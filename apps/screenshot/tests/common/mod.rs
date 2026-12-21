#![allow(dead_code)]

use screenshot::{virtual_bounds, DesktopFrame, Frame, Monitor, Rect};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub fn monitors() -> Vec<Monitor> {
    vec![
        Monitor::new(0, Rect::new(-200, -100, 0, 100), 144, false),
        Monitor::new(1, Rect::new(0, -100, 300, 200), 96, true),
    ]
}

pub fn desktop() -> DesktopFrame {
    let monitors = monitors();
    let bounds = virtual_bounds(&monitors).unwrap();
    let width = bounds.width() as u32;
    let height = bounds.height() as u32;
    let mut pixels = vec![0; width as usize * height as usize * 4];
    for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        pixel.copy_from_slice(&[
            (index % 251) as u8,
            (index % 241) as u8,
            (index % 231) as u8,
            255,
        ]);
    }
    DesktopFrame {
        bounds,
        image: Frame::packed_bgra(width, height, pixels).unwrap(),
        monitors,
        active_window: Some(Rect::new(-150, -50, 50, 80)),
    }
}

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "lyfeos-screenshot-test-{}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn string(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
