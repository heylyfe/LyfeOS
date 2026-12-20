//! Validation of archive entry names.
//!
//! Both `/` and `\` are treated as separators on every platform so that an
//! archive behaves identically on Linux and Windows. A name is rejected when
//! it is absolute, contains `..`, uses drive/UNC syntax, contains `:` (drive
//! letters and NTFS alternate data streams), contains NUL bytes, is not
//! valid UTF-8, names a Windows device (`CON`, `nul.txt`, `COM1`) or ends a
//! component with `.` or space.

use std::path::PathBuf;

use crate::error::ArchiveError;

/// Validates an archive entry name and returns the safe relative path to
/// extract to. The result never contains parent components, roots, or
/// prefixes, so joining it onto a destination directory stays inside it.
pub(crate) fn validate_entry_name(name: &str) -> Result<PathBuf, ArchiveError> {
    if name.is_empty() {
        return Err(ArchiveError::invalid_path(name, "empty name"));
    }
    if name.contains('\0') {
        return Err(ArchiveError::invalid_path(name, "NUL byte in name"));
    }
    if name.contains(':') {
        return Err(ArchiveError::invalid_path(
            name,
            "':' is not allowed (drive letters and NTFS alternate data streams)",
        ));
    }

    // Treat backslashes as separators everywhere for consistent behaviour.
    let unified = name.replace('\\', "/");
    // Directory entries conventionally end with a separator; the caller
    // determines directory-ness from entry metadata, so strip trailing ones.
    let trimmed = unified.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(ArchiveError::invalid_path(name, "empty name"));
    }
    if trimmed.starts_with('/') {
        return Err(ArchiveError::invalid_path(name, "absolute path"));
    }

    let mut result = PathBuf::new();
    for component in trimmed.split('/') {
        match component {
            "" | "." => continue,
            ".." => {
                return Err(ArchiveError::invalid_path(
                    name,
                    "'..' path traversal component",
                ))
            }
            c => {
                if let Some(reason) = windows_unsafe_component(c) {
                    return Err(ArchiveError::invalid_path(name, reason));
                }
                result.push(c)
            }
        }
    }
    if result.as_os_str().is_empty() {
        return Err(ArchiveError::invalid_path(name, "empty name"));
    }
    Ok(result)
}

/// Names Windows silently rewrites or maps to a device: "CON", "nul.txt",
/// "COM1" open the device instead of a file, and a trailing dot or space is
/// dropped, so "a." and "a" would be the same file there.
fn windows_unsafe_component(component: &str) -> Option<&'static str> {
    if component.ends_with('.') || component.ends_with(' ') {
        return Some("trailing '.' or ' ' (Windows drops it)");
    }
    let stem = component.split('.').next().unwrap_or(component).trim_end();
    let upper = stem.to_ascii_uppercase();
    let device = matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((upper.starts_with("COM") || upper.starts_with("LPT"))
        && matches!(
            &stem[3..],
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        ));
    device.then_some("Windows device name")
}

/// Converts raw name bytes from an archive header into a string. Non-UTF-8
/// names are rejected: they cannot be represented on Windows and accepting
/// them would make behaviour platform-dependent.
pub(crate) fn name_from_bytes(bytes: &[u8]) -> Result<String, ArchiveError> {
    String::from_utf8(bytes.to_vec()).map_err(|_| {
        ArchiveError::invalid_path(
            &String::from_utf8_lossy(bytes).into_owned(),
            "name is not valid UTF-8",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_relative_paths() {
        assert_eq!(
            validate_entry_name("a/b/c.txt").unwrap(),
            PathBuf::from("a/b/c.txt")
        );
        assert_eq!(
            validate_entry_name("a\\b\\c.txt").unwrap(),
            PathBuf::from("a/b/c.txt")
        );
        assert_eq!(
            validate_entry_name("file.txt").unwrap(),
            PathBuf::from("file.txt")
        );
        assert_eq!(
            validate_entry_name("./file.txt").unwrap(),
            PathBuf::from("file.txt")
        );
        assert_eq!(
            validate_entry_name("a//b.txt").unwrap(),
            PathBuf::from("a/b.txt")
        );
        assert_eq!(validate_entry_name("dir/").unwrap(), PathBuf::from("dir"));
    }

    #[test]
    fn rejects_traversal() {
        for name in [
            "../evil.txt",
            "a/../../evil.txt",
            "..\\evil.txt",
            "a\\..\\..\\evil.txt",
            "..",
            "a/..",
        ] {
            assert!(
                matches!(
                    validate_entry_name(name),
                    Err(ArchiveError::InvalidEntryPath { .. })
                ),
                "expected rejection of {name:?}"
            );
        }
    }

    #[test]
    fn rejects_absolute_paths() {
        for name in [
            "/etc/passwd",
            "/tmp/evil.txt",
            "\\evil.txt",
            "\\\\server\\share\\evil.txt",
            "//server/share/evil.txt",
            "C:\\evil.txt",
            "C:/evil.txt",
            "c:evil.txt",
            "D:\\..\\evil",
        ] {
            assert!(
                matches!(
                    validate_entry_name(name),
                    Err(ArchiveError::InvalidEntryPath { .. })
                ),
                "expected rejection of {name:?}"
            );
        }
    }

    #[test]
    fn rejects_ads_and_nul_and_empty() {
        for name in ["file.txt:stream", "a:b", "", "/", "a/\0b"] {
            assert!(
                matches!(
                    validate_entry_name(name),
                    Err(ArchiveError::InvalidEntryPath { .. })
                ),
                "expected rejection of {name:?}"
            );
        }
    }

    #[test]
    fn rejects_windows_device_names_and_trailing_dots() {
        for name in [
            "CON",
            "dir/nul.txt",
            "aux.tar.gz",
            "Com1",
            "lpt9.log",
            "COM\u{b9}.txt",
            "conout$",
            "file.",
            "dir./x",
            "a/b ",
            "nul .txt",
        ] {
            assert!(
                matches!(
                    validate_entry_name(name),
                    Err(ArchiveError::InvalidEntryPath { .. })
                ),
                "expected rejection of {name:?}"
            );
        }
        for name in [
            "console.txt",
            "com10",
            "lpt",
            "auxiliary/x",
            "nul_x",
            ".hidden",
        ] {
            assert!(
                validate_entry_name(name).is_ok(),
                "expected {name:?} accepted"
            );
        }
    }

    #[test]
    fn rejects_non_utf8() {
        assert!(name_from_bytes(&[0x66, 0x80, 0x6f]).is_err());
        assert_eq!(name_from_bytes(b"ok.txt").unwrap(), "ok.txt");
    }
}
