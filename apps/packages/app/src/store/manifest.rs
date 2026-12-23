//! What an app's maker wrote about it. WinGet keeps that in one YAML file for
//! each version, always written by the same program, so only its simple forms
//! are read: words, quoted words and lists.

use flate2::read::DeflateDecoder;
use std::io::Read;

const SERVER: &str = "https://cdn.winget.microsoft.com/cache/";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub about: String,
    pub maker: String,
    pub licence: String,
    pub website: String,
    /// The address the installer comes from.
    pub from: String,
    /// It is for every user of this PC, so Windows asks for permission.
    pub admin: bool,
}

/// The list of an app's versions. `hash` is from WinGet's index.
pub fn versions_address(id: &str, hash: &str) -> Option<String> {
    let safe = !hash.is_empty() && !id.contains(['/', '\\', '?', '#', '%']);
    let hash = hash.get(..8)?;
    safe.then(|| format!("{SERVER}packages/{id}/{hash}/versionData.mszyml"))
}

/// Where the text about `version` is, from the list of versions. It is packed
/// in blocks of 32 KB, newest version first, so one block is enough.
pub fn text_address(packed: &[u8], version: &str) -> Option<String> {
    // Windows' Compression API: a head of 24 bytes, the block's size, "CK".
    let size = u32::from_le_bytes(packed.get(24..28)?.try_into().ok()?) as usize;
    let block = packed.get(28..)?.strip_prefix(b"CK")?;
    let block = &block[..size.saturating_sub(2).min(block.len())];
    let mut list = Vec::new();
    DeflateDecoder::new(block)
        .take(32 << 10)
        .read_to_end(&mut list)
        .ok()?;
    let list = String::from_utf8_lossy(&list);
    let mut first = None;
    let mut wanted = false;
    for line in list.lines() {
        if let Some(found) = line.strip_prefix("- v:") {
            wanted = plain(found) == version;
        } else if let Some(path) = line.trim().strip_prefix("rP:") {
            let path = plain(path);
            if wanted {
                first = Some(path);
                break;
            }
            first.get_or_insert(path);
        }
    }
    let path = first.filter(|path| path.starts_with("manifests/") && !path.contains(".."))?;
    Some(format!("{SERVER}{path}"))
}

impl Details {
    pub fn parse(text: &str) -> Self {
        let long = value(text, "Description");
        let inner = |key: &str| {
            let mut lines = text.lines().map(str::trim_start);
            lines.find_map(|line| {
                let line = line.strip_prefix("- ").unwrap_or(line);
                line.strip_prefix(key)?.strip_prefix(':').map(plain)
            })
        };
        let from = inner("InstallerUrl").unwrap_or_default();
        let from = from.split('/').nth(2).unwrap_or_default().to_string();
        let website = value(text, "PackageUrl").or_else(|| value(text, "PublisherUrl"));
        Self {
            about: long
                .or_else(|| value(text, "ShortDescription"))
                .unwrap_or_default(),
            maker: value(text, "Publisher").unwrap_or_default(),
            licence: value(text, "License").unwrap_or_default(),
            website: website.filter(|url| is_web(url)).unwrap_or_default(),
            from,
            admin: inner("Scope").as_deref() == Some("machine")
                || inner("ElevationRequirement").as_deref() == Some("elevationRequired"),
        }
    }
}

pub fn is_web(url: &str) -> bool {
    ["https://", "http://"]
        .iter()
        .any(|start| url.starts_with(start))
        && !url.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"')
}

/// The value of a key that is not inside another one.
fn value(text: &str, key: &str) -> Option<String> {
    let mut lines = text.lines();
    let first = lines
        .by_ref()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))?;
    let rest: Vec<&str> = lines
        .take_while(|line| line.is_empty() || line.starts_with(' '))
        .collect();
    let first = first.trim();
    if let Some(fold) = first
        .strip_prefix('|')
        .map(|_| false)
        .or_else(|| first.strip_prefix('>').map(|_| true))
    {
        let side = rest
            .iter()
            .find(|line| !line.trim().is_empty())
            .map_or(0, |line| line.len() - line.trim_start().len());
        let lines: Vec<&str> = rest
            .iter()
            .map(|line| line.get(side..).unwrap_or(""))
            .collect();
        let whole = if fold {
            folded(&lines)
        } else {
            lines.join("\n")
        };
        return Some(whole.trim().to_string());
    }
    let lines: Vec<&str> = std::iter::once(first)
        .chain(rest.iter().map(|line| line.trim()))
        .collect();
    Some(plain(&folded(&lines)))
}

/// A line break in the file is a space, and an empty line is a line break.
fn folded(lines: &[&str]) -> String {
    let mut whole = String::new();
    let mut empty = 0;
    for line in lines {
        if line.is_empty() {
            empty += 1;
            continue;
        }
        if empty > 0 {
            whole.push_str(&"\n".repeat(empty));
        } else if let Some(joined) = whole.strip_suffix('\\') {
            whole.truncate(joined.len());
        } else if !whole.is_empty() {
            whole.push(' ');
        }
        empty = 0;
        whole.push_str(line);
    }
    whole
}

/// Takes the quotes off.
fn plain(text: &str) -> String {
    let text = text.trim();
    if let Some(text) = text
        .strip_prefix('\'')
        .and_then(|text| text.strip_suffix('\''))
    {
        return text.replace("''", "'");
    }
    let Some(text) = text
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
    else {
        return text.to_string();
    };
    let mut plain = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            plain.push(letter);
            continue;
        }
        let Some(letter) = letters.next() else {
            break;
        };
        let size = match letter {
            'x' => 2,
            'u' => 4,
            'U' => 8,
            _ => 0,
        };
        let code: String = letters.by_ref().take(size).collect();
        plain.push(match letter {
            'n' | 'N' => '\n',
            't' => '\t',
            'r' => '\r',
            '_' => '\u{a0}',
            _ if size > 0 => {
                let code = u32::from_str_radix(&code, 16).ok();
                code.and_then(char::from_u32).unwrap_or('\u{fffd}')
            }
            letter => letter,
        });
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_form_the_file_uses() {
        let text = r#"Description: "One\nfine\n  app \u2014 \U0001F600\
  \ and more\n\nlast
  words"
Installers:
- Architecture: x64
  InstallerUrl: https://get.example.org/a/b.exe
  Scope: machine
License: 'It''s free'
PackageUrl: https://example.org/
Publisher: A maker with a
  long name
"#
        .replace("\\\\", "\\");
        let about = Details::parse(&text);
        assert_eq!(
            about.about,
            "One\nfine\n  app \u{2014} \u{1F600} and more\n\nlast words"
        );
        assert_eq!(about.licence, "It's free");
        assert_eq!(about.maker, "A maker with a long name");
        assert_eq!(about.from, "get.example.org");
        assert!(about.admin);
        let block = "Description: |-\n  One\n    two\n\n  three\nPackageUrl: file:///c:/x\n";
        let about = Details::parse(block);
        assert_eq!(about.about, "One\n  two\n\nthree");
        assert_eq!(about.website, "");
        assert!(!about.admin);
    }

    #[test]
    fn finds_the_file_of_a_version() {
        use flate2::{write::DeflateEncoder, Compression};
        use std::io::Write;
        let list =
            "sV: 1.0\nvD:\n- v: 2.0\n  rP: manifests/a/2\n- v: \"1.10\"\n  rP: manifests/a/1\n";
        let mut block = DeflateEncoder::new(Vec::new(), Compression::default());
        block.write_all(list.as_bytes()).unwrap();
        let block = block.finish().unwrap();
        let mut packed = vec![0; 24];
        packed.extend((block.len() as u32 + 2).to_le_bytes());
        packed.extend(b"CK");
        packed.extend(block);
        let find = |version| text_address(&packed, version).unwrap();
        assert!(find("1.10").ends_with("cache/manifests/a/1"));
        assert!(find("9").ends_with("cache/manifests/a/2"));
        assert_eq!(text_address(&packed[..20], "1"), None);
        assert_eq!(versions_address("a/../b", "0123456789"), None);
        assert_eq!(versions_address("a.b", "0123"), None);
    }
}
