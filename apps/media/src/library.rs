use crate::{MediaError, Result};
use std::collections::VecDeque;
#[cfg(windows)]
use std::path::{Component, Prefix};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Audio,
    Video,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

impl Repeat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "repeat off",
            Self::All => "repeat all",
            Self::One => "repeat one",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaItem {
    path: PathBuf,
    kind: MediaKind,
}

impl MediaItem {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn kind(&self) -> MediaKind {
        self.kind
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

#[derive(Debug, Clone)]
pub struct MediaLibrary {
    items: Vec<MediaItem>,
    current: usize,
    order: Vec<usize>,
    queue: VecDeque<usize>,
    repeat: Repeat,
    shuffled: bool,
    random_state: u64,
}

pub(crate) fn canonical_local_path(path: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    reject_non_local_prefix(path)?;
    let path = std::fs::canonicalize(path)
        .map_err(|error| MediaError::new(format!("cannot open {}: {error}", path.display())))?;
    #[cfg(windows)]
    reject_non_local_prefix(&path)?;
    Ok(plain(path))
}

/// Windows' answer starts with `\\?\`, which its own dialogs refuse and people
/// should not see. Only paths too long for them keep it.
fn plain(path: PathBuf) -> PathBuf {
    let short = path
        .to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .filter(|text| text.as_bytes().get(1) == Some(&b':') && text.len() < 248)
        .map(PathBuf::from);
    short.unwrap_or(path)
}

#[cfg(windows)]
fn reject_non_local_prefix(path: &Path) -> Result<()> {
    if let Some(Component::Prefix(prefix)) = path.components().next() {
        if matches!(
            prefix.kind(),
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) | Prefix::DeviceNS(..)
        ) {
            return Err(MediaError::new(format!(
                "{} is not a local disk path",
                path.display()
            )));
        }
    }
    Ok(())
}

impl MediaLibrary {
    pub fn open(path: &Path) -> Result<Self> {
        let path = canonical_local_path(path)?;
        let metadata = std::fs::metadata(&path)
            .map_err(|error| MediaError::new(format!("cannot open {}: {error}", path.display())))?;
        let (folder, selected) = if metadata.is_dir() {
            (path, None)
        } else if metadata.is_file() {
            let selected = MediaItem::from_path(&path)?;
            (
                path.parent()
                    .ok_or_else(|| {
                        MediaError::new(format!("{} has no parent folder", path.display()))
                    })?
                    .to_path_buf(),
                Some(selected),
            )
        } else {
            return Err(MediaError::new(format!(
                "{} is not a regular file or folder",
                path.display()
            )));
        };
        let selected_path = selected
            .as_ref()
            .map(MediaItem::path)
            .map(Path::to_path_buf);
        let selected_kind = selected.as_ref().map(MediaItem::kind);
        let mut items = Vec::new();
        for entry in std::fs::read_dir(&folder).map_err(|error| {
            MediaError::new(format!("cannot read {}: {error}", folder.display()))
        })? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            if let Ok(item) = MediaItem::from_path(&entry.path()) {
                items.push(item);
            }
        }
        items.sort_by(|left, right| {
            natural_cmp(&left.name(), &right.name()).then_with(|| left.path.cmp(&right.path))
        });
        if items.is_empty() {
            return Err(MediaError::new(format!(
                "no supported media found in {}",
                folder.display()
            )));
        }
        let current = selected_path
            .as_ref()
            .and_then(|path| items.iter().position(|item| item.path() == path))
            .or_else(|| {
                selected_kind.and_then(|kind| items.iter().position(|item| item.kind() == kind))
            })
            .unwrap_or(0);
        let order = (0..items.len()).collect();
        Ok(Self {
            items,
            current,
            order,
            queue: VecDeque::new(),
            repeat: Repeat::All,
            shuffled: false,
            random_state: 0,
        })
    }

    pub fn items(&self) -> &[MediaItem] {
        &self.items
    }

    pub fn current_index(&self) -> usize {
        self.current
    }

    pub fn current(&self) -> &MediaItem {
        &self.items[self.current]
    }

    pub fn candidate(&self, delta: i32) -> Option<usize> {
        self.candidate_matching(delta, None)
    }

    pub(crate) fn candidate_kind(&self, delta: i32, kind: MediaKind) -> Option<usize> {
        self.candidate_matching(delta, Some(kind))
    }

    fn candidate_matching(&self, delta: i32, kind: Option<MediaKind>) -> Option<usize> {
        if delta == 0 {
            return Some(self.current);
        }
        if self.items.is_empty() {
            return None;
        }
        let matches = |index: usize| kind.is_none_or(|kind| self.items[index].kind() == kind);
        if let Some(index) = self.queue.front().copied().filter(|index| matches(*index)) {
            if delta.is_positive() {
                return Some(index);
            }
        }
        if self.repeat == Repeat::One && matches(self.current) {
            return Some(self.current);
        }
        let position = self
            .order
            .iter()
            .position(|index| *index == self.current)
            .unwrap_or(0);
        for offset in 1..=self.order.len() {
            if !delta.is_positive() && offset > position && self.repeat != Repeat::All {
                return None;
            }
            let next = if delta.is_positive() {
                position + offset
            } else {
                position + self.order.len() - offset
            };
            if next >= self.order.len() && self.repeat != Repeat::All {
                return None;
            }
            let index = self.order[next % self.order.len()];
            if matches(index) {
                return Some(index);
            }
        }
        None
    }

    pub fn position(&self) -> usize {
        self.order
            .iter()
            .position(|index| *index == self.current)
            .unwrap_or(0)
            + 1
    }

    pub fn order(&self) -> &[usize] {
        &self.order
    }

    pub fn queue_len(&self) -> usize {
        self.queue.len()
    }

    pub fn enqueue(&mut self, index: usize) -> Result<()> {
        if index >= self.items.len() {
            return Err(MediaError::new("queue item is outside the playlist"));
        }
        self.queue.push_back(index);
        Ok(())
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn cycle_repeat(&mut self) -> Repeat {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.repeat
    }

    pub fn set_shuffle(&mut self, enabled: bool, seed: u64) {
        if self.shuffled == enabled {
            return;
        }
        self.shuffled = enabled;
        self.random_state = seed;
        self.order = (0..self.items.len()).collect();
        if enabled {
            for index in (1..self.order.len()).rev() {
                self.random_state = shuffled_random(self.random_state);
                let other = self.random_state as usize % (index + 1);
                self.order.swap(index, other);
            }
        }
    }

    pub fn shuffled(&self) -> bool {
        self.shuffled
    }

    pub(crate) fn add_item(&mut self, item: MediaItem, queued: bool) -> usize {
        let index = self.upsert_item(item);
        if queued {
            self.queue.push_back(index);
        }
        index
    }

    pub(crate) fn add_item_next(&mut self, item: MediaItem) -> usize {
        let index = self.upsert_item(item);
        self.queue.push_front(index);
        index
    }

    fn upsert_item(&mut self, item: MediaItem) -> usize {
        self.items
            .iter()
            .position(|existing| *existing == item)
            .unwrap_or_else(|| {
                let index = self.items.len();
                self.items.push(item);
                self.order.push(index);
                index
            })
    }

    fn set_current(&mut self, index: usize, consume_queue: bool) {
        self.current = index;
        if consume_queue && self.queue.front() == Some(&index) {
            self.queue.pop_front();
        }
    }
}

/// Ignores case and reads runs of digits as numbers, so `img2` comes before `img10`.
fn natural_cmp(left: &str, right: &str) -> std::cmp::Ordering {
    let (left, right) = (left.to_lowercase(), right.to_lowercase());
    let (mut left, mut right) = (left.as_str(), right.as_str());
    loop {
        let digits =
            |text: &str| text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (a, b) = (digits(left), digits(right));
        let order = if a > 0 && b > 0 {
            let (first, second) = (
                left[..a].trim_start_matches('0'),
                right[..b].trim_start_matches('0'),
            );
            (left, right) = (&left[a..], &right[b..]);
            first.len().cmp(&second.len()).then(first.cmp(second))
        } else {
            let (mut one, mut two) = (left.chars(), right.chars());
            let (first, second) = (one.next(), two.next());
            if first.is_none() || second.is_none() {
                return first.cmp(&second);
            }
            (left, right) = (one.as_str(), two.as_str());
            first.cmp(&second)
        };
        if order.is_ne() {
            return order;
        }
    }
}

fn shuffled_random(mut state: u64) -> u64 {
    if state == 0 {
        state = 0x9e37_79b9_7f4a_7c15;
    }
    state ^= state >> 12;
    state ^= state << 25;
    state ^= state >> 27;
    state.wrapping_mul(0x2545_f491_4f6c_dd1d)
}

impl MediaItem {
    fn from_path(path: &Path) -> Result<Self> {
        Ok(Self {
            path: path.to_path_buf(),
            kind: kind_for_path(path)?,
        })
    }

    pub(crate) fn from_local_path(path: &Path) -> Result<Self> {
        Self::from_path(&canonical_local_path(path)?)
    }
}

fn kind_for_path(path: &Path) -> Result<MediaKind> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => Ok(MediaKind::Image),
        "mp3" | "wav" | "m4a" | "aac" | "wma" | "flac" | "ogg" | "opus" => Ok(MediaKind::Audio),
        "mp4" | "m4v" | "mov" | "wmv" | "avi" | "mkv" | "webm" | "mpeg" | "mpg" => {
            Ok(MediaKind::Video)
        }
        _ => Err(MediaError::new(format!(
            "unsupported media extension: {}",
            path.display()
        ))),
    }
}

pub(crate) fn audio_path(path: &Path) -> bool {
    kind_for_path(path) == Ok(MediaKind::Audio)
}

pub(crate) fn set_library_current(library: &mut MediaLibrary, index: usize, consume_queue: bool) {
    library.set_current(index, consume_queue);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_lose_the_prefix_unless_they_need_it() {
        let check = |from: &str, to: &str| assert_eq!(plain(from.into()), PathBuf::from(to));
        check(r"\\?\C:\Music\a.mp3", r"C:\Music\a.mp3");
        check(r"\\?\UNC\nas\a.mp3", r"\\?\UNC\nas\a.mp3");
        check("/music/a.mp3", "/music/a.mp3");
        let long = format!(r"\\?\C:\{}", "a".repeat(250));
        check(&long, &long);
    }
}
