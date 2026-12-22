use crate::image::{read_bounded, MAX_DECODER_ALLOCATION, MAX_IMAGE_AXIS};
use crate::Result;
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, Frame, Frames, ImageDecoder, RgbaImage};
use std::fmt::{Debug, Formatter};
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Browsers show frames that ask for 10 ms or less at this pace; GIF makers rely on it.
const DEFAULT_DELAY: Duration = Duration::from_millis(100);

/// Plays an animated GIF one decoded frame at a time, so a long one needs no more memory
/// than a short one. Going back decodes again from the start.
pub(crate) struct Animation {
    bytes: Arc<[u8]>,
    frames: Frames<'static>,
    next: Option<Frame>,
    index: usize,
    delay: Duration,
    pub playing: bool,
}

impl Debug for Animation {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Animation")
            .field("index", &self.index)
            .field("playing", &self.playing)
            .finish_non_exhaustive()
    }
}

impl Animation {
    /// `None` when the file holds a single frame.
    pub fn open(path: &Path, playing: bool) -> Result<Option<Self>> {
        let bytes: Arc<[u8]> = read_bounded(path)?.into();
        let mut animation = Self {
            frames: decoder(&bytes)?,
            bytes,
            next: None,
            index: 0,
            delay: DEFAULT_DELAY,
            playing,
        };
        animation.rewind()?;
        Ok(animation.next.is_some().then_some(animation))
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn delay(&self) -> Duration {
        self.delay
    }

    /// The next frame, or the first one after the last.
    pub fn advance(&mut self) -> Result<RgbaImage> {
        match self.next.take() {
            Some(frame) => {
                self.index += 1;
                Ok(self.show(frame))
            }
            None => self.rewind(),
        }
    }

    /// Shows frame `index`, or the last one when the file is shorter.
    pub fn seek(&mut self, index: usize) -> Result<RgbaImage> {
        let mut pixels = self.rewind()?;
        while self.index < index && self.next.is_some() {
            pixels = self.advance()?;
        }
        Ok(pixels)
    }

    pub fn back(&mut self) -> Result<RgbaImage> {
        self.seek(self.index.checked_sub(1).unwrap_or(usize::MAX))
    }

    fn rewind(&mut self) -> Result<RgbaImage> {
        self.frames = decoder(&self.bytes)?;
        self.index = 0;
        let first = self
            .frames
            .next()
            .ok_or_else(|| crate::MediaError::new("the GIF has no frames"))??;
        Ok(self.show(first))
    }

    fn show(&mut self, frame: Frame) -> RgbaImage {
        let delay = Duration::from(frame.delay());
        self.delay = if delay <= Duration::from_millis(10) {
            DEFAULT_DELAY
        } else {
            delay
        };
        // A damaged frame ends the animation there: what came before it still plays.
        self.next = self.frames.next().and_then(|frame| frame.ok());
        frame.into_buffer()
    }
}

fn decoder(bytes: &Arc<[u8]>) -> Result<Frames<'static>> {
    let mut decoder = GifDecoder::new(Cursor::new(Arc::clone(bytes)))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_AXIS);
    limits.max_image_height = Some(MAX_IMAGE_AXIS);
    limits.max_alloc = Some(MAX_DECODER_ALLOCATION);
    decoder.set_limits(limits)?;
    Ok(decoder.into_frames())
}
