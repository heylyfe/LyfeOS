//! Sectioned result list: Apps → Settings → Folders → Files, with an optional
//! "Best match" section on top.
//!
//! Pure data, no Win32: the UI maps these rows onto an owner-drawn, variable
//! height listbox. Empty sections are omitted. The best-match hit is never
//! repeated in a lower section. Section order is fixed so keyboard order stays
//! predictable; "adaptive" means Best match appears only when the query and
//! the top hit justify it.

use search_core::model::{SearchHit, Source};
use search_core::query::Query;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    BestMatch,
    Apps,
    Settings,
    Folders,
    Files,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Section::BestMatch => "Best match",
            Section::Apps => "Apps",
            Section::Settings => "Settings",
            Section::Folders => "Folders",
            Section::Files => "Files",
        }
    }

    pub fn order(self) -> u8 {
        match self {
            Section::BestMatch => 0,
            Section::Apps => 1,
            Section::Settings => 2,
            Section::Folders => 3,
            Section::Files => 4,
        }
    }

    fn for_source(source: Source) -> Section {
        match source {
            Source::App => Section::Apps,
            Source::Setting => Section::Settings,
            Source::Folder => Section::Folders,
            Source::File => Section::Files,
        }
    }
}

/// One listbox row. `Hit.index` points into [`GroupedResults::hits`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Header { section: Section, count: usize },
    Hit { section: Section, index: usize },
}

#[derive(Clone, Debug, Default)]
pub struct GroupedResults {
    /// Deduplicated, ranked hits (same order as the input, truncated).
    pub hits: Vec<SearchHit>,
    /// Headers and hits in display order.
    pub rows: Vec<Row>,
    /// Index into `hits` of the Best match, when one is shown.
    pub best: Option<usize>,
}

impl GroupedResults {
    /// Row index of a hit, if it is displayed.
    pub fn row_of_hit(&self, hit: usize) -> Option<usize> {
        self.rows.iter().position(|row| matches!(row, Row::Hit { index, .. } if *index == hit))
    }

    /// Hit index of a row, if it is a hit row.
    pub fn hit_of_row(&self, row: usize) -> Option<usize> {
        match self.rows.get(row) {
            Some(Row::Hit { index, .. }) => Some(*index),
            _ => None,
        }
    }

    /// Next row at or after `from` that contains a hit.
    pub fn next_hit_row(&self, from: usize) -> Option<usize> {
        (from..self.rows.len()).find(|row| matches!(self.rows[*row], Row::Hit { .. }))
    }

    /// Previous row at or before `from` that contains a hit.
    pub fn prev_hit_row(&self, from: usize) -> Option<usize> {
        (0..=from.min(self.rows.len().saturating_sub(1)))
            .rev()
            .find(|row| matches!(self.rows[*row], Row::Hit { .. }))
    }

    pub fn hit_count(&self) -> usize {
        self.hits.len()
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Non-empty sections in display order with their hit counts.
    pub fn sections(&self) -> Vec<(Section, usize)> {
        self.rows
            .iter()
            .filter_map(|row| match row {
                Row::Header { section, count } => Some((*section, *count)),
                _ => None,
            })
            .collect()
    }
}

/// Build the display model from already deduplicated, ranked hits.
///
/// Best-match rules:
/// - a file-like hit whose name/path/extension exactly matches the query wins
///   the top slot (e.g. `quarterly.pdf` or `ext:pdf` for a specific PDF);
/// - otherwise, for explicit file queries (path hints, file-ish extensions,
///   Everything file modifiers), the best file-like hit is promoted;
/// - otherwise there is no Best match section and Apps → Settings → Folders →
///   Files is used unchanged.
pub fn build(hits: &[SearchHit], query: &Query, limit: usize) -> GroupedResults {
    let _ = (hits, query, limit);
    todo!("Worker B implements the sectioned result model")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_order_is_stable() {
        assert!(Section::BestMatch < Section::Apps);
        assert!(Section::Apps < Section::Settings);
        assert!(Section::Settings < Section::Folders);
        assert!(Section::Folders < Section::Files);
        assert_eq!(Section::for_source(Source::Folder), Section::Folders);
        assert_eq!(Section::for_source(Source::File), Section::Files);
    }
}
