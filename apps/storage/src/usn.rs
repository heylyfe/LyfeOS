//! Incremental change tracking through a volume's USN change journal.
//!
//! `FSCTL_QUERY_USN_JOURNAL` and `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`
//! (Windows 10 1709+) work on an ordinary folder handle without administrator
//! rights. The journal identifies *which folders changed* since a saved
//! position; folder contents are then re-listed. A journal id change or a
//! position outside `[FirstUsn, NextUsn]` means a gap: rescan instead.
//!
//! Phase-4 hardening: record lengths are validated and 8-byte aligned, V3/V4
//! records are skipped without trusting their layout, names are decoded only
//! when they fit, reads are cancellable, and journal rollover has an explicit
//! state machine with tests.
//!
//! The journal read is read-only. No raw volume handle is opened.

use std::collections::HashSet;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

type Handle = isize;
const INVALID_HANDLE_VALUE: Handle = -1;
const FILE_READ_ATTRIBUTES: u32 = 0x0080;
const FILE_SHARE_ALL: u32 = 0x0007;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

const FSCTL_QUERY_USN_JOURNAL: u32 = 0x0009_00F4;
const FSCTL_READ_UNPRIVILEGED_USN_JOURNAL: u32 = 0x0009_03AB;
const USN_RECORD_V2_HEADER: usize = 60;
const USN_REASON_ANY: u32 = u32::MAX;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct UsnJournalDataV0 {
    usn_journal_id: u64,
    first_usn: i64,
    next_usn: i64,
    lowest_valid_usn: i64,
    max_usn: i64,
    maximum_size: u64,
    allocation_delta: u64,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct ReadUsnJournalDataV1 {
    start_usn: i64,
    reason_mask: u32,
    return_only_on_close: u32,
    timeout: u64,
    bytes_to_wait_for: u64,
    usn_journal_id: u64,
    min_major_version: u16,
    max_major_version: u16,
}

#[repr(C)]
struct UsnRecordV2Header {
    record_length: u32,
    major_version: u16,
    minor_version: u16,
    file_reference: u64,
    parent_reference: u64,
    usn: i64,
    timestamp: i64,
    reason: u32,
    source_info: u32,
    security_id: u32,
    file_attributes: u32,
    file_name_length: u16,
    file_name_offset: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(
        file_name: *const u16,
        desired_access: u32,
        share_mode: u32,
        security_attributes: *mut c_void,
        creation_disposition: u32,
        flags_and_attributes: u32,
        template_file: Handle,
    ) -> Handle;
    fn DeviceIoControl(
        device: Handle,
        code: u32,
        in_buffer: *const c_void,
        in_size: u32,
        out_buffer: *mut c_void,
        out_size: u32,
        returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}

struct VolumeHandle(Handle);

impl Drop for VolumeHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn open(path: &Path) -> Option<VolumeHandle> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_ALL,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            0,
        )
    };
    (h != INVALID_HANDLE_VALUE).then_some(VolumeHandle(h))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Journal {
    pub id: u64,
    pub first: i64,
    pub next: i64,
}

/// Whether a saved journal position can still be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalCheck {
    /// Same journal and the saved position is inside its current range.
    Current { from: i64, next: i64 },
    /// The journal was deleted and recreated (id differs): old positions are meaningless.
    ForeignJournal,
    /// Records before the saved position were dropped: changes were missed.
    RolledOver,
    /// The saved position is ahead of the journal (reset or corrupted state).
    Ahead,
}

pub fn journal_check(now: Journal, saved_id: u64, saved_usn: i64) -> JournalCheck {
    if saved_id != now.id {
        JournalCheck::ForeignJournal
    } else if saved_usn < now.first {
        JournalCheck::RolledOver
    } else if saved_usn > now.next {
        JournalCheck::Ahead
    } else {
        JournalCheck::Current {
            from: saved_usn,
            next: now.next,
        }
    }
}

/// Where the journal of the volume holding `path` stands, or `None` when the
/// volume has no journal / the query is not permitted.
pub fn query(path: &Path) -> Option<Journal> {
    let h = open(path)?;
    let mut data = UsnJournalDataV0::default();
    let mut got = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h.0,
            FSCTL_QUERY_USN_JOURNAL,
            std::ptr::null(),
            0,
            &mut data as *mut _ as *mut c_void,
            std::mem::size_of::<UsnJournalDataV0>() as u32,
            &mut got,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(Journal {
        id: data.usn_journal_id,
        first: data.first_usn,
        next: data.next_usn,
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum UsnError {
    Lost,
    Unreadable,
    Cancelled,
    Corrupt,
}

/// One journal read: parent folders and file references that changed.
#[derive(Debug, Default)]
pub struct UsnChanges {
    pub folders: HashSet<u64>,
    pub files: HashSet<u64>,
    pub next: i64,
    /// Records of a version this reader does not understand (V3/V4): the
    /// caller must not treat the delta as complete.
    pub non_v2: bool,
}

/// Parent folder ids that changed since `from`, and the journal position after
/// reading. `max` bounds the number of distinct folders before giving up.
pub fn changed_folders(
    path: &Path,
    id: u64,
    from: i64,
    max: usize,
    reason_mask: u32,
    cancel: &AtomicBool,
) -> Result<(HashSet<u64>, i64), UsnError> {
    changed_entries(path, id, from, max, reason_mask, cancel).map(|c| (c.folders, c.next))
}

/// Like [`changed_folders`], but also returns the changed file references so a
/// caller can invalidate every hard-link name of a changed file.
pub fn changed_entries(
    path: &Path,
    id: u64,
    from: i64,
    max: usize,
    reason_mask: u32,
    cancel: &AtomicBool,
) -> Result<UsnChanges, UsnError> {
    let h = open(path).ok_or(UsnError::Unreadable)?;
    let now = query(path).ok_or(UsnError::Unreadable)?;
    match journal_check(now, id, from) {
        JournalCheck::Current { .. } => {}
        JournalCheck::ForeignJournal | JournalCheck::RolledOver | JournalCheck::Ahead => {
            return Err(UsnError::Lost)
        }
    }
    let mut req = ReadUsnJournalDataV1 {
        start_usn: from,
        reason_mask,
        return_only_on_close: 0,
        timeout: 0,
        bytes_to_wait_for: 0,
        usn_journal_id: id,
        min_major_version: 2,
        max_major_version: 2,
    };
    let mut buf = vec![0u8; 1 << 16];
    let mut out = UsnChanges::default();
    let mut at = from;
    while at < now.next {
        if cancel.load(Ordering::Relaxed) {
            return Err(UsnError::Cancelled);
        }
        let mut got = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                h.0,
                FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
                &req as *const _ as *const c_void,
                std::mem::size_of::<ReadUsnJournalDataV1>() as u32,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut got,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(match query(path) {
                Some(j) if j.id == id && at >= j.first => UsnError::Unreadable,
                _ => UsnError::Lost,
            });
        }
        let (next, records, malformed) = parse_records_checked(&buf[..got as usize]);
        if malformed {
            return Err(UsnError::Corrupt);
        }
        for r in records {
            if r.major != 2 {
                out.non_v2 = true;
                continue;
            }
            out.folders.insert(r.parent);
            out.files.insert(r.file_reference);
            if out.folders.len() > max || out.files.len() > max.saturating_mul(16).max(4096) {
                return Err(UsnError::Lost);
            }
        }
        if next <= at {
            break;
        }
        at = next;
        req.start_usn = next;
    }
    out.next = at;
    Ok(out)
}

/// Convenience wrapper with the all-reasons mask and no cancellation.
pub fn changed_folders_default(
    path: &Path,
    id: u64,
    from: i64,
    max: usize,
) -> Result<(HashSet<u64>, i64), UsnError> {
    changed_folders(path, id, from, max, USN_REASON_ANY, &AtomicBool::new(false))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsnRecord {
    pub file_reference: u64,
    pub parent: u64,
    pub reason: u32,
    pub major: u16,
    pub name: Option<String>,
}

/// Parses a buffer returned by a USN journal read. The first 8 bytes are the
/// next starting USN; records follow, 8-byte aligned.
pub fn parse_records(buf: &[u8]) -> (i64, Vec<UsnRecord>) {
    let (next, records, _) = parse_records_checked(buf);
    (next, records)
}

/// Like [`parse_records`], but also reports whether the buffer ended with a
/// malformed or truncated record. A caller applying a delta must treat that as
/// an incomplete read, not silently advance past the unparsed tail.
pub fn parse_records_checked(buf: &[u8]) -> (i64, Vec<UsnRecord>, bool) {
    let mut out = Vec::new();
    if buf.len() < 8 {
        return (0, out, true);
    }
    let next = i64::from_le_bytes(buf[..8].try_into().unwrap());
    let mut off = 8usize;
    while off < buf.len() {
        if off + 8 > buf.len() {
            return (next, out, true);
        }
        // Only the first 8 bytes are common to every USN record version.
        let len = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        let major = u16::from_le_bytes([buf[off + 4], buf[off + 5]]);
        if len < 8 || off % 8 != 0 || len % 8 != 0 || off + len > buf.len() {
            return (next, out, true);
        }
        if major != 2 {
            // V3/V4 layout is not interpreted. A placeholder keeps the fact
            // visible so callers can refuse to treat the delta as complete.
            out.push(UsnRecord {
                file_reference: 0,
                parent: 0,
                reason: 0,
                major,
                name: None,
            });
            off += len;
            continue;
        }
        if len < USN_RECORD_V2_HEADER {
            return (next, out, true);
        }
        let rec: UsnRecordV2Header =
            unsafe { std::ptr::read_unaligned(buf.as_ptr().add(off) as *const UsnRecordV2Header) };
        let name_len = rec.file_name_length as usize;
        let name_off = rec.file_name_offset as usize;
        let name = if name_len > 0 && name_off >= USN_RECORD_V2_HEADER && name_off + name_len <= len
        {
            let units: Vec<u16> = buf[off + name_off..off + name_off + name_len]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            Some(String::from_utf16_lossy(&units))
        } else {
            None
        };
        out.push(UsnRecord {
            file_reference: rec.file_reference,
            parent: rec.parent_reference,
            reason: rec.reason,
            major: rec.major_version,
            name,
        });
        off += len;
    }
    (next, out, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(file: u64, parent: u64, reason: u32) -> Vec<u8> {
        let mut b = vec![0u8; 64];
        b[0..4].copy_from_slice(&64u32.to_le_bytes());
        b[4..6].copy_from_slice(&2u16.to_le_bytes());
        b[8..16].copy_from_slice(&file.to_le_bytes());
        b[16..24].copy_from_slice(&parent.to_le_bytes());
        b[40..44].copy_from_slice(&reason.to_le_bytes());
        b
    }

    fn named_record(name: &str) -> Vec<u8> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let len = (USN_RECORD_V2_HEADER + units.len() * 2).div_ceil(8) * 8;
        let mut b = vec![0u8; len];
        b[0..4].copy_from_slice(&(len as u32).to_le_bytes());
        b[4..6].copy_from_slice(&2u16.to_le_bytes());
        b[56..58].copy_from_slice(&((units.len() * 2) as u16).to_le_bytes());
        b[58..60].copy_from_slice(&(USN_RECORD_V2_HEADER as u16).to_le_bytes());
        for (i, u) in units.iter().enumerate() {
            b[USN_RECORD_V2_HEADER + i * 2..USN_RECORD_V2_HEADER + i * 2 + 2]
                .copy_from_slice(&u.to_le_bytes());
        }
        b
    }

    #[test]
    fn parses_next_usn_and_records() {
        let mut buf = 1234i64.to_le_bytes().to_vec();
        buf.extend(record(10, 5, 1));
        buf.extend(record(11, 5, 2));
        let (next, recs) = parse_records(&buf);
        assert_eq!(next, 1234);
        assert_eq!(recs.len(), 2);
        assert_eq!(
            recs[1],
            UsnRecord {
                file_reference: 11,
                parent: 5,
                reason: 2,
                major: 2,
                name: None
            }
        );
    }

    #[test]
    fn decodes_a_name_when_it_fits() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        buf.extend(named_record("hello.txt"));
        let (_, recs) = parse_records(&buf);
        assert_eq!(recs[0].name.as_deref(), Some("hello.txt"));
    }

    #[test]
    fn rejects_a_zero_length_record() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        buf.extend(vec![0u8; 64]);
        let (_, recs) = parse_records(&buf);
        assert!(recs.is_empty());
    }

    #[test]
    fn rejects_a_record_shorter_than_the_header() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        let mut r = record(1, 2, 3);
        r[0..4].copy_from_slice(&16u32.to_le_bytes());
        buf.extend(r);
        assert!(parse_records(&buf).1.is_empty());
    }

    #[test]
    fn rejects_a_record_longer_than_the_buffer() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        let mut r = record(1, 2, 3);
        r[0..4].copy_from_slice(&1024u32.to_le_bytes());
        buf.extend(r);
        assert!(parse_records(&buf).1.is_empty());
    }

    #[test]
    fn rejects_an_unaligned_record() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        buf.push(0); // shift the following record off an 8-byte boundary
        buf.extend(record(1, 2, 3));
        assert!(parse_records(&buf).1.is_empty());
    }

    #[test]
    fn v3_records_are_skipped_without_trusting_their_layout() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        let mut r = record(1, 2, 3);
        r[4..6].copy_from_slice(&3u16.to_le_bytes());
        // Plausible V2 name fields must not be decoded for a V3 record.
        r[56..58].copy_from_slice(&8u16.to_le_bytes());
        r[58..60].copy_from_slice(&60u16.to_le_bytes());
        buf.extend(r);
        let (_, recs) = parse_records(&buf);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].major, 3);
        assert_eq!(recs[0].name, None);
    }

    #[test]
    fn a_v2_record_shorter_than_the_aligned_header_is_malformed() {
        for len in [60u32, 63] {
            let mut buf = 0i64.to_le_bytes().to_vec();
            let mut r = record(1, 2, 3);
            r[0..4].copy_from_slice(&len.to_le_bytes());
            buf.extend(&r[..len as usize]);
            let (_, recs, malformed) = parse_records_checked(&buf);
            assert!(recs.is_empty(), "len {len}");
            assert!(malformed, "len {len}");
        }
    }

    #[test]
    fn parsing_never_panics_on_any_prefix() {
        let mut buf = 99i64.to_le_bytes().to_vec();
        buf.extend(record(1, 2, 3));
        buf.extend(named_record("x.txt"));
        buf.extend(record(4, 5, 6));
        for n in 0..=buf.len() {
            let _ = parse_records_checked(&buf[..n]);
        }
    }

    #[test]
    fn v4_records_are_placeholders_not_v2_fields() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        let mut r = record(1, 2, 3);
        r[4..6].copy_from_slice(&4u16.to_le_bytes());
        buf.extend(r);
        let (_, recs, malformed) = parse_records_checked(&buf);
        assert!(!malformed);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].major, 4);
        assert_eq!((recs[0].file_reference, recs[0].parent), (0, 0));
    }

    #[test]
    fn a_truncated_tail_is_reported_not_skipped() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        buf.extend(record(1, 2, 3));
        buf.extend([0u8; 8]);
        let (_, recs, malformed) = parse_records_checked(&buf);
        assert_eq!(recs.len(), 1);
        assert!(malformed);
    }

    #[test]
    fn a_zero_length_record_is_reported_malformed() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        buf.extend(vec![0u8; 64]);
        let (_, recs, malformed) = parse_records_checked(&buf);
        assert!(recs.is_empty());
        assert!(malformed);
    }

    #[test]
    fn journal_state_machine() {
        let now = Journal {
            id: 7,
            first: 100,
            next: 500,
        };
        assert_eq!(
            journal_check(now, 7, 100),
            JournalCheck::Current {
                from: 100,
                next: 500
            }
        );
        assert_eq!(
            journal_check(now, 7, 400),
            JournalCheck::Current {
                from: 400,
                next: 500
            }
        );
        assert_eq!(journal_check(now, 7, 99), JournalCheck::RolledOver);
        assert_eq!(journal_check(now, 7, 501), JournalCheck::Ahead);
        assert_eq!(journal_check(now, 8, 200), JournalCheck::ForeignJournal);
    }

    /// Reads the real journal position of the temp volume, if permitted. This
    /// is a read-only, non-admin query; it skips itself when the OS refuses.
    #[test]
    fn journal_query_is_non_destructive() {
        let dir = std::env::temp_dir();
        match query(&dir) {
            Some(j) => {
                assert!(j.next >= j.first);
                let _ = changed_folders_default(&dir, j.id, j.next, 1024);
            }
            None => eprintln!("USN journal query not available here; skipped"),
        }
    }
}
