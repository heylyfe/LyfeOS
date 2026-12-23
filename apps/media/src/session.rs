use crate::animation::Animation;
use crate::library::set_library_current;
use crate::{
    decode_path, sketch_launcher_path, AppLauncher, CropRect, DecodedImage, ImageKind, ImageOps,
    ImageView, LibraryBrowse, LibraryRow, MediaBackend, MediaError, MediaItem, MediaKind,
    MediaLibrary, MediaSettings, MusicLibrary, PlaybackSnapshot, PlaybackStatus, PositionStore,
    Repeat, Result, SubtitleBackend, SubtitleSettings, SubtitleTrack, TagReader,
    MAX_SUBTITLE_DELAY_MS, MAX_SUBTITLE_SIZE, MIN_SUBTITLE_SIZE,
};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SLIDESHOW_INTERVAL: Duration = Duration::from_secs(5);

/// How many damaged files in a row Next and Previous pass over.
const MAX_SKIPPED: usize = 100;

/// How often a looping section checks whether it reached its end.
const SECTION_CHECK: Duration = Duration::from_millis(30);

#[derive(Debug)]
enum LoadedMedia {
    Image(DecodedImage, Option<Animation>),
    Playback(PlaybackSnapshot),
}

/// The part to repeat: seconds of audio or video, or frames of a GIF.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Section {
    #[default]
    Off,
    From(f64),
    Loop(f64, f64),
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
    settings: MediaSettings,
    subtitles: Option<SubtitleTrack>,
    resume_position: Option<Duration>,
    slideshow_enabled: bool,
    slideshow_elapsed: Duration,
    section: Section,
    autoplay_animations: bool,
    end_handled: bool,
}

impl<B: MediaBackend> MediaSession<B> {
    pub fn new(backend: B) -> Self {
        Self::with_positions(backend, PositionStore::default())
    }

    pub fn with_positions(backend: B, positions: PositionStore) -> Self {
        Self::with_state(backend, positions, MediaSettings::default())
    }

    pub fn with_state(backend: B, positions: PositionStore, settings: MediaSettings) -> Self {
        Self {
            backend,
            library: None,
            music: MusicLibrary::default(),
            loaded: None,
            view: ImageView::default(),
            status: "Open a local image, audio file, or video file.".to_string(),
            positions,
            settings,
            subtitles: None,
            resume_position: None,
            slideshow_enabled: false,
            slideshow_elapsed: Duration::ZERO,
            section: Section::Off,
            autoplay_animations: true,
            end_handled: false,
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
        self.subtitles = None;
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
        let playing = self
            .playback()
            .is_some_and(|playback| playback.status == PlaybackStatus::Playing);
        // Moves on a copy: when nothing opens, the playlist and its queue stay as they were.
        let mut library = self
            .library
            .clone()
            .ok_or_else(|| MediaError::new("no playlist is open"))?;
        let mut tried = Vec::new();
        let mut first_error = None;
        let (item, loaded, view) = loop {
            let index = match kind {
                Some(kind) => library.candidate_kind(delta, kind),
                None => library.candidate(delta),
            }
            .filter(|index| !tried.contains(index) && tried.len() < MAX_SKIPPED);
            let Some(index) = index else {
                return Err(first_error.unwrap_or_else(|| {
                    MediaError::new("no next item follows the current repeat settings")
                }));
            };
            let item = library.items()[index].clone();
            set_library_current(&mut library, index, delta.is_positive());
            match self.load(&item, viewport_width, viewport_height) {
                Ok((loaded, view)) => break (item, loaded, view),
                // One damaged file must not block the way to the files behind it.
                Err(error) => {
                    first_error.get_or_insert(error);
                    tried.push(index);
                }
            }
        };
        if item.kind() != MediaKind::Image {
            self.slideshow_enabled = false;
        }
        self.library = Some(library);
        self.loaded = Some(loaded);
        self.subtitles = None;
        self.view = view;
        self.slideshow_elapsed = Duration::ZERO;
        self.status = match tried.len() {
            0 => format!("Opened {}", item.name()),
            skipped => format!(
                "Opened {}; skipped {skipped} that could not be opened",
                item.name()
            ),
        };
        if playing && item.kind() != MediaKind::Image {
            self.start_playback()?;
        }
        Ok(())
    }

    /// Plays on when a track ends: the queue first, then the next track, or the
    /// same item with repeat one. A video that ends stays, unless it is queued
    /// for more. Returns whether another item opened.
    pub fn advance_after_end(&mut self, viewport_width: f64, viewport_height: f64) -> Result<bool> {
        let ended = self
            .playback()
            .is_some_and(|playback| playback.status == PlaybackStatus::Ended);
        if !ended || matches!(self.section, Section::Loop(..)) {
            self.end_handled = false;
            return Ok(false);
        }
        // Once per ending, so a playlist that is over is not searched again and again.
        if std::mem::replace(&mut self.end_handled, true) {
            return Ok(false);
        }
        let Some(library) = &self.library else {
            return Ok(false);
        };
        let kind = if library.queue_len() > 0 {
            None
        } else if library.current().kind() == MediaKind::Audio {
            Some(MediaKind::Audio)
        } else if library.repeat() == Repeat::One {
            Some(MediaKind::Video)
        } else {
            return Ok(false);
        };
        let next = match kind {
            Some(kind) => library.candidate_kind(1, kind),
            None => library.candidate(1),
        };
        if next.is_none() {
            return Ok(false);
        }
        self.step_matching(1, kind, viewport_width, viewport_height)?;
        self.end_handled = false;
        if self.playback().is_some() {
            self.start_playback()?;
        }
        Ok(true)
    }

    /// Plays what is open, for an item that was picked to be heard.
    pub fn start_playback(&mut self) -> Result<()> {
        self.require_playback()?;
        self.backend.play()?;
        self.refresh_playback()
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

    pub fn flush_state(&mut self) -> Result<()> {
        self.positions.flush()?;
        self.settings.flush()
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

    pub fn crop_current(&mut self, rectangle: CropRect, ops: &dyn ImageOps) -> Result<()> {
        let image = self.require_image()?.clone();
        let edited = ops.crop(&image, rectangle)?;
        self.replace_current_image(edited);
        self.status = "Cropped the in-memory image; the original is unchanged".to_string();
        Ok(())
    }

    pub fn crop_to_view(&mut self, ops: &dyn ImageOps) -> Result<()> {
        let image = self.require_image()?.clone();
        let rotated = ops.rotate(&image, self.view.rotation())?;
        let layout = self.view.layout();
        let (viewport_width, viewport_height) = self.view.viewport();
        let left = (-layout.x / layout.scale).max(0.0).floor() as u32;
        let top = (-layout.y / layout.scale).max(0.0).floor() as u32;
        let right = ((viewport_width - layout.x) / layout.scale)
            .min(f64::from(rotated.width()))
            .ceil() as u32;
        let bottom = ((viewport_height - layout.y) / layout.scale)
            .min(f64::from(rotated.height()))
            .ceil() as u32;
        let rectangle = CropRect {
            x: left,
            y: top,
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        };
        if rectangle.width == rotated.width() && rectangle.height == rotated.height() {
            return Err(MediaError::new(
                "the whole image is visible; zoom or pan to choose a smaller crop",
            ));
        }
        let edited = ops.crop(&rotated, rectangle)?;
        self.replace_current_image(edited);
        self.status = format!(
            "Cropped to {} × {}; the original is unchanged",
            rectangle.width, rectangle.height
        );
        Ok(())
    }

    pub fn resize_current(&mut self, width: u32, height: u32, ops: &dyn ImageOps) -> Result<()> {
        let image = self.require_image()?.clone();
        let rotation = self.view.rotation();
        let image = if rotation == 0 {
            image
        } else {
            ops.rotate(&image, rotation)?
        };
        let edited = ops.resize(&image, width, height)?;
        self.replace_current_image(edited);
        self.status = format!("Resized to {width} × {height}; the original is unchanged");
        Ok(())
    }

    pub fn save_current_as(&mut self, destination: &Path, ops: &dyn ImageOps) -> Result<PathBuf> {
        let source = self
            .current_item()
            .ok_or_else(|| MediaError::new("no image is open"))?
            .path()
            .to_path_buf();
        let image = self.require_image()?.clone();
        let rotated = ops.rotate(&image, self.view.rotation())?;
        let saved = ops.save_png(&rotated, &source, destination)?;
        self.status = format!("Saved a new PNG: {}", saved.display());
        Ok(saved)
    }

    pub fn save_current_as_and_open_sketch(
        &mut self,
        destination: &Path,
        install_root: &Path,
        ops: &dyn ImageOps,
        launcher: &dyn AppLauncher,
    ) -> Result<PathBuf> {
        let saved = self.save_current_as(destination, ops)?;
        let executable = sketch_launcher_path(install_root);
        if let Err(error) = launcher.launch(&executable, &saved) {
            return Err(MediaError::new(format!(
                "saved {} but could not open Sketch: {error}",
                saved.display()
            )));
        }
        self.status = format!("Opened {} in Sketch", saved.display());
        Ok(saved)
    }

    /// Whether an animated GIF starts moving when it opens.
    pub fn set_autoplay_animations(&mut self, autoplay: bool) {
        self.autoplay_animations = autoplay;
    }

    /// How soon `frame_tick` is due, or `None` when nothing needs it.
    pub fn frame_due(&self) -> Option<Duration> {
        match &self.loaded {
            Some(LoadedMedia::Image(_, Some(animation))) if animation.playing => {
                Some(animation.delay())
            }
            Some(LoadedMedia::Playback(snapshot))
                // Ended too: the section may reach the end of the file.
                if matches!(
                    snapshot.status,
                    PlaybackStatus::Playing | PlaybackStatus::Ended
                ) && matches!(self.section, Section::Loop(..)) =>
            {
                Some(SECTION_CHECK)
            }
            _ => None,
        }
    }

    /// Moves a playing GIF on and keeps a looping section inside its ends.
    /// Returns whether the picture changed.
    pub fn frame_tick(&mut self) -> Result<bool> {
        let section = self.section;
        match &mut self.loaded {
            Some(LoadedMedia::Image(image, Some(animation))) if animation.playing => {
                let pixels = match section {
                    Section::Loop(start, end) if animation.index() >= end as usize => {
                        animation.seek(start as usize)
                    }
                    _ => animation.advance(),
                };
                match pixels.and_then(|pixels| image.with_pixels(pixels)) {
                    Ok(next) => *image = next,
                    Err(error) => {
                        animation.playing = false;
                        return Err(error);
                    }
                }
                Ok(true)
            }
            Some(LoadedMedia::Playback(_)) => {
                if let Section::Loop(start, end) = section {
                    let snapshot = self.backend.snapshot();
                    let ended = snapshot.status == PlaybackStatus::Ended;
                    if ended || snapshot.position.as_secs_f64() >= end {
                        self.backend.seek(start)?;
                        if ended {
                            self.backend.play()?;
                        }
                    }
                }
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    /// Pauses, then shows the frame after or before this one.
    pub fn step_frame(&mut self, forward: bool) -> Result<()> {
        match &mut self.loaded {
            Some(LoadedMedia::Image(image, Some(animation))) => {
                animation.playing = false;
                let pixels = if forward {
                    animation.advance()?
                } else {
                    animation.back()?
                };
                *image = image.with_pixels(pixels)?;
                self.status = format!("Frame {}", animation.index() + 1);
                Ok(())
            }
            Some(LoadedMedia::Playback(snapshot))
                if self
                    .library
                    .as_ref()
                    .is_some_and(|library| library.current().kind() == MediaKind::Video) =>
            {
                if snapshot.status == PlaybackStatus::Playing {
                    self.backend.pause()?;
                }
                self.resume_position = None;
                self.backend.step_frame(forward)?;
                self.refresh_playback()
            }
            _ => Err(MediaError::new(
                "only videos and animated GIFs have frames to step through",
            )),
        }
    }

    /// First call marks the start, the second the end, the third stops repeating.
    pub fn toggle_section(&mut self) -> Result<()> {
        let now = match &self.loaded {
            Some(LoadedMedia::Image(_, Some(animation))) => animation.index() as f64,
            Some(LoadedMedia::Playback(_)) => self.backend.snapshot().position.as_secs_f64(),
            _ => {
                return Err(MediaError::new(
                    "only audio, video and animated GIFs can repeat a section",
                ))
            }
        };
        self.section = match self.section {
            Section::Off => Section::From(now),
            // A GIF may have started over since: take the two marks in order.
            Section::From(start) if now != start => Section::Loop(start.min(now), start.max(now)),
            Section::From(_) => {
                return Err(MediaError::new(
                    "the section needs an end that differs from its start",
                ))
            }
            Section::Loop(..) => Section::Off,
        };
        Ok(())
    }

    /// What repeats, for the status line.
    pub fn section_text(&self) -> Option<String> {
        let point = |at: f64| match &self.loaded {
            Some(LoadedMedia::Image(..)) => format!("frame {}", at as usize + 1),
            _ => format!("{}:{:04.1}", at as u64 / 60, at % 60.0),
        };
        match self.section {
            Section::Off => None,
            Section::From(start) => Some(format!("Loop from {}, press L at the end", point(start))),
            Section::Loop(start, end) => {
                Some(format!("Looping {} to {}", point(start), point(end)))
            }
        }
    }

    pub fn toggle_playback(&mut self) -> Result<()> {
        if let Some(LoadedMedia::Image(_, Some(animation))) = &mut self.loaded {
            animation.playing = !animation.playing;
            self.status = if animation.playing {
                "Playing".to_string()
            } else {
                format!("Paused at frame {}", animation.index() + 1)
            };
            return Ok(());
        }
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
        let volume = volume.clamp(0.0, 1.0);
        self.backend.set_volume(volume)?;
        self.settings.set_volume(volume);
        self.refresh_playback()?;
        Ok(())
    }

    pub fn set_rate(&mut self, rate: f64) -> Result<()> {
        if !rate.is_finite() {
            return Err(MediaError::new("playback speed must be finite"));
        }
        self.require_playback()?;
        let rate = rate.clamp(0.5, 2.0);
        self.backend.set_rate(rate)?;
        self.settings.set_rate(rate);
        self.refresh_playback()?;
        Ok(())
    }

    pub fn change_rate(&mut self, delta: f64) -> Result<()> {
        if !delta.is_finite() {
            return Err(MediaError::new("speed offset must be finite"));
        }
        let rate = self.settings.rate();
        self.set_rate(rate + delta)
    }

    pub fn toggle_mute(&mut self) -> Result<()> {
        let muted = self.require_playback()?.muted;
        self.backend.set_muted(!muted)?;
        self.refresh_playback()?;
        Ok(())
    }

    /// The words under a video, or the lyrics of a song.
    pub fn autoload_subtitles(&mut self, backend: &dyn SubtitleBackend) {
        self.subtitles = None;
        let Some(item) = self.current_item().cloned() else {
            return;
        };
        let song = match item.kind() {
            MediaKind::Video => false,
            MediaKind::Audio => true,
            MediaKind::Image => return,
        };
        let on = if self.words_enabled() { "on" } else { "off" };
        match backend.load_next_to(item.path()) {
            Ok(Some(track)) => {
                let count = track.cues().len();
                self.status = if song {
                    format!("Found the lyrics, {count} lines; lyrics are {on}")
                } else {
                    format!("Loaded {count} subtitle cues; subtitles are {on}")
                };
                self.subtitles = Some(track);
            }
            Ok(None) if song => {}
            Ok(None) => self.status = "No same-name SRT/VTT subtitle file found".to_string(),
            Err(error) if song => self.status = format!("Song opened without lyrics: {error}"),
            Err(error) => {
                self.status = format!("Video opened without subtitles: {error}");
            }
        }
    }

    fn has_words(&self) -> bool {
        self.current_item()
            .is_some_and(|item| matches!(item.kind(), MediaKind::Video | MediaKind::Audio))
    }

    fn is_song(&self) -> bool {
        self.current_item()
            .is_some_and(|item| item.kind() == MediaKind::Audio)
    }

    /// Whether the switch for the current item is on: a song has its own.
    pub fn words_enabled(&self) -> bool {
        let settings = self.settings.subtitles();
        if self.is_song() {
            settings.lyrics
        } else {
            settings.enabled
        }
    }

    pub fn load_subtitle_file(&mut self, path: &Path, backend: &dyn SubtitleBackend) -> Result<()> {
        if !self.has_words() {
            return Err(MediaError::new(
                "subtitles and lyrics need a current video or song",
            ));
        }
        let track = backend.load_file(path)?;
        self.status = format!("Loaded {} subtitle cues", track.cues().len());
        self.subtitles = Some(track);
        Ok(())
    }

    pub fn set_subtitles_enabled(&mut self, enabled: bool) -> Result<()> {
        let mut settings = self.settings.subtitles();
        let song = self.is_song();
        if song {
            settings.lyrics = enabled;
        } else {
            settings.enabled = enabled;
        }
        self.settings.set_subtitles(settings)?;
        self.status = format!(
            "{} {}",
            if song { "Lyrics" } else { "Subtitles" },
            if enabled { "on" } else { "off" }
        );
        Ok(())
    }

    pub fn change_subtitle_size(&mut self, delta: i32) -> Result<()> {
        let mut settings = self.settings.subtitles();
        settings.size_px = (i64::from(settings.size_px) + i64::from(delta))
            .clamp(i64::from(MIN_SUBTITLE_SIZE), i64::from(MAX_SUBTITLE_SIZE))
            as u32;
        self.settings.set_subtitles(settings)?;
        self.status = format!("Subtitle size: {} px", settings.size_px);
        Ok(())
    }

    pub fn change_subtitle_delay(&mut self, delta_ms: i64) -> Result<()> {
        let mut settings = self.settings.subtitles();
        settings.delay_ms = settings
            .delay_ms
            .saturating_add(delta_ms)
            .clamp(-MAX_SUBTITLE_DELAY_MS, MAX_SUBTITLE_DELAY_MS);
        self.settings.set_subtitles(settings)?;
        self.status = format!(
            "Subtitle delay: {} ms (positive is later)",
            settings.delay_ms
        );
        Ok(())
    }

    pub fn subtitle_text(&self) -> Option<&str> {
        let settings = self.settings.subtitles();
        if !self.has_words() || !self.words_enabled() {
            return None;
        }
        let position = self.playback()?.position;
        self.subtitles
            .as_ref()?
            .text_at(position, settings.delay_ms)
    }

    /// The line that was just said, also while subtitles are off.
    pub fn last_subtitle_text(&self) -> Option<&str> {
        let position = self.playback()?.position;
        let delay = self.settings.subtitles().delay_ms;
        self.subtitles.as_ref()?.last_text(position, delay)
    }

    pub fn subtitles(&self) -> Option<&SubtitleTrack> {
        self.subtitles.as_ref()
    }

    pub fn subtitle_settings(&self) -> SubtitleSettings {
        self.settings.subtitles()
    }

    pub fn settings(&self) -> &MediaSettings {
        &self.settings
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
            Some(LoadedMedia::Image(image, _)) => Some(image),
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
                let animation = if image.kind() == ImageKind::Gif {
                    Animation::open(item.path(), self.autoplay_animations)?
                } else {
                    None
                };
                self.backend.close();
                self.resume_position = None;
                self.section = Section::Off;
                let mut view = ImageView::default();
                view.reset(
                    image.width(),
                    image.height(),
                    viewport_width,
                    viewport_height,
                );
                Ok((LoadedMedia::Image(image, animation), view))
            }
            MediaKind::Audio | MediaKind::Video => {
                let resume = if item.kind() == MediaKind::Video {
                    self.positions.resume(item.path())
                } else {
                    None
                };
                self.backend.open_with_settings(
                    item.path(),
                    item.kind(),
                    self.settings.volume(),
                    self.settings.rate(),
                )?;
                let snapshot = self.backend.snapshot();
                self.resume_position = resume;
                self.section = Section::Off;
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

    fn replace_current_image(&mut self, image: DecodedImage) {
        self.view.reset_image(image.width(), image.height());
        self.loaded = Some(LoadedMedia::Image(image, None));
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
