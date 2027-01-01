use crate::app::UiCommand;
use notava_audio::{PlaybackSnapshot, RepeatMode};
use notava_core::Song;
use std::path::PathBuf;
use std::thread;
use tokio::sync::mpsc;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub enum MprisUpdate {
    Track {
        song: Option<Song>,
        art_path: Option<PathBuf>,
    },
    Snapshot(PlaybackSnapshot),
    Seeked(f64),
    Shuffle(bool),
    Repeat(RepeatMode),
    Shutdown,
}

#[derive(Clone)]
pub struct MprisHandle {
    tx: mpsc::UnboundedSender<MprisUpdate>,
}

impl MprisHandle {
    pub fn send(&self, update: MprisUpdate) {
        let _ = self.tx.send(update);
    }

    pub fn spawn(cmd_tx: async_channel::Sender<UiCommand>) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let _ = thread::Builder::new()
            .name("notava-mpris".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        warn!("MPRIS runtime failed: {e}");
                        return;
                    }
                };
                let local = tokio::task::LocalSet::new();
                local.block_on(&rt, run_mpris(rx, cmd_tx));
            });
        Self { tx }
    }
}

async fn run_mpris(
    mut rx: mpsc::UnboundedReceiver<MprisUpdate>,
    cmd_tx: async_channel::Sender<UiCommand>,
) {
    use mpris_server::{LoopStatus, Metadata, PlaybackStatus, Player, Time, TrackId};

    let player = match Player::builder("io.github.halildnm.Notava")
        .identity("Notava")
        .desktop_entry("io.github.halildnm.Notava")
        .can_play(true)
        .can_pause(true)
        .can_go_next(true)
        .can_go_previous(true)
        .can_seek(true)
        .can_control(true)
        .can_raise(true)
        .can_quit(true)
        .build()
        .await
    {
        Ok(p) => p,
        Err(e) => {
            warn!("MPRIS2 unavailable (no session D-Bus?): {e}");
            return;
        }
    };

    info!("MPRIS2 interface registered as io.github.halildnm.Notava");

    let c = cmd_tx.clone();
    player.connect_play(move |_| {
        let _ = c.send_blocking(UiCommand::Resume);
    });
    let c = cmd_tx.clone();
    player.connect_pause(move |_| {
        let _ = c.send_blocking(UiCommand::Pause);
    });
    let c = cmd_tx.clone();
    player.connect_stop(move |_| {
        let _ = c.send_blocking(UiCommand::StopPlayback);
    });
    let c = cmd_tx.clone();
    player.connect_play_pause(move |_| {
        let _ = c.send_blocking(UiCommand::TogglePause);
    });
    let c = cmd_tx.clone();
    player.connect_next(move |_| {
        let _ = c.send_blocking(UiCommand::Next);
    });
    let c = cmd_tx.clone();
    player.connect_previous(move |_| {
        let _ = c.send_blocking(UiCommand::Previous);
    });
    let c = cmd_tx.clone();
    player.connect_seek(move |_, offset| {
        let secs = offset.as_micros() as f64 / 1_000_000.0;
        let _ = c.send_blocking(UiCommand::SeekRelative(secs));
    });
    let c = cmd_tx.clone();
    player.connect_set_position(move |_, _id, pos| {
        let secs = pos.as_micros() as f64 / 1_000_000.0;
        let _ = c.send_blocking(UiCommand::SeekAbsolute(secs));
    });
    let c = cmd_tx.clone();
    player.connect_set_shuffle(move |_, shuffle| {
        let _ = c.send_blocking(UiCommand::SetShuffle(shuffle));
    });
    let c = cmd_tx.clone();
    player.connect_set_loop_status(move |_, status| {
        let mode = match status {
            LoopStatus::None => RepeatMode::Off,
            LoopStatus::Playlist => RepeatMode::All,
            LoopStatus::Track => RepeatMode::One,
        };
        let _ = c.send_blocking(UiCommand::SetRepeat(mode));
    });
    let c = cmd_tx.clone();
    player.connect_set_volume(move |_, vol| {
        let pct = (vol.clamp(0.0, 1.0)) * 100.0;
        let _ = c.send_blocking(UiCommand::SetVolume(pct));
    });
    let c = cmd_tx.clone();
    player.connect_raise(move |_| {
        let _ = c.send_blocking(UiCommand::ShowMainWindow);
    });
    let c = cmd_tx.clone();
    player.connect_quit(move |_| {
        let _ = c.send_blocking(UiCommand::Quit);
    });

    tokio::task::spawn_local(player.run());

    let mut current_meta: Option<Metadata> = None;
    let mut current_track_id: Option<String> = None;
    let mut last_status = PlaybackStatus::Stopped;
    let mut last_volume = -1.0_f64;
    let mut last_length_secs: i64 = 0;

    while let Some(msg) = rx.recv().await {
        match msg {
            MprisUpdate::Track { song, art_path } => {
                if let Some(s) = song {
                    current_track_id = Some(s.video_id.clone());
                    let fallback_art = s.high_res_thumbnail();
                    let mut meta = Metadata::new();
                    let safe_id: String = s
                        .video_id
                        .chars()
                        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                        .collect();
                    let path = format!(
                        "/io/github/halildnm/Notava/track/{}",
                        if safe_id.is_empty() { "0" } else { &safe_id }
                    );
                    if let Ok(tid) = TrackId::try_from(path) {
                        meta.set_trackid(Some(tid));
                    }
                    meta.set_title(Some(s.title));
                    if !s.artist.is_empty() {
                        meta.set_artist(Some([s.artist]));
                    }
                    if let Some(al) = s.album_name {
                        meta.set_album(Some(al));
                    }
                    last_length_secs = s.duration_secs.unwrap_or(0) as i64;
                    if last_length_secs > 0 {
                        meta.set_length(Some(Time::from_secs(last_length_secs)));
                    }
                    if let Some(p) = art_path {
                        if let Ok(u) = url::Url::from_file_path(p) {
                            meta.set_art_url(Some(u.to_string()));
                        }
                    } else if let Some(url) = fallback_art {
                        meta.set_art_url(Some(url));
                    }
                    current_meta = Some(meta.clone());
                    let _ = player.set_metadata(meta).await;
                } else {
                    current_track_id = None;
                    current_meta = None;
                    last_length_secs = 0;
                    let _ = player.set_metadata(Metadata::new()).await;
                    let _ = player.set_playback_status(PlaybackStatus::Stopped).await;
                    last_status = PlaybackStatus::Stopped;
                }
            }
            MprisUpdate::Snapshot(snap) => {
                let status = if current_track_id.is_none() {
                    PlaybackStatus::Stopped
                } else if snap.playing {
                    PlaybackStatus::Playing
                } else {
                    PlaybackStatus::Paused
                };
                if status != last_status {
                    last_status = status;
                    let _ = player.set_playback_status(status).await;
                }
                player.set_position(Time::from_micros((snap.position_secs * 1_000_000.0) as i64));
                let dur_i = snap.duration_secs.round() as i64;
                if dur_i > 0 && (dur_i - last_length_secs).abs() >= 2 {
                    if let Some(ref mut meta) = current_meta {
                        last_length_secs = dur_i;
                        meta.set_length(Some(Time::from_secs(dur_i)));
                        let _ = player.set_metadata(meta.clone()).await;
                    }
                }
                let vol = (snap.volume / 100.0).clamp(0.0, 1.0);
                if (vol - last_volume).abs() >= 0.02 {
                    last_volume = vol;
                    let _ = player.set_volume(vol).await;
                }
            }
            MprisUpdate::Seeked(secs) => {
                let _ = player
                    .seeked(Time::from_micros((secs.max(0.0) * 1_000_000.0) as i64))
                    .await;
            }
            MprisUpdate::Shuffle(s) => {
                let _ = player.set_shuffle(s).await;
            }
            MprisUpdate::Repeat(r) => {
                let status = match r {
                    RepeatMode::Off => LoopStatus::None,
                    RepeatMode::All => LoopStatus::Playlist,
                    RepeatMode::One => LoopStatus::Track,
                };
                let _ = player.set_loop_status(status).await;
            }
            MprisUpdate::Shutdown => break,
        }
    }
}
