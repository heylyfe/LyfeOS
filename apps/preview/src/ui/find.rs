//! Finding and highlighting text in what is shown.

use eframe::egui::{self, text::ByteIndex, text::LayoutJob};
use std::ops::Range;

use super::tokens::ThemeColors;

const MAX_MATCHES: usize = 10_000;

/// Where a match is: page, block on that page, bytes in that block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub page: usize,
    pub block: usize,
    pub range: Range<usize>,
}

#[derive(Default)]
pub struct Find {
    pub query: String,
    pub matches: Vec<Match>,
    pub current: usize,
    /// The next frame scrolls to the current match.
    pub scroll: bool,
    /// The next frame puts the caret in the field.
    pub focus: bool,
}

impl Find {
    pub fn field() -> egui::Id {
        egui::Id::new("preview-find")
    }

    /// Searches again and stays near `page`.
    pub fn search<'a>(
        &mut self,
        blocks: impl Iterator<Item = (usize, usize, &'a str)>,
        page: usize,
    ) {
        self.matches.clear();
        for (page, block, text) in blocks {
            let left = MAX_MATCHES - self.matches.len();
            let ranges = find_all(text, &self.query).take(left);
            self.matches
                .extend(ranges.map(|range| Match { page, block, range }));
        }
        let near = self.matches.iter().position(|one| one.page >= page);
        self.current = near.unwrap_or(0);
        self.scroll = true;
    }

    /// Moves on, round the end, and returns the page to show.
    pub fn step(&mut self, back: bool) -> Option<usize> {
        let count = self.matches.len();
        if count == 0 {
            return None;
        }
        self.current = (self.current + if back { count - 1 } else { 1 }) % count;
        self.scroll = true;
        self.page()
    }

    pub fn page(&self) -> Option<usize> {
        self.matches.get(self.current).map(|one| one.page)
    }

    pub fn summary(&self) -> String {
        match self.matches.len() {
            _ if self.query.is_empty() => String::new(),
            0 => "Not found".to_string(),
            MAX_MATCHES => format!("{} of {MAX_MATCHES} or more", self.current + 1),
            count => format!("{} of {count}", self.current + 1),
        }
    }

    /// The text with its matches coloured. Scrolls to the current one if asked.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        job: LayoutJob,
        place: (usize, usize),
        colors: ThemeColors,
    ) {
        self.show_part(ui, job, place, 0, colors);
    }

    /// Where in this block the view still has to scroll to.
    pub fn target(&self, (page, block): (usize, usize)) -> Option<usize> {
        let one = self.matches.get(self.current).filter(|_| self.scroll)?;
        (one.page == page && one.block == block).then_some(one.range.start)
    }

    /// Shows a piece of a block's text that starts at byte `offset`.
    pub fn show_part(
        &mut self,
        ui: &mut egui::Ui,
        job: LayoutJob,
        place: (usize, usize),
        offset: usize,
        colors: ThemeColors,
    ) {
        let (job, current) = self.mark(job, place, offset, colors);
        let galley = ui.painter().layout_job(job);
        let cursor = current.filter(|_| self.scroll).map(|start| {
            let character = galley.text()[..start].chars().count();
            galley.pos_from_cursor(egui::text::CCursor::new(character))
        });
        let shown = ui.add(egui::Label::new(galley).selectable(true));
        if let Some(cursor) = cursor {
            self.scroll = false;
            let target = cursor.translate(shown.rect.min.to_vec2());
            ui.scroll_to_rect(target, Some(egui::Align::Center));
        }
    }

    /// Also says at which byte the current match starts, if it is in here.
    fn mark(
        &self,
        mut job: LayoutJob,
        (page, block): (usize, usize),
        offset: usize,
        colors: ThemeColors,
    ) -> (LayoutJob, Option<usize>) {
        let mut current = None;
        let mut matches = self
            .matches
            .iter()
            .enumerate()
            .filter(|(_, one)| one.page == page && one.block == block && one.range.start >= offset)
            .map(|(index, one)| (index, one.range.start - offset..one.range.end - offset))
            .peekable();
        for section in std::mem::take(&mut job.sections) {
            let (mut at, end) = (section.byte_range.start.0, section.byte_range.end.0);
            while at < end {
                while matches.next_if(|(_, one)| one.end <= at).is_some() {}
                let mut part = section.clone();
                let mut until = end;
                if let Some((index, one)) = matches.peek() {
                    if one.start > at {
                        until = end.min(one.start);
                    } else {
                        until = end.min(one.end);
                        (part.format.background, part.format.color) = if *index == self.current {
                            current = Some(one.start);
                            (colors.accent, colors.accent_text)
                        } else {
                            (colors.border, colors.text)
                        };
                    }
                }
                part.byte_range = ByteIndex(at)..ByteIndex(until);
                job.sections.push(part);
                at = until;
            }
        }
        (job, current)
    }
}

/// Every place `needle` is in `text`, ignoring case, not overlapping.
fn find_all<'a>(text: &'a str, needle: &str) -> impl Iterator<Item = Range<usize>> + 'a {
    let needle: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    let mut after = 0;
    text.char_indices().filter_map(move |(start, _)| {
        if start < after {
            return None;
        }
        after = start + match_length(&text[start..], &needle)?;
        Some(start..after)
    })
}

/// How many bytes at the start of `text` match the lowercase `needle`.
fn match_length(text: &str, needle: &[char]) -> Option<usize> {
    let mut needle = needle.iter();
    for (index, character) in text.char_indices() {
        if !character
            .to_lowercase()
            .all(|one| needle.next() == Some(&one))
        {
            return None;
        }
        if needle.len() == 0 {
            return Some(index + character.len_utf8());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_ignore_case_and_never_split_a_character() {
        let found = |text, needle| find_all(text, needle).collect::<Vec<_>>();
        assert_eq!(found("Été, été", "ÉTÉ"), [0..5, 7..12]);
        assert_eq!(found("aaaa", "aa"), [0..2, 2..4]);
        // One capital letter that becomes two characters in lowercase.
        assert_eq!(found("xİy", "i\u{307}y"), vec![1..4]);
        assert!(found("abc", "").is_empty());
        assert!(found("ab", "abc").is_empty());
    }

    #[test]
    fn stepping_goes_round_and_across_pages() {
        let mut find = Find {
            query: "a".to_string(),
            ..Default::default()
        };
        find.search([(0, 0, "a b a"), (2, 1, "A")].into_iter(), 1);
        assert_eq!((find.page(), find.summary().as_str()), (Some(2), "3 of 3"));
        assert_eq!(find.step(false), Some(0));
        assert_eq!(find.step(true), Some(2));
        find.query = "z".to_string();
        find.search([(0, 0, "a")].into_iter(), 0);
        assert_eq!(
            (find.step(false), find.summary().as_str()),
            (None, "Not found")
        );
    }
}
