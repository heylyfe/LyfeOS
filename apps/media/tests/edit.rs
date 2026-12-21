mod common;

use common::{FakeBackend, TestFolder};
use image::ImageFormat;
use media::{
    decode_path, AppLauncher, CropRect, DecodedImage, ImageOps, MediaError, MediaSession,
    PureRustImageOps, Result,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct FakeImageOps {
    calls: RefCell<Vec<String>>,
    fail_save: bool,
}

impl ImageOps for FakeImageOps {
    fn crop(&self, image: &DecodedImage, rectangle: CropRect) -> Result<DecodedImage> {
        self.calls.borrow_mut().push("crop".to_string());
        PureRustImageOps.crop(image, rectangle)
    }

    fn rotate(&self, image: &DecodedImage, quarter_turns: u8) -> Result<DecodedImage> {
        self.calls.borrow_mut().push("rotate".to_string());
        PureRustImageOps.rotate(image, quarter_turns)
    }

    fn resize(&self, image: &DecodedImage, width: u32, height: u32) -> Result<DecodedImage> {
        self.calls.borrow_mut().push("resize".to_string());
        PureRustImageOps.resize(image, width, height)
    }

    fn save_png(&self, image: &DecodedImage, source: &Path, destination: &Path) -> Result<PathBuf> {
        self.calls.borrow_mut().push("save".to_string());
        if self.fail_save {
            return Err(MediaError::new("injected save failure"));
        }
        PureRustImageOps.save_png(image, source, destination)
    }
}

#[derive(Default)]
struct FakeLauncher {
    calls: RefCell<Vec<(PathBuf, PathBuf)>>,
}

impl AppLauncher for FakeLauncher {
    fn launch(&self, executable: &Path, file: &Path) -> Result<()> {
        self.calls
            .borrow_mut()
            .push((executable.to_path_buf(), file.to_path_buf()));
        Ok(())
    }
}

#[test]
fn pure_rust_edit_operations_preserve_pixels_and_never_overwrite() {
    let folder = TestFolder::new();
    let source = folder.write_image("source.png", ImageFormat::Png, 3, 2);
    let original = std::fs::read(&source).unwrap();
    let image = decode_path(&source).unwrap();
    let ops = PureRustImageOps;
    let cropped = ops
        .crop(
            &image,
            CropRect {
                x: 1,
                y: 0,
                width: 2,
                height: 2,
            },
        )
        .unwrap();
    assert_eq!((cropped.width(), cropped.height()), (2, 2));
    assert_eq!(
        cropped.pixels().get_pixel(0, 0),
        image.pixels().get_pixel(1, 0)
    );
    let rotated = ops.rotate(&image, 1).unwrap();
    assert_eq!((rotated.width(), rotated.height()), (2, 3));
    let resized = ops.resize(&image, 6, 4).unwrap();
    assert_eq!((resized.width(), resized.height()), (6, 4));

    assert!(ops.save_png(&image, &source, &source).is_err());
    assert_eq!(std::fs::read(&source).unwrap(), original);
    let existing = folder.write("existing.png", b"keep me");
    assert!(ops.save_png(&image, &source, &existing).is_err());
    assert_eq!(std::fs::read(&existing).unwrap(), b"keep me");
    let destination = folder.path().join("new.png");
    let saved = ops.save_png(&rotated, &source, &destination).unwrap();
    let saved_image = decode_path(&saved).unwrap();
    assert_eq!((saved_image.width(), saved_image.height()), (2, 3));
    assert_eq!(std::fs::read(&source).unwrap(), original);
}

#[test]
fn session_crop_resize_save_and_sketch_use_injected_operations() {
    let folder = TestFolder::new();
    let source = folder.write_image("source.png", ImageFormat::Png, 4, 4);
    let original = std::fs::read(&source).unwrap();
    let ops = FakeImageOps::default();
    let launcher = FakeLauncher::default();
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&source, 2.0, 2.0).unwrap();
    session.actual_size().unwrap();

    session.crop_to_view(&ops).unwrap();
    assert_eq!(
        (
            session.image().unwrap().width(),
            session.image().unwrap().height()
        ),
        (2, 2)
    );
    session.resize_current(8, 6, &ops).unwrap();
    assert_eq!(
        (
            session.image().unwrap().width(),
            session.image().unwrap().height()
        ),
        (8, 6)
    );
    let destination = folder.path().join("edited.png");
    let install = folder.path().join("install");
    let saved = session
        .save_current_as_and_open_sketch(&destination, &install, &ops, &launcher)
        .unwrap();

    assert_eq!(saved, destination);
    assert_eq!(
        launcher.calls.borrow().as_slice(),
        &[(install.join("sketch").join("launch.exe"), saved)]
    );
    assert_eq!(
        ops.calls.borrow().as_slice(),
        &["rotate", "crop", "resize", "rotate", "save"]
    );
    assert_eq!(std::fs::read(&source).unwrap(), original);

    session.rotate_clockwise().unwrap();
    let rotated = session.image().unwrap().rotated(1);
    let expected = PureRustImageOps.resize(&rotated, 12, 16).unwrap();
    session.resize_current(12, 16, &ops).unwrap();
    assert_eq!(session.image().unwrap().pixels(), expected.pixels());
    assert_eq!(session.view().rotation(), 0);
    assert_eq!(std::fs::read(&source).unwrap(), original);
}

#[test]
fn failed_save_does_not_launch_sketch_or_touch_the_original() {
    let folder = TestFolder::new();
    let source = folder.write_image("source.png", ImageFormat::Png, 4, 4);
    let original = std::fs::read(&source).unwrap();
    let ops = FakeImageOps {
        fail_save: true,
        ..FakeImageOps::default()
    };
    let launcher = FakeLauncher::default();
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&source, 20.0, 20.0).unwrap();

    assert!(session
        .save_current_as_and_open_sketch(
            &folder.path().join("edited.png"),
            folder.path(),
            &ops,
            &launcher,
        )
        .is_err());
    assert!(launcher.calls.borrow().is_empty());
    assert_eq!(std::fs::read(&source).unwrap(), original);
}
