#![allow(dead_code)]

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);

pub struct TestFolder {
    path: PathBuf,
}

impl TestFolder {
    pub fn new() -> Self {
        let id = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("lyfeos-media-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create test folder");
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
