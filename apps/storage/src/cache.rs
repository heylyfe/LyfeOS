//! Binary scan snapshot: fast to load, checksummed, atomically replaced.
//!
//! The format is deliberately simple (arrays + UTF-16 name pool + CRC32) so a
//! future version can migrate field by field. It is a local cache, not a
//! portable archive.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::model::{Tree, TreeParts, NONE};

const MAGIC: &[u8; 8] = b"LFSNAP01";
const VERSION: u32 = 3;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn crc32(data: &[u8]) -> u32 {
    crc_checked(data, &|| Ok(())).unwrap()
}
fn crc_checked(data: &[u8], check: &impl Fn() -> io::Result<()>) -> io::Result<u32> {
    let mut crc = 0xFFFF_FFFFu32;
    for (i, &b) in data.iter().enumerate() {
        if i % 65536 == 0 {
            check()?;
        }
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    Ok(!crc)
}

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Writer {
            buf: Vec::with_capacity(1 << 20),
        }
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn u16s(&mut self, v: &[u16]) {
        for &x in v {
            self.buf.extend_from_slice(&x.to_le_bytes());
        }
    }
    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn u32s(&mut self, v: &[u32]) {
        for &x in v {
            self.buf.extend_from_slice(&x.to_le_bytes());
        }
    }
    fn u64s(&mut self, v: &[u64]) {
        for &x in v {
            self.buf.extend_from_slice(&x.to_le_bytes());
        }
    }
    fn i64s(&mut self, v: &[i64]) {
        for &x in v {
            self.buf.extend_from_slice(&x.to_le_bytes());
        }
    }
    fn u16_slice(&mut self, v: &[u16]) {
        self.u32(v.len() as u32);
        self.u16s(v);
    }
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, at: 0 }
    }
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(n)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "length overflow"))?;
        let slice = self
            .data
            .get(self.at..end)
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "truncated snapshot"))?;
        self.at = end;
        Ok(slice)
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u32s(&mut self, n: usize) -> io::Result<Vec<u32>> {
        let b = self.take(n * 4)?;
        Ok(b.chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect())
    }
    fn u64s(&mut self, n: usize) -> io::Result<Vec<u64>> {
        let b = self.take(n * 8)?;
        Ok(b.chunks_exact(8)
            .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
            .collect())
    }
    fn i64s(&mut self, n: usize) -> io::Result<Vec<i64>> {
        let b = self.take(n * 8)?;
        Ok(b.chunks_exact(8)
            .map(|c| i64::from_le_bytes(c.try_into().unwrap()))
            .collect())
    }
    fn u16s(&mut self, n: usize) -> io::Result<Vec<u16>> {
        let b = self.take(n * 2)?;
        Ok(b.chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect())
    }
}

/// Serializes a tree to `path` via a temporary file and an atomic rename.
pub fn save(tree: &Tree, path: &Path) -> io::Result<()> {
    let mut w = Writer::new();
    w.buf.extend_from_slice(MAGIC);
    w.u32(VERSION);
    let root: Vec<u16> = tree
        .root()
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .collect();
    w.u16_slice(&root);
    let (jid, jnext) = tree.journal().unwrap_or((0, 0));
    w.u64s(&[jid]);
    w.i64s(&[jnext]);
    w.u8(tree.source() as u8);
    w.u8(tree.ads_enabled() as u8);
    w.u32(tree.skipped());
    w.u8(tree.cancelled() as u8);
    let (parent, first_child, child_count, file_id, mtime, flags, size, allocated, counted) =
        tree.arrays();
    let n = parent.len();
    w.u32(n as u32);
    w.u32s(parent);
    w.u32s(first_child);
    w.u32s(child_count);
    w.u64s(file_id);
    w.i64s(mtime);
    w.u16s(flags);
    w.u64s(size);
    w.u64s(allocated);
    w.u64s(counted);
    w.u64s(tree.ads());
    let (name_off, name_len) = tree.name_offsets();
    w.u32s(name_off);
    w.u16s(name_len);
    w.u16_slice(tree.names());
    let crc = crc32(&w.buf);
    w.u32(crc);
    let tmp = path.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    {
        let mut f = io::BufWriter::new(std::fs::File::create(&tmp)?);
        f.write_all(&w.buf)?;
        f.flush()?;
        f.get_ref().sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Loads a snapshot, validating magic, version, lengths and CRC.
pub fn load(path: &Path) -> io::Result<Tree> {
    load_file(&mut std::fs::File::open(path)?, &|| Ok(()))
}

pub(crate) fn load_file(
    file: &mut std::fs::File,
    check: &impl Fn() -> io::Result<()>,
) -> io::Result<Tree> {
    let mut data = Vec::new();
    let mut buf = vec![0; 65536];
    loop {
        check()?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
    }
    if data.len() < 8 + 4 + 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "snapshot too short",
        ));
    }
    let stored_crc = u32::from_le_bytes(data[data.len() - 4..].try_into().unwrap());
    if crc_checked(&data[..data.len() - 4], check)? != stored_crc {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "snapshot checksum mismatch",
        ));
    }
    let mut r = Reader::new(&data[..data.len() - 4]);
    if r.take(8)? != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a storage snapshot",
        ));
    }
    if r.u32()? != VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported snapshot version",
        ));
    }
    let root_len = r.u32()? as usize;
    let root = PathBuf::from(OsString::from_wide(&r.u16s(root_len)?));
    let journal_id = r.u64s(1)?[0];
    let journal_next = r.i64s(1)?[0];
    let journal = if journal_id == 0 {
        None
    } else {
        Some((journal_id, journal_next))
    };
    let source = match r.u8()? {
        1 => crate::model::ScanSource::Mft,
        _ => crate::model::ScanSource::Walk,
    };
    let ads_enabled = r.u8()? != 0;
    let skipped = r.u32()?;
    let cancelled = r.u8()? != 0;
    let n = r.u32()? as usize;
    if n == 0 || n > 200_000_000 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "implausible node count",
        ));
    }
    let parent = r.u32s(n)?;
    let first_child = r.u32s(n)?;
    let child_count = r.u32s(n)?;
    let file_id = r.u64s(n)?;
    let mtime = r.i64s(n)?;
    let flags = r.u16s(n)?;
    let size = r.u64s(n)?;
    let allocated = r.u64s(n)?;
    let counted = r.u64s(n)?;
    let ads_allocated = r.u64s(n)?;
    let name_off = r.u32s(n)?;
    let name_len = r.u16s(n)?;
    let names_len = r.u32()? as usize;
    let names = r.u16s(names_len)?;
    if parent.first().copied() != Some(NONE) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "root parent is not NONE",
        ));
    }
    // Structural validation: a corrupt-but-CRC-valid file must not be able to
    // panic or hang path()/children() later.
    for i in 0..n {
        if i % 4096 == 0 {
            check()?;
        }
        let p = parent[i];
        if i == 0 {
            if p != NONE {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "root has a parent",
                ));
            }
        } else if p != NONE && p as usize >= i {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "parent after child",
            ));
        }
        let end = first_child[i] as u64 + child_count[i] as u64;
        if end > n as u64 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "child range out of bounds",
            ));
        }
        if name_off[i] as usize + name_len[i] as usize > names.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "name out of bounds",
            ));
        }
    }
    let parts = TreeParts {
        parent,
        first_child,
        child_count,
        file_id,
        mtime,
        flags,
        size,
        allocated,
        counted_allocated: counted,
        ads_allocated,
        name_off,
        name_len,
        names,
        journal,
        source,
        ads_enabled,
        skipped,
        cancelled,
    };
    Ok(Tree::from_parts(root, parts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Chunk, RawEntry};

    fn sample() -> Tree {
        fixture(2)
    }
    fn fixture(skipped: u32) -> Tree {
        let chunks = vec![
            Chunk {
                base: 1,
                parent: 0,
                entries: vec![
                    RawEntry {
                        name: OsString::from("alpha.txt"),
                        is_dir: false,
                        size: 123,
                        allocated: 4096,
                        counted_allocated: 4096,
                        ads_allocated: 512,
                        file_id: 7,
                        mtime: 1,
                        flags: 0,
                    },
                    RawEntry::dir(OsString::from("Sub"), 8, 2, 0),
                ],
            },
            Chunk {
                base: 3,
                parent: 2,
                entries: vec![RawEntry {
                    name: OsString::from("beta.bin"),
                    is_dir: false,
                    size: 10_000,
                    allocated: 12_288,
                    counted_allocated: 12_288,
                    ads_allocated: 0,
                    file_id: 9,
                    mtime: 3,
                    flags: 0,
                }],
            },
        ];
        Tree::assemble(PathBuf::from("C:\\test"), 4, chunks, skipped, false)
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("lyfe-cache-{name}-{}.snap", std::process::id()))
    }

    #[test]
    fn roundtrip_preserves_totals_names_and_paths() {
        let mut tree = sample();
        tree.set_source(crate::model::ScanSource::Mft);
        tree.set_journal(4242, 987_654);
        let p = temp("roundtrip");
        save(&tree, &p).unwrap();
        let back = load(&p).unwrap();
        assert_eq!(back.len(), tree.len());
        assert_eq!(
            back.weight(0, crate::model::Metric::Logical),
            tree.weight(0, crate::model::Metric::Logical)
        );
        assert_eq!(
            back.weight(0, crate::model::Metric::Allocated),
            tree.weight(0, crate::model::Metric::Allocated)
        );
        assert_eq!(back.path(3), tree.path(3));
        assert_eq!(back.journal(), Some((4242, 987_654)));
        assert_eq!(back.source(), crate::model::ScanSource::Mft);
        assert_eq!(back.own_ads_allocated(1), 512);
        assert_eq!(back.skipped(), 2);
        std::fs::remove_file(p).ok();
    }

    #[test]
    fn corruption_and_truncation_are_rejected() {
        let tree = sample();
        let p = temp("corrupt");
        save(&tree, &p).unwrap();
        let mut data = std::fs::read(&p).unwrap();
        let mid = data.len() / 2;
        data[mid] ^= 0xFF;
        std::fs::write(&p, &data).unwrap();
        assert!(load(&p).is_err());
        std::fs::write(&p, &data[..20]).unwrap();
        assert!(load(&p).is_err());
        std::fs::remove_file(p).ok();
    }
    #[test]
    fn incomplete_trees_never_publish() {
        let src = temp("partial");
        let dst = temp("partial-feed");
        for (skipped, inaccessible) in [(1, None), (0, Some(0)), (0, Some(2))] {
            let mut tree = fixture(skipped);
            if let Some(id) = inaccessible {
                tree.mark_inaccessible(id);
            }
            save(&tree, &src).unwrap();
            assert!(crate::feed::export(&src, &dst, || false).is_err());
            assert!(!dst.exists());
        }
        std::fs::remove_file(src).unwrap();
    }

    #[test]
    fn invalid_component_aborts_entire_feed() {
        let src = temp("component");
        let dst = temp("component-feed");
        let chunks = vec![Chunk {
            base: 1,
            parent: 0,
            entries: vec![
                RawEntry::dir(OsString::from("good"), 1, 0, 0),
                RawEntry::dir(OsString::from("bad\nentry"), 2, 0, 0),
            ],
        }];
        let tree = Tree::assemble(PathBuf::from("C:\\test"), 3, chunks, 0, false);
        save(&tree, &src).unwrap();
        assert!(crate::feed::export(&src, &dst, || false).is_err());
        assert!(!dst.exists());
        std::fs::remove_file(src).unwrap();
    }

    #[test]
    fn locked_destination_preserves_feed_and_cleans_temp() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp("locked");
        std::fs::create_dir(&dir).unwrap();
        let src = dir.join("snapshot");
        let dst = dir.join("feed");
        save(&fixture(0), &src).unwrap();
        std::fs::write(&dst, "previous").unwrap();
        let lock = std::fs::File::options()
            .read(true)
            .share_mode(1)
            .open(&dst)
            .unwrap();
        assert!(crate::feed::export(&src, &dst, || false).is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), b"previous");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        drop(lock);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn feed_publication_is_transactional() {
        use crate::feed::export;
        use std::{cell::Cell, fs};
        let src = temp("source");
        let dst = temp("output");
        save(&fixture(0), &src).unwrap();
        let original = fs::read(&src).unwrap();
        fs::write(&dst, "previous").unwrap();
        let calls = Cell::new(0);
        let err = export(&src, &dst, || {
            calls.set(calls.get() + 1);
            calls.get() == 4
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        assert!(export(&src, &src, || false).is_err());
        assert_eq!(fs::read(&src).unwrap(), original);
        assert!(export(src.parent().unwrap(), &dst, || false).is_err());
        let mut wrong = original.clone();
        wrong[8] = 4;
        let end = wrong.len() - 4;
        let crc = crc32(&wrong[..end]);
        wrong[end..].copy_from_slice(&crc.to_le_bytes());
        for bytes in [&wrong[..], &original[..end], b"bad snapshot"] {
            fs::write(&src, bytes).unwrap();
            assert!(export(&src, &dst, || false).is_err());
            assert_eq!(fs::read(&dst).unwrap(), b"previous");
        }
        fs::write(&src, original).unwrap();
        export(&src, &dst, || false).unwrap();
        let feed = fs::read_to_string(&dst).unwrap();
        assert!(feed.contains("entry f\t123\t0\tC:\\test\\alpha.txt\n"));
        assert!(feed.contains("entry d\t0\t0\tC:\\test\\Sub\n"));
        fs::remove_file(src).unwrap();
        fs::remove_file(dst).unwrap();
    }
}
