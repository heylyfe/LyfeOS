//! How a hit is worded on screen: short subtitles, which letters to mark and
//! which glyph stands in for an icon. Pure functions, no Win32.
//!
//! The listbox strings (what screen readers hear) keep the full subtitle;
//! only the painted text is shortened.

use std::ops::Range;
use std::path::Path;

use search_core::model::{SearchHit, Source};
use search_core::query::Query;

/// Folder names kept at the end of a long path.
const TAIL: usize = 2;

/// A directory as a person would name it: relative to the profile, without the
/// drive, and with the middle elided when it is long.
pub fn short_path(dir: &str, home: Option<&str>) -> String {
    let dir = dir.trim_end_matches('\\');
    let under_home = home
        .map(|home| home.trim_end_matches('\\'))
        .filter(|home| !home.is_empty())
        .and_then(|home| {
            let head = dir.get(..home.len())?;
            let rest = dir.get(home.len()..)?;
            (head.eq_ignore_ascii_case(home) && (rest.is_empty() || rest.starts_with('\\')))
                .then(|| rest.trim_start_matches('\\'))
        });
    let rest = match under_home {
        Some("") => return "Home".into(),
        Some(rest) => rest,
        None => match dir.split_once(":\\") {
            Some((_, rest)) => rest,
            // A bare drive ("C:") or a UNC path stays as it is.
            None => dir,
        },
    };
    let parts: Vec<&str> = rest
        .split('\\')
        .enumerate()
        .map(|(i, part)| {
            if i == 0 && part.eq_ignore_ascii_case("windows") {
                "Windows"
            } else {
                part
            }
        })
        .collect();
    if parts.len() > TAIL + 1 {
        format!("{}\\…\\{}", parts[0], parts[parts.len() - TAIL..].join("\\"))
    } else {
        parts.join("\\")
    }
}

/// The painted second line: what kind of thing this is, then where.
pub fn subtitle(hit: &SearchHit, home: Option<&str>) -> String {
    let raw = hit.item.subtitle.as_str();
    match hit.source() {
        Source::Search => raw.to_string(),
        Source::Setting => match raw.strip_prefix("Setting · ") {
            Some(category) => format!("Settings · {category}"),
            None if raw == "Tool · Tools" => "Windows tool".into(),
            None => raw.to_string(),
        },
        Source::App => match raw.strip_prefix("Command · ") {
            Some(dir) => format!("Command · {}", short_path(dir, home)),
            None if raw.ends_with("(url)") => "Web link".into(),
            None => raw.trim_end_matches(" (appref-ms)").to_string(),
        },
        Source::File | Source::Folder => {
            // "Recent" shell entries have no parent folder worth showing.
            if raw == "Recent" {
                return raw.to_string();
            }
            let Some(path) = &hit.item.path else {
                return raw.to_string();
            };
            let mut parts = Vec::new();
            if hit.source() == Source::Folder {
                parts.push("Folder".to_string());
            } else {
                parts.push(file_kind(path));
                // The providers put the size first: "20 KB · C:\…".
                if let Some((size, _)) = raw.split_once(" · ") {
                    if size.ends_with('B') {
                        parts.push(size.to_string());
                    }
                }
            }
            if let Some(parent) = path.parent() {
                let parent = parent.display().to_string();
                if !parent.is_empty() {
                    parts.push(short_path(&parent, home));
                }
            }
            parts.join(" · ")
        }
    }
}

fn file_kind(path: &Path) -> String {
    match path.extension().map(|e| e.to_string_lossy()) {
        Some(ext) if !ext.is_empty() && ext.len() <= 6 => format!("{} file", ext.to_uppercase()),
        _ => "File".into(),
    }
}

/// The characters to mark in a title: each query word where it appears as one
/// unbroken run, preferring the start of a word. Gapped (fuzzy) matches mark
/// nothing, so highlights never look scattered.
pub fn marks(title: &str, query: &str) -> Vec<Range<u32>> {
    let fold = |c: char| c.to_lowercase().next().unwrap_or(c);
    let title: Vec<char> = title.chars().map(fold).collect();
    let mut marks: Vec<Range<u32>> = Vec::new();
    for token in Query::parse(query).local_tokens() {
        let token: Vec<char> = token.chars().map(fold).collect();
        if token.is_empty() || token.len() > title.len() {
            continue;
        }
        let found = (0..=title.len() - token.len())
            .filter(|&at| title[at..at + token.len()] == token[..])
            // `false` sorts first: a word start beats an earlier mid-word run.
            .min_by_key(|&at| (at > 0 && title[at - 1].is_alphanumeric(), at));
        if let Some(at) = found {
            marks.push(at as u32..(at + token.len()) as u32);
        }
    }
    marks
}

/// Segoe Fluent Icons glyph for a settings page, chosen by its category.
pub fn setting_glyph(subtitle: &str) -> char {
    let category = subtitle.rsplit(" · ").next().unwrap_or("").to_ascii_lowercase();
    match category.as_str() {
        "display" => '\u{E7F4}',
        "sound" => '\u{E767}',
        "network" | "network & internet" => '\u{E774}',
        "bluetooth" | "devices" | "bluetooth & devices" => '\u{E702}',
        "privacy" | "privacy & security" | "security" => '\u{E72E}',
        "personalization" | "personalisation" => '\u{E771}',
        "apps" => '\u{E71D}',
        "accounts" => '\u{E77B}',
        "gaming" => '\u{E7FC}',
        "accessibility" => '\u{E776}',
        "update" | "windows update" => '\u{E895}',
        "time & language" | "time" | "language" => '\u{E775}',
        _ => '\u{E713}',
    }
}

/// True for a program found on `PATH` rather than through a shortcut.
pub fn is_command(hit: &SearchHit) -> bool {
    hit.source() == Source::App && hit.item.subtitle.starts_with("Command · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use search_core::model::{Action, SearchItem};

    fn hit(title: &str, subtitle: &str, source: Source, path: Option<&str>) -> SearchHit {
        let item = SearchItem::new(
            title,
            title,
            subtitle,
            source,
            Action::OpenUri("x:".into()),
        )
        .with_path(path.map(Into::into));
        SearchHit {
            item,
            score: 0,
            ranges: Vec::new(),
        }
    }

    #[test]
    fn paths_are_short_and_drive_free() {
        assert_eq!(short_path(r"C:\WINDOWS\system32", None), r"Windows\system32");
        assert_eq!(
            short_path(r"C:\Users\me\AppData\Local\Microsoft\WindowsApps", Some(r"C:\Users\me")),
            r"AppData\…\Microsoft\WindowsApps"
        );
        assert_eq!(short_path(r"C:\Users\me", Some(r"c:\users\me")), "Home");
        // A profile name that is only a prefix of another must not match.
        assert_eq!(short_path(r"C:\Users\meg\x", Some(r"C:\Users\me")), r"Users\meg\x");
    }

    #[test]
    fn subtitles_say_the_kind_first() {
        let command = hit("a", r"Command · C:\Windows\System32", Source::App, None);
        assert_eq!(subtitle(&command, None), r"Command · Windows\System32");
        assert!(is_command(&command));
        let setting = hit("Display", "Setting · Display", Source::Setting, None);
        assert_eq!(subtitle(&setting, None), "Settings · Display");
        let file = hit(
            "r.pdf",
            r"20 KB · C:\Users\me\Documents",
            Source::File,
            Some(r"C:\Users\me\Documents\r.pdf"),
        );
        assert_eq!(subtitle(&file, Some(r"C:\Users\me")), "PDF file · 20 KB · Documents");
    }

    #[test]
    fn only_unbroken_runs_are_marked() {
        assert_eq!(marks("Notification privacy", "cat"), vec![6..9]);
        // c…a…t scattered through the word marks nothing.
        assert!(marks("CheckNetStart", "cat").is_empty());
        // A word start wins over an earlier run inside a word.
        assert_eq!(marks("Locate Catalog", "cat"), vec![7..10]);
        assert!(marks("Anything", "").is_empty());
    }
}
