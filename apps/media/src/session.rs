use crate::library::set_library_current;
use crate::{
    decode_path, DecodedImage, ImageView, LibraryBrowse, LibraryRow, MediaBackend, MediaError,
    MediaItem, MediaKind, MediaLibrary, MusicLibrary, PlaybackSnapshot, PlaybackStatus,
    PositionStore, Repeat, Result, TagReader,
};
use std::path::Path;
use std::time::Duration;

pub const SLIDESHOW_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
enum LoadedMedia {
    Image(DecodedImage),
    Playback(PlaybackSnapshot),
}

#[derive(Debug)]
pub struct MediaSession<B> {
    backend: B,
    library: Option<MediaLibrary>,
    music: MusicLibrary,
    loaded: Option<LoadedMedia>,
    view: ImageView,
    status: String,
    positions: PositionStore,
    resume_position: Option<Duration>,
    slideshow_enabled: bool,
    slideshow_elapsed: Duration,
}

impl<B: MediaBackend> MediaSession<B> {
    pub fn new(backend: B) -> Self {
        Self::with_positions(backend, PositionStore::default())
    }

    pub fn with_positions(backend: B, positions: PositionStore) -> Self {
        Self {
            backend,
            library: None,
            music: MusicLibrary::default(),
            loaded: None,
            view: ImageView::default(),
            status: "Open a local image, audio file, or video file.".to_string(),
            positions,
            resume_position: None,
            slideshow_enabled: false,
            slideshow_elapsed: Duration::ZERO,
        }
    }

    pub fn open(&mut self, path: &Path, viewport_width: f64, viewport_height: f64) -> Result<()> {
        self.remember_current_position();
        let library = MediaLibrary::open(path)?;
        let item = library.current().clone();
        let (loaded, view) = self.load(&item, viewport_width, viewport_height)?;
        if item.kind() != MediaKind::Image {
            self.slideshow_enabled = false;
        }
        self.library = Some(library);
        self.loaded = Some(loaded);
        self.view = view;
        self.slideshow_elapsed = Duration::ZERO;
        self.status = format!("Opened {}", item.name());
        Ok(())
    }

    pub fn step(&mut self, delta: i32, viewport_width: f64, viewport_height: f64) -> Result<()> {
        self.step_matching(delta, None, viewport_width, viewport_height)
    }

    pub fn step_images(&mut self, viewport_width: f64, viewport_height: f64) -> Result<()> {
        self.step_matching(1, Some(MediaKind::Image), viewport_width, viewport_height)
    }

    fn step_matching(
        &mut self,
        delta: i32,
        kind: Option<MediaKind>,
        viewport_width: f64,
        viewport_height: f64,
    ) -> Result<()> {
        self.remember_current_position();
        let (index, item) = {
            let library = self
                .library
                .as_ref()
                .ok_or_else(|| MediaError::new("no playlist is open"))?;
            let index = match kind {
                Some(kind) => library.candidate_kind(delta, kind),
                None => library.candidate(delta),
            }
            .ok_or_else(|| MediaError::new("no next item follows the current repeat settings"))?;
            (index, library.items()[index].clone())
        };
        let (loaded, view) = self.load(&item, viewport_width, viewport_height)?;
        if item.kind() != MediaKind::Image {
            self.slideshow_enabled = false;
        }
        let library = self.library.as_mut().expect("library checked above");
        set_library_current(library, index, delta.is_positive());
        self.loaded = Some(loaded);
        self.view = view;
        self.slideshow_elapsed = Duration::ZERO;
        self.status = format!("Opened {}", item.name());
        Ok(())
    }

    pub fn add_path(&mut self, path: &Path, queued: bool) -> Result<()> {
        self.require_library()?;
        let addition = MediaLibrary::open(path)?;
        let item = addition.current().clone();
        self.require_library_mut()?.add_item(item.clone(), queued);
        self.status = format!(
            "{} {}",
            if queued {
                "Queued"
            } else {
                "Added to playlist"
            },
            item.name()
        );
        Ok(())
    }

    pub fn add_music_folder(&mut self, path: &Path, reader: &dyn TagReader) -> Result<usize> {
        let added = self.music.add_folder(path, reader)?;
        self.status = format!(
            "Added {added} tracks; library contains {} tracks from {} folders",
            self.music.len(),
            self.music.folders().len()
        );
        Ok(added)
    }

    pub fn music_rows(
        &self,
        browse: LibraryBrowse,
        filter: Option<&str>,
        query: &str,
    ) -> Vec<LibraryRow> {
        self.music.rows(browse, filter, query)
    }

    pub fn queue_next_music(&mut self, index: usize) -> Result<()> {
        let path = self.music.track_path(index)?;
        self.require_library()?;
        let item = MediaItem::from_local_path(&path)?;
        if item.kind() != MediaKind::Audio {
            return Err(MediaError::new("queue next requires an audio track"));
        }
        self.require_library_mut()?.add_item_next(item);
        self.status = format!("Queue next: {}", path.display());
        Ok(())
    }

    pub fn music(&self) -> &MusicLibrary {
        &self.music
    }

    pub fn cycle_repeat(&mut self) -> Result<Repeat> {
        let repeat = self.require_library_mut()?.cycle_repeat();
        self.status = repeat.label().to_string();
        Ok(repeat)
    }

    pub fn set_shuffle(&mut self, enabled: bool, seed: u64) -> Result<()> {
        self.require_library_mut()?.set_shuffle(enabled, seed);
        self.status = format!("Shuffle {}", if enabled { "on" } else { "off" });
        Ok(())
    }

    pub fn clear_queue(&mut self) -> Result<()> {
        self.require_library_mut()?.clear_queue();
        self.status = "Queue cleared".to_string();
        Ok(())
    }

    pub fn set_slideshow(&mut self, enabled: bool) -> Result<()> {
        if enabled
            && !self
                .current_item()
                .is_some_and(|item| item.kind() == MediaKind::Image)
        {
            return Err(MediaError::new("slideshow needs a current image"));
        }
        self.slideshow_enabled = enabled;
        self.slideshow_elapsed = Duration::ZERO;
        self.status = format!(
            "Slideshow {} (one image every {} seconds)",
            if enabled { "on" } else { "off" },
            SLIDESHOW_INTERVAL.as_secs()
        );
        Ok(())
    }

    pub fn slideshow_tick(&mut self, elapsed: Duration) -> bool {
        if !self.slideshow_enabled
            || !self
                .current_item()
                .is_some_and(|item| item.kind() == MediaKind::Image)
        {
            return false;
        }
        self.slideshow_elapsed = self.slideshow_elapsed.saturating_add(elapsed);
        if self.slideshow_elapsed >= SLIDESHOW_INTERVAL {
            self.slideshow_elapsed = Duration::ZERO;
            true
        } else {
            false
        }
    }

    pub fn slideshow_enabled(&self) -> bool {
        self.slideshow_enabled
    }

    pub fn flush_positions(&mut self) -> Result<()> {
        self.positions.flush()
    }

    pub fn zoom_by(&mut self, factor: f64) -> Result<()> {
        self.require_image()?;
        self.view.zoom_by(factor);
        Ok(())
    }

    pub fn pan_by(&mut self, x: f64, y: f64) -> Result<()> {
        self.require_image()?;
        self.view.pan_by(x, y);
        Ok(())
    }

    pub fn rotate_clockwise(&mut self) -> Result<()> {
        self.require_image()?;
        self.view.rotate_clockwise();
        Ok(())
    }

    pub fn rotate_counterclockwise(&mut self) -> Result<()> {
        self.require_image()?;
        self.view.rotate_counterclockwise();
        Ok(())
    }

    pub fn fit(&mut self) -> Result<()> {
        self.require_image()?;
        self.view.fit();
        Ok(())
    }

    pub fn actual_size(&mut self) -> Result<()> {
        self.require_image()?;
        self.view.actual_size();
        Ok(())
    }

    pub fn set_viewport(&mut self, width: f64, height: f64) {
        self.view.set_viewport(width, height);
    }

    pub fn copy_current(&mut self) -> Result<()> {
        let image = self.require_image()?.rotated(self.view.rotation());
        self.backend.copy_image(&image)?;
        self.status = "Copied the rotated image to the clipboard.".to_string();
        Ok(())
    }

    pub fn toggle_playback(&mut self) -> Result<()> {
        let status = self.require_playback()?.status;
        if status == PlaybackStatus::Playing {
            self.backend.pause()?;
        } else {
            self.backend.play()?;
        }
        self.refresh_playback()?;
        Ok(())
    }

    pub fn seek_by(&mut self, seconds: f64) -> Result<()> {
        if !seconds.is_finite() {
            return Err(MediaError::new("seek offset must be finite"));
        }
        let snapshot = self.require_playback()?.clone();
        let position = snapshot.position.as_secs_f64() + seconds;
        let position = position.max(0.0).min(
            snapshot
                .duration
                .map(|duration| duration.as_secs_f64())
                .unwrap_or(position.max(0.0)),
        );
        self.resume_position = None;
        self.backend.seek(position)?;
        self.refresh_playback()?;
        Ok(())
    }

    pub fn set_volume(&mut self, volume: f64) -> Result<()> {
        if !volume.is_finite() {
            return Err(MediaError::new("volume must be finite"));
        }
        self.require_playback()?;
        self.backend.set_volume(volume.clamp(0.0, 1.0))?;
        self.refresh_playback()?;
        Ok(())
    }

    pub fn toggle_mute(&mut self) -> Result<()> {
        let muted = self.require_playback()?.muted;
        self.backend.set_muted(!muted)?;
        self.refresh_playback()?;
        Ok(())
    }

    pub fn refresh_playback(&mut self) -> Result<()> {
        if matches!(&self.loaded, Some(LoadedMedia::Playback(_))) {
            let mut snapshot = self.backend.snapshot();
            let current = self.current_item().cloned();
            if let Some(item) = current.filter(|item| item.kind() == MediaKind::Video) {
                if let Some(resume) = self.resume_position {
                    if let Some(duration) = snapshot.duration {
                        self.resume_position = None;
                        if resume > Duration::ZERO && resume < duration {
                            if let Err(error) = self.backend.seek(resume.as_secs_f64()) {
                                self.resume_position = Some(resume);
                                return Err(error.into());
                            }
                            snapshot = self.backend.snapshot();
                        } else {
                            self.positions.remember(item.path(), Duration::ZERO, false);
                        }
                    }
                }
                if self.resume_position.is_none() {
                    self.positions.remember(
                        item.path(),
                        snapshot.position,
                        snapshot.status == PlaybackStatus::Ended,
                    );
                }
            }
            self.status = snapshot
                .message
                .clone()
                .unwrap_or_else(|| format!("Playback: {:?}", snapshot.status));
            self.loaded = Some(LoadedMedia::Playback(snapshot));
        }
        Ok(())
    }

    pub fn current_item(&self) -> Option<&MediaItem> {
        self.library.as_ref().map(MediaLibrary::current)
    }

    pub fn library(&self) -> Option<&MediaLibrary> {
        self.library.as_ref()
    }

    pub fn image(&self) -> Option<&DecodedImage> {
        match &self.loaded {
            Some(LoadedMedia::Image(image)) => Some(image),
            _ => None,
        }
    }

    pub fn playback(&self) -> Option<&PlaybackSnapshot> {
        match &self.loaded {
            Some(LoadedMedia::Playback(snapshot)) => Some(snapshot),
            _ => None,
        }
    }

    pub fn view(&self) -> &ImageView {
        &self.view
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    fn load(
        &mut self,
        item: &MediaItem,
        viewport_width: f64,
        viewport_height: f64,
    ) -> Result<(LoadedMedia, ImageView)> {
        match item.kind() {
            MediaKind::Image => {
                let image = decode_path(item.path())?;
                self.backend.close();
                self.resume_position = None;
                let mut view = ImageView::default();
                view.reset(
                    image.width(),
                    image.height(),
                    viewport_width,
                    viewport_height,
                );
                Ok((LoadedMedia::Image(image), view))
            }
            MediaKind::Audio | MediaKind::Video => {
                let resume = if item.kind() == MediaKind::Video {
                    self.positions.resume(item.path())
                } else {
                    None
                };
                self.backend.open(item.path(), item.kind())?;
                let snapshot = self.backend.snapshot();
                self.resume_position = resume;
                Ok((LoadedMedia::Playback(snapshot), ImageView::default()))
            }
        }
    }

    fn remember_current_position(&mut self) {
        if self.resume_position.is_some() {
            return;
        }
        let Some(item) = self.current_item().cloned() else {
            return;
        };
        if item.kind() != MediaKind::Video {
            return;
        }
        let snapshot = self.backend.snapshot();
        self.positions.remember(
            item.path(),
            snapshot.position,
            snapshot.status == PlaybackStatus::Ended,
        );
    }

    fn require_library(&self) -> Result<()> {
        self.library
            .as_ref()
            .map(|_| ())
            .ok_or_else(|| MediaError::new("open a playlist before adding items"))
    }

    fn require_library_mut(&mut self) -> Result<&mut MediaLibrary> {
        self.library
            .as_mut()
            .ok_or_else(|| MediaError::new("no playlist is open"))
    }

    fn require_image(&self) -> Result<&DecodedImage> {
        self.image()
            .ok_or_else(|| MediaError::new("the current item is not an image"))
    }

    fn require_playback(&self) -> Result<&PlaybackSnapshot> {
        self.playback()
            .ok_or_else(|| MediaError::new("the current item is not audio or video"))
    }
}
