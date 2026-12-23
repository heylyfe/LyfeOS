//! Small changes to copied text. The copy they start from stays in history.

use regex::Regex;
use serde::de::IgnoredAny;
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    CleanLinks,
    OneLine,
    TidySpaces,
    UpperCase,
    LowerCase,
    SortLines,
    UniqueLines,
    TidyJson,
}

impl Change {
    pub const ALL: [Self; 8] = [
        Self::CleanLinks,
        Self::OneLine,
        Self::TidySpaces,
        Self::UpperCase,
        Self::LowerCase,
        Self::SortLines,
        Self::UniqueLines,
        Self::TidyJson,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CleanLinks => "Remove tracking from links",
            Self::OneLine => "Join into one line",
            Self::TidySpaces => "Remove extra spaces and empty lines",
            Self::UpperCase => "UPPER CASE",
            Self::LowerCase => "lower case",
            Self::SortLines => "Sort the lines",
            Self::UniqueLines => "Remove repeated lines",
            Self::TidyJson => "Tidy JSON",
        }
    }

    /// The changed text, or why there is nothing to change.
    pub fn apply(self, text: &str) -> Result<String, &'static str> {
        let changed = match self {
            Self::CleanLinks => clean_links(text),
            Self::OneLine => text.split_whitespace().collect::<Vec<_>>().join(" "),
            Self::TidySpaces => tidy_spaces(text),
            Self::UpperCase => text.to_uppercase(),
            Self::LowerCase => text.to_lowercase(),
            Self::SortLines => {
                let mut lines: Vec<&str> = text.lines().collect();
                lines.sort_by_cached_key(|line| line.to_lowercase());
                lines.join("\r\n")
            }
            Self::UniqueLines => {
                let mut seen = HashSet::new();
                let lines = text.lines().filter(|line| seen.insert(*line));
                lines.collect::<Vec<_>>().join("\r\n")
            }
            Self::TidyJson => tidy_json(text).ok_or("This is not JSON")?,
        };
        let lines = |text: &str| text.lines().map(str::to_owned).collect::<Vec<_>>();
        if changed.trim().is_empty() || lines(&changed) == lines(text) {
            return Err("Nothing to change here");
        }
        Ok(changed)
    }
}

/// Parts of a link that only say who sent you. Everything else is kept,
/// because a page may need it.
fn is_tracking(name: &str, host: &str) -> bool {
    const NAMES: [&str; 18] = [
        "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid",
        "ttclid", "igshid", "igsh", "mc_eid", "mc_cid", "_hsenc", "_hsmi", "mkt_tok", "vero_id",
    ];
    let name = name.to_ascii_lowercase();
    let on = |site: &str| host == site || host.ends_with(&format!(".{site}"));
    name.starts_with("utm_")
        || NAMES.contains(&name.as_str())
        || (name == "si"
            && ["youtube.com", "youtu.be", "spotify.com"]
                .into_iter()
                .any(on))
}

fn clean_links(text: &str) -> String {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)https?://[^\s<>"]+"#).expect("fixed pattern"));
    LINK.replace_all(text, |found: &regex::Captures<'_>| clean_link(&found[0]))
        .into_owned()
}

fn clean_link(link: &str) -> String {
    let (page, anchor) = match link.split_once('#') {
        Some((page, anchor)) => (page, Some(anchor)),
        None => (link, None),
    };
    let Some((address, query)) = page.split_once('?') else {
        return link.to_owned();
    };
    let host = address.split('/').nth(2).unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    // A bracket or full stop after the link belongs to the sentence.
    let end = query.trim_end_matches(['.', ',', ';', '!', ')', ']']).len();
    let (query, after) = if anchor.is_none() {
        query.split_at(end)
    } else {
        (query, "")
    };
    let parts: Vec<&str> = query.split('&').collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|part| !is_tracking(part.split('=').next().unwrap_or(part), &host))
        .collect();
    if kept.len() == parts.len() {
        return link.to_owned();
    }
    let mut clean = address.to_owned();
    if !kept.is_empty() {
        clean = format!("{clean}?{}", kept.join("&"));
    }
    if let Some(anchor) = anchor {
        clean = format!("{clean}#{anchor}");
    }
    clean + after
}

fn tidy_spaces(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        // One empty line still separates paragraphs.
        if !line.is_empty() || lines.last().is_some_and(|last| !last.is_empty()) {
            lines.push(line);
        }
    }
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\r\n")
}

/// Only the space between the parts changes: names keep their order and
/// numbers keep every digit.
fn tidy_json(text: &str) -> Option<String> {
    serde_json::from_str::<IgnoredAny>(text).ok()?;
    let mut tidy = String::new();
    let mut depth = 0;
    let mut characters = text.chars().filter(|c| *c != '\r').peekable();
    let line = |tidy: &mut String, depth: usize| {
        tidy.push_str("\r\n");
        tidy.push_str(&"  ".repeat(depth));
    };
    while let Some(character) = characters.next() {
        match character {
            '"' => {
                tidy.push('"');
                while let Some(inside) = characters.next() {
                    tidy.push(inside);
                    match inside {
                        '\\' => tidy.extend(characters.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '{' | '[' => {
                tidy.push(character);
                while characters.next_if(|c| c.is_ascii_whitespace()).is_some() {}
                match characters.next_if(|c| matches!(c, '}' | ']')) {
                    Some(close) => tidy.push(close),
                    None => {
                        depth += 1;
                        line(&mut tidy, depth);
                    }
                }
            }
            '}' | ']' => {
                depth -= 1;
                line(&mut tidy, depth);
                tidy.push(character);
            }
            ',' => {
                tidy.push(',');
                line(&mut tidy, depth);
            }
            ':' => tidy.push_str(": "),
            c if c.is_ascii_whitespace() => {}
            c => tidy.push(c),
        }
    }
    Some(tidy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_lose_only_the_tracking_parts() {
        let clean = |text: &str| Change::CleanLinks.apply(text).unwrap();
        assert_eq!(
            clean("see https://a.fr/p?id=7&utm_source=x&fbclid=9#top now"),
            "see https://a.fr/p?id=7#top now"
        );
        assert_eq!(
            clean("(https://a.fr/p?utm_medium=mail)."),
            "(https://a.fr/p)."
        );
        assert_eq!(
            clean("https://youtu.be/abc?si=xyz&t=30"),
            "https://youtu.be/abc?t=30"
        );
        for kept in [
            "https://shop.fr/?si=4&ref=home",
            "https://notyoutube.com/?si=4",
            "https://a.fr/p#utm_source=x",
            "utm_source=x is a word here",
        ] {
            assert!(Change::CleanLinks.apply(kept).is_err(), "{kept}");
        }
    }

    #[test]
    fn json_keeps_its_order_numbers_and_strings() {
        let text = r#"{"b":1.10,"a":[],"c":[1,{"d":"x, {y}: \"z\""}],"e":12345678901234567890}"#;
        let tidy = Change::TidyJson.apply(text).unwrap();
        assert_eq!(
            tidy.replace("\r\n", "\n"),
            "{\n  \"b\": 1.10,\n  \"a\": [],\n  \"c\": [\n    1,\n    {\n      \"d\": \"x, {y}: \\\"z\\\"\"\n    }\n  ],\n  \"e\": 12345678901234567890\n}"
        );
        assert_eq!(Change::TidyJson.apply(&tidy), Err("Nothing to change here"));
        assert_eq!(Change::TidyJson.apply("{a:1}"), Err("This is not JSON"));
    }

    #[test]
    fn lines_and_spaces() {
        let apply =
            |change: Change, text: &str| change.apply(text).map(|t| t.replace("\r\n", "\n"));
        assert_eq!(apply(Change::OneLine, "a\r\n  b\n\nc ").unwrap(), "a b c");
        assert_eq!(
            apply(Change::TidySpaces, "\n a  b \n\n\n\nc\n\n").unwrap(),
            "a b\n\nc"
        );
        assert_eq!(
            apply(Change::SortLines, "b\nÉ\nA\nc").unwrap(),
            "A\nb\nc\nÉ"
        );
        assert_eq!(apply(Change::UniqueLines, "a\nb\na\n").unwrap(), "a\nb");
        assert_eq!(apply(Change::UpperCase, "été").unwrap(), "ÉTÉ");
        assert!(apply(Change::SortLines, "a\nb\n").is_err());
    }
}
