//! A word of a subtitle as a flashcard for Notepad: the line with a gap, and
//! the word that belongs in it. Cards go to one note in the notes folder.

use crate::{MediaError, Result};
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};

const MAX_WORDS: usize = 40;
const MAX_NOTE_BYTES: u64 = 4 * 1024 * 1024;

/// A line as it was said, on one row and without the marks for italics.
pub struct Line {
    text: String,
    words: Vec<Range<usize>>,
}

impl Line {
    pub fn new(subtitle: &str) -> Self {
        let text = without_marks(subtitle).replace("::", ":");
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let words = words_in(&text);
        Self { text, words }
    }

    /// Each word once, in the order of the line.
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.words.iter().map(|range| &self.text[range.clone()])
    }

    /// `question :: answer`, which is how Notepad finds a card.
    pub fn card(&self, word: usize) -> Result<String> {
        let range = self
            .words
            .get(word)
            .ok_or_else(|| MediaError::new("that word is not in the line"))?;
        let (before, after) = (&self.text[..range.start], &self.text[range.end..]);
        if !before
            .chars()
            .chain(after.chars())
            .any(char::is_alphanumeric)
        {
            return Err(MediaError::new(
                "this line is only one word, so there is nothing to put a gap in",
            ));
        }
        Ok(format!(
            "{before}____{after} :: {}",
            &self.text[range.clone()]
        ))
    }
}

/// Without `<i>` and `{\an8}`.
fn without_marks(text: &str) -> String {
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['<', '{']) {
        let close = if rest[at..].starts_with('<') {
            '>'
        } else {
            '}'
        };
        let Some(end) = rest[at..].find(close) else {
            break;
        };
        plain.push_str(&rest[..at]);
        rest = &rest[at + end + 1..];
    }
    plain.push_str(rest);
    plain
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
    Kanji,
    Katakana,
    Hiragana,
    Other,
}

fn script(c: char) -> Script {
    match c {
        '\u{3041}'..='\u{309f}' => Script::Hiragana,
        '\u{30a0}'..='\u{30ff}' => Script::Katakana,
        '\u{3400}'..='\u{9fff}' | '々' => Script::Kanji,
        _ => Script::Other,
    }
}

/// Japanese has no spaces. There a new word starts where the writing changes,
/// except that hiragana stays with what it ends: 学校に, 行きます.
fn words_in(text: &str) -> Vec<Range<usize>> {
    let mut words: Vec<Range<usize>> = Vec::new();
    let mut open: Option<(usize, Script)> = None;
    let mut characters = text.char_indices().peekable();
    let mut add = |range: Range<usize>| {
        let known = |old: &Range<usize>| text[old.clone()] == text[range.clone()];
        if words.len() < MAX_WORDS && !words.iter().any(known) {
            words.push(range);
        }
    };
    while let Some((at, c)) = characters.next() {
        let next = characters.peek().map(|(_, next)| *next);
        // It's, porte-clés: such a mark only counts between letters.
        let inside = matches!(c, '\'' | '’' | '-')
            && open.is_some()
            && next.is_some_and(char::is_alphanumeric);
        // Accents that are written as a character of their own.
        let accent = ('\u{300}'..='\u{36f}').contains(&c) && open.is_some();
        if !(c.is_alphanumeric() || inside || accent) {
            if let Some((start, _)) = open.take() {
                add(start..at);
            }
            continue;
        }
        let new = if inside || accent {
            Script::Other
        } else {
            script(c)
        };
        match open {
            Some((start, old)) if new != old && new != Script::Hiragana => {
                if inside || accent {
                    continue;
                }
                add(start..at);
                open = Some((at, new));
            }
            Some((start, _)) => open = Some((start, new)),
            None => open = Some((at, new)),
        }
    }
    if let Some((start, _)) = open {
        add(start..text.len());
    }
    words
}

/// The same folder that Notepad uses when nothing else was chosen.
pub fn default_note(home: &Path) -> PathBuf {
    home.join("Documents/LyfeOS Notes/Study/Words from subtitles.md")
}

/// Adds the card at the end of the note; what is there is never rewritten.
/// `false` if the note already has it.
pub fn save(note: &Path, card: &str) -> Result<bool> {
    let old = match std::fs::metadata(note) {
        Ok(metadata) if metadata.len() > MAX_NOTE_BYTES => {
            return Err(MediaError::new(format!(
                "{} is full; move its cards to another note",
                note.display()
            )));
        }
        Ok(_) => std::fs::read(note)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error.into()),
    };
    if String::from_utf8_lossy(&old)
        .lines()
        .any(|line| line == card)
    {
        return Ok(false);
    }
    let start = match old.last() {
        None => "#flashcards\n\n",
        Some(b'\n') => "",
        Some(_) => "\n",
    };
    if let Some(folder) = note.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(note)?;
    file.write_all(format!("{start}{card}\n").as_bytes())?;
    file.sync_all()?;
    Ok(true)
}
