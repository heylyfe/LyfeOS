use std::error::Error;
use std::fmt;

use settings::WhatChangedScreen;

pub const RELEASE_NOTES_PATH: &str = "updater/release-notes.txt";
pub const MAX_RELEASE_NOTES_BYTES: u64 = 4096;
const MAX_NOTES_LINES: usize = 5;
const MAX_LINE_CHARS: usize = 200;
const MAX_TOTAL_CHARS: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseNotes {
    lines: Vec<String>,
}

impl ReleaseNotes {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ReleaseNotesError> {
        if bytes.is_empty() || bytes.len() as u64 > MAX_RELEASE_NOTES_BYTES {
            return Err(ReleaseNotesError::new(
                "release notes must contain 1 to 4096 bytes",
            ));
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|_| ReleaseNotesError::new("release notes must be UTF-8"))?;
        if text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r'))
        {
            return Err(ReleaseNotesError::new(
                "release notes contain unsupported control characters",
            ));
        }
        let lines: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
        if lines.is_empty() || lines.len() > MAX_NOTES_LINES {
            return Err(ReleaseNotesError::new(format!(
                "release notes must contain 1 to {MAX_NOTES_LINES} non-empty lines"
            )));
        }
        if lines
            .iter()
            .any(|line| line.chars().count() > MAX_LINE_CHARS)
        {
            return Err(ReleaseNotesError::new(format!(
                "each release-note line must contain at most {MAX_LINE_CHARS} characters"
            )));
        }
        let total_chars: usize = lines.iter().map(|line| line.chars().count()).sum();
        if total_chars > MAX_TOTAL_CHARS {
            return Err(ReleaseNotesError::new(format!(
                "release notes must contain at most {MAX_TOTAL_CHARS} characters"
            )));
        }
        Ok(Self { lines })
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn render(&self) -> String {
        self.lines.join("\n")
    }

    pub fn what_changed(
        &self,
        current_version: &str,
        target_version: &str,
    ) -> Result<WhatChangedScreen, ReleaseNotesError> {
        WhatChangedScreen::new(current_version, target_version, &self.lines)
            .map_err(|error| ReleaseNotesError::new(error.to_string()))
    }
}

pub trait UpdateConsent: Send + Sync {
    fn review(&self, notes: Option<&ReleaseNotes>) -> Result<bool, String>;
}

#[derive(Debug, Default)]
pub struct NoopConsent;

impl UpdateConsent for NoopConsent {
    fn review(&self, notes: Option<&ReleaseNotes>) -> Result<bool, String> {
        Ok(notes.is_none())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseNotesError {
    message: String,
}

impl ReleaseNotesError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ReleaseNotesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for ReleaseNotesError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_bounded_plain_text() {
        let notes = ReleaseNotes::from_bytes(b"Faster startup\nClearer settings\n").unwrap();
        assert_eq!(notes.lines(), &["Faster startup", "Clearer settings"]);
        assert_eq!(notes.render(), "Faster startup\nClearer settings");
        assert!(ReleaseNotes::from_bytes(b"").is_err());
        assert!(ReleaseNotes::from_bytes(b"one\ntwo\nthree\nfour\nfive\nsix").is_err());
        assert!(ReleaseNotes::from_bytes(&[0xff]).is_err());
        assert!(ReleaseNotes::from_bytes(b"bad\0note").is_err());
        assert!(ReleaseNotes::from_bytes(b"bad\tnote").is_err());
    }

    #[test]
    fn verified_notes_convert_to_the_settings_screen_model() {
        let notes = ReleaseNotes::from_bytes(b"Faster startup\nClearer settings").unwrap();
        let screen = notes.what_changed("1.0.0", "2.0.0").unwrap();
        assert_eq!(screen.title(), "What changed");
        assert_eq!(screen.current_version(), "1.0.0");
        assert_eq!(screen.target_version(), "2.0.0");
        assert_eq!(screen.changes(), &["Faster startup", "Clearer settings"]);
        assert!(screen.render().contains("Accept: Install update"));
    }
}
