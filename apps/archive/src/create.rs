//! Zip creation: deflate, folders kept, links skipped.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::control::{ExtractionControl, ExtractionPhase, ExtractionProgress};
use crate::error::ArchiveError;

struct Item {
    path: PathBuf,
    name: String,
    size: u64,
    is_dir: bool,
}

/// Puts `sources` (files and folders, each under its own name) in a new zip at
/// `output` and returns how many files went in. The originals are only read.
/// The zip appears at `output` when it is complete; an existing file there is
/// kept unless `replace` is set. Links are skipped, never followed.
pub fn create_zip(
    output: &Path,
    sources: &[PathBuf],
    replace: bool,
    control: &mut dyn ExtractionControl,
) -> Result<usize, ArchiveError> {
    if !replace && output.try_exists()? {
        return Err(ArchiveError::AlreadyExists(output.to_path_buf()));
    }
    control.progress(ExtractionProgress::planning(0, 0))?;
    let mut items = Vec::new();
    for source in sources {
        // `.` and `..` have no name of their own.
        let source = source
            .canonicalize()
            .map_err(|error| named(source, error))?;
        let name = source.file_name().ok_or(ArchiveError::NothingToAdd)?;
        let name = entry_name(name)?;
        collect(&source, name, &mut items)?;
    }
    let mut temporary = output.as_os_str().to_owned();
    temporary.push(".part");
    let temporary = PathBuf::from(temporary);
    // The zip may be saved inside a folder that goes into it.
    let own = [output, &temporary].map(|path| {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty());
        let parent = parent.unwrap_or(Path::new(".")).canonicalize().ok()?;
        Some(parent.join(path.file_name()?))
    });
    items.retain(|item| !own.iter().flatten().any(|path| *path == item.path));
    if items.is_empty() {
        return Err(ArchiveError::NothingToAdd);
    }

    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| match error.kind() {
            // Left by a crash, or another save is running: say which file it is.
            io::ErrorKind::AlreadyExists => ArchiveError::AlreadyExists(temporary.clone()),
            _ => error.into(),
        })?;
    let written = write_zip(file, &items, control).and_then(|files| {
        fs::rename(&temporary, output)?;
        Ok(files)
    });
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// Windows does not say which file is locked or missing.
fn named(path: &Path, error: io::Error) -> ArchiveError {
    io::Error::new(error.kind(), format!("{}: {error}", path.display())).into()
}

fn entry_name(name: &std::ffi::OsStr) -> Result<String, ArchiveError> {
    name.to_str().map(str::to_owned).ok_or_else(|| {
        ArchiveError::invalid_path(&name.to_string_lossy(), "the name is not valid Unicode")
    })
}

fn collect(path: &Path, name: String, items: &mut Vec<Item>) -> Result<(), ArchiveError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| named(path, error))?;
    let is_dir = metadata.is_dir();
    if !is_dir && !metadata.is_file() {
        return Ok(());
    }
    items.push(Item {
        path: path.to_path_buf(),
        name: name.clone(),
        size: if is_dir { 0 } else { metadata.len() },
        is_dir,
    });
    if is_dir {
        let mut children = fs::read_dir(path)
            .and_then(|children| children.collect::<Result<Vec<_>, _>>())
            .map_err(|error| named(path, error))?;
        children.sort_by_key(|child| child.file_name());
        for child in children {
            let child_name = format!("{name}/{}", entry_name(&child.file_name())?);
            collect(&child.path(), child_name, items)?;
        }
    }
    Ok(())
}

fn write_zip(
    file: File,
    items: &[Item],
    control: &mut dyn ExtractionControl,
) -> Result<usize, ArchiveError> {
    let mut progress =
        ExtractionProgress::planning(items.len(), items.iter().map(|item| item.size).sum());
    control.progress(progress)?;
    progress.phase = ExtractionPhase::Extracting;
    let mut writer = ZipWriter::new(file);
    let mut files = 0;
    let mut buffer = vec![0u8; 64 * 1024];
    for (index, item) in items.iter().enumerate() {
        let map_error = |error| match error {
            ZipError::InvalidArchive(message) if message.starts_with("Duplicate") => {
                ArchiveError::DuplicateName(item.name.clone())
            }
            ZipError::Io(error) => ArchiveError::Io(error),
            error => ArchiveError::corrupt("zip", error.to_string()),
        };
        let mut options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            // A file can grow while it is read, so leave room below 4 GiB.
            .large_file(item.size >= 1 << 31);
        if item.is_dir {
            writer
                .add_directory(item.name.as_str(), options)
                .map_err(map_error)?;
            continue;
        }
        let mut source = File::open(&item.path).map_err(|error| named(&item.path, error))?;
        if let Some(modified) = source.metadata()?.modified().ok().and_then(dos_time) {
            options = options.last_modified_time(modified);
        }
        writer
            .start_file(item.name.as_str(), options)
            .map_err(map_error)?;
        let mut done = 0;
        loop {
            control.progress(ExtractionProgress {
                entry_index: index,
                completed_entries: index,
                current_entry: Some(&item.name),
                current_entry_bytes: done,
                current_entry_size: item.size,
                ..progress
            })?;
            let read = source
                .read(&mut buffer)
                .map_err(|error| named(&item.path, error))?;
            if read == 0 {
                break;
            }
            writer.write_all(&buffer[..read])?;
            done += read as u64;
            progress.total_bytes_processed += read as u64;
        }
        files += 1;
    }
    let file = writer
        .finish()
        .map_err(|error| ArchiveError::corrupt("zip", error.to_string()))?;
    file.sync_all()?;
    control.progress(ExtractionProgress {
        phase: ExtractionPhase::Completed,
        completed_entries: items.len(),
        ..progress
    })?;
    Ok(files)
}

/// shortcut: UTC, because std has no local time; zip readers show it as local,
/// so times are off by the time zone. Use a time crate if that ever matters.
fn dos_time(time: SystemTime) -> Option<DateTime> {
    let seconds = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let (mut year, mut days) = (1970u16, seconds / 86_400);
    let leap = |year: u16| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year = year.checked_add(1)?;
    }
    let february = 28 + u64::from(leap(year));
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    let of_day = |unit: u64, limit: u64| (seconds / unit % limit) as u8;
    DateTime::from_date_and_time(
        year,
        month,
        days as u8 + 1,
        of_day(3600, 24),
        of_day(60, 60),
        of_day(1, 60),
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dates_are_right_around_leap_days() {
        let text = |seconds| {
            let time = dos_time(UNIX_EPOCH + Duration::from_secs(seconds)).unwrap();
            (
                time.year(),
                time.month(),
                time.day(),
                time.hour(),
                time.minute(),
            )
        };
        assert_eq!(text(951_782_400), (2000, 2, 29, 0, 0));
        assert_eq!(text(1_709_251_140), (2024, 2, 29, 23, 59));
        assert_eq!(text(1_735_689_599), (2024, 12, 31, 23, 59));
        assert!(dos_time(UNIX_EPOCH).is_none());
    }
}
