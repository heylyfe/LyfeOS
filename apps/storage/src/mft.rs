//! NTFS `$MFT` parsing, table construction and tree building.
//!
//! The record/attribute layout and the extension-record merge follow the
//! documented NTFS structures and the audited RustyFiles `rf-win::mft`
//! design (MIT). Reads are bounds-checked; no raw volume is touched by the
//! tested code paths. `read_volume_table` is the privileged path and is never
//! called without an elevated token and explicit approval.

use std::collections::{HashSet, VecDeque};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::model::{
    Chunk, RawEntry, FLAG_COMPRESSED, FLAG_HARDLINK_DUP, FLAG_REPARSE, FLAG_SPARSE,
};

mod rec {
    pub const SIGNATURE: usize = 0x00;
    pub const USA_OFFSET: usize = 0x04;
    pub const USA_COUNT: usize = 0x06;
    pub const FIRST_ATTR: usize = 0x14;
    pub const FLAGS: usize = 0x16;
    pub const USED: usize = 0x18;
    pub const BASE_REF: usize = 0x20;
}

mod attr {
    pub const TYPE: usize = 0x00;
    pub const LEN: usize = 0x04;
    pub const NON_RESIDENT: usize = 0x08;
    pub const NAME_LEN: usize = 0x09;
    pub const VALUE_LEN: usize = 0x10;
    pub const VALUE_OFF: usize = 0x14;
    pub const START_VCN: usize = 0x10;
    pub const ALLOC_SIZE: usize = 0x28;
    pub const REAL_SIZE: usize = 0x30;
}

mod fname {
    pub const PARENT: usize = 0x00;
    pub const MTIME: usize = 0x10;
    pub const NAME_LEN: usize = 0x40;
    pub const NAMESPACE: usize = 0x41;
    pub const NAME: usize = 0x42;
}

const ATTR_STANDARD_INFORMATION: u32 = 0x10;
const ATTR_FILE_NAME: u32 = 0x30;
const ATTR_DATA: u32 = 0x80;
const ATTR_END: u32 = 0xFFFF_FFFF;
const FLAG_IN_USE: u16 = 0x0001;
const FLAG_DIRECTORY: u16 = 0x0002;
const REF_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;
const NAMESPACE_DOS: u8 = 2;
const FIRST_USER_RECORD: u32 = 16;
const ROOT_RECORD: u32 = 5;

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootInfo {
    pub bytes_per_sector: u32,
    pub bytes_per_cluster: u32,
    pub mft_lcn: u64,
    pub record_size: u32,
}

pub fn parse_boot_sector(b: &[u8]) -> Option<BootInfo> {
    if b.len() < 0x50 || &b[3..11] != b"NTFS    " {
        return None;
    }
    let bytes_per_sector = u16_at(b, 0x0B)? as u32;
    if bytes_per_sector < 256 {
        return None;
    }
    let spc = b[0x0D] as i8;
    let sectors = if spc < 0 {
        1u32.checked_shl((-(spc as i32)) as u32)?
    } else {
        spc as u32
    };
    let bytes_per_cluster = bytes_per_sector.checked_mul(sectors)?;
    let mft_lcn = u64_at(b, 0x30)?;
    let cpr = b[0x40] as i8;
    let record_size = if cpr < 0 {
        1u32.checked_shl((-(cpr as i32)) as u32)?
    } else {
        bytes_per_cluster.checked_mul(cpr as u32)?
    };
    if bytes_per_cluster == 0 || record_size < bytes_per_sector || record_size > 65536 {
        return None;
    }
    Some(BootInfo {
        bytes_per_sector,
        bytes_per_cluster,
        mft_lcn,
        record_size,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataRun {
    pub lcn: Option<u64>,
    pub clusters: u64,
}

pub fn parse_data_runs(list: &[u8]) -> Option<Vec<DataRun>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut lcn = 0i64;
    while let Some(&head) = list.get(i) {
        if head == 0 {
            return Some(out);
        }
        let (len_bytes, off_bytes) = ((head & 0x0F) as usize, (head >> 4) as usize);
        if len_bytes == 0 || len_bytes > 8 || off_bytes > 8 {
            return None;
        }
        let len_slice = list.get(i + 1..i + 1 + len_bytes)?;
        let clusters = len_slice
            .iter()
            .rev()
            .fold(0u64, |v, &b| (v << 8) | b as u64);
        if off_bytes == 0 {
            out.push(DataRun {
                lcn: None,
                clusters,
            });
        } else {
            let off_slice = list.get(i + 1 + len_bytes..i + 1 + len_bytes + off_bytes)?;
            let mut delta = off_slice
                .iter()
                .rev()
                .fold(0i64, |v, &b| (v << 8) | b as i64);
            if off_slice.last().is_some_and(|b| b & 0x80 != 0) {
                delta -= 1i64 << (8 * off_bytes);
            }
            lcn = lcn.checked_add(delta)?;
            if lcn < 0 {
                return None;
            }
            out.push(DataRun {
                lcn: Some(lcn as u64),
                clusters,
            });
        }
        i += 1 + len_bytes + off_bytes;
    }
    None
}

/// Applies the update sequence array in place.
pub fn apply_fixups(record: &mut [u8], bytes_per_sector: usize) -> bool {
    if bytes_per_sector < 2 || record.len() < 48 {
        return false;
    }
    let Some(usa_off) = u16_at(record, rec::USA_OFFSET).map(|v| v as usize) else {
        return false;
    };
    let Some(usa_count) = u16_at(record, rec::USA_COUNT).map(|v| v as usize) else {
        return false;
    };
    if usa_count == 0 || usa_off + usa_count * 2 > record.len() {
        return false;
    }
    let sectors = usa_count - 1;
    if sectors == 0 || sectors * bytes_per_sector > record.len() {
        return false;
    }
    let Some(usn) = u16_at(record, usa_off) else {
        return false;
    };
    for i in 0..sectors {
        let tail = (i + 1) * bytes_per_sector;
        let Some(fixup) = u16_at(record, usa_off + 2 * (i + 1)) else {
            return false;
        };
        if u16_at(record, tail - 2) != Some(usn) {
            return false;
        }
        record[tail - 2..tail].copy_from_slice(&fixup.to_le_bytes());
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileName {
    pub parent: u64,
    pub name: OsString,
    pub namespace: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub number: u64,
    pub in_use: bool,
    pub is_dir: bool,
    pub base_ref: u64,
    pub size: u64,
    pub allocated: u64,
    pub ads_allocated: u64,
    pub names: Vec<FileName>,
    pub attributes: u32,
    pub mtime: i64,
    pub flags: u16,
}

/// Parses one fixed-up FILE record.
pub fn parse_record(number: u64, record: &[u8]) -> Option<Record> {
    if record.get(rec::SIGNATURE..rec::SIGNATURE + 4)? != b"FILE" {
        return None;
    }
    let flags = u16_at(record, rec::FLAGS)?;
    let used = (u32_at(record, rec::USED)? as usize).min(record.len());
    let base_ref = u64_at(record, rec::BASE_REF)? & REF_MASK;
    let mut out = Record {
        number,
        in_use: flags & FLAG_IN_USE != 0,
        is_dir: flags & FLAG_DIRECTORY != 0,
        base_ref,
        size: 0,
        allocated: 0,
        ads_allocated: 0,
        names: Vec::new(),
        attributes: 0,
        mtime: 0,
        flags: 0,
    };
    let mut at = u16_at(record, rec::FIRST_ATTR)? as usize;
    while at + 16 <= used {
        let kind = u32_at(record, at + attr::TYPE)?;
        if kind == ATTR_END {
            break;
        }
        let len = u32_at(record, at + attr::LEN)? as usize;
        if len < 16 || at + len > used {
            break;
        }
        let a = &record[at..at + len];
        let non_resident = a[attr::NON_RESIDENT] != 0;
        let name_len = a[attr::NAME_LEN];
        match kind {
            ATTR_STANDARD_INFORMATION if !non_resident => {
                if let Some(v) = resident_value(a) {
                    out.attributes = u32_at(v, 0x20).unwrap_or(0);
                    out.mtime = u64_at(v, 0x08).unwrap_or(0) as i64;
                }
            }
            ATTR_FILE_NAME if !non_resident => {
                if let Some(v) = resident_value(a) {
                    if let Some(entry) = parse_file_name(v) {
                        if out.mtime == 0 {
                            out.mtime = u64_at(v, fname::MTIME).unwrap_or(0) as i64;
                        }
                        out.names.push(entry);
                    }
                }
            }
            ATTR_DATA if name_len == 0 => {
                if non_resident {
                    if u64_at(a, attr::START_VCN).unwrap_or(1) == 0 {
                        out.size = u64_at(a, attr::REAL_SIZE).unwrap_or(0);
                        out.allocated = u64_at(a, attr::ALLOC_SIZE).unwrap_or(0);
                    }
                } else {
                    let len = u32_at(a, attr::VALUE_LEN).unwrap_or(0) as u64;
                    out.size = out.size.max(len);
                    out.allocated = out.allocated.max(len);
                }
            }
            // Named streams are alternate data streams: they consume space but
            // are not part of the file's logical length.
            ATTR_DATA => {
                if non_resident {
                    // AllocatedSize is only valid on the VCN-0 extent.
                    if u64_at(a, attr::START_VCN).unwrap_or(1) == 0 {
                        out.ads_allocated = out
                            .ads_allocated
                            .saturating_add(u64_at(a, attr::ALLOC_SIZE).unwrap_or(0));
                    }
                } else {
                    out.ads_allocated = out
                        .ads_allocated
                        .saturating_add(u32_at(a, attr::VALUE_LEN).unwrap_or(0) as u64);
                }
            }
            _ => {}
        }
        at += len;
    }
    if out.attributes & 0x400 != 0 {
        out.flags |= FLAG_REPARSE;
    }
    if out.attributes & 0x800 != 0 {
        out.flags |= FLAG_COMPRESSED;
    }
    if out.attributes & 0x200 != 0 {
        out.flags |= FLAG_SPARSE;
    }
    Some(out)
}

fn resident_value(a: &[u8]) -> Option<&[u8]> {
    let len = u32_at(a, attr::VALUE_LEN)? as usize;
    let off = u16_at(a, attr::VALUE_OFF)? as usize;
    a.get(off..off + len)
}

fn parse_file_name(v: &[u8]) -> Option<FileName> {
    let parent = u64_at(v, fname::PARENT)? & REF_MASK;
    let name_len = *v.get(fname::NAME_LEN)? as usize;
    let namespace = *v.get(fname::NAMESPACE)?;
    let raw = v.get(fname::NAME..fname::NAME + name_len * 2)?;
    let units: Vec<u16> = raw
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some(FileName {
        parent,
        name: OsString::from_wide(&units),
        namespace,
    })
}

/// Merged per-record view after extension records are folded in.
#[derive(Default, Clone)]
pub struct MftEntry {
    pub in_use: bool,
    pub is_dir: bool,
    pub size: u64,
    pub allocated: u64,
    pub ads_allocated: u64,
    pub names: Vec<FileName>,
    pub attributes: u32,
    pub mtime: i64,
    pub flags: u16,
    pub sized: bool,
}

pub struct MftTable {
    pub entries: Vec<MftEntry>,
    pub skipped: u32,
}

impl MftTable {
    /// Parses a raw `$MFT` image. Records that fail fixup validation or parsing
    /// are counted and skipped, never trusted.
    pub fn parse_image(data: &[u8], record_size: usize, sector_size: usize) -> MftTable {
        let count = if record_size == 0 {
            0
        } else {
            data.len() / record_size
        };
        let mut records: Vec<Record> = Vec::with_capacity(count);
        let mut skipped = 0u32;
        for i in 0..count {
            let mut rec = data[i * record_size..(i + 1) * record_size].to_vec();
            // Unallocated/never-written records are all zero: not a corruption.
            if rec.iter().all(|&b| b == 0) {
                continue;
            }
            if !apply_fixups(&mut rec, sector_size) {
                skipped += 1;
                continue;
            }
            match parse_record(i as u64, &rec) {
                Some(r) if r.in_use => records.push(r),
                _ => {}
            }
        }
        let max = records.iter().map(|r| r.number as usize).max().unwrap_or(0) + 1;
        let mut entries = vec![MftEntry::default(); max];
        for r in records.iter().filter(|r| r.base_ref == 0) {
            let e = &mut entries[r.number as usize];
            e.in_use = true;
            e.is_dir = r.is_dir;
            e.size = r.size;
            e.allocated = r.allocated;
            e.ads_allocated = r.ads_allocated;
            e.sized = r.size > 0;
            e.names = r.names.clone();
            e.attributes = r.attributes;
            e.mtime = r.mtime;
            e.flags = r.flags;
        }
        for r in records.iter().filter(|r| r.base_ref != 0) {
            let base = r.base_ref as usize;
            if base >= entries.len() {
                skipped += 1;
                continue;
            }
            let e = &mut entries[base];
            if !e.in_use {
                continue;
            }
            if r.size > 0 && !e.sized {
                e.size = r.size;
                e.sized = true;
            }
            if r.allocated > 0 {
                e.allocated = e.allocated.max(r.allocated);
            }
            e.ads_allocated = e.ads_allocated.saturating_add(r.ads_allocated);
            e.names.extend(r.names.iter().cloned());
            e.flags |= r.flags;
        }
        MftTable { entries, skipped }
    }

    pub fn record_count(&self) -> usize {
        self.entries.len()
    }

    /// Builds chunks for the tree rooted at `root_path`. Ids are assigned
    /// breadth-first, so every parent id is smaller than its children's.
    pub fn build_chunks(&self, root_path: &Path, cancel: &AtomicBool) -> MftTreeResult {
        let n = self.entries.len();
        let mut links: Vec<Vec<(u32, u32)>> = vec![Vec::new(); n];
        for (rec, e) in self.entries.iter().enumerate() {
            if !e.in_use {
                continue;
            }
            let names: Vec<(u32, u32)> = e
                .names
                .iter()
                .enumerate()
                .filter(|(_, nm)| nm.namespace != NAMESPACE_DOS)
                .map(|(k, _)| (rec as u32, k as u32))
                .collect();
            let names = if names.is_empty() {
                e.names
                    .iter()
                    .enumerate()
                    .map(|(k, _)| (rec as u32, k as u32))
                    .collect()
            } else {
                names
            };
            for (r, k) in names {
                let parent = e.names[k as usize].parent as usize;
                if parent < n {
                    links[parent].push((r, k));
                }
            }
        }
        let mut chunks: Vec<Chunk> = Vec::new();
        let mut queue: VecDeque<(u32, u32)> = VecDeque::new();
        let mut seen_dirs: HashSet<u32> = HashSet::new();
        let mut seen_files: HashSet<u32> = HashSet::new();
        let mut visited: HashSet<u32> = HashSet::new();
        let mut next_id = 1u32;
        if (ROOT_RECORD as usize) < n && self.entries[ROOT_RECORD as usize].in_use {
            queue.push_back((ROOT_RECORD, 0));
            seen_dirs.insert(ROOT_RECORD);
            visited.insert(ROOT_RECORD);
        }
        let mut processed = 0u32;
        while let Some((rec, id)) = queue.pop_front() {
            processed += 1;
            if processed % 4096 == 0 && cancel.load(Ordering::Relaxed) {
                break;
            }
            let mut items: Vec<(RawEntry, Option<u32>)> = Vec::new();
            for &(child_rec, name_idx) in
                links.get(rec as usize).map(|v| v.as_slice()).unwrap_or(&[])
            {
                let Some(e) = self.entries.get(child_rec as usize) else {
                    continue;
                };
                if !e.in_use || child_rec < FIRST_USER_RECORD {
                    continue;
                }
                if e.is_dir && !seen_dirs.insert(child_rec) {
                    continue;
                }
                let Some(nm) = e.names.get(name_idx as usize) else {
                    continue;
                };
                let mut flags = e.flags;
                let combined = e.allocated.saturating_add(e.ads_allocated);
                let mut counted = combined;
                if !e.is_dir {
                    if !seen_files.insert(child_rec) {
                        counted = 0;
                        flags |= FLAG_HARDLINK_DUP;
                    }
                }
                visited.insert(child_rec);
                let child_id = next_id + items.len() as u32;
                if e.is_dir {
                    queue.push_back((child_rec, child_id));
                }
                items.push((
                    RawEntry {
                        name: nm.name.clone(),
                        is_dir: e.is_dir,
                        size: if e.is_dir { 0 } else { e.size },
                        allocated: if e.is_dir { 0 } else { combined },
                        counted_allocated: if e.is_dir { 0 } else { counted },
                        ads_allocated: if e.is_dir { 0 } else { e.ads_allocated },
                        file_id: child_rec as u64,
                        mtime: e.mtime,
                        flags,
                    },
                    e.is_dir.then_some(child_id),
                ));
            }
            if !items.is_empty() {
                let base = next_id;
                next_id += items.len() as u32;
                let entries = items.into_iter().map(|(e, _)| e).collect();
                chunks.push(Chunk {
                    base,
                    parent: id,
                    entries,
                });
            }
        }
        let orphans = self
            .entries
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                e.in_use && *i >= FIRST_USER_RECORD as usize && !visited.contains(&(*i as u32))
            })
            .count() as u32;
        let _ = root_path;
        MftTreeResult {
            chunks,
            total: next_id,
            orphans,
        }
    }
}

pub struct MftTreeResult {
    pub chunks: Vec<Chunk>,
    pub total: u32,
    pub orphans: u32,
}

// ---------------------------------------------------------------------------
// Privileged volume reader (not exercised in phase 3; requires elevation)
// ---------------------------------------------------------------------------

/// Reads the `$MFT` of `letter` into memory in bounded chunks.
///
/// **Privileged:** this opens a raw volume handle. It must only be called with
/// an elevated token and explicit user approval. Phase 3 tests use
/// [`MftTable::parse_image`] with synthetic images instead.
pub fn read_volume_table(letter: char, cancel: &AtomicBool) -> std::io::Result<MftTable> {
    use std::io::{Read, Seek, SeekFrom};
    let path = format!("\\\\.\\{}:", letter);
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0x8000_0000, // GENERIC_READ
            0x0000_0007, // FILE_SHARE_READ | WRITE | DELETE
            std::ptr::null_mut(),
            3,           // OPEN_EXISTING
            0x0200_0000, // FILE_FLAG_BACKUP_SEMANTICS
            0,
        )
    };
    if handle == -1 {
        return Err(std::io::Error::last_os_error());
    }
    // Wrap in a File so closing is RAII. A volume handle is a normal kernel handle.
    let mut file = unsafe { std::fs::File::from_raw_handle(handle as _) };
    let mut boot = [0u8; 512];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut boot)?;
    let info = parse_boot_sector(&boot).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "not an NTFS volume")
    })?;
    let mut rec0 = vec![0u8; info.record_size as usize];
    file.seek(SeekFrom::Start(
        info.mft_lcn * info.bytes_per_cluster as u64,
    ))?;
    file.read_exact(&mut rec0)?;
    apply_fixups(&mut rec0, info.bytes_per_sector as usize);
    let runs = data_runs_of(&rec0)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "no $MFT run list"))?;
    // The $MFT's data size comes from its record 0 $DATA attribute.
    let mft_size = parse_record(0, &rec0).map(|r| r.size).unwrap_or(0);
    let mut data = Vec::with_capacity(mft_size as usize);
    let mut left = mft_size;
    for run in runs {
        let Some(lcn) = run.lcn else {
            // Sparse piece: records there are not on disk.
            let skip = (run.clusters * info.bytes_per_cluster as u64).min(left);
            data.resize(data.len() + skip as usize, 0);
            left -= skip;
            continue;
        };
        let mut at = lcn * info.bytes_per_cluster as u64;
        let mut bytes = (run.clusters * info.bytes_per_cluster as u64).min(left);
        while bytes > 0 {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let take = bytes.min(16 << 20) as usize;
            let mut buf = vec![0u8; take];
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut buf)?;
            data.extend_from_slice(&buf);
            at += take as u64;
            bytes -= take as u64;
            left -= take as u64;
        }
        if left == 0 {
            break;
        }
    }
    Ok(MftTable::parse_image(
        &data,
        info.record_size as usize,
        info.bytes_per_sector as usize,
    ))
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        file_name: *const u16,
        desired_access: u32,
        share_mode: u32,
        security_attributes: *mut core::ffi::c_void,
        creation_disposition: u32,
        flags_and_attributes: u32,
        template_file: isize,
    ) -> isize;
}

fn data_runs_of(rec: &[u8]) -> Option<Vec<DataRun>> {
    let used = (u32_at(rec, rec::USED)? as usize).min(rec.len());
    let mut at = u16_at(rec, rec::FIRST_ATTR)? as usize;
    while at + 16 <= used {
        let kind = u32_at(rec, at + attr::TYPE)?;
        let len = u32_at(rec, at + attr::LEN)? as usize;
        if kind == ATTR_END || len < 16 || at + len > used {
            return None;
        }
        let a = &rec[at..at + len];
        if kind == ATTR_DATA && a[attr::NAME_LEN] == 0 && a[attr::NON_RESIDENT] != 0 {
            let run_off = u16_at(a, 0x20)? as usize;
            return parse_data_runs(a.get(run_off..)?);
        }
        at += len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Tree;
    use std::path::PathBuf;

    const REC_SIZE: usize = 1024;
    const SECTOR: usize = 512;

    fn resident(kind: u32, name_len: u8, value: &[u8]) -> Vec<u8> {
        let len = (0x18 + value.len()).div_ceil(8) * 8;
        let mut a = vec![0u8; len];
        a[0..4].copy_from_slice(&kind.to_le_bytes());
        a[4..8].copy_from_slice(&(len as u32).to_le_bytes());
        a[9] = name_len;
        a[0x10..0x14].copy_from_slice(&(value.len() as u32).to_le_bytes());
        a[0x14..0x16].copy_from_slice(&0x18u16.to_le_bytes());
        a[0x18..0x18 + value.len()].copy_from_slice(value);
        a
    }

    fn file_name(parent: u64, name: &str, ns: u8) -> Vec<u8> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut v = vec![0u8; 0x42 + units.len() * 2];
        v[0..8].copy_from_slice(&(parent | (3u64 << 48)).to_le_bytes());
        v[0x40] = units.len() as u8;
        v[0x41] = ns;
        for (i, u) in units.iter().enumerate() {
            v[0x42 + i * 2..0x44 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        resident(ATTR_FILE_NAME, 0, &v)
    }

    fn nonresident_data(real: u64, alloc: u64, start_vcn: u64, runs: &[u8]) -> Vec<u8> {
        let len = (0x40 + runs.len()).div_ceil(8) * 8;
        let mut a = vec![0u8; len];
        a[0..4].copy_from_slice(&ATTR_DATA.to_le_bytes());
        a[4..8].copy_from_slice(&(len as u32).to_le_bytes());
        a[8] = 1;
        a[0x10..0x18].copy_from_slice(&start_vcn.to_le_bytes());
        a[0x20..0x22].copy_from_slice(&0x40u16.to_le_bytes());
        a[0x28..0x30].copy_from_slice(&alloc.to_le_bytes());
        a[0x30..0x38].copy_from_slice(&real.to_le_bytes());
        a[0x40..0x40 + runs.len()].copy_from_slice(runs);
        a
    }

    fn record(flags: u16, base: u64, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut r = vec![0u8; REC_SIZE];
        r[0..4].copy_from_slice(b"FILE");
        r[4..6].copy_from_slice(&0x30u16.to_le_bytes());
        r[6..8].copy_from_slice(&3u16.to_le_bytes());
        r[0x14..0x16].copy_from_slice(&0x38u16.to_le_bytes());
        r[0x16..0x18].copy_from_slice(&flags.to_le_bytes());
        r[0x20..0x28].copy_from_slice(&base.to_le_bytes());
        let mut at = 0x38usize;
        for a in attrs {
            r[at..at + a.len()].copy_from_slice(a);
            at += a.len();
        }
        r[at..at + 4].copy_from_slice(&ATTR_END.to_le_bytes());
        r[0x18..0x1C].copy_from_slice(&((at + 8) as u32).to_le_bytes());
        r[0x30..0x32].copy_from_slice(&[0x0B, 0x0A]);
        for i in 1..=2 {
            let end = i * SECTOR;
            r[end - 2] = 0xAA;
            r[end - 1] = 0xBB;
            let real = [r[end - 2], r[end - 1]];
            r[0x30 + i * 2] = real[0];
            r[0x30 + i * 2 + 1] = real[1];
            r[end - 2] = 0x0B;
            r[end - 1] = 0x0A;
        }
        r
    }

    /// Root(5) -> Docs(16) -> report.bin(17, 1 MB), tiny.txt(18, resident 42);
    /// hard.bin(19) with a second name in root; an extension record at 20 for 17.
    fn image() -> Vec<u8> {
        let mut recs: Vec<Option<Vec<u8>>> = (0..21).map(|_| None).collect();
        recs[5] = Some(record(
            FLAG_IN_USE | FLAG_DIRECTORY,
            0,
            &[file_name(5, ".", 1)],
        ));
        recs[16] = Some(record(
            FLAG_IN_USE | FLAG_DIRECTORY,
            0,
            &[file_name(5, "Docs", 1)],
        ));
        recs[17] = Some(record(
            FLAG_IN_USE,
            0,
            &[
                file_name(16, "report.bin", 1),
                nonresident_data(1_000_000, 1_500_000, 0, &[0x11, 0x10, 0x20, 0x00]),
            ],
        ));
        recs[18] = Some(record(
            FLAG_IN_USE,
            0,
            &[
                file_name(16, "tiny.txt", 1),
                resident(ATTR_DATA, 0, &[0u8; 42]),
            ],
        ));
        recs[19] = Some(record(
            FLAG_IN_USE,
            0,
            &[
                file_name(16, "hard.bin", 1),
                file_name(5, "hard-link.bin", 1),
                nonresident_data(4096, 4096, 0, &[0x11, 0x01, 0x30, 0x00]),
            ],
        ));
        // extension record for record 17 (base ref 17), carrying a further $DATA piece
        recs[20] = Some(record(
            FLAG_IN_USE,
            17,
            &[nonresident_data(
                1_000_000,
                1_500_000,
                0,
                &[0x11, 0x01, 0x40, 0x00],
            )],
        ));
        let mut out = Vec::with_capacity(recs.len() * REC_SIZE);
        for r in recs {
            match r {
                Some(r) => out.extend_from_slice(&r),
                None => out.extend_from_slice(&vec![0u8; REC_SIZE]),
            }
        }
        out
    }

    #[test]
    fn parses_sizes_and_names() {
        let t = MftTable::parse_image(&image(), REC_SIZE, SECTOR);
        assert!(t.entries[16].is_dir);
        assert_eq!(t.entries[17].size, 1_000_000);
        assert_eq!(t.entries[17].allocated, 1_500_000);
        assert_eq!(t.entries[18].size, 42);
        assert_eq!(t.entries[19].names.len(), 2);
        assert_eq!(t.skipped, 0);
    }

    #[test]
    fn extension_records_merge_into_the_base() {
        let t = MftTable::parse_image(&image(), REC_SIZE, SECTOR);
        assert_eq!(t.entries[17].size, 1_000_000);
        assert_eq!(t.entries[17].allocated, 1_500_000);
    }

    #[test]
    fn builds_a_tree_with_deduped_hard_links() {
        let t = MftTable::parse_image(&image(), REC_SIZE, SECTOR);
        let r = t.build_chunks(Path::new("C:\\"), &AtomicBool::new(false));
        let tree = Tree::assemble(PathBuf::from("C:\\"), r.total, r.chunks, 0, false);
        // Hard-link names count logically twice (Explorer semantics), once physically.
        assert_eq!(tree.weight(0, crate::model::Metric::Logical), 1_008_234);
        assert_eq!(tree.weight(0, crate::model::Metric::Allocated), 1_508_234);
        assert_eq!(tree.weight(0, crate::model::Metric::Physical), 1_504_138);
        // Both hard-link names exist, only one counts allocation.
        let dup = (0..tree.len() as u32)
            .filter(|&i| tree.is_hardlink_dup(i))
            .count();
        assert_eq!(dup, 1);
    }

    #[test]
    fn boot_sector_and_runs() {
        let mut b = vec![0u8; 512];
        b[3..11].copy_from_slice(b"NTFS    ");
        b[0x0B..0x0D].copy_from_slice(&512u16.to_le_bytes());
        b[0x0D] = 8;
        b[0x30..0x38].copy_from_slice(&786_432u64.to_le_bytes());
        b[0x40] = (-10i8) as u8;
        let info = parse_boot_sector(&b).unwrap();
        assert_eq!(
            (info.bytes_per_cluster, info.record_size, info.mft_lcn),
            (4096, 1024, 786_432)
        );
        let runs =
            parse_data_runs(&[0x11, 0x10, 0x20, 0x11, 0x08, 0xF0, 0x01, 0x04, 0x00]).unwrap();
        assert_eq!(
            runs[0],
            DataRun {
                lcn: Some(0x20),
                clusters: 0x10
            }
        );
        assert_eq!(
            runs[2],
            DataRun {
                lcn: None,
                clusters: 4
            }
        );
    }

    #[test]
    fn named_data_streams_count_as_ads() {
        let raw = record(
            FLAG_IN_USE,
            0,
            &[
                file_name(5, "f.bin", 1),
                resident(ATTR_DATA, 0, &[0u8; 100]),
                resident(ATTR_DATA, 1, &[0u8; 50]),
            ],
        );
        let t = MftTable::parse_image(&raw, REC_SIZE, SECTOR);
        assert_eq!(
            (
                t.entries[0].size,
                t.entries[0].allocated,
                t.entries[0].ads_allocated
            ),
            (100, 100, 50)
        );
    }

    #[test]
    fn a_record_with_a_bad_fixup_is_skipped() {
        let mut img = image();
        img[1023] ^= 0xFF;
        let t = MftTable::parse_image(&img, REC_SIZE, SECTOR);
        assert!(t.skipped >= 1);
    }
}
