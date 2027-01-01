use notava_core::Song;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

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

/// Queue state supporting Play Next preservation, deterministic Fisher-Yates shuffle,
/// repeat modes, gapless tail radio replacement, reordering, and SQLite persistence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybackQueue {
    tracks: Vec<Song>,
    current_index: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    #[serde(default)]
    shuffle_order: Vec<usize>,
    #[serde(default)]
    shuffle_pos: usize,
    /// Number of user-inserted "Play Next" items immediately after `current_index`.
    #[serde(default)]
    user_queued_count: usize,
    #[serde(skip, default = "default_seed")]
    rng_state: u64,
}

fn default_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15);
    if nanos == 0 {
        0x9e37_79b9_7f4a_7c15
    } else {
        nanos
    }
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
            shuffle_order: Vec::new(),
            shuffle_pos: 0,
            user_queued_count: 0,
            rng_state: default_seed(),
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
        if self.shuffle == shuffle {
            return;
        }
        self.shuffle = shuffle;
        if shuffle {
            self.rebuild_shuffle_order();
        } else {
            self.shuffle_order.clear();
            self.shuffle_pos = 0;
        }
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng_state;
        if x == 0 {
            x = default_seed();
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    fn rebuild_shuffle_order(&mut self) {
        let len = self.tracks.len();
        if len == 0 {
            self.shuffle_order.clear();
            self.shuffle_pos = 0;
            return;
        }
        let mut rest: Vec<usize> = (0..len)
            .filter(|&i| Some(i) != self.current_index)
            .collect();
        // Fisher-Yates shuffle
        for i in (1..rest.len()).rev() {
            let j = (self.next_rand() as usize) % (i + 1);
            rest.swap(i, j);
        }
        let mut order = Vec::with_capacity(len);
        if let Some(cur) = self.current_index.filter(|&i| i < len) {
            order.push(cur);
        }
        order.extend(rest);
        self.shuffle_order = order;
        self.shuffle_pos = 0;
    }

    fn ensure_shuffle_valid(&self) -> bool {
        self.shuffle
            && self.tracks.len() > 1
            && self.shuffle_order.len() == self.tracks.len()
            && self.shuffle_pos < self.shuffle_order.len()
    }

    pub fn play_tracks(&mut self, songs: Vec<Song>, start_index: usize) -> Option<&Song> {
        self.user_queued_count = 0;
        if songs.is_empty() {
            self.tracks.clear();
            self.current_index = None;
            self.shuffle_order.clear();
            self.shuffle_pos = 0;
            return None;
        }
        let idx = start_index.min(songs.len() - 1);
        self.tracks = songs;
        self.current_index = Some(idx);
        if self.shuffle {
            self.rebuild_shuffle_order();
        } else {
            self.shuffle_order.clear();
            self.shuffle_pos = 0;
        }
        self.tracks.get(idx)
    }

    pub fn jump_to(&mut self, index: usize) -> Option<&Song> {
        if index < self.tracks.len() {
            if let Some(cur) = self.current_index {
                if index > cur && index <= cur + self.user_queued_count {
                    self.user_queued_count = self.user_queued_count.saturating_sub(index - cur);
                } else if index != cur {
                    self.user_queued_count = 0;
                }
            }
            self.current_index = Some(index);
            if self.shuffle {
                if let Some(pos) = self.shuffle_order.iter().position(|&i| i == index) {
                    self.shuffle_pos = pos;
                } else {
                    self.rebuild_shuffle_order();
                }
            }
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
            self.user_queued_count += 1;
            if self.shuffle {
                for idx in &mut self.shuffle_order {
                    if *idx >= insert_at {
                        *idx += 1;
                    }
                }
                let order_insert = (self.shuffle_pos + 1).min(self.shuffle_order.len());
                self.shuffle_order.insert(order_insert, insert_at);
            }
        } else {
            self.tracks.push(song);
            self.current_index = Some(0);
            self.user_queued_count = 0;
            if self.shuffle {
                self.rebuild_shuffle_order();
            }
        }
    }

    pub fn add_to_queue(&mut self, song: Song) {
        let new_idx = self.tracks.len();
        if self.tracks.is_empty() {
            self.current_index = Some(0);
        }
        self.tracks.push(song);
        if self.shuffle {
            self.shuffle_order.push(new_idx);
        }
    }

    /// Appends `radio_tracks` after `current_index` and any user-queued "Play Next" items
    /// if `seed_video_id` is still active. Preserves user-added Play Next tracks.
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
        let keep_end = (cur + 1 + self.user_queued_count).min(self.tracks.len());
        self.tracks.truncate(keep_end);
        let mut existing: HashSet<String> =
            self.tracks.iter().map(|s| s.video_id.clone()).collect();
        existing.insert(seed_video_id.to_string());
        for song in radio_tracks {
            if existing.insert(song.video_id.clone()) {
                self.tracks.push(song);
            }
        }
        if self.shuffle {
            self.rebuild_shuffle_order();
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
        if self.shuffle {
            self.rebuild_shuffle_order();
        }
    }

    pub fn remove(&mut self, index: usize) -> Option<Song> {
        if index >= self.tracks.len() {
            return None;
        }
        let removed = self.tracks.remove(index);
        if let Some(cur) = self.current_index {
            if index > cur && index <= cur + self.user_queued_count {
                self.user_queued_count = self.user_queued_count.saturating_sub(1);
            }
        }
        if self.tracks.is_empty() {
            self.current_index = None;
            self.user_queued_count = 0;
            self.shuffle_order.clear();
            self.shuffle_pos = 0;
        } else if let Some(cur) = self.current_index {
            if index < cur {
                self.current_index = Some(cur - 1);
            } else if index == cur {
                self.current_index = Some(cur.min(self.tracks.len() - 1));
            }
        }
        if self.shuffle && !self.tracks.is_empty() {
            self.rebuild_shuffle_order();
        }
        Some(removed)
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
        self.current_index = None;
        self.user_queued_count = 0;
        self.shuffle_order.clear();
        self.shuffle_pos = 0;
    }

    pub fn next_index(&self, automatic: bool) -> Option<usize> {
        let cur = self.current_index?;
        if self.tracks.is_empty() {
            return None;
        }
        if automatic && self.repeat == RepeatMode::One {
            return Some(cur);
        }
        if self.ensure_shuffle_valid() {
            let next_pos = self.shuffle_pos + 1;
            if next_pos < self.shuffle_order.len() {
                return self.shuffle_order.get(next_pos).copied();
            }
            if self.repeat == RepeatMode::All || (!automatic && self.repeat == RepeatMode::One) {
                return self.shuffle_order.first().copied();
            }
            return None;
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
        if self.ensure_shuffle_valid() {
            if self.shuffle_pos > 0 {
                return self.shuffle_order.get(self.shuffle_pos - 1).copied();
            }
            if self.repeat == RepeatMode::All {
                return self.shuffle_order.last().copied();
            }
            return Some(cur);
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

    /// Ensures the queue is valid after JSON deserialization.
    pub fn sanitize(&mut self) {
        if self.tracks.is_empty() {
            self.clear();
            return;
        }
        if let Some(cur) = self.current_index {
            if cur >= self.tracks.len() {
                self.current_index = Some(0);
            }
        } else {
            self.current_index = Some(0);
        }
        if self.rng_state == 0 {
            self.rng_state = default_seed();
        }
        if self.shuffle && self.shuffle_order.len() != self.tracks.len() {
            self.rebuild_shuffle_order();
        }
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
    fn play_next_preserved_on_replace_tail_with_radio() {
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
        assert!(q.replace_tail_with_radio("a", vec![song("r1"), song("a"), song("n"), song("r2")]));
        assert_eq!(
            q.tracks()
                .iter()
                .map(|s| s.video_id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "n", "r1", "r2"]
        );
        assert!(!q.replace_tail_with_radio("wrong", vec![song("x")]));
    }

    #[test]
    fn shuffle_order_is_deterministic_and_prev_walks_back() {
        let mut q = PlaybackQueue::new();
        let list: Vec<Song> = (0..10).map(|i| song(&format!("t{i}"))).collect();
        q.play_tracks(list, 3);
        q.set_shuffle(true);
        let first_peek = q.next_index(true);
        assert!(first_peek.is_some());
        for _ in 0..50 {
            assert_eq!(q.next_index(true), first_peek);
            assert_eq!(
                q.peek_next().map(|s| s.video_id.as_str()),
                q.tracks()
                    .get(first_peek.unwrap())
                    .map(|s| s.video_id.as_str())
            );
        }
        let next = first_peek.unwrap();
        assert_ne!(next, 3);
        q.jump_to(next);
        assert_eq!(q.prev_index(), Some(3));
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
