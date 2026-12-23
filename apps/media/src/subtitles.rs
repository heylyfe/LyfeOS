use crate::library::canonical_local_path;
use crate::{MediaError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

pub const MAX_SUBTITLE_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_SUBTITLE_CUES: usize = 10_000;
pub const MIN_SUBTITLE_SIZE: u32 = 12;
pub const MAX_SUBTITLE_SIZE: u32 = 48;
pub const MAX_SUBTITLE_DELAY_MS: i64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleSettings {
    pub enabled: bool,
    pub size_px: u32,
    pub delay_ms: i64,
}

impl Default for SubtitleSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            size_px: 20,
            delay_ms: 0,
        }
    }
}

impl SubtitleSettings {
    pub fn validate(self) -> Result<Self> {
        if !(MIN_SUBTITLE_SIZE..=MAX_SUBTITLE_SIZE).contains(&self.size_px)
            || !(-MAX_SUBTITLE_DELAY_MS..=MAX_SUBTITLE_DELAY_MS).contains(&self.delay_ms)
        {
            return Err(MediaError::new(
                "subtitle settings are outside their supported limits",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCue {
    pub start: Duration,
    pub end: Duration,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubtitleTrack {
    cues: Vec<SubtitleCue>,
}

impl SubtitleTrack {
    pub fn new(mut cues: Vec<SubtitleCue>) -> Result<Self> {
        if cues.is_empty() || cues.len() > MAX_SUBTITLE_CUES {
            return Err(MediaError::new(
                "subtitle track has no cues or too many cues",
            ));
        }
        cues.sort_by_key(|cue| cue.start);
        Ok(Self { cues })
    }

    pub fn cues(&self) -> &[SubtitleCue] {
        &self.cues
    }

    pub fn text_at(&self, position: Duration, delay_ms: i64) -> Option<&str> {
        let position = position.as_millis() as i128 - i128::from(delay_ms);
        self.cues
            .iter()
            .find(|cue| {
                position >= cue.start.as_millis() as i128 && position < cue.end.as_millis() as i128
            })
            .map(|cue| cue.text.as_str())
    }
}

pub trait SubtitleBackend {
    fn load_next_to(&self, video: &Path) -> Result<Option<SubtitleTrack>>;
    fn load_file(&self, path: &Path) -> Result<SubtitleTrack>;
}

#[derive(Debug, Default)]
pub struct FileSubtitles;

impl SubtitleBackend for FileSubtitles {
    fn load_next_to(&self, video: &Path) -> Result<Option<SubtitleTrack>> {
        for extension in ["srt", "vtt", "SRT", "VTT"] {
            let candidate = video.with_extension(extension);
            if candidate.is_file() {
                return self.load_file(&candidate).map(Some);
            }
        }
        Ok(None)
    }

    fn load_file(&self, path: &Path) -> Result<SubtitleTrack> {
        let path = canonical_local_path(path)?;
        let metadata = std::fs::metadata(&path)?;
        if !metadata.is_file() || metadata.len() > MAX_SUBTITLE_BYTES {
            return Err(MediaError::new(format!(
                "{} is not a subtitle file within the 4 MiB limit",
                path.display()
            )));
        }
        let bytes = std::fs::read(&path)?;
        parse_subtitles(&bytes)
            .map_err(|error| MediaError::new(format!("{}: {error}", path.display())))
    }
}

pub fn parse_subtitles(bytes: &[u8]) -> Result<SubtitleTrack> {
    if bytes.len() as u64 > MAX_SUBTITLE_BYTES {
        return Err(MediaError::new("subtitle file exceeds 4 MiB"));
    }
    let text = decode_text(bytes);
    let vtt = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| line.trim_start().starts_with("WEBVTT"));
    let normalized = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n");
    let mut cues = Vec::new();
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        if vtt
            && (lines[0].trim_start().starts_with("WEBVTT")
                || lines[0].trim_start().starts_with("NOTE")
                || lines[0].trim_start().starts_with("STYLE")
                || lines[0].trim_start().starts_with("REGION"))
        {
            continue;
        }
        let Some(timing) = lines.iter().position(|line| line.contains("-->")) else {
            continue;
        };
        let Some((start, end)) = parse_timing(lines[timing]) else {
            continue;
        };
        if end <= start {
            continue;
        }
        let text = truncate_text(&strip_markup(&lines[timing + 1..].join("\n")));
        if text.is_empty() {
            continue;
        }
        cues.push(SubtitleCue { start, end, text });
        if cues.len() > MAX_SUBTITLE_CUES {
            return Err(MediaError::new("subtitle file has too many cues"));
        }
    }
    if cues.is_empty() {
        return Err(MediaError::new("subtitle file contains no valid cues"));
    }
    SubtitleTrack::new(cues)
}

/// UTF-8, UTF-16 with its mark, or else Windows-1252, which most older
/// French and English subtitle files use.
fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |unit: fn([u8; 2]) -> u16, bytes: &[u8]| {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| unit([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return utf16(u16::from_le_bytes, rest);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        return utf16(u16::from_be_bytes, rest);
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|byte| windows_1252(*byte)).collect(),
    }
}

fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// Takes out `<i>`, `<font …>` and `{\an8}`, which are instructions, not words.
fn strip_markup(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['<', '{']) {
        plain.push_str(&rest[..at]);
        let tail = &rest[at..];
        let next = tail[1..].chars().next();
        let (tag, end) = if tail.starts_with('<') {
            let tag = next.is_some_and(|c| c == '/' || c.is_ascii_alphanumeric());
            (tag, '>')
        } else {
            (next == Some('\\'), '}')
        };
        match tail.find(end).filter(|_| tag) {
            Some(end) => rest = &tail[end + 1..],
            None => {
                plain.push_str(&tail[..1]);
                rest = &tail[1..];
            }
        }
    }
    plain.push_str(rest);
    plain
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", "\u{a0}")
        .replace("&amp;", "&")
}

fn parse_timing(line: &str) -> Option<(Duration, Duration)> {
    let (start, end) = line.split_once("-->")?;
    let start = start.split_whitespace().next()?;
    let end = end.split_whitespace().next()?;
    Some((parse_timestamp(start)?, parse_timestamp(end)?))
}

fn parse_timestamp(value: &str) -> Option<Duration> {
    let value = value.trim().replace(',', ".");
    let (whole, fraction) = value.split_once('.').unwrap_or((&value, ""));
    let parts: Vec<&str> = whole.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [hours, minutes, seconds] => (
            hours.parse::<u64>().ok()?,
            minutes.parse::<u64>().ok()?,
            seconds.parse::<u64>().ok()?,
        ),
        [minutes, seconds] => (
            0,
            minutes.parse::<u64>().ok()?,
            seconds.parse::<u64>().ok()?,
        ),
        _ => return None,
    };
    if minutes >= 60
        || seconds >= 60
        || fraction.len() > 3
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let mut millis = fraction.to_string();
    while millis.len() < 3 {
        millis.push('0');
    }
    let millis = millis.parse::<u64>().ok()?;
    let total_seconds = hours
        .checked_mul(3600)?
        .checked_add(minutes.checked_mul(60)?)?
        .checked_add(seconds)?;
    Some(Duration::new(total_seconds, (millis * 1_000_000) as u32))
}

fn truncate_text(text: &str) -> String {
    let text = text.trim();
    let mut lines = text.lines().take(8).collect::<Vec<_>>().join("\n");
    if lines.chars().count() > 512 {
        lines = lines.chars().take(511).collect::<String>() + "…";
    }
    lines
}
