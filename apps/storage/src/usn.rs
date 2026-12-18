//! Incremental change tracking through a volume's USN change journal.
//!
//! `FSCTL_QUERY_USN_JOURNAL` and `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`
//! (Windows 10 1709+) work on an ordinary folder handle without administrator
//! rights. The journal identifies *which folders changed* since a saved
//! position; folder contents are then re-listed. A journal id change or a
//! position below `FirstUsn` means a gap: rescan instead.
//!
//! The journal read is read-only. No raw volume handle is opened.

use std::collections::HashSet;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

type Handle = isize;
const INVALID_HANDLE_VALUE: Handle = -1;
const FILE_READ_ATTRIBUTES: u32 = 0x0080;
const FILE_SHARE_ALL: u32 = 0x0007;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

const FSCTL_QUERY_USN_JOURNAL: u32 = 0x0009_00F4;
const FSCTL_READ_UNPRIVILEGED_USN_JOURNAL: u32 = 0x0009_03AB;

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
}

/// Parent folder ids that changed since `from`, and the journal position after
/// reading. `max` bounds the number of distinct folders before giving up.
pub fn changed_folders(
    path: &Path,
    id: u64,
    from: i64,
    max: usize,
) -> Result<(HashSet<u64>, i64), UsnError> {
    let h = open(path).ok_or(UsnError::Unreadable)?;
    let now = query(path).ok_or(UsnError::Unreadable)?;
    if now.id != id || from < now.first || from > now.next {
        return Err(UsnError::Lost);
    }
    let mut req = ReadUsnJournalDataV1 {
        start_usn: from,
        reason_mask: u32::MAX,
        return_only_on_close: 0,
        timeout: 0,
        bytes_to_wait_for: 0,
        usn_journal_id: id,
        min_major_version: 2,
        max_major_version: 2,
    };
    let mut buf = vec![0u8; 1 << 16];
    let mut folders = HashSet::new();
    let mut at = from;
    while at < now.next {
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
        let (next, records) = parse_records(&buf[..got as usize]);
        for r in records {
            folders.insert(r.parent);
            if folders.len() > max {
                return Err(UsnError::Lost);
            }
        }
        if next <= at {
            break;
        }
        at = next;
        req.start_usn = next;
    }
    Ok((folders, at))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsnRecord {
    pub file_reference: u64,
    pub parent: u64,
    pub reason: u32,
}

/// Parses a buffer returned by a USN journal read. The first 8 bytes are the
/// next starting USN; records follow, 8-byte aligned.
pub fn parse_records(buf: &[u8]) -> (i64, Vec<UsnRecord>) {
    let mut out = Vec::new();
    if buf.len() < 8 {
        return (0, out);
    }
    let next = i64::from_le_bytes(buf[..8].try_into().unwrap());
    let mut off = 8usize;
    while off + std::mem::size_of::<UsnRecordV2Header>() <= buf.len() {
        let rec: UsnRecordV2Header =
            unsafe { std::ptr::read_unaligned(buf.as_ptr().add(off) as *const UsnRecordV2Header) };
        if rec.record_length == 0 || off + rec.record_length as usize > buf.len() {
            break;
        }
        if rec.major_version == 2 {
            out.push(UsnRecord {
                file_reference: rec.file_reference,
                parent: rec.parent_reference,
                reason: rec.reason,
            });
        }
        off += rec.record_length as usize;
    }
    (next, out)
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
                reason: 2
            }
        );
    }

    #[test]
    fn rejects_a_zero_length_record() {
        let mut buf = 0i64.to_le_bytes().to_vec();
        buf.extend(vec![0u8; 64]);
        let (_, recs) = parse_records(&buf);
        assert!(recs.is_empty());
    }

    /// Reads the real journal position of the temp volume, if permitted. This
    /// is a read-only, non-admin query; it skips itself when the OS refuses.
    #[test]
    fn journal_query_is_non_destructive() {
        let dir = std::env::temp_dir();
        match query(&dir) {
            Some(j) => {
                assert!(j.next >= j.first);
                let _ = changed_folders(&dir, j.id, j.next, 1024);
            }
            None => eprintln!("USN journal query not available here; skipped"),
        }
    }
}
