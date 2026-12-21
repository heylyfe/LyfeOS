use crate::image::{MAX_ENCODED_BYTES, MAX_IMAGE_AXIS, MAX_IMAGE_PIXELS};
use crate::library::canonical_local_path;
use crate::{DecodedImage, MediaError, Result};
use image::{DynamicImage, ImageFormat};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub trait ImageOps {
    fn crop(&self, image: &DecodedImage, rectangle: CropRect) -> Result<DecodedImage>;
    fn rotate(&self, image: &DecodedImage, quarter_turns: u8) -> Result<DecodedImage>;
    fn resize(&self, image: &DecodedImage, width: u32, height: u32) -> Result<DecodedImage>;
    fn save_png(&self, image: &DecodedImage, source: &Path, destination: &Path) -> Result<PathBuf>;
}

#[derive(Debug, Default)]
pub struct PureRustImageOps;

impl ImageOps for PureRustImageOps {
    fn crop(&self, image: &DecodedImage, rectangle: CropRect) -> Result<DecodedImage> {
        if rectangle.width == 0
            || rectangle.height == 0
            || rectangle.x.saturating_add(rectangle.width) > image.width()
            || rectangle.y.saturating_add(rectangle.height) > image.height()
        {
            return Err(MediaError::new("crop rectangle is outside the image"));
        }
        let pixels = image::imageops::crop_imm(
            image.pixels(),
            rectangle.x,
            rectangle.y,
            rectangle.width,
            rectangle.height,
        )
        .to_image();
        image.with_pixels(pixels)
    }

    fn rotate(&self, image: &DecodedImage, quarter_turns: u8) -> Result<DecodedImage> {
        Ok(image.rotated(quarter_turns))
    }

    fn resize(&self, image: &DecodedImage, width: u32, height: u32) -> Result<DecodedImage> {
        validate_dimensions(width, height)?;
        let pixels = image::imageops::resize(
            image.pixels(),
            width,
            height,
            image::imageops::FilterType::Lanczos3,
        );
        image.with_pixels(pixels)
    }

    fn save_png(&self, image: &DecodedImage, source: &Path, destination: &Path) -> Result<PathBuf> {
        if !destination
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            return Err(MediaError::new(
                "save-as destination must use the .png extension",
            ));
        }
        let source = canonical_local_path(source)?;
        let destination = new_destination(&source, destination)?;
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(image.pixels().clone())
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)?;
        if bytes.len() > MAX_ENCODED_BYTES {
            return Err(MediaError::new("encoded PNG exceeds the 128 MiB limit"));
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
            .map_err(|error| {
                MediaError::new(format!(
                    "cannot create new file {}: {error}; the original and existing files are never overwritten",
                    destination.display()
                ))
            })?;
        let result = (|| -> Result<()> {
            file.write_all(&bytes)?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(error) = result {
            drop(file);
            let _ = std::fs::remove_file(&destination);
            return Err(error);
        }
        drop(file);
        Ok(destination)
    }
}

pub trait AppLauncher {
    fn launch(&self, executable: &Path, file: &Path) -> Result<()>;
}

#[derive(Debug, Default)]
pub struct ProcessAppLauncher;

impl AppLauncher for ProcessAppLauncher {
    fn launch(&self, executable: &Path, file: &Path) -> Result<()> {
        let metadata = std::fs::symlink_metadata(executable)?;
        if !metadata.file_type().is_file() {
            return Err(MediaError::new(format!(
                "{} is not a regular file",
                executable.display()
            )));
        }
        let directory = executable.parent().ok_or_else(|| {
            MediaError::new(format!("{} has no parent folder", executable.display()))
        })?;
        std::process::Command::new(executable)
            .arg(file)
            .current_dir(directory)
            .spawn()
            .map_err(|error| {
                MediaError::new(format!("cannot start {}: {error}", executable.display()))
            })?;
        Ok(())
    }
}

pub fn default_install_root() -> Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|root| root.join("Programs").join("LyfeOS"))
        .ok_or_else(|| MediaError::new("LOCALAPPDATA is unavailable; Sketch was not opened"))
}

pub fn sketch_launcher_path(install_root: &Path) -> PathBuf {
    install_root.join("sketch").join("launch.exe")
}

fn new_destination(source: &Path, destination: &Path) -> Result<PathBuf> {
    if destination.exists() {
        let existing = canonical_local_path(destination)?;
        if existing == source {
            return Err(MediaError::new(
                "save-as destination is the original; choose a new filename",
            ));
        }
        return Err(MediaError::new(format!(
            "{} already exists; choose a new filename",
            destination.display()
        )));
    }
    let name = destination
        .file_name()
        .ok_or_else(|| MediaError::new("save-as destination has no filename"))?;
    let parent = destination.parent().ok_or_else(|| {
        MediaError::new(format!("{} has no parent folder", destination.display()))
    })?;
    let parent = canonical_local_path(parent)?;
    let destination = parent.join(name);
    if destination == source {
        return Err(MediaError::new(
            "save-as destination is the original; choose a new filename",
        ));
    }
    Ok(destination)
}

pub(crate) fn validate_dimensions(width: u32, height: u32) -> Result<()> {
    let pixels = u64::from(width) * u64::from(height);
    if width == 0
        || height == 0
        || width > MAX_IMAGE_AXIS
        || height > MAX_IMAGE_AXIS
        || pixels > MAX_IMAGE_PIXELS
    {
        return Err(MediaError::new(format!(
            "image dimensions {width} × {height} exceed the supported limits"
        )));
    }
    Ok(())
}
