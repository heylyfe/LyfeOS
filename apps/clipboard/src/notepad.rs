use std::error::Error;
use std::fmt::{Display, Formatter};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

use crate::content::{validate_local_path, ClipboardContent, ContentError};
use crate::history::{ClipboardEntry, ExclusionReason, HistoryConfig};
use crate::sensitivity;

const MAX_TITLE_CHARS: usize = 120;
const MAX_SLUG_BYTES: usize = 48;
const MAX_NAME_ATTEMPTS: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotepadOutcome {
    Created(PathBuf),
    Skipped(ExclusionReason),
}

#[derive(Debug)]
pub enum NotepadError {
    Content(ContentError),
    Json(serde_json::Error),
    Io(std::io::Error),
    UnsupportedContent(&'static str),
    InvalidTitle,
    InvalidFolder,
    InvalidTimestamp,
    TooManyCollisions,
    HomeNotFound,
}

impl Display for NotepadError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Content(error) => write!(formatter, "invalid history content: {error}"),
            Self::Json(error) => write!(formatter, "could not encode Notepad note: {error}"),
            Self::Io(error) => write!(formatter, "could not write Notepad note: {error}"),
            Self::UnsupportedContent(kind) => write!(
                formatter,
                "{kind} history items cannot be saved as one Markdown note"
            ),
            Self::InvalidTitle => write!(formatter, "note title must contain 1 to 120 characters"),
            Self::InvalidFolder => write!(
                formatter,
                "Notepad folder must be an absolute local path; UNC, device, and URL paths are not allowed"
            ),
            Self::InvalidTimestamp => write!(formatter, "note timestamp is outside the supported range"),
            Self::TooManyCollisions => {
                write!(formatter, "could not allocate a new note filename after 1000 attempts")
            }
            Self::HomeNotFound => write!(
                formatter,
                "could not determine your home folder; choose a Notepad folder explicitly"
            ),
        }
    }
}

impl Error for NotepadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Content(source) => Some(source),
            Self::Json(source) => Some(source),
            Self::Io(source) => Some(source),
            _ => None,
        }
    }
}

impl From<ContentError> for NotepadError {
    fn from(error: ContentError) -> Self {
        Self::Content(error)
    }
}

impl From<serde_json::Error> for NotepadError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<std::io::Error> for NotepadError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn default_notepad_folder() -> Result<PathBuf, NotepadError> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    let home = home
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .ok_or(NotepadError::HomeNotFound)?;
    Ok(notepad_inbox_for_home(&home))
}

fn notepad_inbox_for_home(home: &Path) -> PathBuf {
    home.join("Documents").join("LyfeOS Notes").join("Inbox")
}

pub fn send_to_notepad_vault(
    entry: &ClipboardEntry,
    policy: &HistoryConfig,
    folder: &Path,
    title: Option<&str>,
    now_unix_ms: u64,
) -> Result<NotepadOutcome, NotepadError> {
    entry.content.validate()?;
    if policy.excludes_app(entry.source_app.as_deref()) {
        return Ok(NotepadOutcome::Skipped(
            ExclusionReason::ExcludedApplication,
        ));
    }
    let searchable = Zeroizing::new(entry.content.searchable_text());
    if let Some(kind) = sensitivity::classify(&searchable) {
        return Ok(NotepadOutcome::Skipped(ExclusionReason::Sensitive(kind)));
    }
    if !folder.is_absolute() {
        return Err(NotepadError::InvalidFolder);
    }
    let folder_text = folder.to_str().ok_or(NotepadError::InvalidFolder)?;
    validate_local_path(folder_text).map_err(|_| NotepadError::InvalidFolder)?;
    let title = note_title(entry, title)?;
    let date = utc_date(now_unix_ms)?;
    let note = Zeroizing::new(render_note(entry, &title, &date)?);
    fs::create_dir_all(folder)?;
    write_new_note(folder, &date, entry.id, &title, &note)
}

fn note_title(entry: &ClipboardEntry, title: Option<&str>) -> Result<String, NotepadError> {
    if let Some(title) = title {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
            return Err(NotepadError::InvalidTitle);
        }
        return Ok(title.to_string());
    }
    let summary = entry.content.summary(60);
    let summary = summary.trim();
    if summary.is_empty() {
        Ok("Clipboard note".to_string())
    } else {
        Ok(summary.to_string())
    }
}

fn utc_date(now_unix_ms: u64) -> Result<String, NotepadError> {
    let days =
        i64::try_from(now_unix_ms / 1000 / 86_400).map_err(|_| NotepadError::InvalidTimestamp)?;
    let (year, month, day) = civil_from_days(days);
    Ok(format!("{year:04}-{month:02}-{day:02}"))
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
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
    (year, month, day)
}

fn render_note(entry: &ClipboardEntry, title: &str, date: &str) -> Result<String, NotepadError> {
    let mut note = String::from("---\n");
    push_json_field(&mut note, "title", title)?;
    push_json_field(&mut note, "date", date)?;
    note.push_str(&format!("history_id: {}\n", entry.id));
    note.push_str(&format!(
        "captured_at_unix_ms: {}\n",
        entry.captured_at_unix_ms
    ));
    if let Some(source_app) = &entry.source_app {
        push_json_field(&mut note, "source_app", source_app)?;
    }
    push_json_field(&mut note, "content_kind", entry.content.kind())?;
    note.push_str("---\n\n");
    match &entry.content {
        ClipboardContent::Text(text) => push_body(&mut note, text),
        ClipboardContent::RichText(rich) => {
            note.push_str("_Plain-text fallback; RTF formatting is not preserved._\n\n");
            push_body(&mut note, &rich.plain_text);
        }
        ClipboardContent::Files(files) => {
            note.push_str("```json\n");
            note.push_str(&serde_json::to_string_pretty(&files.paths)?);
            note.push_str("\n```\n");
        }
        ClipboardContent::Image(_) => {
            return Err(NotepadError::UnsupportedContent("image"));
        }
    }
    Ok(note)
}

fn push_json_field(note: &mut String, key: &str, value: &str) -> Result<(), NotepadError> {
    note.push_str(key);
    note.push_str(": ");
    note.push_str(&serde_json::to_string(value)?);
    note.push('\n');
    Ok(())
}

fn push_body(note: &mut String, text: &str) {
    note.push_str(text);
    if !text.ends_with('\n') {
        note.push('\n');
    }
}

fn write_new_note(
    folder: &Path,
    date: &str,
    history_id: u64,
    title: &str,
    note: &str,
) -> Result<NotepadOutcome, NotepadError> {
    let stem = format!("{date}-clipboard-{history_id}-{}", slugify(title));
    for attempt in 0..MAX_NAME_ATTEMPTS {
        let file_name = if attempt == 0 {
            format!("{stem}.md")
        } else {
            format!("{stem}-{}.md", attempt + 1)
        };
        let path = folder.join(file_name);
        match create_note_file(&path) {
            Ok(mut file) => {
                if let Err(error) = write_and_sync(&mut file, note) {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(error.into());
                }
                return Ok(NotepadOutcome::Created(path));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(NotepadError::TooManyCollisions)
}

fn create_note_file(path: &Path) -> std::io::Result<fs::File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn write_and_sync(file: &mut fs::File, note: &str) -> std::io::Result<()> {
    file.write_all(note.as_bytes())?;
    file.sync_all()
}

fn slugify(title: &str) -> String {
    let mut slug = String::new();
    let mut separator = false;
    for character in title.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
            separator = false;
        } else if !slug.is_empty() && !separator {
            slug.push('-');
            separator = true;
        }
    }
    let slug = slug.trim_matches('-');
    let slug = slug.chars().take(MAX_SLUG_BYTES).collect::<String>();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "note".to_string()
    } else {
        slug.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::{notepad_inbox_for_home, slugify, utc_date};
    use std::path::Path;

    #[test]
    fn dates_include_leap_days() {
        assert_eq!(utc_date(0).unwrap(), "1970-01-01");
        assert_eq!(utc_date(1_704_067_200_000).unwrap(), "2024-01-01");
        assert_eq!(utc_date(1_709_164_800_000).unwrap(), "2024-02-29");
    }

    #[test]
    fn slugs_are_safe_nonempty_and_bounded() {
        assert_eq!(slugify(" Hello / World "), "hello-world");
        assert_eq!(slugify("***"), "note");
        assert_eq!(slugify(&"a".repeat(100)).len(), 48);
        assert!(!slugify("../CON").contains(['/', '\\', '.']));
    }

    #[test]
    fn default_inbox_is_below_documents() {
        let home = Path::new("owner-home");
        assert_eq!(
            notepad_inbox_for_home(home),
            home.join("Documents").join("LyfeOS Notes").join("Inbox")
        );
    }
}
