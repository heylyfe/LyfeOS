use crate::image::{ClipboardPayload, Frame};
use screenshot_config::validate_save_folder;
use std::error::Error;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum SaveError {
    InvalidFolder(String),
    InvalidTime,
    Io {
        operation: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    Image(crate::image::ImageError),
}

impl fmt::Display for SaveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFolder(message) => write!(formatter, "unsafe save folder: {message}"),
            Self::InvalidTime => formatter.write_str("screenshot timestamp is out of range"),
            Self::Io {
                operation,
                path,
                source,
            } => write!(
                formatter,
                "could not {operation} {}: {source}",
                path.display()
            ),
            Self::Image(error) => write!(formatter, "could not encode screenshot: {error}"),
        }
    }
}

impl Error for SaveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Image(error) => Some(error),
            _ => None,
        }
    }
}

impl From<crate::image::ImageError> for SaveError {
    fn from(error: crate::image::ImageError) -> Self {
        Self::Image(error)
    }
}

pub fn default_save_folder() -> Result<String, SaveError> {
    // Pictures is often moved into OneDrive.
    #[cfg(windows)]
    if let Some(folder) = crate::windows::screenshots_folder() {
        return Ok(folder.to_string_lossy().into_owned());
    }
    #[cfg(windows)]
    let variable = "USERPROFILE";
    #[cfg(not(windows))]
    let variable = "HOME";
    let base = std::env::var_os(variable)
        .map(PathBuf::from)
        .ok_or_else(|| SaveError::InvalidFolder(format!("{variable} is not set")))?;
    Ok(base
        .join("Pictures")
        .join("Screenshots")
        .to_string_lossy()
        .into_owned())
}

pub fn file_name_at(unix_ms: i64) -> Result<String, SaveError> {
    let seconds = unix_ms.div_euclid(1000);
    let milliseconds = unix_ms.rem_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days).ok_or(SaveError::InvalidTime)?;
    if !(0..=9999).contains(&year) {
        return Err(SaveError::InvalidTime);
    }
    let hour = second_of_day / 3600;
    let minute = second_of_day % 3600 / 60;
    let second = second_of_day % 60;
    Ok(format!(
        "screenshot-{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}-{milliseconds:03}Z.png"
    ))
}

pub fn save_png(
    payload: &ClipboardPayload,
    folder: &str,
    unix_ms: i64,
) -> Result<PathBuf, SaveError> {
    save_frame_png(payload.frame(), folder, unix_ms)
}

pub fn save_frame_png(frame: &Frame, folder: &str, unix_ms: i64) -> Result<PathBuf, SaveError> {
    let png = frame.encode_png()?;
    save_bytes(&png, folder, unix_ms)
}

pub fn save_bytes(bytes: &[u8], folder: &str, unix_ms: i64) -> Result<PathBuf, SaveError> {
    if folder.is_empty() {
        return Err(SaveError::InvalidFolder(
            "no save folder was selected".to_owned(),
        ));
    }
    validate_save_folder(folder).map_err(|error| SaveError::InvalidFolder(error.message))?;
    let requested = Path::new(folder);
    reject_symlinks(requested)?;
    fs::create_dir_all(requested).map_err(|source| SaveError::Io {
        operation: "create save folder",
        path: requested.to_owned(),
        source,
    })?;
    reject_symlinks(requested)?;
    let folder = fs::canonicalize(requested)
        .map(plain)
        .map_err(|source| SaveError::Io {
            operation: "resolve save folder",
            path: requested.to_owned(),
            source,
        })?;
    if !folder.is_dir() {
        return Err(SaveError::InvalidFolder(
            "the save path is not a directory".to_owned(),
        ));
    }
    let stem = file_name_at(unix_ms)?;
    for suffix in 0..1000 {
        let name = if suffix == 0 {
            stem.clone()
        } else {
            format!("{}-{suffix}.png", stem.trim_end_matches(".png"))
        };
        let path = folder.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let result = file.write_all(bytes).and_then(|()| file.sync_all());
                if let Err(source) = result {
                    let _ = fs::remove_file(&path);
                    return Err(SaveError::Io {
                        operation: "write screenshot",
                        path,
                        source,
                    });
                }
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(SaveError::Io {
                    operation: "create screenshot",
                    path,
                    source,
                });
            }
        }
    }
    Err(SaveError::InvalidFolder(
        "could not allocate a unique screenshot name".to_owned(),
    ))
}

/// Windows' answer starts with `\\?\`, which its own dialogs refuse and people
/// should not see. Only paths too long for them keep it.
fn plain(path: PathBuf) -> PathBuf {
    let short = path
        .to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .filter(|text| text.as_bytes().get(1) == Some(&b':') && text.len() < 248)
        .map(PathBuf::from);
    short.unwrap_or(path)
}

fn reject_symlinks(path: &Path) -> Result<(), SaveError> {
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            // Junctions count as links here. OneDrive folders do not.
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(SaveError::InvalidFolder(format!(
                    "{} is a symbolic link",
                    ancestor.display()
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(SaveError::Io {
                    operation: "inspect save folder",
                    path: ancestor.to_owned(),
                    source,
                });
            }
        }
    }
    Ok(())
}

fn civil_from_days(days: i64) -> Option<(i64, i64, i64)> {
    let z = days.checked_add(719_468)?;
    let era = if z >= 0 { z } else { z - 146_096 }.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    Some((year, month, day))
}
