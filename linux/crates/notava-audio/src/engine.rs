use crate::mpv_sys;
use anyhow::{anyhow, Result};
use std::ffi::{c_char, c_double, c_int, c_void, CStr, CString};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use tokio::sync::watch;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub enum AudioCommand {
    PlayUrl { url: String, title: String },
    AppendGapless { url: String },
    Pause,
    Resume,
    TogglePause,
    SeekAbsolute(f64),
    SeekRelative(f64),
    SetVolume(f64),
    Stop,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackSnapshot {
    pub playing: bool,
    pub buffering: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub volume: f64,
    pub track_ended_nonce: u64,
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
            track_ended_nonce: 0,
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

        observe(handle, "pause", mpv_sys::MPV_FORMAT_FLAG, 1);
        observe(handle, "time-pos", mpv_sys::MPV_FORMAT_DOUBLE, 2);
        observe(handle, "duration", mpv_sys::MPV_FORMAT_DOUBLE, 3);
        observe(handle, "core-idle", mpv_sys::MPV_FORMAT_FLAG, 4);
        observe(handle, "paused-for-cache", mpv_sys::MPV_FORMAT_FLAG, 5);
        observe(handle, "volume", mpv_sys::MPV_FORMAT_DOUBLE, 6);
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
    let mut running = true;

    while running {
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AudioCommand::PlayUrl { url, title } => {
                    suppress_next_eof = true;
                    state.error = None;
                    state.position_secs = 0.0;
                    state.duration_secs = 0.0;
                    state.buffering = true;
                    if let Ok(k) = CString::new("force-media-title") {
                        if let Ok(v) = CString::new(title) {
                            unsafe {
                                mpv_sys::mpv_set_property_string(handle, k.as_ptr(), v.as_ptr())
                            };
                        }
                    }
                    if let Err(e) = unsafe { run_cmd(handle, &["loadfile", &url, "replace"]) } {
                        state.error = Some(e.to_string());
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
                    let _ = unsafe { run_cmd(handle, &["loadfile", &url, "append"]) };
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
                    let _ = unsafe { run_cmd(handle, &["stop"]) };
                    state.playing = false;
                    state.buffering = false;
                    state.position_secs = 0.0;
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
            mpv_sys::MPV_EVENT_START_FILE => {
                suppress_next_eof = false;
                state.buffering = true;
                changed = true;
            }
            mpv_sys::MPV_EVENT_FILE_LOADED => {
                state.buffering = false;
                state.error = None;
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
                        state.error = Some(mpv_err(end.error));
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
}
