use crate::mpv_sys;
use anyhow::{anyhow, Result};
use std::ffi::{c_char, c_double, c_int, c_void, CStr, CString};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use tokio::sync::watch;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub enum AudioCommand {
    PlayUrl {
        url: String,
        title: String,
        user_agent: Option<String>,
        referrer: Option<String>,
        headers: Vec<(String, String)>,
    },
    AppendGapless {
        url: String,
    },
    SetEqualizer {
        enabled: bool,
        bands_db: [f64; 7],
        balance: f64,
        loudness_norm: bool,
    },
    SetSpeed(f64),
    Pause,
    Resume,
    TogglePause,
    SeekAbsolute(f64),
    SeekRelative(f64),
    SetVolume(f64),
    Stop,
    Shutdown,
}

pub const EQ_FREQUENCIES: [u32; 7] = [60, 170, 310, 600, 1000, 3000, 6000];

/// Builds a `libmpv` `af` filter string using FFmpeg `lavfi` filters for
/// 7-band parametric EQ, stereo balance, and optional EBU R128 loudness normalization.
pub fn build_af_chain(
    enabled: bool,
    bands_db: [f64; 7],
    balance: f64,
    loudness_norm: bool,
) -> String {
    let mut filters = Vec::new();
    if enabled {
        for (freq, gain) in EQ_FREQUENCIES.iter().zip(bands_db.iter()) {
            let g = gain.clamp(-12.0, 12.0);
            if g.abs() >= 0.05 {
                filters.push(format!("equalizer=f={freq}:t=q:w=1.4:g={g:.2}"));
            }
        }
        let bal = balance.clamp(-1.0, 1.0);
        if bal.abs() >= 0.02 {
            filters.push(format!("stereotools=balance_out={bal:.2}"));
        }
    }
    if loudness_norm {
        filters.push("loudnorm=I=-14:TP=-1.5:LRA=11".to_string());
    }
    if filters.is_empty() {
        String::new()
    } else {
        format!("lavfi=[{}]", filters.join(","))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackSnapshot {
    pub playing: bool,
    pub buffering: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f64,
    pub speed: f64,
    pub track_ended_nonce: u64,
    pub error_nonce: u64,
    pub error: Option<String>,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            playing: false,
            buffering: false,
            position_secs: 0.0,
            duration_secs: 0.0,
            volume: 85.0,
            speed: 1.0,
            track_ended_nonce: 0,
            error_nonce: 0,
            error: None,
        }
    }
}

struct SendHandle(*mut mpv_sys::mpv_handle);
unsafe impl Send for SendHandle {}

/// Thread-safe handle around a dedicated OS thread driving `libmpv`.
#[derive(Clone)]
pub struct MpvEngine {
    cmd_tx: Sender<AudioCommand>,
    state_rx: watch::Receiver<PlaybackSnapshot>,
    wakeup_handle: std::sync::Arc<std::sync::Mutex<Option<SendHandle>>>,
}

impl MpvEngine {
    pub fn start(initial_volume: f64) -> Result<Self> {
        let initial = PlaybackSnapshot {
            volume: initial_volume.clamp(0.0, 100.0),
            ..Default::default()
        };
        let (cmd_tx, cmd_rx) = mpsc::channel::<AudioCommand>();
        let (state_tx, state_rx) = watch::channel(initial.clone());
        let wakeup_handle = std::sync::Arc::new(std::sync::Mutex::new(None));
        let wakeup_slot = wakeup_handle.clone();

        let (ready_tx, ready_rx) = mpsc::channel::<Result<()>>();

        thread::Builder::new()
            .name("notava-mpv".into())
            .spawn(move || run_mpv_thread(cmd_rx, state_tx, wakeup_slot, ready_tx, initial))?;

        ready_rx
            .recv()
            .map_err(|_| anyhow!("libmpv thread exited before initialization"))??;

        Ok(Self {
            cmd_tx,
            state_rx,
            wakeup_handle,
        })
    }

    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.cmd_tx.send(cmd);
        if let Ok(guard) = self.wakeup_handle.lock() {
            if let Some(h) = guard.as_ref() {
                unsafe { mpv_sys::mpv_wakeup(h.0) };
            }
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<PlaybackSnapshot> {
        self.state_rx.clone()
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.state_rx.borrow().clone()
    }
}

fn mpv_err(code: c_int) -> String {
    unsafe {
        let ptr = mpv_sys::mpv_error_string(code);
        if ptr.is_null() {
            format!("mpv error {code}")
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }
}

unsafe fn set_opt(handle: *mut mpv_sys::mpv_handle, key: &str, val: &str) {
    if let (Ok(k), Ok(v)) = (CString::new(key), CString::new(val)) {
        let rc = mpv_sys::mpv_set_option_string(handle, k.as_ptr(), v.as_ptr());
        if rc < 0 {
            warn!("mpv option {key}={val} ignored: {}", mpv_err(rc));
        }
    }
}

unsafe fn set_prop_str(handle: *mut mpv_sys::mpv_handle, key: &str, val: &str) {
    if let (Ok(k), Ok(v)) = (CString::new(key), CString::new(val)) {
        let rc = mpv_sys::mpv_set_property_string(handle, k.as_ptr(), v.as_ptr());
        if rc < 0 {
            warn!("mpv property {key} ignored: {}", mpv_err(rc));
        }
    }
}

/// Applies per-stream HTTP identity (`user-agent`, `referrer`, and `http-header-fields`)
/// using `MPV_FORMAT_NODE_ARRAY` so values containing commas (e.g. `Accept-Language`)
/// are preserved verbatim.
unsafe fn set_http_headers(
    handle: *mut mpv_sys::mpv_handle,
    user_agent: Option<&str>,
    referrer: Option<&str>,
    headers: &[(String, String)],
) {
    set_prop_str(handle, "user-agent", user_agent.unwrap_or("libmpv"));
    set_prop_str(handle, "referrer", referrer.unwrap_or(""));

    let cstrings: Vec<CString> = headers
        .iter()
        .filter(|(k, _)| !k.trim().is_empty())
        .filter_map(|(k, v)| CString::new(format!("{k}: {v}")).ok())
        .collect();

    let mut nodes: Vec<mpv_sys::mpv_node> = cstrings
        .iter()
        .map(|s| mpv_sys::mpv_node {
            u: mpv_sys::mpv_node_u {
                string: s.as_ptr().cast_mut(),
            },
            format: mpv_sys::MPV_FORMAT_STRING,
        })
        .collect();

    let mut list = mpv_sys::mpv_node_list {
        num: nodes.len() as c_int,
        values: if nodes.is_empty() {
            std::ptr::null_mut()
        } else {
            nodes.as_mut_ptr()
        },
        keys: std::ptr::null_mut(),
    };

    let mut root = mpv_sys::mpv_node {
        u: mpv_sys::mpv_node_u { list: &mut list },
        format: mpv_sys::MPV_FORMAT_NODE_ARRAY,
    };

    let rc = mpv_sys::mpv_set_property(
        handle,
        c"http-header-fields".as_ptr(),
        mpv_sys::MPV_FORMAT_NODE,
        (&mut root as *mut mpv_sys::mpv_node).cast::<c_void>(),
    );
    if rc < 0 {
        warn!("mpv http-header-fields ignored: {}", mpv_err(rc));
    }
    // `cstrings`, `nodes`, `list`, and `root` stay alive until after `mpv_set_property` returns.
}

unsafe fn observe(handle: *mut mpv_sys::mpv_handle, name: &str, format: c_int, id: u64) {
    if let Ok(n) = CString::new(name) {
        mpv_sys::mpv_observe_property(handle, id, n.as_ptr(), format);
    }
}

unsafe fn run_cmd(handle: *mut mpv_sys::mpv_handle, args: &[&str]) -> Result<()> {
    let cargs: Vec<CString> = args
        .iter()
        .map(|s| CString::new(*s))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut ptrs: Vec<*const c_char> = cargs.iter().map(|s| s.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    let rc = mpv_sys::mpv_command(handle, ptrs.as_ptr());
    if rc < 0 {
        Err(anyhow!("mpv command {:?} failed: {}", args, mpv_err(rc)))
    } else {
        Ok(())
    }
}

fn should_replace_log_error(
    current: Option<&(c_int, String)>,
    new_level: c_int,
    new_text: &str,
) -> bool {
    let is_high_signal = |s: &str| {
        s.contains("403")
            || s.contains("404")
            || s.contains("HTTP")
            || s.contains("TLS")
            || s.contains("SSL")
            || s.contains("Server returned")
    };
    match current {
        None => true,
        Some((prev_level, prev_text)) => {
            if is_high_signal(new_text) && !is_high_signal(prev_text) {
                true
            } else if is_high_signal(prev_text) && !is_high_signal(new_text) {
                false
            } else {
                new_level < *prev_level
            }
        }
    }
}

fn compact_log_text(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= 200 {
        trimmed.to_string()
    } else {
        let cut: String = trimmed.chars().take(200).collect();
        format!("{cut}…")
    }
}

/// libmpv strictly requires `LC_NUMERIC="C"` (GTK4's `setlocale(LC_ALL, "")` sets
/// locale-specific decimal separators like `tr_TR.UTF-8`, making `mpv_create()` return NULL).
/// Setting only `LC_NUMERIC` preserves `LC_MESSAGES`/`LANG` for Turkish UI & system dialogs.
pub fn ensure_c_numeric_locale() {
    unsafe {
        libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
    }
}

fn run_mpv_thread(
    cmd_rx: Receiver<AudioCommand>,
    state_tx: watch::Sender<PlaybackSnapshot>,
    wakeup_slot: std::sync::Arc<std::sync::Mutex<Option<SendHandle>>>,
    ready_tx: Sender<Result<()>>,
    mut state: PlaybackSnapshot,
) {
    ensure_c_numeric_locale();
    let handle = unsafe { mpv_sys::mpv_create() };
    if handle.is_null() {
        let _ = ready_tx.send(Err(anyhow!("mpv_create returned null")));
        return;
    }

    unsafe {
        set_opt(handle, "vid", "no");
        set_opt(handle, "audio-display", "no");
        set_opt(handle, "ao", "pipewire,pulse,alsa,null");
        set_opt(handle, "gapless-audio", "yes");
        set_opt(handle, "audio-client-name", "Notava");
        set_opt(handle, "cache", "yes");
        set_opt(handle, "demuxer-max-bytes", "32MiB");
        set_opt(handle, "demuxer-readahead-secs", "20");
        set_opt(handle, "network-timeout", "15");
        set_opt(
            handle,
            "stream-lavf-o",
            "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5",
        );
        set_opt(handle, "ytdl", "no");
        set_opt(
            handle,
            "volume",
            &format!("{:.1}", state.volume.clamp(0.0, 100.0)),
        );

        let init_rc = mpv_sys::mpv_initialize(handle);
        if init_rc < 0 {
            let err = mpv_err(init_rc);
            mpv_sys::mpv_terminate_destroy(handle);
            let _ = ready_tx.send(Err(anyhow!("mpv_initialize failed: {err}")));
            return;
        }

        let _ = mpv_sys::mpv_request_log_messages(handle, c"warn".as_ptr());

        observe(handle, "pause", mpv_sys::MPV_FORMAT_FLAG, 1);
        observe(handle, "time-pos", mpv_sys::MPV_FORMAT_DOUBLE, 2);
        observe(handle, "duration", mpv_sys::MPV_FORMAT_DOUBLE, 3);
        observe(handle, "core-idle", mpv_sys::MPV_FORMAT_FLAG, 4);
        observe(handle, "paused-for-cache", mpv_sys::MPV_FORMAT_FLAG, 5);
        observe(handle, "volume", mpv_sys::MPV_FORMAT_DOUBLE, 6);
        observe(handle, "speed", mpv_sys::MPV_FORMAT_DOUBLE, 7);
    }

    if let Ok(mut g) = wakeup_slot.lock() {
        *g = Some(SendHandle(handle));
    }
    info!("libmpv engine initialized");
    let _ = ready_tx.send(Ok(()));

    let mut paused = true;
    let mut core_idle = true;
    let mut buffering = false;
    let mut suppress_next_eof = false;
    let mut has_gapless_appended = false;
    let mut last_log_error: Option<(c_int, String)> = None;
    let mut running = true;

    while running {
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AudioCommand::PlayUrl {
                    url,
                    title,
                    user_agent,
                    referrer,
                    headers,
                } => {
                    suppress_next_eof = true;
                    has_gapless_appended = false;
                    buffering = false;
                    last_log_error = None;
                    state.error = None;
                    state.position_secs = 0.0;
                    state.duration_secs = 0.0;
                    state.buffering = true;
                    unsafe {
                        set_http_headers(
                            handle,
                            user_agent.as_deref(),
                            referrer.as_deref(),
                            &headers,
                        );
                        set_prop_str(handle, "force-media-title", &title);
                    }
                    if let Err(e) = unsafe { run_cmd(handle, &["loadfile", &url, "replace"]) } {
                        state.error = Some(e.to_string());
                        state.error_nonce += 1;
                        state.buffering = false;
                        state.playing = false;
                    } else {
                        let mut flag: c_int = 0;
                        if let Ok(k) = CString::new("pause") {
                            unsafe {
                                mpv_sys::mpv_set_property(
                                    handle,
                                    k.as_ptr(),
                                    mpv_sys::MPV_FORMAT_FLAG,
                                    (&mut flag as *mut c_int).cast::<c_void>(),
                                );
                            }
                        }
                        paused = false;
                    }
                    let _ = state_tx.send(state.clone());
                }
                AudioCommand::AppendGapless { url } => {
                    if has_gapless_appended {
                        let _ = unsafe { run_cmd(handle, &["playlist-remove", "1"]) };
                    }
                    if unsafe { run_cmd(handle, &["loadfile", &url, "append"]) }.is_ok() {
                        has_gapless_appended = true;
                    }
                }
                AudioCommand::SetEqualizer {
                    enabled,
                    bands_db,
                    balance,
                    loudness_norm,
                } => {
                    let af = build_af_chain(enabled, bands_db, balance, loudness_norm);
                    unsafe {
                        set_prop_str(handle, "af", &af);
                    }
                }
                AudioCommand::SetSpeed(spd) => {
                    let mut s: c_double = spd.clamp(0.5, 2.0);
                    if let Ok(k) = CString::new("speed") {
                        unsafe {
                            mpv_sys::mpv_set_property(
                                handle,
                                k.as_ptr(),
                                mpv_sys::MPV_FORMAT_DOUBLE,
                                (&mut s as *mut c_double).cast::<c_void>(),
                            );
                        }
                    }
                    state.speed = s;
                    let _ = state_tx.send(state.clone());
                }
                AudioCommand::Pause => {
                    let mut flag: c_int = 1;
                    if let Ok(k) = CString::new("pause") {
                        unsafe {
                            mpv_sys::mpv_set_property(
                                handle,
                                k.as_ptr(),
                                mpv_sys::MPV_FORMAT_FLAG,
                                (&mut flag as *mut c_int).cast::<c_void>(),
                            );
                        }
                    }
                }
                AudioCommand::Resume => {
                    let mut flag: c_int = 0;
                    if let Ok(k) = CString::new("pause") {
                        unsafe {
                            mpv_sys::mpv_set_property(
                                handle,
                                k.as_ptr(),
                                mpv_sys::MPV_FORMAT_FLAG,
                                (&mut flag as *mut c_int).cast::<c_void>(),
                            );
                        }
                    }
                }
                AudioCommand::TogglePause => {
                    let _ = unsafe { run_cmd(handle, &["cycle", "pause"]) };
                }
                AudioCommand::SeekAbsolute(secs) => {
                    let target = format!("{:.2}", secs.max(0.0));
                    let _ = unsafe { run_cmd(handle, &["seek", &target, "absolute"]) };
                }
                AudioCommand::SeekRelative(delta) => {
                    let target = format!("{:.2}", delta);
                    let _ = unsafe { run_cmd(handle, &["seek", &target, "relative"]) };
                }
                AudioCommand::SetVolume(vol) => {
                    let mut v: c_double = vol.clamp(0.0, 100.0);
                    if let Ok(k) = CString::new("volume") {
                        unsafe {
                            mpv_sys::mpv_set_property(
                                handle,
                                k.as_ptr(),
                                mpv_sys::MPV_FORMAT_DOUBLE,
                                (&mut v as *mut c_double).cast::<c_void>(),
                            );
                        }
                    }
                    state.volume = v;
                    let _ = state_tx.send(state.clone());
                }
                AudioCommand::Stop => {
                    suppress_next_eof = true;
                    has_gapless_appended = false;
                    buffering = false;
                    last_log_error = None;
                    let _ = unsafe { run_cmd(handle, &["stop"]) };
                    state.playing = false;
                    state.buffering = false;
                    state.position_secs = 0.0;
                    state.duration_secs = 0.0;
                    let _ = state_tx.send(state.clone());
                }
                AudioCommand::Shutdown => {
                    running = false;
                    break;
                }
            }
        }

        if !running {
            break;
        }

        let ev = unsafe { mpv_sys::mpv_wait_event(handle, 0.25) };
        if ev.is_null() {
            continue;
        }
        let event = unsafe { &*ev };
        let mut changed = false;

        match event.event_id {
            mpv_sys::MPV_EVENT_SHUTDOWN => break,
            mpv_sys::MPV_EVENT_LOG_MESSAGE if !event.data.is_null() => {
                let msg = unsafe { &*(event.data.cast::<mpv_sys::mpv_event_log_message>()) };
                let prefix = if msg.prefix.is_null() {
                    "mpv".to_string()
                } else {
                    unsafe { CStr::from_ptr(msg.prefix) }
                        .to_string_lossy()
                        .into_owned()
                };
                let level = if msg.level.is_null() {
                    "warn".to_string()
                } else {
                    unsafe { CStr::from_ptr(msg.level) }
                        .to_string_lossy()
                        .into_owned()
                };
                let text = if msg.text.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(msg.text) }
                        .to_string_lossy()
                        .into_owned()
                };
                let compact = compact_log_text(&text);
                if !compact.is_empty() {
                    warn!("libmpv [{prefix}] {level}: {compact}");
                    let relevant_prefix = matches!(
                        prefix.as_str(),
                        "ffmpeg" | "stream" | "demux" | "ao" | "cplayer" | "http" | "tls"
                    ) || prefix.starts_with("ffmpeg/");
                    if msg.log_level <= mpv_sys::MPV_LOG_LEVEL_ERROR
                        || (msg.log_level <= mpv_sys::MPV_LOG_LEVEL_WARN && relevant_prefix)
                    {
                        let summary = format!("{prefix}: {compact}");
                        if should_replace_log_error(
                            last_log_error.as_ref(),
                            msg.log_level,
                            &summary,
                        ) {
                            last_log_error = Some((msg.log_level, summary));
                        }
                    }
                }
            }
            mpv_sys::MPV_EVENT_START_FILE => {
                suppress_next_eof = false;
                state.buffering = true;
                changed = true;
            }
            mpv_sys::MPV_EVENT_FILE_LOADED => {
                buffering = false;
                state.buffering = false;
                state.error = None;
                last_log_error = None;
                changed = true;
            }
            mpv_sys::MPV_EVENT_END_FILE if !event.data.is_null() => {
                let end = unsafe { &*(event.data.cast::<mpv_sys::mpv_event_end_file>()) };
                match end.reason {
                    mpv_sys::MPV_END_FILE_REASON_EOF => {
                        if suppress_next_eof {
                            suppress_next_eof = false;
                        } else {
                            state.track_ended_nonce += 1;
                            changed = true;
                        }
                    }
                    mpv_sys::MPV_END_FILE_REASON_ERROR => {
                        let base = mpv_err(end.error);
                        let combined = match last_log_error.take() {
                            Some((_, detail)) => format!("{base} ({detail})"),
                            None => base,
                        };
                        buffering = false;
                        state.error = Some(combined);
                        state.error_nonce += 1;
                        state.playing = false;
                        state.buffering = false;
                        changed = true;
                    }
                    _ => {}
                }
            }
            mpv_sys::MPV_EVENT_PROPERTY_CHANGE if !event.data.is_null() => {
                let prop = unsafe { &*(event.data.cast::<mpv_sys::mpv_event_property>()) };
                if !prop.data.is_null() {
                    match event.reply_userdata {
                        1 if prop.format == mpv_sys::MPV_FORMAT_FLAG => {
                            paused = unsafe { *(prop.data.cast::<c_int>()) } != 0;
                            state.playing = !paused && !core_idle;
                            changed = true;
                        }
                        2 if prop.format == mpv_sys::MPV_FORMAT_DOUBLE => {
                            let pos = unsafe { *(prop.data.cast::<c_double>()) }.max(0.0);
                            if (pos - state.position_secs).abs() >= 0.08 {
                                state.position_secs = pos;
                                changed = true;
                            }
                        }
                        3 if prop.format == mpv_sys::MPV_FORMAT_DOUBLE => {
                            let dur = unsafe { *(prop.data.cast::<c_double>()) }.max(0.0);
                            if (dur - state.duration_secs).abs() >= 0.1 {
                                state.duration_secs = dur;
                                changed = true;
                            }
                        }
                        4 if prop.format == mpv_sys::MPV_FORMAT_FLAG => {
                            core_idle = unsafe { *(prop.data.cast::<c_int>()) } != 0;
                            state.playing = !paused && !core_idle;
                            changed = true;
                        }
                        5 if prop.format == mpv_sys::MPV_FORMAT_FLAG => {
                            buffering = unsafe { *(prop.data.cast::<c_int>()) } != 0;
                            state.buffering = buffering;
                            changed = true;
                        }
                        6 if prop.format == mpv_sys::MPV_FORMAT_DOUBLE => {
                            let vol = unsafe { *(prop.data.cast::<c_double>()) }.clamp(0.0, 100.0);
                            if (vol - state.volume).abs() >= 0.5 {
                                state.volume = vol;
                                changed = true;
                            }
                        }
                        7 if prop.format == mpv_sys::MPV_FORMAT_DOUBLE => {
                            let spd = unsafe { *(prop.data.cast::<c_double>()) }.clamp(0.5, 2.0);
                            if (spd - state.speed).abs() >= 0.01 {
                                state.speed = spd;
                                changed = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }

        if changed {
            state.playing = !paused && !core_idle && !buffering;
            let _ = state_tx.send(state.clone());
        }
    }

    if let Ok(mut g) = wakeup_slot.lock() {
        *g = None;
    }
    unsafe { mpv_sys::mpv_terminate_destroy(handle) };
    info!("libmpv engine shut down");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpv_engine_starts_and_shuts_down_cleanly_in_headless_env() {
        let engine = MpvEngine::start(70.0).expect("libmpv should initialize with null fallback");
        assert!((engine.snapshot().volume - 70.0).abs() < 0.1);
        engine.send(AudioCommand::SetVolume(55.0));
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert!((engine.snapshot().volume - 55.0).abs() < 1.0);
        engine.send(AudioCommand::Shutdown);
        std::thread::sleep(std::time::Duration::from_millis(80));
    }

    #[test]
    fn locale_is_reset_to_c_for_libmpv() {
        unsafe {
            libc::setlocale(libc::LC_ALL, c"".as_ptr());
        }
        ensure_c_numeric_locale();
        let active = unsafe {
            let ptr = libc::setlocale(libc::LC_NUMERIC, std::ptr::null());
            assert!(!ptr.is_null());
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        };
        assert_eq!(active, "C");
        let engine = MpvEngine::start(65.0).expect("libmpv should start after LC_NUMERIC=C");
        engine.send(AudioCommand::Shutdown);
        std::thread::sleep(std::time::Duration::from_millis(80));
    }

    #[test]
    fn mpv_engine_accepts_headers_and_increments_error_nonce_on_missing_file() {
        let engine = MpvEngine::start(60.0).expect("libmpv should start");
        engine.send(AudioCommand::PlayUrl {
            url: "/nonexistent/notava-test-missing-audio.opus".into(),
            title: "Test".into(),
            user_agent: Some("NotavaTest/1.0".into()),
            referrer: Some("https://www.youtube.com/".into()),
            headers: vec![("Accept-Language".into(), "tr-TR,tr;q=0.9,en;q=0.8".into())],
        });
        let mut saw_error = false;
        for _ in 0..30 {
            let snap = engine.snapshot();
            if snap.error_nonce > 0 && snap.error.is_some() {
                saw_error = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        engine.send(AudioCommand::Shutdown);
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert!(saw_error, "expected libmpv error_nonce to increment");
    }

    #[test]
    fn af_chain_builds_valid_lavfi_expressions() {
        assert_eq!(build_af_chain(false, [3.0; 7], 0.0, false), "");
        assert_eq!(build_af_chain(true, [0.0; 7], 0.0, false), "");
        let chain = build_af_chain(true, [4.0, 0.0, 0.0, 0.0, 0.0, 0.0, -2.5], 0.25, true);
        assert!(chain.starts_with("lavfi=["));
        assert!(chain.ends_with(']'));
        assert!(chain.contains("equalizer=f=60:t=q:w=1.4:g=4.00"));
        assert!(chain.contains("equalizer=f=6000:t=q:w=1.4:g=-2.50"));
        assert!(chain.contains("stereotools=balance_out=0.25"));
        assert!(chain.contains("loudnorm=I=-14:TP=-1.5:LRA=11"));
    }
}
