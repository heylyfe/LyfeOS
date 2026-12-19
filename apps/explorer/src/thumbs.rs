//! Worker-only disk cache. Supply absolute source paths and plug a Win32
//! extractor into ThumbnailExtractor on a miss. Serialize access per directory.
#![allow(dead_code)]

use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub trait ThumbnailExtractor {
    fn extract(&self, path: &Path) -> Option<Vec<u8>>;
}

pub(crate) fn replace(path: &Path, data: &[u8]) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut f = fs::File::create_new(&tmp)?;
    let result = f.write_all(data).and_then(|_| f.sync_all());
    drop(f);
    let result = result.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

pub struct ThumbCache {
    dir: PathBuf,
    limit: usize,
    age: u64,
}
impl ThumbCache {
    pub fn new(base_dir: &Path) -> Self {
        Self {
            dir: base_dir.into(),
            limit: 512,
            age: 30 * 86400,
        }
    }
    fn file(&self, path: &Path) -> PathBuf {
        let mut h = DefaultHasher::new();
        path.hash(&mut h);
        self.dir.join(format!("{:016x}.thumb", h.finish()))
    }
    // After magic and access time, compare the entire source identity on hits.
    fn identity(path: &Path, modified: i64, size: u64) -> Vec<u8> {
        let p = path.as_os_str().as_encoded_bytes();
        [
            &modified.to_le_bytes()[..],
            &size.to_le_bytes(),
            &(p.len() as u64).to_le_bytes(),
            p,
        ]
        .concat()
    }
    pub fn get(&self, path: &Path, modified: i64, size: u64) -> Option<Vec<u8>> {
        let file = self.file(path);
        let mut data = fs::read(&file).ok()?;
        let id = Self::identity(path, modified, size);
        if !data.starts_with(b"TH01") || !data.get(12..)?.starts_with(&id) {
            return None;
        }
        data[4..12].copy_from_slice(&now().to_le_bytes());
        let _ = replace(&file, &data);
        Some(data.split_off(12 + id.len()))
    }
    pub fn put(&self, path: &Path, modified: i64, size: u64, bytes: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let mut data = b"TH01".to_vec();
        data.extend(now().to_le_bytes());
        data.extend(Self::identity(path, modified, size));
        data.extend(bytes);
        replace(&self.file(path), &data)?;
        self.trim()
    }
    fn entries(&self) -> impl Iterator<Item = (u64, PathBuf, u64)> {
        fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let e = e.ok()?;
                let p = e.path();
                if !e.file_type().ok()?.is_file()
                    || p.extension()? != "thumb"
                    || p.file_stem()?.to_str()?.len() != 16
                {
                    return None;
                }
                let mut header = [0; 12];
                fs::File::open(&p).ok()?.read_exact(&mut header).ok()?;
                if &header[..4] != b"TH01" {
                    return None;
                }
                Some((
                    u64::from_le_bytes(header[4..].try_into().ok()?),
                    p,
                    e.metadata().ok()?.len(),
                ))
            })
    }
    pub fn stats(&self) -> (usize, u64) {
        self.entries()
            .fold((0, 0), |(n, b), (_, _, len)| (n + 1, b + len))
    }
    /// Change the limits for this instance and apply them immediately.
    pub fn evict_lru(&mut self, max_entries: usize, max_age_secs: u64) -> io::Result<()> {
        self.limit = max_entries;
        self.age = max_age_secs;
        self.trim()
    }
    fn trim(&self) -> io::Result<()> {
        let mut entries: Vec<_> = self.entries().collect();
        entries.sort_unstable_by_key(|e| std::cmp::Reverse(e.0));
        let cutoff = now().saturating_sub(self.age.saturating_mul(1_000_000_000));
        for (i, (at, p, _)) in entries.into_iter().enumerate() {
            if i >= self.limit || at < cutoff || self.age == 0 {
                fs::remove_file(p)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) fn fixture(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("explorer-{name}-{}-{}", std::process::id(), now()));
    fs::create_dir(&p).unwrap();
    p
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_stale_atomic_stats() {
        let d = fixture("cache");
        let c = ThumbCache::new(&d);
        let p = d.join("source");
        c.put(&p, 1, 2, b"old").unwrap();
        c.put(&p, 1, 2, b"new").unwrap();
        assert_eq!(c.get(&p, 1, 2).unwrap(), b"new");
        assert_eq!(c.get(&p, 2, 2), None);
        assert_eq!(c.get(&p, 1, 3), None);
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        assert_eq!(c.stats(), (1, fs::metadata(c.file(&p)).unwrap().len()));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn lru() {
        let d = fixture("lru");
        let mut c = ThumbCache::new(&d);
        let a = d.join("a");
        let b = d.join("b");
        for p in [&a, &b] {
            c.put(p, 1, 1, b"x").unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
        c.get(&a, 1, 1).unwrap();
        c.evict_lru(1, 60).unwrap();
        assert!(c.get(&b, 1, 1).is_none());
        assert!(c.get(&a, 1, 1).is_some());
        c.evict_lru(1, 0).unwrap();
        assert_eq!(c.stats(), (0, 0));
        fs::remove_dir_all(d).unwrap();
    }
}
