//! Tiny local usage history used to boost frequently/recently opened items.
//!
//! Deliberately not an index: it stores at most [`MAX_ENTRIES`] small records as
//! escaped tab-separated lines, saved atomically. Corrupt lines are ignored, so
//! a partial write can never break startup.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::{Action, SearchItem, Source};

pub const MAX_ENTRIES: usize = 128;
pub const MAX_QUERIES: usize = 32;
const FORMAT: &str = "v1";
const QUERY_FORMAT: &str = "q1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub source: Source,
    pub action: Action,
    pub count: u32,
    pub last_used: u64,
}

/// A remembered search query. Queries are stored separately from launched
/// items and are capped much lower: a handful of recent searches is useful,
/// a long list is clutter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryEntry {
    pub text: String,
    pub count: u32,
    pub last_used: u64,
}

#[derive(Debug, Default)]
pub struct History {
    path: Option<PathBuf>,
    entries: BTreeMap<String, HistoryEntry>,
    queries: BTreeMap<String, QueryEntry>,
    dirty: bool,
}

impl History {
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut history = Self {
            path,
            entries: BTreeMap::new(),
            queries: BTreeMap::new(),
            dirty: false,
        };
        if let Some(path) = history.path.clone() {
            if let Ok(text) = fs::read_to_string(&path) {
                history.parse(&text);
            }
        }
        history
    }

    /// In-memory history for tests or callers that do not want persistence.
    pub fn in_memory() -> Self {
        Self::default()
    }

    fn parse(&mut self, text: &str) {
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(entry) = parse_line(line) {
                self.entries.insert(entry.id.clone(), entry);
            } else if let Some(query) = parse_query_line(line) {
                self.queries.insert(query.text.clone(), query);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn query_len(&self) -> usize {
        self.queries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Remember a committed search query (2..=200 chars), capped separately
    /// from launched items.
    pub fn record_query(&mut self, text: &str) {
        let text = text.trim();
        if text.chars().count() < 2 {
            return;
        }
        let text: String = text.chars().take(200).collect();
        let now = unix_now();
        let entry = self.queries.entry(text.clone()).or_insert_with(|| QueryEntry {
            text,
            count: 0,
            last_used: now,
        });
        entry.count = entry.count.saturating_add(1);
        entry.last_used = now;
        self.evict_queries();
        self.dirty = true;
    }

    fn evict_queries(&mut self) {
        while self.queries.len() > MAX_QUERIES {
            let victim = self
                .queries
                .values()
                .min_by_key(|e| (e.last_used, e.count, e.text.clone()))
                .map(|e| e.text.clone());
            match victim {
                Some(text) => {
                    self.queries.remove(&text);
                }
                None => break,
            }
        }
    }

    /// Recent searches as ready-to-display items (newest first).
    pub fn recent_queries(&self, limit: usize) -> Vec<SearchItem> {
        let mut queries: Vec<&QueryEntry> = self.queries.values().collect();
        queries.sort_by(|a, b| {
            b.last_used
                .cmp(&a.last_used)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| a.text.cmp(&b.text))
        });
        queries
            .into_iter()
            .take(limit)
            .map(|query| {
                SearchItem::new(
                    format!("search:{}", query.text.to_ascii_lowercase()),
                    query.text.clone(),
                    "Recent search",
                    Source::Search,
                    Action::SetQuery(query.text.clone()),
                )
                .with_keywords(vec!["recent".into(), "search".into()])
            })
            .collect()
    }

    pub fn record(&mut self, item: &SearchItem) {
        let now = unix_now();
        let entry = self
            .entries
            .entry(item.id.clone())
            .or_insert_with(|| HistoryEntry {
                id: item.id.clone(),
                title: item.title.clone(),
                subtitle: item.subtitle.clone(),
                source: item.source,
                action: item.action.clone(),
                count: 0,
                last_used: now,
            });
        entry.count = entry.count.saturating_add(1);
        entry.last_used = now;
        entry.title = item.title.clone();
        entry.subtitle = item.subtitle.clone();
        entry.action = item.action.clone();
        self.evict();
        self.dirty = true;
    }

    fn evict(&mut self) {
        while self.entries.len() > MAX_ENTRIES {
            let victim = self
                .entries
                .values()
                .min_by_key(|e| (e.last_used, e.count, e.id.clone()))
                .map(|e| e.id.clone());
            match victim {
                Some(id) => {
                    self.entries.remove(&id);
                }
                None => break,
            }
        }
    }

    /// Ranking boost for an item id. Bounded so history can never drown out
    /// a much better textual match.
    pub fn boost(&self, id: &str) -> i64 {
        let Some(entry) = self.entries.get(id) else {
            return 0;
        };
        let frequency = entry.count.min(10) as i64 * 20;
        let age = unix_now().saturating_sub(entry.last_used);
        let recency = match age {
            0..=3_600 => 120,
            3_601..=86_400 => 80,
            86_401..=604_800 => 40,
            604_801..=2_592_000 => 10,
            _ => 0,
        };
        frequency + recency
    }

    /// Most recent entries, newest first.
    pub fn recent(&self, limit: usize) -> Vec<SearchItem> {
        let mut entries: Vec<&HistoryEntry> = self.entries.values().collect();
        entries.sort_by(|a, b| {
            b.last_used
                .cmp(&a.last_used)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| a.id.cmp(&b.id))
        });
        entries
            .into_iter()
            .take(limit)
            .map(|e| {
                SearchItem::new(
                    e.id.clone(),
                    e.title.clone(),
                    e.subtitle.clone(),
                    e.source,
                    e.action.clone(),
                )
            })
            .collect()
    }

    pub fn entry(&self, id: &str) -> Option<&HistoryEntry> {
        self.entries.get(id)
    }

    /// Persist if anything changed. Failures are reported, never fatal.
    pub fn save(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if !self.dirty {
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut body = String::with_capacity(256 + self.entries.len() * 80);
        for entry in self.entries.values() {
            body.push_str(&format_line(entry));
            body.push('\n');
        }
        for query in self.queries.values() {
            body.push_str(&format_query_line(query));
            body.push('\n');
        }
        let tmp = path.with_extension("tmp");
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(body.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(&tmp, path)?;
        self.dirty = false;
        Ok(())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.queries.clear();
        self.dirty = true;
    }
}

fn format_query_line(q: &QueryEntry) -> String {
    [
        QUERY_FORMAT.to_string(),
        q.count.to_string(),
        q.last_used.to_string(),
        escape(&q.text),
    ]
    .join("\t")
}

fn parse_query_line(line: &str) -> Option<QueryEntry> {
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() != 4 || fields[0] != QUERY_FORMAT {
        return None;
    }
    Some(QueryEntry {
        count: fields[1].parse().ok()?,
        last_used: fields[2].parse().ok()?,
        text: unescape(fields[3]),
    })
}

fn format_line(e: &HistoryEntry) -> String {
    let (kind, target) = match &e.action {
        Action::OpenPath(path) => ("path", path.display().to_string()),
        Action::OpenUri(uri) => ("uri", uri.clone()),
        Action::SetQuery(query) => ("query", query.clone()),
    };
    [
        FORMAT.to_string(),
        e.count.to_string(),
        e.last_used.to_string(),
        source_code(e.source).to_string(),
        escape(&e.id),
        escape(&e.title),
        escape(&e.subtitle),
        kind.to_string(),
        escape(&target),
    ]
    .join("\t")
}

fn parse_line(line: &str) -> Option<HistoryEntry> {
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() != 9 || fields[0] != FORMAT {
        return None;
    }
    let count: u32 = fields[1].parse().ok()?;
    let last_used: u64 = fields[2].parse().ok()?;
    let source = match fields[3] {
        "app" => Source::App,
        "set" => Source::Setting,
        "file" => Source::File,
        "dir" => Source::Folder,
        "go" => Source::Search,
        _ => return None,
    };
    let action = match fields[7] {
        "path" => Action::OpenPath(PathBuf::from(unescape(fields[8]))),
        "uri" => Action::OpenUri(unescape(fields[8])),
        "query" => Action::SetQuery(unescape(fields[8])),
        _ => return None,
    };
    Some(HistoryEntry {
        id: unescape(fields[4]),
        title: unescape(fields[5]),
        subtitle: unescape(fields[6]),
        source,
        action,
        count,
        last_used,
    })
}

fn source_code(source: Source) -> &'static str {
    match source {
        Source::App => "app",
        Source::Setting => "set",
        Source::File => "file",
        Source::Folder => "dir",
        Source::Search => "go",
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, title: &str) -> SearchItem {
        SearchItem::new(
            id,
            title,
            "subtitle",
            Source::App,
            Action::OpenPath(PathBuf::from(r"C:\Program Files\Test\app.lnk")),
        )
    }

    #[test]
    fn record_increments_and_boosts() {
        let mut h = History::in_memory();
        assert_eq!(h.boost("app:test"), 0);
        h.record(&item("app:test", "Test"));
        let once = h.boost("app:test");
        h.record(&item("app:test", "Test"));
        let twice = h.boost("app:test");
        assert!(twice >= once);
        assert!(once > 0);
    }

    #[test]
    fn recent_is_newest_first() {
        let mut h = History::in_memory();
        h.record(&item("a", "A"));
        h.record(&item("b", "B"));
        // Force distinct timestamps without sleeping.
        h.entries.get_mut("a").unwrap().last_used = 1;
        h.entries.get_mut("b").unwrap().last_used = 2;
        let recent = h.recent(2);
        assert_eq!(recent[0].title, "B");
        assert_eq!(recent[1].title, "A");
    }

    #[test]
    fn round_trips_through_disk_with_escaping() {
        let dir = std::env::temp_dir().join(format!("lyfe-search-history-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("history.txt");
        let weird = SearchItem::new(
            "file:c:\\odd\tname",
            "Weird\tTitle\\Here",
            "line\nbreak",
            Source::File,
            Action::OpenPath(PathBuf::from("C:\\odd\tname\\file.txt")),
        );
        {
            let mut h = History::load(Some(path.clone()));
            h.record(&weird);
            h.record(&item("app:test", "Test"));
            h.save().unwrap();
        }
        let h = History::load(Some(path));
        assert_eq!(h.len(), 2);
        let entry = h.entry("file:c:\\odd\tname").unwrap();
        assert_eq!(entry.title, "Weird\tTitle\\Here");
        assert_eq!(entry.subtitle, "line\nbreak");
        assert_eq!(
            entry.action,
            Action::OpenPath(PathBuf::from("C:\\odd\tname\\file.txt"))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_lines_are_skipped() {
        let dir = std::env::temp_dir().join(format!("lyfe-search-corrupt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.txt");
        fs::write(
            &path,
            "garbage\nv1\t1\t2\tapp\ta\tA\ts\tpath\tC:\\a\nextra\tfields\nv1\tx\t2\tapp\n",
        )
        .unwrap();
        let h = History::load(Some(path));
        assert_eq!(h.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn caps_entries() {
        let mut h = History::in_memory();
        for i in 0..(MAX_ENTRIES + 20) {
            h.record(&item(&format!("app:{i}"), "x"));
        }
        assert_eq!(h.len(), MAX_ENTRIES);
    }

    #[test]
    fn queries_are_recorded_capped_and_ordered() {
        let mut h = History::in_memory();
        h.record_query("a"); // too short: ignored
        h.record_query("chrome");
        h.record_query("display");
        h.record_query("chrome");
        assert_eq!(h.query_len(), 2);
        let recent = h.recent_queries(5);
        assert_eq!(recent[0].title, "chrome", "higher count, newest first");
        assert_eq!(recent[0].source, Source::Search);
        assert!(matches!(recent[0].action, Action::SetQuery(_)));
        for i in 0..(MAX_QUERIES + 10) {
            h.record_query(&format!("query {i}"));
        }
        assert_eq!(h.query_len(), MAX_QUERIES);
    }

    #[test]
    fn queries_and_items_round_trip_together() {
        let dir = std::env::temp_dir().join(format!("lyfe-search-qhistory-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("history.txt");
        {
            let mut h = History::load(Some(path.clone()));
            h.record(&item("app:test", "Test"));
            h.record_query("display settings");
            h.save().unwrap();
        }
        let h = History::load(Some(path));
        assert_eq!(h.len(), 1);
        assert_eq!(h.query_len(), 1);
        assert_eq!(h.recent_queries(1)[0].title, "display settings");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_removes_items_and_queries() {
        let mut h = History::in_memory();
        h.record(&item("app:test", "Test"));
        h.record_query("display");
        h.clear();
        assert_eq!(h.len(), 0);
        assert_eq!(h.query_len(), 0);
        assert!(h.recent(5).is_empty());
        assert!(h.recent_queries(5).is_empty());
    }
}
