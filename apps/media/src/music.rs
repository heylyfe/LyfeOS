use crate::library::{audio_path, canonical_local_path};
use crate::{MediaError, Result};
use lofty::config::ParseOptions;
use lofty::prelude::*;
use lofty::probe::Probe;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const MAX_LIBRARY_TRACKS: usize = 16_384;
pub const MAX_AUDIO_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_COVER_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrackTags {
    pub title: String,
    pub artist: String,
    pub album: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverArt {
    pub mime_type: String,
    pub data: Vec<u8>,
}

pub trait TagReader {
    fn read_tags(&self, path: &Path) -> Result<TrackTags>;
    fn read_cover(&self, path: &Path) -> Result<Option<CoverArt>>;
}

#[derive(Debug, Default)]
pub struct LoftyTagReader;

impl LoftyTagReader {
    fn read(path: &Path, cover: bool) -> Result<lofty::file::TaggedFile> {
        let metadata = std::fs::metadata(path)?;
        if !metadata.is_file() || metadata.len() > MAX_AUDIO_BYTES {
            return Err(MediaError::new(format!(
                "{} is not a regular audio file within the 512 MiB limit",
                path.display()
            )));
        }
        Probe::open(path)
            .map_err(|error| MediaError::new(error.to_string()))?
            .options(
                ParseOptions::new()
                    .read_properties(false)
                    .read_cover_art(cover),
            )
            .read()
            .map_err(|error| MediaError::new(error.to_string()))
    }
}

impl TagReader for LoftyTagReader {
    fn read_tags(&self, path: &Path) -> Result<TrackTags> {
        let tagged = Self::read(path, false)?;
        let mut result = TrackTags::default();
        for tag in tagged.tags() {
            if result.title.is_empty() {
                result.title = tag
                    .title()
                    .map(|value| value.into_owned())
                    .unwrap_or_default();
            }
            if result.artist.is_empty() {
                result.artist = tag
                    .artist()
                    .map(|value| value.into_owned())
                    .unwrap_or_default();
            }
            if result.album.is_empty() {
                result.album = tag
                    .album()
                    .map(|value| value.into_owned())
                    .unwrap_or_default();
            }
        }
        Ok(result)
    }

    fn read_cover(&self, path: &Path) -> Result<Option<CoverArt>> {
        let tagged = Self::read(path, true)?;
        for tag in tagged.tags() {
            for picture in tag.pictures() {
                if picture.data().is_empty() || picture.data().len() > MAX_COVER_BYTES {
                    continue;
                }
                return Ok(Some(CoverArt {
                    mime_type: picture
                        .mime_type()
                        .map(|mime| mime.as_str().to_string())
                        .unwrap_or_else(|| "application/octet-stream".to_string()),
                    data: picture.data().to_vec(),
                }));
            }
        }
        Ok(None)
    }
}

#[derive(Debug, Clone)]
pub struct MusicTrack {
    path: PathBuf,
    tags: TrackTags,
}

impl MusicTrack {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn tags(&self) -> &TrackTags {
        &self.tags
    }

    pub fn title(&self) -> String {
        if !self.tags.title.trim().is_empty() {
            return self.tags.title.clone();
        }
        self.path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }

    pub fn artist(&self) -> String {
        nonempty_or(&self.tags.artist, "Unknown artist")
    }

    pub fn album(&self) -> String {
        nonempty_or(&self.tags.album, "Unknown album")
    }

    fn matches(&self, query: &str) -> bool {
        let query = query.to_lowercase();
        [
            self.title(),
            self.artist(),
            self.album(),
            self.path.display().to_string(),
        ]
        .iter()
        .any(|value| value.to_lowercase().contains(&query))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryBrowse {
    All,
    Artists,
    Albums,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryRow {
    pub label: String,
    pub detail: String,
    pub track: Option<usize>,
    pub group: Option<String>,
}

impl LibraryRow {
    fn track(index: usize, track: &MusicTrack) -> Self {
        Self {
            label: track.title(),
            detail: format!("{} — {}", track.artist(), track.album()),
            track: Some(index),
            group: None,
        }
    }

    fn group(label: String, count: usize) -> Self {
        let group = Some(label.clone());
        Self {
            detail: format!("{count} {}", if count == 1 { "track" } else { "tracks" }),
            label,
            track: None,
            group,
        }
    }
}

#[derive(Debug, Default)]
pub struct MusicLibrary {
    tracks: Vec<MusicTrack>,
    folders: Vec<PathBuf>,
    warnings: Vec<String>,
}

impl MusicLibrary {
    pub fn add_folder(&mut self, folder: &Path, reader: &dyn TagReader) -> Result<usize> {
        let folder = canonical_local_path(folder)?;
        if !std::fs::metadata(&folder)?.is_dir() {
            return Err(MediaError::new(format!(
                "{} is not a folder",
                folder.display()
            )));
        }
        if self.folders.contains(&folder) {
            return Ok(0);
        }
        let mut paths = Vec::new();
        for entry in std::fs::read_dir(&folder)? {
            let entry = entry?;
            if entry.file_type()?.is_file() && audio_path(&entry.path()) {
                paths.push(entry.path());
            }
        }
        paths.sort_by(|left, right| {
            left.file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .cmp(
                    &right
                        .file_name()
                        .map(|name| name.to_string_lossy().to_lowercase()),
                )
                .then_with(|| left.cmp(right))
        });
        if self.tracks.len().saturating_add(paths.len()) > MAX_LIBRARY_TRACKS {
            return Err(MediaError::new(format!(
                "music library is limited to {MAX_LIBRARY_TRACKS} tracks"
            )));
        }
        let mut staged = Vec::new();
        let mut warnings = Vec::new();
        for path in paths {
            match reader.read_tags(&path) {
                Ok(tags) => staged.push(MusicTrack { path, tags }),
                Err(error) => warnings.push(format!("Skipped {}: {error}", path.display())),
            }
        }
        if staged.is_empty() {
            return Err(MediaError::new(format!(
                "no readable audio found in {}",
                folder.display()
            )));
        }
        let added = staged.len();
        self.tracks.extend(staged);
        self.folders.push(folder);
        self.warnings.extend(warnings);
        Ok(added)
    }

    pub fn rows(
        &self,
        browse: LibraryBrowse,
        filter: Option<&str>,
        query: &str,
    ) -> Vec<LibraryRow> {
        let query = query.trim();
        if let Some(filter) = filter {
            let filter = filter.to_lowercase();
            return self.track_rows(
                self.tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, track)| match browse {
                        LibraryBrowse::Artists => track.artist().to_lowercase() == filter,
                        LibraryBrowse::Albums => track.album().to_lowercase() == filter,
                        LibraryBrowse::All => true,
                    })
                    .map(|(index, _)| index),
                query,
            );
        }
        match browse {
            LibraryBrowse::All => self.track_rows(0..self.tracks.len(), query),
            LibraryBrowse::Artists => self.group_rows(query, MusicTrack::artist),
            LibraryBrowse::Albums => self.group_rows(query, MusicTrack::album),
        }
    }

    fn track_rows(&self, indices: impl Iterator<Item = usize>, query: &str) -> Vec<LibraryRow> {
        let mut indices: Vec<usize> = indices
            .filter(|index| query.is_empty() || self.tracks[*index].matches(query))
            .collect();
        indices.sort_by(|left, right| {
            let left = &self.tracks[*left];
            let right = &self.tracks[*right];
            left.title()
                .to_lowercase()
                .cmp(&right.title().to_lowercase())
                .then_with(|| {
                    left.artist()
                        .to_lowercase()
                        .cmp(&right.artist().to_lowercase())
                })
                .then_with(|| {
                    left.album()
                        .to_lowercase()
                        .cmp(&right.album().to_lowercase())
                })
                .then_with(|| left.path.cmp(&right.path))
        });
        indices
            .into_iter()
            .map(|index| LibraryRow::track(index, &self.tracks[index]))
            .collect()
    }

    fn group_rows(&self, query: &str, value: fn(&MusicTrack) -> String) -> Vec<LibraryRow> {
        let query = query.trim();
        let folded_query = query.to_lowercase();
        let mut groups: BTreeMap<String, (String, usize, bool)> = BTreeMap::new();
        for track in &self.tracks {
            let label = value(track);
            let key = label.to_lowercase();
            let matches = query.is_empty() || key.contains(&folded_query) || track.matches(query);
            let entry = groups.entry(key).or_insert_with(|| (label, 0, false));
            entry.1 += 1;
            entry.2 |= matches;
        }
        groups
            .into_values()
            .filter(|(_, _, matches)| *matches)
            .map(|(label, count, _)| LibraryRow::group(label, count))
            .collect()
    }

    pub fn cover(&self, index: usize, reader: &dyn TagReader) -> Result<Option<CoverArt>> {
        let track = self
            .tracks
            .get(index)
            .ok_or_else(|| MediaError::new("music track is outside the library"))?;
        reader.read_cover(track.path())
    }

    pub fn track_path(&self, index: usize) -> Result<PathBuf> {
        self.tracks
            .get(index)
            .map(|track| track.path.clone())
            .ok_or_else(|| MediaError::new("music track is outside the library"))
    }

    pub fn tracks(&self) -> &[MusicTrack] {
        &self.tracks
    }

    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }
}

fn nonempty_or(value: &str, fallback: &str) -> String {
    if value.trim().is_empty() {
        fallback.to_string()
    } else {
        value.to_string()
    }
}
