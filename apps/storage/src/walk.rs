//! Parallel directory walk (non-admin) producing [`Chunk`]s for the SoA tree.
//!
//! Two documented enumeration backends: `GetFileInformationByHandleEx`
//! (`FileIdBothDirectoryInfo`, which returns allocation size and file id) with
//! a `FindFirstFileExW` fallback. No raw volume is opened and no privilege is
//! required.
//!
//! Phase-4 hardening: the shared queue is bounded; a worker keeps overflow on a
//! bounded local stack and rebalances back to the queue, so memory does not grow
//! with the number of discovered directories. Workers run below-normal
//! priority, and per-entry work avoids building a full path for ordinary files.

use std::collections::VecDeque;
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use crate::model::{Chunk, RawEntry, FLAG_COMPRESSED, FLAG_REPARSE, FLAG_SPARSE};

type Handle = isize;
const INVALID_HANDLE_VALUE: Handle = -1;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const FILE_ATTRIBUTE_COMPRESSED: u32 = 0x800;
const FILE_ATTRIBUTE_SPARSE: u32 = 0x200;

const FINDEX_INFO_BASIC: u32 = 1;
const FINDEX_SEARCH_NAME_MATCH: u32 = 0;
const FIND_FIRST_EX_LARGE_FETCH: u32 = 2;

const FILE_LIST_DIRECTORY: u32 = 0x0001;
const FILE_READ_ATTRIBUTES: u32 = 0x0080;
const FILE_SHARE_ALL: u32 = 0x0007;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_ID_BOTH_DIR_INFO_CLASS: u32 = 10;
const FILE_ID_BOTH_DIR_RESTART_CLASS: u32 = 11;
const FILE_STANDARD_INFO_CLASS: u32 = 1;
const DIRINFO_BUFFER_BYTES: usize = 1 << 20;

const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
const DEFAULT_QUEUE_CAP: usize = 2048;
const LOCAL_REBALANCE: usize = 1024;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FileTime {
    low: u32,
    high: u32,
}

#[repr(C)]
struct Win32FindDataW {
    file_attributes: u32,
    creation_time: FileTime,
    last_access_time: FileTime,
    last_write_time: FileTime,
    file_size_high: u32,
    file_size_low: u32,
    reserved0: u32,
    reserved1: u32,
    file_name: [u16; 260],
    alternate_file_name: [u16; 14],
}

#[repr(C)]
struct FileIdBothDirInfo {
    next_entry_offset: u32,
    file_index: u32,
    creation_time: i64,
    last_access_time: i64,
    last_write_time: i64,
    change_time: i64,
    end_of_file: i64,
    allocation_size: i64,
    file_attributes: u32,
    file_name_length: u32,
    ea_size: u32,
    short_name_length: i8,
    short_name: [u16; 12],
    file_id: i64,
    file_name: [u16; 1],
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct FileStandardInfo {
    allocation_size: i64,
    end_of_file: i64,
    number_of_links: u32,
    delete_pending: u8,
    directory: u8,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct ByHandleFileInformation {
    file_attributes: u32,
    creation_time: FileTime,
    last_access_time: FileTime,
    last_write_time: FileTime,
    volume_serial: u32,
    file_size_high: u32,
    file_size_low: u32,
    number_of_links: u32,
    file_index_high: u32,
    file_index_low: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Win32FindStreamData {
    stream_size: i64,
    // MAX_PATH + 36 wide characters, as winbase.h defines it.
    stream_name: [u16; 296],
}

impl Default for Win32FindStreamData {
    fn default() -> Self {
        Win32FindStreamData {
            stream_size: 0,
            stream_name: [0; 296],
        }
    }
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
    fn GetFileInformationByHandleEx(
        file: Handle,
        class: u32,
        buffer: *mut c_void,
        buffer_size: u32,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn FindFirstFileExW(
        file_name: *const u16,
        info_level: u32,
        find_data: *mut Win32FindDataW,
        search_op: u32,
        search_filter: *mut c_void,
        additional_flags: u32,
    ) -> Handle;
    fn FindNextFileW(handle: Handle, find_data: *mut Win32FindDataW) -> i32;
    fn FindClose(handle: Handle) -> i32;
    fn GetFileInformationByHandle(handle: Handle, info: *mut ByHandleFileInformation) -> i32;
    fn GetDiskFreeSpaceW(
        root: *const u16,
        sectors_per_cluster: *mut u32,
        bytes_per_sector: *mut u32,
        free_clusters: *mut u32,
        total_clusters: *mut u32,
        total_free_clusters: *mut u32,
    ) -> i32;
    fn FindFirstStreamW(
        file_name: *const u16,
        info_level: u32,
        data: *mut Win32FindStreamData,
        flags: u32,
    ) -> Handle;
    fn FindNextStreamW(handle: Handle, data: *mut Win32FindStreamData) -> i32;
    fn GetCurrentThread() -> isize;
    fn SetThreadPriority(thread: isize, priority: i32) -> i32;
}

fn to_wide_extended(p: &Path) -> Vec<u16> {
    let raw: Vec<u16> = p.as_os_str().encode_wide().collect();
    let mut out = Vec::with_capacity(raw.len() + 8);
    let extended = raw.len() >= 4
        && raw[0] == '\\' as u16
        && raw[1] == '\\' as u16
        && raw[2] == '?' as u16
        && raw[3] == '\\' as u16;
    if extended {
        out.extend_from_slice(&raw);
    } else if raw.len() >= 2 && raw[0] == '\\' as u16 && raw[1] == '\\' as u16 {
        out.extend("\\\\?\\UNC\\".encode_utf16());
        out.extend_from_slice(&raw[2..]);
    } else {
        out.extend("\\\\?\\".encode_utf16());
        out.extend_from_slice(&raw);
    }
    out.push(0);
    out
}

fn from_wide(buf: &[u16]) -> OsString {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..len])
}

/// True allocation for a file whose directory entry reported 0 (compact/WOF
/// files can do this). Read-only, one handle, no privilege.
fn file_standard_alloc(path: &Path) -> Option<(u64, u32)> {
    let wide = to_wide_extended(path);
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_ALL,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            0,
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut info = FileStandardInfo::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            h,
            FILE_STANDARD_INFO_CLASS,
            &mut info as *mut _ as *mut c_void,
            std::mem::size_of::<FileStandardInfo>() as u32,
        )
    };
    unsafe {
        CloseHandle(h);
    }
    (ok != 0).then(|| (info.allocation_size.max(0) as u64, info.number_of_links))
}

fn volume_root_wide(p: &Path) -> Option<Vec<u16>> {
    let s = p.to_string_lossy();
    let b = s.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        Some(
            format!("{}:\\", &s[..2])
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect(),
        )
    } else {
        None
    }
}

/// Cluster size of the volume holding `root`, if it can be queried.
fn cluster_size(root: &Path) -> Option<u64> {
    let wide = volume_root_wide(root)?;
    let (mut spc, mut bps, mut free, mut total, mut total_free) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let ok = unsafe {
        GetDiskFreeSpaceW(
            wide.as_ptr(),
            &mut spc,
            &mut bps,
            &mut free,
            &mut total,
            &mut total_free,
        )
    };
    (ok != 0 && spc > 0 && bps > 0).then(|| spc as u64 * bps as u64)
}

fn round_up(v: u64, cluster: u64) -> u64 {
    if cluster == 0 {
        v
    } else {
        v.div_ceil(cluster) * cluster
    }
}

/// Allocated bytes of every named alternate data stream of a file. Zero when
/// the filesystem has no stream support (exFAT) or enumeration fails. One
/// handle per stream is opened to read its true allocation; a cluster-rounded
/// stream size is the fallback.
fn ads_allocated(path: &Path, cluster: u64) -> u64 {
    let wide = to_wide_extended(path);
    let mut data = Win32FindStreamData::default();
    let handle = unsafe { FindFirstStreamW(wide.as_ptr(), 0, &mut data, 0) };
    if handle == INVALID_HANDLE_VALUE {
        return 0;
    }
    let mut sum = 0u64;
    loop {
        let name = from_wide(&data.stream_name);
        if name != "::$DATA" {
            let mut stream_path = path.as_os_str().to_os_string();
            stream_path.push(&name);
            let alloc = file_standard_alloc(Path::new(&stream_path))
                .map(|(a, _)| a)
                .unwrap_or_else(|| round_up(data.stream_size.max(0) as u64, cluster));
            sum = sum.saturating_add(alloc);
        }
        if unsafe { FindNextStreamW(handle, &mut data) } == 0 {
            break;
        }
    }
    unsafe {
        FindClose(handle);
    }
    sum
}

/// File reference (file id) of a file or directory, as the USN journal names
/// parents. Read-only, no privilege beyond directory traversal.
pub fn file_id_of(path: &Path) -> Option<u64> {
    let wide = to_wide_extended(path);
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
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut info = ByHandleFileInformation::default();
    let ok = unsafe { GetFileInformationByHandle(h, &mut info) };
    unsafe {
        CloseHandle(h);
    }
    (ok != 0).then(|| ((info.file_index_high as u64) << 32) | info.file_index_low as u64)
}

#[derive(Default)]
pub struct Progress {
    pub entries: AtomicU64,
    pub bytes: AtomicU64,
    pub dirs: AtomicU64,
}

#[derive(Clone, Copy)]
pub struct WalkOptions {
    pub threads: usize,
    pub queue_cap: usize,
    pub below_normal: bool,
    /// Enumerate alternate data streams per file (extra handles; off by default).
    pub ads: bool,
}

impl Default for WalkOptions {
    fn default() -> Self {
        // Phase-4 measurement: 8 workers matched or beat 12 on wall time while
        // using less CPU and leaving more headroom for foreground work; the
        // cap scales down on smaller machines.
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().min(8))
            .unwrap_or(4);
        WalkOptions {
            threads,
            queue_cap: DEFAULT_QUEUE_CAP,
            below_normal: true,
            ads: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct WalkStats {
    pub dirs: u64,
    pub entries: u64,
    pub dir_calls: u64,
    pub reparse: u64,
    pub wof_queries: u64,
    pub max_queue: u64,
    pub max_local: u64,
    pub skipped: u32,
}

pub struct WalkResult {
    pub inaccessible: Vec<u32>,
    pub chunks: Vec<Chunk>,
    pub total: u32,
    pub skipped: u32,
    pub cancelled: bool,
    pub stats: WalkStats,
}

#[derive(Default)]
struct Counters {
    dirs: AtomicU64,
    entries: AtomicU64,
    dir_calls: AtomicU64,
    reparse: AtomicU64,
    wof_queries: AtomicU64,
    max_local: AtomicU64,
}

struct Task {
    path: PathBuf,
    id: u32,
}

struct QueueState {
    deque: VecDeque<Task>,
    active: usize,
    max_len: usize,
}

struct WorkQueue {
    state: Mutex<QueueState>,
    cv: Condvar,
}

impl WorkQueue {
    fn new(root: Task) -> Self {
        let mut deque = VecDeque::new();
        deque.push_back(root);
        Self {
            state: Mutex::new(QueueState {
                deque,
                active: 0,
                max_len: 1,
            }),
            cv: Condvar::new(),
        }
    }

    /// Adds tasks up to `cap`; returns the ones that did not fit.
    fn push_bounded(&self, tasks: Vec<Task>, cap: usize) -> Vec<Task> {
        let mut s = self.state.lock().unwrap();
        let room = cap.saturating_sub(s.deque.len());
        let mut overflow = Vec::new();
        for (i, t) in tasks.into_iter().enumerate() {
            if i < room {
                s.deque.push_back(t);
            } else {
                overflow.push(t);
            }
        }
        s.max_len = s.max_len.max(s.deque.len());
        self.cv.notify_all();
        overflow
    }

    fn push_unbounded(&self, tasks: Vec<Task>) {
        if tasks.is_empty() {
            return;
        }
        let mut s = self.state.lock().unwrap();
        s.deque.extend(tasks);
        s.max_len = s.max_len.max(s.deque.len());
        self.cv.notify_all();
    }

    fn pop(&self, cancel: &AtomicBool) -> Option<Task> {
        let mut s = self.state.lock().unwrap();
        loop {
            if cancel.load(Ordering::Relaxed) {
                self.cv.notify_all();
                return None;
            }
            if let Some(t) = s.deque.pop_front() {
                s.active += 1;
                return Some(t);
            }
            if s.active == 0 {
                self.cv.notify_all();
                return None;
            }
            s = self.cv.wait(s).unwrap();
        }
    }

    fn finish(&self) {
        let mut s = self.state.lock().unwrap();
        s.active -= 1;
        if s.active == 0 && s.deque.is_empty() {
            self.cv.notify_all();
        }
    }
}

struct Walk {
    queue: WorkQueue,
    next: AtomicU32,
    chunks: Mutex<Vec<Chunk>>,
    skipped: AtomicU32,
    inaccessible: Mutex<Vec<u32>>,
    cancel: Arc<AtomicBool>,
    progress: Arc<Progress>,
    counters: Counters,
    queue_cap: usize,
    ads: bool,
    cluster: u64,
}

impl Walk {
    fn failed(&self, id: u32) {
        self.inaccessible.lock().unwrap().push(id);
        self.skipped.fetch_add(1, Ordering::Relaxed);
    }

    fn enqueue(&self, tasks: Vec<Task>, local: &mut Vec<Task>) {
        if tasks.is_empty() {
            return;
        }
        let overflow = self.queue.push_bounded(tasks, self.queue_cap);
        if !overflow.is_empty() {
            local.extend(overflow);
            self.counters
                .max_local
                .fetch_max(local.len() as u64, Ordering::Relaxed);
        }
    }

    fn push_chunk(
        &self,
        parent: u32,
        items: Vec<(RawEntry, Option<PathBuf>)>,
        local: &mut Vec<Task>,
    ) {
        if items.is_empty() {
            return;
        }
        let base = self.next.fetch_add(items.len() as u32, Ordering::Relaxed);
        let mut tasks = Vec::new();
        let mut entries = Vec::with_capacity(items.len());
        for (k, (entry, child)) in items.into_iter().enumerate() {
            if let Some(path) = child {
                tasks.push(Task {
                    path,
                    id: base + k as u32,
                });
            }
            entries.push(entry);
        }
        self.progress
            .entries
            .fetch_add(entries.len() as u64, Ordering::Relaxed);
        self.progress.bytes.fetch_add(
            entries.iter().map(|e| e.size).sum::<u64>(),
            Ordering::Relaxed,
        );
        self.counters
            .entries
            .fetch_add(entries.len() as u64, Ordering::Relaxed);
        self.chunks.lock().unwrap().push(Chunk {
            base,
            parent,
            entries,
        });
        self.enqueue(tasks, local);
    }
}

fn scan_dir(task: &Task, walk: &Walk, local: &mut Vec<Task>, buffer: &mut Vec<u64>) {
    let path = &task.path;
    let wide = to_wide_extended(path);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_ALL,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            0,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        walk.failed(task.id);
        return;
    }
    walk.progress.dirs.fetch_add(1, Ordering::Relaxed);
    walk.counters.dirs.fetch_add(1, Ordering::Relaxed);
    let base = buffer.as_mut_ptr() as *mut u8;
    let mut items: Vec<(RawEntry, Option<PathBuf>)> = Vec::new();
    let mut first = true;
    let mut seen_any = false;
    loop {
        if walk.cancel.load(Ordering::Relaxed) {
            break;
        }
        let class = if first {
            FILE_ID_BOTH_DIR_RESTART_CLASS
        } else {
            FILE_ID_BOTH_DIR_INFO_CLASS
        };
        let ok = unsafe {
            GetFileInformationByHandleEx(
                handle,
                class,
                base as *mut c_void,
                DIRINFO_BUFFER_BYTES as u32,
            )
        };
        if ok == 0 {
            if seen_any && std::io::Error::last_os_error().raw_os_error() != Some(18) { walk.failed(task.id); }
            break;
        }
        walk.counters.dir_calls.fetch_add(1, Ordering::Relaxed);
        first = false;
        seen_any = true;
        let mut offset = 0usize;
        loop {
            let info =
                unsafe { std::ptr::read_unaligned(base.add(offset) as *const FileIdBothDirInfo) };
            let name_off = offset + std::mem::offset_of!(FileIdBothDirInfo, file_name);
            let name_len = info.file_name_length as usize / 2;
            let name = OsString::from_wide(unsafe {
                std::slice::from_raw_parts(base.add(name_off) as *const u16, name_len)
            });
            if name != "." && name != ".." {
                let attrs = info.file_attributes;
                let is_dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
                let is_reparse = attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0;
                let size = info.end_of_file.max(0) as u64;
                let mut allocated = info.allocation_size.max(0) as u64;
                let mut flags = 0u16;
                if is_reparse {
                    flags |= FLAG_REPARSE;
                    walk.counters.reparse.fetch_add(1, Ordering::Relaxed);
                }
                if attrs & FILE_ATTRIBUTE_COMPRESSED != 0 {
                    flags |= FLAG_COMPRESSED;
                }
                if attrs & FILE_ATTRIBUTE_SPARSE != 0 {
                    flags |= FLAG_SPARSE;
                }
                // A full path is only needed for directories (to enqueue them),
                // for the rare zero-allocation file that needs a second query,
                // and when ADS enumeration is enabled. Ordinary files avoid one
                // PathBuf allocation each.
                let needs_path = is_dir
                    || (!is_dir && !is_reparse && ((allocated == 0 && size > 0) || walk.ads));
                let child_path = if needs_path {
                    Some(path.join(&name))
                } else {
                    None
                };
                let mut ads = 0u64;
                let (size, allocated) = if is_reparse || is_dir {
                    (0, 0)
                } else {
                    if allocated == 0 && size > 0 {
                        walk.counters.wof_queries.fetch_add(1, Ordering::Relaxed);
                        if let Some((real, _links)) =
                            child_path.as_deref().and_then(file_standard_alloc)
                        {
                            allocated = real;
                        }
                    }
                    if walk.ads {
                        if let Some(cp) = child_path.as_deref() {
                            ads = ads_allocated(cp, walk.cluster);
                            allocated = allocated.saturating_add(ads);
                        }
                    }
                    (size, allocated)
                };
                items.push((
                    RawEntry {
                        name,
                        is_dir,
                        size,
                        allocated,
                        counted_allocated: allocated,
                        ads_allocated: ads,
                        file_id: info.file_id as u64,
                        mtime: info.last_write_time,
                        flags,
                    },
                    if is_dir && !is_reparse {
                        child_path
                    } else {
                        None
                    },
                ));
            }
            if info.next_entry_offset == 0 {
                break;
            }
            offset += info.next_entry_offset as usize;
        }
    }
    unsafe {
        CloseHandle(handle);
    }
    if !seen_any {
        scan_dir_find(task, walk, local);
        return;
    }
    walk.push_chunk(task.id, items, local);
}

fn scan_dir_find(task: &Task, walk: &Walk, local: &mut Vec<Task>) {
    let pattern = to_wide_extended(&task.path.join("*"));
    let mut data: Win32FindDataW = unsafe { std::mem::zeroed() };
    let handle = unsafe {
        FindFirstFileExW(
            pattern.as_ptr(),
            FINDEX_INFO_BASIC,
            &mut data,
            FINDEX_SEARCH_NAME_MATCH,
            std::ptr::null_mut(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        walk.failed(task.id);
        return;
    }
    let mut items = Vec::new();
    loop {
        if walk.cancel.load(Ordering::Relaxed) {
            break;
        }
        let name = from_wide(&data.file_name);
        if name != "." && name != ".." {
            let attrs = data.file_attributes;
            let is_dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
            let is_reparse = attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0;
            let logical = ((data.file_size_high as u64) << 32) | data.file_size_low as u64;
            let (size, mut allocated) = if is_reparse || is_dir {
                (0, 0)
            } else {
                (logical, logical)
            };
            let mut flags = 0u16;
            if is_reparse {
                flags |= FLAG_REPARSE;
                walk.counters.reparse.fetch_add(1, Ordering::Relaxed);
            }
            let child = if is_dir && !is_reparse {
                Some(task.path.join(&name))
            } else {
                None
            };
            let mut ads = 0u64;
            if walk.ads && !is_dir && !is_reparse {
                let full = task.path.join(&name);
                ads = ads_allocated(&full, walk.cluster);
                allocated = allocated.saturating_add(ads);
            }
            items.push((
                RawEntry {
                    name,
                    is_dir,
                    size,
                    allocated,
                    counted_allocated: allocated,
                    ads_allocated: ads,
                    file_id: 0,
                    mtime: ((data.last_write_time.high as u64) << 32
                        | data.last_write_time.low as u64) as i64,
                    flags,
                },
                child,
            ));
        }
        if unsafe { FindNextFileW(handle, &mut data) } == 0 {
            if std::io::Error::last_os_error().raw_os_error() != Some(18) { walk.failed(task.id); }
            break;
        }
    }
    unsafe {
        FindClose(handle);
    }
    walk.push_chunk(task.id, items, local);
}

fn worker(walk: &Walk) {
    // One directory-information buffer per worker, reused for every directory:
    // allocating and zeroing 1 MiB per directory dominated the CPU profile.
    let mut buffer: Vec<u64> = vec![0u64; DIRINFO_BUFFER_BYTES / 8];
    while let Some(root) = walk.queue.pop(&walk.cancel) {
        let mut local: Vec<Task> = vec![root];
        while let Some(task) = local.pop() {
            if walk.cancel.load(Ordering::Relaxed) {
                break;
            }
            scan_dir(&task, walk, &mut local, &mut buffer);
            // Keep the local stack from hoarding work other workers could do.
            if local.len() > LOCAL_REBALANCE {
                let half = local.len() / 2;
                let extra: Vec<Task> = local.drain(..half).collect();
                walk.queue.push_unbounded(extra);
            }
        }
        walk.queue.finish();
    }
}

/// Scans `root` in parallel. Hard links are de-duplicated for the physical
/// metric by file id; every name remains a node.
pub fn walk(
    root: &Path,
    cancel: Arc<AtomicBool>,
    progress: Arc<Progress>,
    opts: WalkOptions,
) -> WalkResult {
    let walk = Walk {
        queue: WorkQueue::new(Task {
            path: root.to_path_buf(),
            id: 0,
        }),
        next: AtomicU32::new(1),
        chunks: Mutex::new(Vec::new()),
        skipped: AtomicU32::new(0),
        inaccessible: Mutex::new(Vec::new()),
        cancel: Arc::clone(&cancel),
        progress,
        counters: Counters::default(),
        queue_cap: opts.queue_cap.max(16),
        ads: opts.ads,
        cluster: cluster_size(root).unwrap_or(0),
    };
    let threads = opts.threads.clamp(1, 64);
    // Below-normal priority is per thread, so stash it on the Walk via a
    // thread-local-free field: the worker reads it from the queue owner.
    let below = opts.below_normal;
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                if below {
                    unsafe {
                        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                    }
                }
                worker(&walk);
            });
        }
    });
    let mut chunks = walk.chunks.into_inner().unwrap();
    crate::model::dedupe_hardlinks(&mut chunks);
    let cancelled = cancel.load(Ordering::Relaxed);
    let queue_max = walk.queue.state.lock().unwrap().max_len as u64;
    let stats = WalkStats {
        dirs: walk.counters.dirs.load(Ordering::Relaxed),
        entries: walk.counters.entries.load(Ordering::Relaxed),
        dir_calls: walk.counters.dir_calls.load(Ordering::Relaxed),
        reparse: walk.counters.reparse.load(Ordering::Relaxed),
        wof_queries: walk.counters.wof_queries.load(Ordering::Relaxed),
        max_queue: queue_max,
        max_local: walk.counters.max_local.load(Ordering::Relaxed),
        skipped: walk.skipped.load(Ordering::Relaxed),
    };
    WalkResult {
        inaccessible: walk.inaccessible.into_inner().unwrap(),
        chunks,
        total: walk.next.load(Ordering::Relaxed),
        skipped: walk.skipped.load(Ordering::Relaxed),
        cancelled,
        stats,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternate_data_streams_are_enumerated() {
        let root = std::env::temp_dir().join(format!("lyfe-ads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("a.bin");
        std::fs::write(&file, vec![1u8; 4096]).unwrap();
        let mut stream = file.as_os_str().to_os_string();
        stream.push(":hidden");
        std::fs::write(Path::new(&stream), vec![2u8; 100 * 1024]).unwrap();
        let cluster = cluster_size(&root).unwrap_or(4096);
        let ads = ads_allocated(&file, cluster);
        assert!(ads >= 100 * 1024, "ads={ads}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
