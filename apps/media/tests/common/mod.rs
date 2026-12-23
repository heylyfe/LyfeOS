#![allow(dead_code)]

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use media::{
    BackendError, DecodedImage, MediaBackend, MediaKind, PlaybackSnapshot, PlaybackStatus,
};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);

pub struct TestFolder {
    path: PathBuf,
}

impl TestFolder {
    pub fn new() -> Self {
        let id = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("lyfeos-media-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create test folder");
        // As Media shows it: Windows may name the temporary folder `RUNNER~1`.
        let path = std::fs::canonicalize(path).expect("find test folder");
        let shown = path.to_string_lossy();
        let path = shown.strip_prefix(r"\\?\").unwrap_or(&shown).into();
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path.join(name);
        std::fs::write(&path, bytes).expect("write test input");
        path
    }

    pub fn write_image(&self, name: &str, format: ImageFormat, width: u32, height: u32) -> PathBuf {
        self.write(name, &encoded_image(format, width, height))
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub fn rgba_image(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        Rgba([(x * 37) as u8, (y * 61) as u8, ((x + y) * 23) as u8, 255])
    })
}

pub fn encoded_image(format: ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(rgba_image(width, height))
        .write_to(&mut Cursor::new(&mut bytes), format)
        .expect("encode generated image");
    bytes
}

#[derive(Debug, Default)]
pub struct FakeBackend {
    pub snapshot: PlaybackSnapshot,
    pub opens: Vec<(PathBuf, MediaKind)>,
    pub copies: Vec<(u32, u32)>,
    pub closes: usize,
    pub fail_open: bool,
    pub unknown_duration: bool,
    pub plays: usize,
    pub pauses: usize,
    pub seeks: Vec<f64>,
    pub steps: Vec<bool>,
    pub volumes: Vec<f64>,
    pub rates: Vec<f64>,
    pub muted: Vec<bool>,
}

impl MediaBackend for FakeBackend {
    fn open(&mut self, path: &Path, kind: MediaKind) -> Result<(), BackendError> {
        if self.fail_open {
            return Err(BackendError::new("injected open failure"));
        }
        self.opens.push((path.to_path_buf(), kind));
        self.snapshot = PlaybackSnapshot {
            status: PlaybackStatus::Paused,
            duration: (!self.unknown_duration).then(|| Duration::from_secs(120)),
            volume: 1.0,
            ..PlaybackSnapshot::default()
        };
        Ok(())
    }

    fn open_with_settings(
        &mut self,
        path: &Path,
        kind: MediaKind,
        volume: f64,
        rate: f64,
    ) -> Result<(), BackendError> {
        self.open(path, kind)?;
        self.snapshot.volume = volume;
        self.snapshot.rate = rate;
        Ok(())
    }

    fn close(&mut self) {
        self.closes += 1;
        self.snapshot = PlaybackSnapshot::default();
    }

    fn play(&mut self) -> Result<(), BackendError> {
        self.plays += 1;
        self.snapshot.status = PlaybackStatus::Playing;
        Ok(())
    }

    fn pause(&mut self) -> Result<(), BackendError> {
        self.pauses += 1;
        self.snapshot.status = PlaybackStatus::Paused;
        Ok(())
    }

    fn seek(&mut self, seconds: f64) -> Result<(), BackendError> {
        self.seeks.push(seconds);
        self.snapshot.position = Duration::from_secs_f64(seconds);
        Ok(())
    }

    fn step_frame(&mut self, forward: bool) -> Result<(), BackendError> {
        self.steps.push(forward);
        Ok(())
    }

    fn set_volume(&mut self, volume: f64) -> Result<(), BackendError> {
        self.volumes.push(volume);
        self.snapshot.volume = volume;
        Ok(())
    }

    fn set_muted(&mut self, muted: bool) -> Result<(), BackendError> {
        self.muted.push(muted);
        self.snapshot.muted = muted;
        Ok(())
    }

    fn set_rate(&mut self, rate: f64) -> Result<(), BackendError> {
        self.rates.push(rate);
        self.snapshot.rate = rate;
        Ok(())
    }

    fn snapshot(&self) -> PlaybackSnapshot {
        self.snapshot.clone()
    }

    fn copy_image(&mut self, image: &DecodedImage) -> Result<(), BackendError> {
        self.copies.push((image.width(), image.height()));
        Ok(())
    }
}
