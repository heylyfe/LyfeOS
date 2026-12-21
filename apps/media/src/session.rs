use crate::library::set_library_current;
use crate::{
    decode_path, DecodedImage, ImageView, MediaBackend, MediaError, MediaItem, MediaKind,
    MediaLibrary, PlaybackSnapshot, PlaybackStatus, Result,
};
use std::path::Path;

#[derive(Debug, Clone)]
enum LoadedMedia {
    Image(DecodedImage),
    Playback(PlaybackSnapshot),
}

#[derive(Debug)]
pub struct MediaSession<B> {
    backend: B,
    library: Option<MediaLibrary>,
    loaded: Option<LoadedMedia>,
    view: ImageView,
    status: String,
}

impl<B: MediaBackend> MediaSession<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            library: None,
            loaded: None,
            view: ImageView::default(),
            status: "Open a local image, audio file, or video file.".to_string(),
        }
    }

    pub fn open(&mut self, path: &Path, viewport_width: f64, viewport_height: f64) -> Result<()> {
        let library = MediaLibrary::open(path)?;
        let item = library.current().clone();
        let (loaded, view) = self.load(&item, viewport_width, viewport_height)?;
        self.library = Some(library);
        self.loaded = Some(loaded);
        self.view = view;
        self.status = format!("Opened {}", item.name());
        Ok(())
    }

    pub fn step(&mut self, delta: i32, viewport_width: f64, viewport_height: f64) -> Result<()> {
        let library = self
            .library
            .as_ref()
            .ok_or_else(|| MediaError::new("no folder is open"))?;
        let index = library
            .candidate(delta)
            .ok_or_else(|| MediaError::new("no other item of this media kind exists"))?;
        let item = library.items()[index].clone();
        let (loaded, view) = self.load(&item, viewport_width, viewport_height)?;
        let library = self.library.as_mut().expect("library checked above");
        set_library_current(library, index);
        self.loaded = Some(loaded);
        self.view = view;
        self.status = format!("Opened {}", item.name());
        Ok(())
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
        if matches!(self.loaded, Some(LoadedMedia::Playback(_))) {
            let snapshot = self.backend.snapshot();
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
                self.backend.open(item.path(), item.kind())?;
                let snapshot = self.backend.snapshot();
                Ok((LoadedMedia::Playback(snapshot), ImageView::default()))
            }
        }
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
