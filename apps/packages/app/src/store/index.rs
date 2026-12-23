//! WinGet's own list of apps: one SQLite file in a zip, which Microsoft writes
//! again whenever an app is added. Only whole tables are read, so this is a
//! small reader and not a database.

use std::collections::HashMap;
use std::io::{Cursor, Read};

pub const ADDRESS: &str = "https://cdn.winget.microsoft.com/cache/source2.msix";
/// The real file is 10 MB.
const MOST: u64 = 200 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    /// A short name, like `vlc`.
    pub short: String,
    pub version: String,
    /// Names the file with this app's versions.
    pub hash: String,
    /// Newer apps have higher numbers.
    pub number: i64,
    pub tags: Vec<i64>,
}

#[derive(Debug, Default)]
pub struct Catalog {
    pub apps: Vec<App>,
    pub tags: HashMap<i64, String>,
}

impl Catalog {
    /// Reads the zip that Microsoft serves.
    pub fn from_msix(bytes: &[u8]) -> Result<Self, String> {
        let bad = |_| "WinGet's list is damaged.".to_string();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(bad)?;
        let file = zip.by_name("Public/index.db").map_err(bad)?;
        let mut db = Vec::new();
        file.take(MOST)
            .read_to_end(&mut db)
            .map_err(|_| "WinGet's list is damaged.".to_string())?;
        Self::from_db(&db).ok_or_else(|| "WinGet's list has a new form.".into())
    }

    fn from_db(bytes: &[u8]) -> Option<Self> {
        let db = Db::new(bytes)?;
        let mut roots = HashMap::new();
        db.rows(1, &mut |_, row| {
            if let (Some(name), Some(root)) = (row.text(1), row.number(3)) {
                roots.insert(name, root);
            }
        })?;
        let root = |name: &str| u32::try_from(*roots.get(name)?).ok();
        let mut major = None;
        db.rows(root("metadata")?, &mut |_, row| {
            if row.text(0).as_deref() == Some("majorVersion") {
                major = row.text(1);
            }
        })?;
        if major.as_deref() != Some("2") {
            return None;
        }
        let mut apps = Vec::new();
        let mut places = HashMap::new();
        db.rows(root("packages")?, &mut |number, row| {
            let (Some(id), Some(name)) = (row.text(1), row.text(2)) else {
                return;
            };
            places.insert(number, apps.len());
            let hash = row.bytes(7).unwrap_or_default();
            apps.push(App {
                id,
                // Mozilla names its apps after their language.
                name: name.trim_end_matches(" (en-US)").into(),
                short: row.text(3).unwrap_or_default(),
                version: row.text(4).unwrap_or_default(),
                hash: hash.iter().map(|byte| format!("{byte:02x}")).collect(),
                number,
                tags: Vec::new(),
            });
        })?;
        let mut tags = HashMap::new();
        db.rows(root("tags2")?, &mut |number, row| {
            tags.extend(row.text(1).map(|tag| (number, tag.to_lowercase())));
        })?;
        db.rows(root("tags2_map")?, &mut |_, row| {
            if let (Some(tag), Some(app)) = (row.number(0), row.number(1)) {
                if let Some(place) = places.get(&app) {
                    apps[*place].tags.push(tag);
                }
            }
        })?;
        (!apps.is_empty()).then_some(Self { apps, tags })
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.apps
            .iter()
            .position(|app| app.id.eq_ignore_ascii_case(id))
    }
}

struct Db<'a> {
    bytes: &'a [u8],
    page: usize,
    usable: usize,
}

/// The values of one row, as `(kind, bytes)`.
struct Row(Vec<(u64, Vec<u8>)>);

impl Row {
    fn bytes(&self, at: usize) -> Option<&[u8]> {
        let (kind, bytes) = self.0.get(at)?;
        (*kind >= 12).then_some(bytes)
    }

    fn text(&self, at: usize) -> Option<String> {
        let bytes = self.bytes(at)?;
        Some(String::from_utf8_lossy(bytes).into_owned())
    }

    fn number(&self, at: usize) -> Option<i64> {
        let (kind, bytes) = self.0.get(at)?;
        match kind {
            1..=6 => {
                let first = if bytes.first()? & 0x80 != 0 { -1 } else { 0 };
                Some(bytes.iter().fold(first, |sum, b| sum << 8 | i64::from(*b)))
            }
            8 => Some(0),
            9 => Some(1),
            _ => None,
        }
    }
}

fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for count in 0..9 {
        let byte = *bytes.get(*at)?;
        *at += 1;
        if count == 8 {
            return Some(value << 8 | u64::from(byte));
        }
        value = value << 7 | u64::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            break;
        }
    }
    Some(value)
}

fn number(bytes: &[u8], at: usize, size: usize) -> Option<usize> {
    let bytes = bytes.get(at..at.checked_add(size)?)?;
    Some(bytes.iter().fold(0, |sum, b| sum << 8 | usize::from(*b)))
}

impl<'a> Db<'a> {
    fn new(bytes: &'a [u8]) -> Option<Self> {
        if !bytes.starts_with(b"SQLite format 3\0") || number(bytes, 56, 4)? != 1 {
            return None;
        }
        let page = match number(bytes, 16, 2)? {
            1 => 65536,
            size => size,
        };
        let usable = page.checked_sub(usize::from(bytes[20]))?;
        let whole = page >= 512 && usable >= 480;
        whole.then_some(Self {
            bytes,
            page,
            usable,
        })
    }

    fn page(&self, index: u32) -> Option<&'a [u8]> {
        let start = (index as usize).checked_sub(1)?.checked_mul(self.page)?;
        self.bytes.get(start..start.checked_add(self.page)?)
    }

    /// Gives every row of a table to `give`. `None` when the file is damaged.
    fn rows(&self, root: u32, give: &mut dyn FnMut(i64, &Row)) -> Option<()> {
        let mut left = self.bytes.len() / self.page + 1;
        self.walk(root, 0, &mut left, give)
    }

    fn walk(
        &self,
        index: u32,
        depth: usize,
        left: &mut usize,
        give: &mut dyn FnMut(i64, &Row),
    ) -> Option<()> {
        // A damaged file can point back at itself.
        *left = left.checked_sub(1)?;
        if depth > 20 {
            return None;
        }
        let page = self.page(index)?;
        let head = if index == 1 { 100 } else { 0 };
        let kind = page[head];
        let count = number(page, head + 3, 2)?;
        let (inner, table) = match kind {
            0x02 => (true, false),
            0x05 => (true, true),
            0x0A => (false, false),
            0x0D => (false, true),
            _ => return None,
        };
        let first = head + if inner { 12 } else { 8 };
        for cell in 0..count {
            let mut at = number(page, first + cell * 2, 2)?;
            if inner {
                let child = number(page, at, 4)? as u32;
                at += 4;
                self.walk(child, depth + 1, left, give)?;
                if table {
                    continue;
                }
            }
            let size = usize::try_from(varint(page, &mut at)?).ok()?;
            let id = if table { varint(page, &mut at)? } else { 0 };
            let record = self.record(page, at, size, table)?;
            give(id as i64, &row(&record)?);
        }
        if inner {
            let last = number(page, head + 8, 4)? as u32;
            self.walk(last, depth + 1, left, give)?;
        }
        Some(())
    }

    /// A long row goes on in other pages.
    fn record(&self, page: &[u8], at: usize, size: usize, table: bool) -> Option<Vec<u8>> {
        let usable = self.usable;
        let most = if table {
            usable - 35
        } else {
            (usable - 12) * 64 / 255 - 23
        };
        if size <= most {
            return Some(page.get(at..at + size)?.to_vec());
        }
        if size > self.bytes.len() {
            return None;
        }
        let least = (usable - 12) * 32 / 255 - 23;
        let here = least + (size - least) % (usable - 4);
        let here = if here <= most { here } else { least };
        let mut record = page.get(at..at + here)?.to_vec();
        let mut next = number(page, at + here, 4)? as u32;
        while record.len() < size {
            let page = self.page(next)?;
            let part = (size - record.len()).min(usable - 4);
            record.extend_from_slice(page.get(4..4 + part)?);
            next = number(page, 0, 4)? as u32;
        }
        Some(record)
    }
}

fn row(record: &[u8]) -> Option<Row> {
    let mut at = 0;
    let head = usize::try_from(varint(record, &mut at)?).ok()?;
    let mut value = head;
    let mut values = Vec::new();
    while at < head {
        let kind = varint(record, &mut at)?;
        let size = match kind {
            0..=4 => kind as usize,
            5 => 6,
            6 | 7 => 8,
            8..=11 => 0,
            _ => usize::try_from((kind - 12) / 2).ok()?,
        };
        let end = value.checked_add(size)?;
        values.push((kind, record.get(value..end)?.to_vec()));
        value = end;
    }
    Some(Row(values))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_list_is_refused_and_never_panics() {
        assert!(Catalog::from_msix(b"no zip").is_err());
        assert!(Catalog::from_db(b"SQLite format 3\0").is_none());
        let good = include_bytes!("../../tests/fixtures/index.db");
        for step in 0..4000 {
            let mut bad = good.to_vec();
            let at = step * 7919 % bad.len();
            bad[at] = bad[at].wrapping_add((step as u8).wrapping_add(1));
            bad.truncate(good.len() - step % 5 * 1000);
            let _ = Catalog::from_db(&bad);
        }
    }

    #[test]
    fn every_app_comes_with_its_tags() {
        // Written by SQLite itself in WinGet's form, with long rows.
        let catalog = Catalog::from_db(include_bytes!("../../tests/fixtures/index.db")).unwrap();
        assert_eq!(catalog.apps.len(), 300);
        let app = &catalog.apps[catalog.find("maker7.app7").unwrap()];
        assert_eq!(app.name, "App 7");
        assert_eq!((app.version.as_str(), app.short.as_str()), ("1.7", "a7"));
        assert_eq!((app.hash.as_str(), app.number), ("0007ff", 8));
        let tags: Vec<_> = app.tags.iter().map(|tag| &catalog.tags[tag]).collect();
        assert_eq!(tags, ["odd", "all"]);
        let long = &catalog.apps[catalog.find("Maker299.App299").unwrap()];
        assert_eq!(long.name.len(), 9000);
    }
}
