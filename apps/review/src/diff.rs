//! One file's changes as rows to show.

/// More rows than this are left out.
pub const MOST_ROWS: usize = 20_000;
/// Longer lines, such as in minified files, are cut.
const MOST_CHARS: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The start of a changed part, with the function it is in.
    Part,
    Same,
    Added,
    Removed,
    /// The comment with this place in the list.
    Comment(usize),
    /// Something to know about the file, not a line of it.
    Remark,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    /// Its line number, in the old file for a removed line.
    pub line: u32,
    pub text: String,
}

impl Row {
    pub fn new(kind: Kind, line: u32, text: &str) -> Self {
        let text = shown(text);
        Self { kind, line, text }
    }

    pub fn is_line(&self) -> bool {
        matches!(self.kind, Kind::Same | Kind::Added | Kind::Removed)
    }
}

/// Reads what `git diff` wrote about one file.
pub fn rows(patch: &[u8], cut: bool) -> Vec<Row> {
    let patch = String::from_utf8_lossy(patch);
    let mut rows = Vec::new();
    let (mut old, mut new) = (0, 0);
    // How many lines this part still has. Only this tells a removed line
    // "-- x" from a header.
    let (mut old_left, mut new_left) = (0, 0);
    for line in patch.split('\n') {
        if rows.len() >= MOST_ROWS {
            break;
        }
        if old_left == 0 && new_left == 0 {
            if let Some((places, context)) = part(line) {
                ([old, old_left], [new, new_left]) = places;
                rows.push(Row::new(Kind::Part, new, context));
            } else if line.starts_with("Binary files ") {
                rows.push(Row::new(Kind::Remark, 0, "This is not a text file."));
            }
            continue;
        }
        let (mark, text) = line.split_at(line.len().min(1));
        match mark {
            "+" => {
                rows.push(Row::new(Kind::Added, new, text));
                (new, new_left) = (new + 1, new_left.saturating_sub(1));
            }
            "-" => {
                rows.push(Row::new(Kind::Removed, old, text));
                (old, old_left) = (old + 1, old_left.saturating_sub(1));
            }
            "\\" => {}
            _ => {
                rows.push(Row::new(Kind::Same, new, text));
                (old, old_left) = (old + 1, old_left.saturating_sub(1));
                (new, new_left) = (new + 1, new_left.saturating_sub(1));
            }
        }
    }
    if cut || rows.len() >= MOST_ROWS {
        rows.push(too_long());
    }
    if rows.is_empty() {
        let text = "Nothing in its text changed, only its name or its kind.";
        rows.push(Row::new(Kind::Remark, 0, text));
    }
    rows
}

/// The rows of a file that is all new.
pub fn new_file(content: &[u8], cut: bool) -> Vec<Row> {
    // The same test as Git's: text has no zero byte near its start.
    if content.iter().take(8_000).any(|byte| *byte == 0) {
        return vec![Row::new(Kind::Remark, 0, "This is not a text file.")];
    }
    let text = String::from_utf8_lossy(content);
    let lines = text.lines().take(MOST_ROWS).enumerate();
    let mut rows: Vec<Row> = lines
        .map(|(index, line)| Row::new(Kind::Added, index as u32 + 1, line))
        .collect();
    if cut || rows.len() >= MOST_ROWS {
        rows.push(too_long());
    }
    if rows.is_empty() {
        rows.push(Row::new(Kind::Remark, 0, "This file is empty."));
    }
    rows
}

fn too_long() -> Row {
    let text = "The rest is too long to show here.";
    Row::new(Kind::Remark, 0, text)
}

type Places = ([u32; 2], [u32; 2]);

/// `@@ -1,2 +3,4 @@ context`
fn part(line: &str) -> Option<(Places, &str)> {
    let (places, context) = line.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = places.split_once(" +")?;
    let place = |text: &str| {
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));
        Some([start.parse().ok()?, count.parse().ok()?])
    };
    Some(((place(old)?, place(new)?), context.trim_start()))
}

/// A line as it can be shown: spaces for tabs, and a visible mark for each
/// character that is hidden or turns the text around, so that code can't look
/// like something else.
fn shown(line: &str) -> String {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let mut text = String::with_capacity(line.len());
    let mut column = 0;
    for (index, letter) in line.chars().enumerate() {
        if index == MOST_CHARS {
            text.push('…');
            break;
        }
        match letter {
            '\t' => {
                let spaces = 4 - column % 4;
                text.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            }
            letter if letter.is_control() || is_hidden(letter) => {
                text.push_str(&format!("⟨{:X}⟩", letter as u32));
                column += 4;
            }
            letter => {
                text.push(letter);
                column += 1;
            }
        }
    }
    text
}

fn is_hidden(letter: char) -> bool {
    matches!(letter,
        '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
        | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
        | '\u{e0000}'..='\u{e007f}')
}
