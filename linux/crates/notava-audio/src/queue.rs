use notava_core::Song;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// Queue state supporting Play Next, gapless tail radio replacement, shuffle, repeat, and reordering.
#[derive(Debug, Clone)]
pub struct PlaybackQueue {
    tracks: Vec<Song>,
    current_index: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
}

impl Default for PlaybackQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackQueue {
    pub fn new() -> Self {
        Self {
            tracks: Vec::new(),
            current_index: None,
            shuffle: false,
            repeat: RepeatMode::Off,
        }
    }

    pub fn tracks(&self) -> &[Song] {
        &self.tracks
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    pub fn current_track(&self) -> Option<&Song> {
        self.current_index.and_then(|i| self.tracks.get(i))
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        self.shuffle = shuffle;
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
    }

    pub fn play_tracks(&mut self, songs: Vec<Song>, start_index: usize) -> Option<&Song> {
        if songs.is_empty() {
            self.tracks.clear();
            self.current_index = None;
            return None;
        }
        let idx = start_index.min(songs.len() - 1);
        self.tracks = songs;
        self.current_index = Some(idx);
        self.tracks.get(idx)
    }

    pub fn jump_to(&mut self, index: usize) -> Option<&Song> {
        if index < self.tracks.len() {
            self.current_index = Some(index);
            self.tracks.get(index)
        } else {
            None
        }
    }

    /// Inserts `song` immediately after the currently playing track (or starts queue if empty).
    pub fn play_next(&mut self, song: Song) {
        if let Some(cur) = self.current_index {
            let insert_at = (cur + 1).min(self.tracks.len());
            self.tracks.insert(insert_at, song);
        } else {
            self.tracks.push(song);
            self.current_index = Some(0);
        }
    }

    pub fn add_to_queue(&mut self, song: Song) {
        if self.tracks.is_empty() {
            self.current_index = Some(0);
        }
        self.tracks.push(song);
    }

    /// Replaces everything after `current_index` with `radio_tracks` if `seed_video_id` is still active.
    pub fn replace_tail_with_radio(
        &mut self,
        seed_video_id: &str,
        radio_tracks: Vec<Song>,
    ) -> bool {
        let Some(cur) = self.current_index else {
            return false;
        };
        let matches = self
            .tracks
            .get(cur)
            .map(|s| s.video_id == seed_video_id)
            .unwrap_or(false);
        if !matches || radio_tracks.is_empty() {
            return false;
        }
        self.tracks.truncate(cur + 1);
        for song in radio_tracks {
            if song.video_id != seed_video_id {
                self.tracks.push(song);
            }
        }
        true
    }

    pub fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.tracks.len() || to >= self.tracks.len() || from == to {
            return;
        }
        let item = self.tracks.remove(from);
        self.tracks.insert(to, item);
        self.current_index = self.current_index.map(|cur| {
            if cur == from {
                to
            } else if from < cur && cur <= to {
                cur - 1
            } else if to <= cur && cur < from {
                cur + 1
            } else {
                cur
            }
        });
    }

    pub fn remove(&mut self, index: usize) -> Option<Song> {
        if index >= self.tracks.len() {
            return None;
        }
        let removed = self.tracks.remove(index);
        if self.tracks.is_empty() {
            self.current_index = None;
        } else if let Some(cur) = self.current_index {
            if index < cur {
                self.current_index = Some(cur - 1);
            } else if index == cur {
                self.current_index = Some(cur.min(self.tracks.len() - 1));
            }
        }
        Some(removed)
    }

    pub fn next_index(&self, automatic: bool) -> Option<usize> {
        let cur = self.current_index?;
        if self.tracks.is_empty() {
            return None;
        }
        if automatic && self.repeat == RepeatMode::One {
            return Some(cur);
        }
        if self.shuffle && self.tracks.len() > 1 {
            let step = (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as usize)
                .unwrap_or(1)
                % (self.tracks.len() - 1))
                + 1;
            return Some((cur + step) % self.tracks.len());
        }
        if cur + 1 < self.tracks.len() {
            Some(cur + 1)
        } else if self.repeat == RepeatMode::All || (!automatic && self.repeat == RepeatMode::One) {
            Some(0)
        } else {
            None
        }
    }

    pub fn prev_index(&self) -> Option<usize> {
        let cur = self.current_index?;
        if self.tracks.is_empty() {
            return None;
        }
        if cur > 0 {
            Some(cur - 1)
        } else if self.repeat == RepeatMode::All {
            Some(self.tracks.len() - 1)
        } else {
            Some(0)
        }
    }

    pub fn peek_next(&self) -> Option<&Song> {
        let idx = self.next_index(true)?;
        self.tracks.get(idx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> Song {
        Song {
            video_id: id.into(),
            title: id.into(),
            artist: "Artist".into(),
            artist_id: None,
            album_id: None,
            album_name: None,
            thumbnail_url: None,
            duration_text: None,
            duration_secs: None,
            is_explicit: false,
            is_video: false,
            local_path: None,
        }
    }

    #[test]
    fn play_next_and_replace_tail_with_radio() {
        let mut q = PlaybackQueue::new();
        q.play_tracks(vec![song("a"), song("b")], 0);
        q.play_next(song("n"));
        assert_eq!(
            q.tracks()
                .iter()
                .map(|s| s.video_id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "n", "b"]
        );
        assert!(q.replace_tail_with_radio("a", vec![song("r1"), song("a"), song("r2")]));
        assert_eq!(
            q.tracks()
                .iter()
                .map(|s| s.video_id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "r1", "r2"]
        );
        assert!(!q.replace_tail_with_radio("wrong", vec![song("x")]));
    }

    #[test]
    fn move_and_remove_preserve_current_index() {
        let mut q = PlaybackQueue::new();
        q.play_tracks(vec![song("a"), song("b"), song("c"), song("d")], 2);
        q.move_item(0, 3);
        assert_eq!(q.current_track().unwrap().video_id, "c");
        assert_eq!(q.current_index(), Some(1));
        q.remove(0);
        assert_eq!(q.current_track().unwrap().video_id, "c");
        assert_eq!(q.current_index(), Some(0));
    }

    #[test]
    fn repeat_modes_advance_correctly() {
        let mut q = PlaybackQueue::new();
        q.play_tracks(vec![song("a"), song("b")], 1);
        assert_eq!(q.next_index(true), None);
        q.set_repeat(RepeatMode::All);
        assert_eq!(q.next_index(true), Some(0));
        assert_eq!(q.prev_index(), Some(0));
        q.set_repeat(RepeatMode::One);
        assert_eq!(q.next_index(true), Some(1));
        assert_eq!(q.next_index(false), Some(0));
    }
}
