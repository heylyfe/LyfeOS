//! Sectioned result list: Apps → Settings → Folders → Files, with an optional
//! "Best match" section on top.
//!
//! Pure data, no Win32: the UI maps these rows onto an owner-drawn, variable
//! height listbox. Empty sections are omitted. The best-match hit is never
//! repeated in a lower section. Section order is fixed so keyboard order stays
//! predictable; "adaptive" means Best match appears only when the query and
//! the top hit justify it.

use std::path::PathBuf;

use search_core::model::{Action, SearchHit, Source};
use search_core::query::Query;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    BestMatch,
    Recent,
    Apps,
    Settings,
    Folders,
    Files,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Section::BestMatch => "Best match",
            Section::Recent => "Recent",
            Section::Apps => "Apps",
            Section::Settings => "Settings",
            Section::Folders => "Folders",
            Section::Files => "Files",
        }
    }

    #[allow(dead_code)] // section order is encoded by build(); kept for callers/tests
    pub fn order(self) -> u8 {
        match self {
            Section::BestMatch => 0,
            Section::Recent => 1,
            Section::Apps => 2,
            Section::Settings => 3,
            Section::Folders => 4,
            Section::Files => 5,
        }
    }

    fn for_source(source: Source) -> Section {
        match source {
            Source::Search => Section::Recent,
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

    /// The hit `delta` places from `hit` in display order, clamped to the ends.
    /// Keyboard movement must use this: `hits` is in rank order, which jumps
    /// between sections.
    pub fn step_hit(&self, hit: usize, delta: isize) -> Option<usize> {
        let order: Vec<usize> = (0..self.rows.len())
            .filter_map(|row| self.hit_of_row(row))
            .collect();
        let at = order.iter().position(|index| *index == hit).unwrap_or(0);
        let last = order.len().checked_sub(1)?;
        Some(order[at.saturating_add_signed(delta).min(last)])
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

/// Lowest top row that still fills the view: the furthest the list scrolls.
pub fn max_top(heights: impl DoubleEndedIterator<Item = i32> + ExactSizeIterator, view: i32) -> usize {
    let rows = heights.len();
    let mut used = 0;
    let fit = heights
        .rev()
        .take_while(|height| {
            used += height;
            used <= view
        })
        .count();
    rows.saturating_sub(fit.max(1))
}

/// Top row after a wheel turn (`delta` is 120 per notch, negative scrolls
/// down). `remainder` carries the partial rows of precision touchpads.
pub fn wheel_top(top: usize, delta: i32, lines: usize, max_top: usize, remainder: &mut i32) -> usize {
    *remainder = remainder.saturating_add(delta.saturating_mul(lines as i32));
    let rows = *remainder / 120;
    *remainder %= 120;
    top.saturating_add_signed(-rows as isize).min(max_top)
}

/// Everything-style modifiers that signal an explicit file query.
const FILE_MODIFIERS: [&str; 7] = ["ext:", "file:", "folder:", "size:", "dm:", "date:", "dupe:"];

/// True when a token looks like a file name with an extension: the last dot
/// is followed by 1..=5 ASCII alphanumerics (e.g. `report.pdf`, `.pdf`).
fn looks_like_extension(token: &str) -> bool {
    match token.rfind('.') {
        Some(dot) => {
            let ext = &token[dot + 1..];
            !ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric())
        }
        None => false,
    }
}

/// True when the query explicitly asks for files: a path hint, a token with a
/// path separator, a file-extension token, or an Everything file modifier.
fn is_explicit_file_query(query: &Query) -> bool {
    if query.is_path_hint() {
        return true;
    }
    query.tokens().iter().any(|token| {
        token.contains('\\')
            || token.contains('/')
            || FILE_MODIFIERS.iter().any(|m| token.starts_with(m))
            || looks_like_extension(token)
    })
}

/// Extract the filesystem path from a hit, preferring `item.path` and falling
/// back to an `OpenPath` action.
fn hit_path(hit: &SearchHit) -> Option<PathBuf> {
    if let Some(path) = &hit.item.path {
        return Some(path.clone());
    }
    match &hit.item.action {
        Action::OpenPath(path) => Some(path.clone()),
        Action::OpenUri(_) | Action::SetQuery(_) => None,
    }
}

/// Lowercase and unify path separators to `\` for comparison.
fn normalize_path(path: &str) -> String {
    path.to_lowercase().replace('/', "\\")
}

/// Pull an extension out of the query tokens: `ext:pdf` → `pdf`, `.pdf` → `pdf`.
fn query_extension_token(query: &Query) -> Option<String> {
    for token in query.tokens() {
        if let Some(rest) = token.strip_prefix("ext:") {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Some(rest.to_string());
            }
        }
        if token.starts_with('.') && token.len() > 1 {
            let ext = &token[1..];
            if ext.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Some(ext.to_string());
            }
        }
    }
    None
}

/// True when a file-like hit exactly matches the query by name, stem,
/// extension token, or path prefix. Name/stem matching only applies for
/// explicit file queries so that generic terms like `chrome` do not promote
/// `chrome.log` over the Chrome app.
fn is_exact_file_match(hit: &SearchHit, query: &Query, explicit_file_query: bool) -> bool {
    if !hit.source().is_file_like() {
        return false;
    }
    let path = match hit_path(hit) {
        Some(p) => p,
        None => return false,
    };

    let normalized_query = query.path_candidate().to_lowercase();

    // 1. File name or stem equals the query (explicit file queries only).
    if explicit_file_query {
        if let Some(name) = path.file_name() {
            let name = name.to_string_lossy().to_lowercase();
            if name == normalized_query {
                return true;
            }
        }
        if let Some(stem) = path.file_stem() {
            let stem = stem.to_string_lossy().to_lowercase();
            if !stem.is_empty() && stem == normalized_query {
                return true;
            }
        }
    }

    // 2. Query carries an extension token and the hit's extension matches.
    if let Some(query_ext) = query_extension_token(query) {
        if let Some(hit_ext) = path.extension() {
            if hit_ext.to_string_lossy().to_lowercase() == query_ext {
                return true;
            }
        }
    }

    // 3. Path-like query: hit path equals or starts with the query path.
    if query.is_path_hint() {
        let hit_norm = normalize_path(&path.to_string_lossy());
        let query_norm = normalize_path(&normalized_query);
        if !query_norm.is_empty()
            && (hit_norm == query_norm || hit_norm.starts_with(&query_norm))
        {
            return true;
        }
    }

    false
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
    let limit = limit.max(1);
    let truncated: Vec<SearchHit> = hits.iter().take(limit).cloned().collect();

    let explicit_file_query = is_explicit_file_query(query);

    // Pick the Best match: first exact file match, else (for explicit file
    // queries) the first file-like hit.
    let mut best: Option<usize> = None;
    for (i, hit) in truncated.iter().enumerate() {
        if is_exact_file_match(hit, query, explicit_file_query) {
            best = Some(i);
            break;
        }
    }
    if best.is_none() && explicit_file_query {
        for (i, hit) in truncated.iter().enumerate() {
            if hit.source().is_file_like() {
                best = Some(i);
                break;
            }
        }
    }

    let mut rows = Vec::new();

    if let Some(best_idx) = best {
        rows.push(Row::Header {
            section: Section::BestMatch,
            count: 1,
        });
        rows.push(Row::Hit {
            section: Section::BestMatch,
            index: best_idx,
        });
    }

    // Group the remaining hits by source in fixed section order.
    for section in [
        Section::Recent,
        Section::Apps,
        Section::Settings,
        Section::Folders,
        Section::Files,
    ] {
        let indices: Vec<usize> = truncated
            .iter()
            .enumerate()
            .filter(|(i, hit)| Some(*i) != best && Section::for_source(hit.source()) == section)
            .map(|(i, _)| i)
            .collect();

        if !indices.is_empty() {
            rows.push(Row::Header {
                section,
                count: indices.len(),
            });
            for index in indices {
                rows.push(Row::Hit { section, index });
            }
        }
    }

    GroupedResults {
        hits: truncated,
        rows,
        best,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use search_core::model::SearchItem;

    fn make_hit(title: &str, source: Source, path: &str) -> SearchHit {
        SearchHit {
            item: SearchItem {
                id: format!("test:{}", title),
                title: title.to_string(),
                subtitle: String::new(),
                source,
                action: Action::OpenPath(PathBuf::from(path)),
                path: Some(PathBuf::from(path)),
                keywords: Vec::new(),
            },
            score: 0,
            ranges: Vec::new(),
        }
    }

    fn make_app_hit(title: &str) -> SearchHit {
        SearchHit {
            item: SearchItem {
                id: format!("app:{}", title),
                title: title.to_string(),
                subtitle: String::new(),
                source: Source::App,
                action: Action::OpenPath(PathBuf::from(format!("C:\\Apps\\{}.lnk", title))),
                path: None,
                keywords: Vec::new(),
            },
            score: 0,
            ranges: Vec::new(),
        }
    }

    #[test]
    fn section_order_is_stable() {
        assert!(Section::BestMatch < Section::Apps);
        assert!(Section::Apps < Section::Settings);
        assert!(Section::Settings < Section::Folders);
        assert!(Section::Folders < Section::Files);
        assert_eq!(Section::for_source(Source::Folder), Section::Folders);
        assert_eq!(Section::for_source(Source::File), Section::Files);
    }

    #[test]
    fn exact_pdf_beats_unrelated_app() {
        let query = Query::parse("quarterly.pdf");
        let hits = vec![
            make_app_hit("Chrome"),
            make_hit("quarterly.pdf", Source::File, "C:\\Docs\\quarterly.pdf"),
        ];
        let result = build(&hits, &query, 10);

        assert_eq!(result.best, Some(1));
        assert_eq!(
            result.rows[0],
            Row::Header {
                section: Section::BestMatch,
                count: 1
            }
        );
        assert_eq!(
            result.rows[1],
            Row::Hit {
                section: Section::BestMatch,
                index: 1
            }
        );

        // The best match hit must not reappear in the Files section.
        let file_hit_rows: Vec<usize> = result
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Hit {
                    section: Section::Files,
                    index,
                } => Some(*index),
                _ => None,
            })
            .collect();
        assert!(!file_hit_rows.contains(&1));

        // Apps section is still present with the Chrome hit.
        let sections = result.sections();
        assert!(sections.contains(&(Section::Apps, 1)));
    }

    #[test]
    fn explicit_path_query_matches_file_path() {
        let query = Query::parse("C:\\Users\\me\\Documents");
        let hits = vec![
            make_app_hit("Chrome"),
            make_hit(
                "report.docx",
                Source::File,
                "C:\\Users\\me\\Documents\\report.docx",
            ),
        ];
        let result = build(&hits, &query, 10);

        assert_eq!(result.best, Some(1));
        assert_eq!(
            result.rows[0],
            Row::Header {
                section: Section::BestMatch,
                count: 1
            }
        );
    }

    #[test]
    fn ext_pdf_token_promotes_pdf() {
        let query = Query::parse("report ext:pdf");
        let hits = vec![
            make_app_hit("Chrome"),
            make_hit("notes.txt", Source::File, "C:\\Docs\\notes.txt"),
            make_hit("report.pdf", Source::File, "C:\\Docs\\report.pdf"),
        ];
        let result = build(&hits, &query, 10);

        // The PDF hit (index 2) has the matching extension.
        assert_eq!(result.best, Some(2));
    }

    #[test]
    fn generic_query_has_no_best_match() {
        let query = Query::parse("chrome");
        let hits = vec![
            make_app_hit("Chrome"),
            make_hit("unrelated.txt", Source::File, "C:\\Logs\\unrelated.txt"),
        ];
        let result = build(&hits, &query, 10);

        assert_eq!(result.best, None);
        // First row is the Apps header.
        assert_eq!(
            result.rows[0],
            Row::Header {
                section: Section::Apps,
                count: 1
            }
        );
    }

    #[test]
    fn folders_and_files_grouped_separately() {
        let query = Query::parse("notes");
        let hits = vec![
            make_hit("Documents", Source::Folder, "C:\\Users\\me\\Documents"),
            make_hit("notes.txt", Source::File, "C:\\Users\\me\\Documents\\notes.txt"),
            make_hit("archive.zip", Source::File, "C:\\Users\\me\\Documents\\archive.zip"),
        ];
        let result = build(&hits, &query, 10);

        // "notes" is a generic query: no Best match, sections only.
        assert_eq!(result.best, None);

        let sections = result.sections();
        assert!(sections.contains(&(Section::Folders, 1)));
        assert!(sections.contains(&(Section::Files, 2)));

        // Verify folder hits are under Folders and file hits under Files.
        for row in &result.rows {
            if let Row::Hit { section, index } = row {
                let src = result.hits[*index].source();
                match src {
                    Source::Folder => assert_eq!(*section, Section::Folders),
                    Source::File => assert_eq!(*section, Section::Files),
                    _ => panic!("unexpected source in file/folder test"),
                }
            }
        }
    }

    #[test]
    fn empty_hits_produce_no_rows() {
        let query = Query::parse("anything");
        let result = build(&[], &query, 10);

        assert!(result.rows.is_empty());
        assert!(result.hits.is_empty());
        assert_eq!(result.best, None);
    }

    #[test]
    fn limit_truncates_hits() {
        let query = Query::parse("chrome");
        let hits = vec![
            make_app_hit("Chrome"),
            make_app_hit("Chromium"),
            make_app_hit("Chrome Dev"),
        ];
        let result = build(&hits, &query, 2);

        assert_eq!(result.hits.len(), 2);
        assert_eq!(result.hit_count(), 2);
    }

    #[test]
    fn limit_zero_is_clamped_to_one() {
        let query = Query::parse("chrome");
        let hits = vec![make_app_hit("Chrome"), make_app_hit("Chromium")];
        let result = build(&hits, &query, 0);

        assert_eq!(result.hits.len(), 1);
    }

    #[test]
    fn row_of_hit_hit_of_row_roundtrip() {
        let query = Query::parse("chrome");
        let hits = vec![
            make_app_hit("Chrome"),
            make_hit("chrome.log", Source::File, "C:\\Logs\\chrome.log"),
            make_hit("Chrome", Source::Folder, "C:\\Chrome"),
        ];
        let result = build(&hits, &query, 10);

        // Every hit row roundtrips.
        for (row_idx, row) in result.rows.iter().enumerate() {
            if let Row::Hit { index, .. } = row {
                assert_eq!(result.hit_of_row(row_idx), Some(*index));
                assert_eq!(result.row_of_hit(*index), Some(row_idx));
            } else {
                assert_eq!(result.hit_of_row(row_idx), None);
            }
        }
    }

    #[test]
    fn next_prev_skip_headers() {
        let query = Query::parse("chrome");
        let hits = vec![
            make_app_hit("Chrome"),
            make_app_hit("Chromium"),
            make_hit("chrome.log", Source::File, "C:\\Logs\\chrome.log"),
        ];
        let result = build(&hits, &query, 10);

        // rows: [Header(Apps,2), Hit(0), Hit(1), Header(Files,1), Hit(2)]
        // row:    0               1       2       3                4
        assert_eq!(result.rows.len(), 5);

        // next_hit_row finds the first hit row at or after `from`.
        assert_eq!(result.next_hit_row(0), Some(1)); // header -> first hit
        assert_eq!(result.next_hit_row(1), Some(1)); // hit -> itself
        assert_eq!(result.next_hit_row(2), Some(2)); // hit -> itself
        assert_eq!(result.next_hit_row(3), Some(4)); // header -> next hit
        assert_eq!(result.next_hit_row(4), Some(4)); // hit -> itself
        assert_eq!(result.next_hit_row(5), None);    // past end

        // prev_hit_row finds the first hit row at or before `from`.
        assert_eq!(result.prev_hit_row(4), Some(4)); // hit -> itself
        assert_eq!(result.prev_hit_row(3), Some(2)); // header -> prev hit
        assert_eq!(result.prev_hit_row(2), Some(2)); // hit -> itself
        assert_eq!(result.prev_hit_row(1), Some(1)); // hit -> itself
        assert_eq!(result.prev_hit_row(0), None);    // header, nothing before
    }

    #[test]
    fn no_duplicate_indices_across_rows() {
        let query = Query::parse("quarterly.pdf");
        let hits = vec![
            make_app_hit("Chrome"),
            make_hit("quarterly.pdf", Source::File, "C:\\Docs\\quarterly.pdf"),
            make_hit("quarterly.pdf.bak", Source::File, "C:\\Docs\\quarterly.pdf.bak"),
            make_hit("Documents", Source::Folder, "C:\\Docs"),
        ];
        let result = build(&hits, &query, 10);

        let mut seen = std::collections::HashSet::new();
        for row in &result.rows {
            if let Row::Hit { index, .. } = row {
                assert!(seen.insert(*index), "duplicate hit index {} in rows", index);
            }
        }

        // Every hit index appears at most once.
        assert_eq!(seen.len(), result.rows.iter().filter(|r| matches!(r, Row::Hit { .. })).count());
    }

    #[test]
    fn best_match_excluded_from_later_sections() {
        let query = Query::parse("quarterly.pdf");
        let hits = vec![
            make_hit("quarterly.pdf", Source::File, "C:\\Docs\\quarterly.pdf"),
            make_hit("other.pdf", Source::File, "C:\\Docs\\other.pdf"),
        ];
        let result = build(&hits, &query, 10);

        assert_eq!(result.best, Some(0));

        // Hit 0 appears exactly once (in BestMatch), hit 1 appears once (in Files).
        let hit_occurrences: Vec<usize> = result
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Hit { index, .. } => Some(*index),
                _ => None,
            })
            .collect();
        assert_eq!(hit_occurrences.iter().filter(|&&i| i == 0).count(), 1);
        assert_eq!(hit_occurrences.iter().filter(|&&i| i == 1).count(), 1);
    }

    #[test]
    fn bare_word_does_not_match_file_stem() {
        // A generic bare-word query must not promote a file whose stem
        // happens to equal the query; only explicit file queries do that.
        let query = Query::parse("quarterly");
        let hits = vec![
            make_app_hit("Chrome"),
            make_hit("quarterly.pdf", Source::File, "C:\\Docs\\quarterly.pdf"),
        ];
        let result = build(&hits, &query, 10);

        assert_eq!(result.best, None);
    }

    #[test]
    fn explicit_extension_query_matches_file_name() {
        // "report.pdf" is an explicit file query (extension token); the hit
        // with the same name is an exact match.
        let query = Query::parse("report.pdf");
        let hits = vec![
            make_app_hit("Chrome"),
            make_hit("report.pdf", Source::File, "C:\\Docs\\report.pdf"),
            make_hit("other.pdf", Source::File, "C:\\Docs\\other.pdf"),
        ];
        let result = build(&hits, &query, 10);

        assert_eq!(result.best, Some(1));
    }

    #[test]
    fn explicit_file_query_promotes_first_file_like_when_no_exact() {
        // "ext:pdf" is an explicit file query but no hit has a .pdf extension.
        let query = Query::parse("ext:pdf");
        let hits = vec![
            make_app_hit("Chrome"),
            make_hit("notes.txt", Source::File, "C:\\Docs\\notes.txt"),
        ];
        let result = build(&hits, &query, 10);

        // No exact match, but explicit file query → first file-like hit wins.
        assert_eq!(result.best, Some(1));
    }

    #[test]
    fn search_items_group_under_recent_first() {
        let mut recent = make_hit("display settings", Source::Search, "");
        recent.item.action = Action::SetQuery("display settings".into());
        recent.item.path = None;
        let hits = vec![recent, make_app_hit("Display")];
        let grouped = build(&hits, &Query::parse(""), 10);

        assert_eq!(
            grouped.rows[0],
            Row::Header {
                section: Section::Recent,
                count: 1
            }
        );
        assert_eq!(
            grouped.rows[1],
            Row::Hit {
                section: Section::Recent,
                index: 0
            }
        );
        assert_eq!(
            grouped.rows[2],
            Row::Header {
                section: Section::Apps,
                count: 1
            }
        );
    }

    /// Apps outrank and underrank the files, so rank order (0..5) differs from
    /// display order (Apps 0, 2, 4 then Files 1, 3).
    fn mixed() -> GroupedResults {
        let hits = vec![
            make_app_hit("a0"),
            make_hit("f1", Source::File, "C:\\x\\f1"),
            make_app_hit("a2"),
            make_hit("f3", Source::File, "C:\\x\\f3"),
            make_app_hit("a4"),
        ];
        build(&hits, &Query::parse("zzz"), 10)
    }

    #[test]
    fn step_follows_display_order_across_sections() {
        let grouped = mixed();
        let mut hit = 0;
        let mut seen = vec![hit];
        for _ in 0..6 {
            hit = grouped.step_hit(hit, 1).unwrap();
            seen.push(hit);
        }
        assert_eq!(seen, [0, 2, 4, 1, 3, 3, 3]);
        assert_eq!(grouped.step_hit(1, -1), Some(4));
    }

    #[test]
    fn step_pages_and_clamps_home_end() {
        let grouped = mixed();
        assert_eq!(grouped.step_hit(0, 3), Some(1));
        assert_eq!(grouped.step_hit(3, -3), Some(2));
        assert_eq!(grouped.step_hit(2, isize::MAX), Some(3));
        assert_eq!(grouped.step_hit(3, isize::MIN), Some(0));
        assert_eq!(GroupedResults::default().step_hit(0, 1), None);
    }

    #[test]
    fn max_top_counts_the_rows_that_fit_from_the_end() {
        // 24 + 40 + 40 fits in 110; the fourth row from the end does not.
        assert_eq!(max_top([24, 40, 40, 24, 40, 40].into_iter(), 110), 3);
        assert_eq!(max_top([24, 40].into_iter(), 110), 0);
        assert_eq!(max_top([40, 40].into_iter(), 10), 1);
        assert_eq!(max_top(std::iter::empty(), 110), 0);
    }

    #[test]
    fn wheel_scrolls_clamps_and_keeps_partial_notches() {
        let mut rest = 0;
        assert_eq!(wheel_top(0, -120, 3, 10, &mut rest), 3);
        assert_eq!(wheel_top(3, 120, 3, 10, &mut rest), 0);
        assert_eq!(wheel_top(9, -120, 3, 10, &mut rest), 10);
        assert_eq!(wheel_top(0, 120, 3, 10, &mut rest), 0);
        // A touchpad sends small deltas; 3 lines per 120 is one row per 40.
        assert_eq!(wheel_top(5, -30, 3, 10, &mut rest), 5);
        assert_eq!(wheel_top(5, -30, 3, 10, &mut rest), 6);
        assert_eq!(rest, -60);
    }
}
