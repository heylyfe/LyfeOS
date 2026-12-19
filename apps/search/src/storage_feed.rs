//! Read-only consumer for the Explorer storage snapshot feed.
//!
//! The Explorer app (apps/storage, branch `feature/explorer-p0p1`) owns the
//! authoritative snapshot cache (LFSNAP01 v3, CRC-checked, internal). Search consumes
//! the exported text feed without linking the storage crate. Search never
//! builds or persists an index of its own: it streams the feed per query.
//!
//! Feed format (UTF-8 text, first line mandatory):
//! ```text
//! LYFE-STORAGE-FEED 1
//! generation 1766161234            # optional unix seconds; else file mtime
//! root C:\Users\me                 # optional, informational
//! entry f\t1234\t1766160000\tC:\Users\me\Documents\report.pdf
//! entry d\t0\t1766160000\tC:\Users\me\Documents
//! ```
//!
//! See `STORAGE_ADAPTER.md` for the full contract and versioning policy.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::cancel::CancelToken;
use crate::matcher::Matcher;
use crate::model::{format_size, Action, SearchHit, SearchItem, Source};
use crate::query::Query;

/// Current feed format version. Breaking changes bump this number;
/// consumers reject any version they do not recognize.
pub const FEED_VERSION: u32 = 1;

/// Maximum bytes per line (content, excluding line terminator).
/// Longer lines are skipped and counted in `skipped`.
const MAX_LINE_BYTES: usize = 64 * 1024;

fn check(cancel: &CancelToken) -> Result<(), StorageFeedError> {
    cancel.check().map_err(|_| StorageFeedError::Cancelled)
}

// Keep at most the payload and a possible CR. Drain excess in buffer-sized
// chunks without allocating for it. None means EOF, Some(false) means oversized.
fn next_line(
    reader: &mut impl BufRead,
    line: &mut Vec<u8>,
    cancel: &CancelToken,
) -> Result<Option<bool>, StorageFeedError> {
    line.clear();
    let mut overflow = false;
    loop {
        check(cancel)?;
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            if line.is_empty() && !overflow {
                return Ok(None);
            }
            break;
        }
        let end = buf.iter().position(|&b| b == b'\n');
        let n = end.unwrap_or(buf.len());
        if line.len() + n > MAX_LINE_BYTES + 1 {
            overflow = true;
        }
        if !overflow {
            line.extend_from_slice(&buf[..n]);
        }
        reader.consume(n + usize::from(end.is_some()));
        if end.is_some() {
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            break;
        }
    }
    check(cancel)?;
    Ok(Some(!overflow && line.len() <= MAX_LINE_BYTES))
}

fn text(bytes: &[u8]) -> Result<&str, StorageFeedError> {
    std::str::from_utf8(bytes).map_err(|_| StorageFeedError::Malformed("invalid UTF-8".into()))
}

#[derive(Debug)]
pub enum StorageFeedError {
    Io(std::io::Error),
    UnsupportedVersion(u32),
    Malformed(String),
    Stale { age_secs: u64 },
    Cancelled,
}

impl std::fmt::Display for StorageFeedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StorageFeedError::Io(e) => write!(f, "storage feed I/O error: {e}"),
            StorageFeedError::UnsupportedVersion(v) => {
                write!(
                    f,
                    "unsupported storage feed version {v} (expected {FEED_VERSION})"
                )
            }
            StorageFeedError::Malformed(msg) => write!(f, "malformed storage feed: {msg}"),
            StorageFeedError::Stale { age_secs } => {
                write!(f, "storage feed is stale (age {age_secs}s)")
            }
            StorageFeedError::Cancelled => f.write_str("storage feed search cancelled"),
        }
    }
}

impl std::error::Error for StorageFeedError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StorageFeedError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for StorageFeedError {
    fn from(e: std::io::Error) -> Self {
        StorageFeedError::Io(e)
    }
}

/// A validated storage feed. Cheap to open: only the header and metadata
/// lines are read, never the full entry list.
#[derive(Debug)]
pub struct StorageFeed {
    path: PathBuf,
    file: std::sync::Mutex<File>,
    version: u32,
    generation: Option<u64>,
    #[allow(dead_code)]
    modified: u64,
}

impl StorageFeed {
    /// Validate header/version and staleness. Cheap: reads only metadata lines.
    pub fn open(path: &Path, max_age: Option<Duration>) -> Result<StorageFeed, StorageFeedError> {
        Self::open_cancellable(path, max_age, &CancelToken::never())
    }

    pub fn open_cancellable(
        path: &Path,
        max_age: Option<Duration>,
        cancel: &CancelToken,
    ) -> Result<StorageFeed, StorageFeedError> {
        check(cancel)?;
        // Allow atomic replacement, deny in-place changes.
        let file = File::options().read(true).share_mode(1 | 4).open(path)?;
        let metadata = file.metadata()?;
        if metadata.is_dir() {
            return Err(StorageFeedError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{} is a directory, not a feed file", path.display()),
            )));
        }
        let modified = metadata
            .modified()?
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut reader = BufReader::new(file);
        let mut bytes = Vec::new();
        if next_line(&mut reader, &mut bytes, cancel)? != Some(true) {
            return Err(StorageFeedError::Malformed(
                "missing or oversized header".into(),
            ));
        }
        let header = text(&bytes)?;
        let mut parts = header.split_whitespace();
        let magic = parts.next().unwrap_or("");
        let version_str = parts.next().unwrap_or("");
        if magic != "LYFE-STORAGE-FEED" || version_str.is_empty() || parts.next().is_some() {
            return Err(StorageFeedError::Malformed(format!(
                "bad header line: {header:?}"
            )));
        }
        let version: u32 = version_str.parse().map_err(|_| {
            StorageFeedError::Malformed(format!("invalid version: {version_str:?}"))
        })?;
        if version != FEED_VERSION {
            return Err(StorageFeedError::UnsupportedVersion(version));
        }

        // Scan metadata lines (generation, root, comments) until the first
        // entry or EOF. Unknown lines are skipped per the format spec.
        let mut generation: Option<u64> = None;
        loop {
            match next_line(&mut reader, &mut bytes, cancel)? {
                None => break,
                Some(false) => continue,
                Some(true) => {}
            }
            let line = text(&bytes)?;
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("generation ") {
                if generation.is_some() {
                    return Err(StorageFeedError::Malformed("duplicate generation".into()));
                }
                generation = Some(
                    rest.trim()
                        .parse()
                        .map_err(|_| StorageFeedError::Malformed("invalid generation".into()))?,
                );
                continue;
            }
            if line.starts_with("root ") {
                continue;
            }
            if line.starts_with("entry\t") || line.starts_with("entry ") {
                break;
            }
            // Unknown metadata line: skip.
        }

        // Staleness: age = now - generation (or file mtime when absent).
        let reference = generation.unwrap_or(modified);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if modified > now {
            return Err(StorageFeedError::Malformed("future file timestamp".into()));
        }
        let age_secs = now
            .checked_sub(reference)
            .ok_or_else(|| StorageFeedError::Malformed("future timestamp".into()))?;
        if let Some(max_age) = max_age {
            if age_secs > max_age.as_secs() {
                return Err(StorageFeedError::Stale { age_secs });
            }
        }

        check(cancel)?;
        Ok(StorageFeed {
            file: std::sync::Mutex::new(reader.into_inner()),
            path: path.to_path_buf(),
            version,
            generation,
            modified,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn generation(&self) -> Option<u64> {
        self.generation
    }

    /// Stream the snapshot, match, rank and cap. Cancellable.
    pub fn search(
        &self,
        query: &Query,
        limit: usize,
        cancel: &CancelToken,
    ) -> Result<StorageSearch, StorageFeedError> {
        if cancel.is_cancelled() {
            return Err(StorageFeedError::Cancelled);
        }
        let tokens = query.local_tokens();
        if tokens.is_empty() {
            return Ok(StorageSearch::default());
        }
        let matcher = Matcher::new(&tokens);
        let query_raw = query.raw();
        let limit = limit.max(1);

        let mut file = self
            .file
            .lock()
            .map_err(|_| std::io::Error::other("feed lock poisoned"))?;
        file.rewind()?;
        let mut reader = BufReader::new(&*file);
        let mut result = StorageSearch::default();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut seen: HashSet<String> = HashSet::new();
        let mut line = Vec::new();
        while let Some(valid) = next_line(&mut reader, &mut line, cancel)? {
            if !valid {
                result.skipped += 1;
                continue;
            }
            let content = text(&line)?;
            if content.is_empty() || content.starts_with('#') {
                continue;
            }
            // Skip header and metadata lines.
            if content.starts_with("LYFE-STORAGE-FEED")
                || content.starts_with("generation ")
                || content.starts_with("root ")
            {
                continue;
            }
            let rest = if let Some(r) = content.strip_prefix("entry\t") {
                r
            } else if let Some(r) = content.strip_prefix("entry ") {
                r
            } else if content == "entry" {
                result.skipped += 1;
                continue;
            } else {
                continue; // unknown line, not an entry
            };

            // Entry fields: kind \t size \t mtime \t path (path may contain spaces).
            let mut fields = rest.splitn(4, '\t');
            let kind = fields.next().unwrap_or("");
            let size_str = fields.next().unwrap_or("");
            let mtime_str = fields.next().unwrap_or("");
            let path_str = match fields.next() {
                Some(p) if !p.is_empty() && !p.chars().any(char::is_control) => p,
                _ => {
                    result.skipped += 1;
                    continue;
                }
            };

            let is_dir = match kind {
                "f" => false,
                "d" => true,
                _ => {
                    result.skipped += 1;
                    continue;
                }
            };
            let size: u64 = match size_str.parse() {
                Ok(v) => v,
                Err(_) => {
                    result.skipped += 1;
                    continue;
                }
            };
            if !matches!(mtime_str.parse::<u64>(), Ok(timestamp) if timestamp <= now) {
                result.skipped += 1;
                continue;
            }

            let path = PathBuf::from(path_str);
            if !path.is_absolute() || path.file_name().is_none() {
                result.skipped += 1;
                continue;
            }
            result.scanned += 1;
            let name = match path.file_name() {
                Some(n) => n.to_string_lossy().to_string(),
                None => {
                    result.skipped += 1;
                    continue;
                }
            };
            if name.is_empty() {
                result.skipped += 1;
                continue;
            }
            let parent = path
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            // Dedupe by lowercased path.
            let lower_path = path_str.to_lowercase();
            if seen.contains(&lower_path) {
                continue;
            }

            let matched = match matcher.score(&name, Some(&parent)) {
                Some(m) => m,
                None => continue,
            };

            let boost = crate::rank::exact_match_boost(&path, &name, query_raw);
            let penalty = crate::rank::path_penalty(&path);
            let score = matched.score.saturating_add(boost).saturating_sub(penalty);

            seen.insert(lower_path.clone());

            let subtitle = if is_dir {
                format!("Folder · {parent}")
            } else {
                format!("{} · {parent}", format_size(size))
            };
            let source = if is_dir { Source::Folder } else { Source::File };

            result.hits.push(SearchHit {
                score,
                ranges: matched.ranges,
                item: SearchItem::new(
                    format!("file:{lower_path}"),
                    name,
                    subtitle,
                    source,
                    Action::OpenPath(path.clone()),
                )
                .with_path(Some(path)),
            });
        }

        result.hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.item.title.cmp(&b.item.title))
        });
        result.hits.truncate(limit);
        check(cancel)?;
        Ok(result)
    }
}

#[derive(Debug, Default)]
pub struct StorageSearch {
    pub hits: Vec<SearchHit>,
    pub scanned: u64,
    pub skipped: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::CancelSource;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "lyfe-storage-feed-test-{}-{}",
            std::process::id(),
            id
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_feed(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        let mut f = File::create(&path).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        path
    }

    fn now_unix() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    #[test]
    fn replacement_does_not_switch_validated_handle() {
        let dir = temp_dir();
        let path = write_feed(
            &dir,
            "original",
            "LYFE-STORAGE-FEED 1\nentry f\t1\t0\tC:\\report.txt\n",
        );
        let feed = StorageFeed::open(&path, None).unwrap();
        let next = write_feed(&dir, "next", "LYFE-STORAGE-FEED 99\n");
        std::fs::rename(next, &path).unwrap();
        assert!(matches!(
            StorageFeed::open(&path, None),
            Err(StorageFeedError::UnsupportedVersion(99))
        ));
        assert_eq!(
            feed.search(&Query::parse("report"), 1, &CancelToken::never())
                .unwrap()
                .hits
                .len(),
            1
        );
        drop(feed);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bounded_lines_and_control_paths() {
        let dir = temp_dir();
        let exact = "#".repeat(MAX_LINE_BYTES);
        let path = write_feed(&dir, "feed", &format!("LYFE-STORAGE-FEED 1\n{exact}\r\n{exact}x\nentry f\t1\t0\tC:\\bad\tname\nentry f\t1\t0\tC:\\report.txt\n"));
        let result = StorageFeed::open(&path, None)
            .unwrap()
            .search(&Query::parse("report"), 1, &CancelToken::never())
            .unwrap();
        assert_eq!((result.skipped, result.scanned), (2, 1));
        let file = File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() + Duration::from_secs(3600))
            .unwrap();
        drop(file);
        assert!(StorageFeed::open(&path, None).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cancellation_inside_an_oversized_line() {
        use std::io::Read;
        let source = CancelSource::new();
        let token = source.token();
        struct Stream(CancelSource, usize);
        impl Read for Stream {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                self.1 += 1;
                if self.1 == 20 {
                    self.0.cancel();
                }
                assert!(self.1 <= 21);
                out.fill(b'x');
                Ok(out.len())
            }
        }
        let mut reader = BufReader::with_capacity(8192, Stream(source, 0));
        let mut bytes = Vec::new();
        assert!(matches!(
            next_line(&mut reader, &mut bytes, &token),
            Err(StorageFeedError::Cancelled)
        ));
        assert!(bytes.len() <= MAX_LINE_BYTES + 1);
    }

    #[test]
    fn valid_feed_returns_matches_with_paths() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\ngeneration {now}\nentry f\t1234\t{now}\tC:\\Users\\me\\Documents\\report.pdf\nentry f\t5678\t{now}\tC:\\Users\\me\\Documents\\notes.txt\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        assert_eq!(storage.version(), FEED_VERSION);
        assert!(storage.generation().is_some());
        assert_eq!(storage.path(), feed.as_path());

        let query = Query::parse("report");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.hits[0].item.title, "report.pdf");
        assert_eq!(
            result.hits[0].item.path,
            Some(PathBuf::from(r"C:\Users\me\Documents\report.pdf"))
        );
        assert_eq!(result.hits[0].item.source, Source::File);
        assert_eq!(result.scanned, 2);
        assert_eq!(result.skipped, 0);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn wrong_version_rejected() {
        let dir = temp_dir();
        let feed = write_feed(&dir, "feed.txt", "LYFE-STORAGE-FEED 99\n");
        let err = StorageFeed::open(&feed, None).unwrap_err();
        assert!(matches!(err, StorageFeedError::UnsupportedVersion(99)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_header_rejected() {
        let dir = temp_dir();
        let feed = write_feed(
            &dir,
            "feed.txt",
            "not-a-feed\nentry f\t1\t0\tC:\\x\\y.txt\n",
        );
        let err = StorageFeed::open(&feed, None).unwrap_err();
        assert!(matches!(err, StorageFeedError::Malformed(_)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn generation_based_stale() {
        let dir = temp_dir();
        let old = now_unix().saturating_sub(10_000);
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!("LYFE-STORAGE-FEED 1\ngeneration {old}\n"),
        );
        let err = StorageFeed::open(&feed, Some(Duration::from_secs(60))).unwrap_err();
        match err {
            StorageFeedError::Stale { age_secs } => assert!(age_secs >= 10_000),
            other => panic!("expected Stale, got {other:?}"),
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn stale_check_passes_when_fresh() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!("LYFE-STORAGE-FEED 1\ngeneration {now}\n"),
        );
        let storage = StorageFeed::open(&feed, Some(Duration::from_secs(3600)));
        assert!(storage.is_ok());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn malformed_entries_skipped_and_counted() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\ngeneration {now}\n\
                 entry f\t1234\t{now}\tC:\\Users\\me\\good.txt\n\
                 entry x\t1234\t{now}\tC:\\Users\\me\\badkind.txt\n\
                 entry f\tnotanumber\t{now}\tC:\\Users\\me\\badsize.txt\n\
                 entry f\t1234\t{now}\n\
                 entry f\t1234\t{now}\t\n\
                 # a comment line\n\
                 unknown metadata line\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("txt");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        // Only the first entry is valid and matches.
        assert_eq!(result.scanned, 1);
        // badkind, badsize, missing path, empty path = 4 skipped.
        // Comment and unknown metadata lines are skipped but not counted.
        assert_eq!(result.skipped, 4);
        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.hits[0].item.title, "good.txt");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cancellation_returns_cancelled() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!("LYFE-STORAGE-FEED 1\ngeneration {now}\nentry f\t1\t{now}\tC:\\a\\b.txt\n"),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let source = CancelSource::new();
        let token = source.token();
        source.cancel();
        let query = Query::parse("b");
        let err = storage.search(&query, 10, &token).unwrap_err();
        assert!(matches!(err, StorageFeedError::Cancelled));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn limit_caps_results() {
        let dir = temp_dir();
        let now = now_unix();
        let mut content = format!("LYFE-STORAGE-FEED 1\ngeneration {now}\n");
        for i in 0..20 {
            content.push_str(&format!("entry f\t1\t{now}\tC:\\files\\match_{i:02}.txt\n"));
        }
        let feed = write_feed(&dir, "feed.txt", &content);
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("match");
        let result = storage.search(&query, 5, &CancelToken::never()).unwrap();
        assert_eq!(result.hits.len(), 5);
        assert_eq!(result.scanned, 20);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn limit_clamped_to_at_least_one() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\ngeneration {now}\nentry f\t1\t{now}\tC:\\a\\b.txt\nentry f\t1\t{now}\tC:\\a\\c.txt\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("txt");
        let result = storage.search(&query, 0, &CancelToken::never()).unwrap();
        assert_eq!(result.hits.len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exact_filename_boost_ranks_first() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\ngeneration {now}\n\
                 entry f\t1\t{now}\tC:\\Users\\me\\Documents\\report_final_v2.pdf\n\
                 entry f\t1\t{now}\tC:\\Users\\me\\Documents\\report.pdf\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("report.pdf");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        assert_eq!(result.hits.len(), 2);
        // Exact filename match should rank first.
        assert_eq!(result.hits[0].item.title, "report.pdf");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn folder_entries_have_folder_source() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\ngeneration {now}\n\
                 entry d\t0\t{now}\tC:\\Users\\me\\Documents\n\
                 entry f\t100\t{now}\tC:\\Users\\me\\Documents\\file.txt\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("documents");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        let folder_hit = result
            .hits
            .iter()
            .find(|h| h.item.title == "Documents")
            .expect("folder hit must be present");
        assert_eq!(folder_hit.item.source, Source::Folder);
        assert!(folder_hit.item.subtitle.starts_with("Folder · "));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn file_subtitle_contains_size_and_parent() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\ngeneration {now}\nentry f\t2048\t{now}\tC:\\Users\\me\\Documents\\report.pdf\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("report");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        assert_eq!(result.hits.len(), 1);
        let subtitle = &result.hits[0].item.subtitle;
        assert!(subtitle.contains("2.0 KB"), "subtitle: {subtitle}");
        assert!(
            subtitle.contains(r"C:\Users\me\Documents"),
            "subtitle: {subtitle}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn open_on_directory_returns_io_error() {
        let dir = temp_dir();
        let err = StorageFeed::open(&dir, None).unwrap_err();
        assert!(matches!(err, StorageFeedError::Io(_)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn open_on_missing_file_returns_io_error() {
        let dir = temp_dir();
        let missing = dir.join("does-not-exist.txt");
        let err = StorageFeed::open(&missing, None).unwrap_err();
        assert!(matches!(err, StorageFeedError::Io(_)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn crlf_lines_accepted() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\r\ngeneration {now}\r\nentry f\t1234\t{now}\tC:\\Users\\me\\Documents\\report.pdf\r\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("report");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.hits[0].item.title, "report.pdf");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn empty_query_returns_empty() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!("LYFE-STORAGE-FEED 1\ngeneration {now}\nentry f\t1\t{now}\tC:\\a\\b.txt\n"),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        assert!(result.hits.is_empty());
        assert_eq!(result.scanned, 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn duplicate_paths_deduped() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\ngeneration {now}\n\
                 entry f\t1\t{now}\tC:\\Users\\me\\Documents\\Report.pdf\n\
                 entry f\t1\t{now}\tC:\\Users\\me\\Documents\\report.pdf\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("report");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        // Same lowercased path -> deduped to one hit, but both counted as scanned.
        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.scanned, 2);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn no_generation_uses_file_mtime() {
        let dir = temp_dir();
        let feed = write_feed(
            &dir,
            "feed.txt",
            "LYFE-STORAGE-FEED 1\nentry f\t1\t0\tC:\\a\\b.txt\n",
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        assert!(storage.generation().is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn paths_with_spaces_parsed_correctly() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\ngeneration {now}\nentry f\t1234\t{now}\tC:\\Users\\me\\My Documents\\annual report 2024.pdf\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("annual");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.hits[0].item.title, "annual report 2024.pdf");
        assert_eq!(
            result.hits[0].item.path,
            Some(PathBuf::from(
                r"C:\Users\me\My Documents\annual report 2024.pdf"
            ))
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn hit_id_uses_lowercased_path() {
        let dir = temp_dir();
        let now = now_unix();
        let feed = write_feed(
            &dir,
            "feed.txt",
            &format!(
                "LYFE-STORAGE-FEED 1\ngeneration {now}\nentry f\t1\t{now}\tC:\\Users\\Me\\Documents\\Report.PDF\n"
            ),
        );
        let storage = StorageFeed::open(&feed, None).unwrap();
        let query = Query::parse("report");
        let result = storage.search(&query, 10, &CancelToken::never()).unwrap();
        assert_eq!(result.hits.len(), 1);
        assert_eq!(
            result.hits[0].item.id,
            r"file:c:\users\me\documents\report.pdf"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
