//! Background transfers. Indices are zero-based, counts refer to regular files.
//! Poll the receiver with try_recv on the UI thread. Dropping the handle detaches.
#![allow(dead_code)]

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    thread::{self, JoinHandle},
};

use crate::undo::{identity_of, is_cross_volume, manifest_of, move_non_replacing, Identity};

const CHUNK: usize = 256 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPolicy {
    Skip,
    Rename,
    Replace,
}
pub struct Job {
    pub sources: Vec<PathBuf>,
    pub dest_dir: PathBuf,
    pub policy: ConflictPolicy,
    pub is_move: bool,
}
#[derive(Clone, Debug, Default)]
pub struct ConflictReport {
    pub files: Vec<(PathBuf, Outcome)>,
}
#[derive(Clone, Debug)]
pub enum Outcome {
    Copied(PathBuf),
    RenamedTo(PathBuf),
    Skipped,
    Failed(String),
}
/// A transfer that committed, with the destination identity captured at
/// commit time on the worker thread. Capturing later (after the whole job
/// joins) could record a user replacement made while a later file was still
/// transferring, authorizing its own deletion by undo.
#[derive(Clone, Debug)]
pub struct Committed {
    pub src: PathBuf,
    pub dst: PathBuf,
    pub identity: Identity,
    /// Relative-path identities when a whole directory moved as one unit.
    pub manifest: Option<Vec<(PathBuf, Identity)>>,
}

#[derive(Debug)]
pub enum Progress {
    FileStarted {
        index: usize,
        total: usize,
        name: String,
    },
    Bytes {
        files_done: usize,
        files_total: usize,
        bytes_done: u64,
        bytes_total: u64,
    },
    FileDone {
        index: usize,
        committed: Option<Committed>,
    },
    Completed {
        report: ConflictReport,
    },
    Failed {
        index: usize,
        name: String,
        error: String,
    },
    Cancelled {
        files_done: usize,
        report: ConflictReport,
    },
}
#[derive(Clone, Default)]
pub struct CancellationToken(Arc<AtomicBool>);
impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed)
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    fn check(&self) -> io::Result<()> {
        if self.is_cancelled() {
            Err(io::ErrorKind::Interrupted.into())
        } else {
            Ok(())
        }
    }
}

fn same_volume(src: &Path, dir: &Path) -> bool {
    src.components().next() == dir.components().next()
}

#[cfg(test)]
static MOVE_HOOK: std::sync::Mutex<Vec<(PathBuf, u8)>> = std::sync::Mutex::new(Vec::new());

/// The engine works with canonicalized verbatim paths; normalize both sides
/// of the hook comparison through the (existing) parent directory.
#[cfg(test)]
fn normalize_test_path(p: &Path) -> PathBuf {
    match (p.parent(), p.file_name()) {
        (Some(parent), Some(name)) => fs::canonicalize(parent)
            .map(|c| c.join(name))
            .unwrap_or_else(|_| p.to_path_buf()),
        _ => p.to_path_buf(),
    }
}

/// Arms the boundary hook for one exact destination path. Fires once,
/// immediately before the same-volume move, only when the move's
/// destination matches; per-path entries keep concurrent tests isolated.
/// 1 = foreign file, 2 = foreign non-empty directory.
#[cfg(test)]
fn arm_move_hook(dest: PathBuf, mode: u8) {
    let dest = normalize_test_path(&dest);
    let mut guard = MOVE_HOOK.lock().unwrap();
    guard.retain(|(target, _)| target.as_path() != dest.as_path());
    guard.push((dest, mode));
}

#[cfg(test)]
fn fire_move_hook(dest: &Path) {
    let dest = normalize_test_path(dest);
    let dest = dest.as_path();
    let mode = {
        let mut guard = MOVE_HOOK.lock().unwrap();
        match guard
            .iter()
            .position(|(target, _)| target.as_path() == dest)
        {
            Some(i) => Some(guard.remove(i).1),
            None => None,
        }
    };
    match mode {
        Some(1) => {
            let _ = fs::remove_dir_all(dest);
            let _ = fs::remove_file(dest);
            fs::write(dest, b"foreign").unwrap();
        }
        Some(2) => {
            let _ = fs::remove_file(dest);
            let _ = fs::remove_dir_all(dest);
            fs::create_dir(dest).unwrap();
            fs::write(dest.join("foreign.txt"), b"foreign").unwrap();
        }
        _ => {}
    }
}

/// The handle always returns the (possibly partial) report; never join on the UI thread.
pub fn start_job(
    job: Job,
    cancel: CancellationToken,
) -> (JoinHandle<Option<ConflictReport>>, Receiver<Progress>) {
    spawn(job, cancel, same_volume)
}
fn spawn(
    job: Job,
    cancel: CancellationToken,
    volume: fn(&Path, &Path) -> bool,
) -> (JoinHandle<Option<ConflictReport>>, Receiver<Progress>) {
    let (tx, rx) = mpsc::channel();
    let h = thread::spawn(move || {
        let mut w = Worker {
            tx,
            cancel,
            volume,
            policy: job.policy,
            moving: job.is_move,
            total: 0,
            size: 0,
            bytes: 0,
            report: ConflictReport::default(),
            current: job.dest_dir.clone(),
        };
        let result = w.run(job);
        if let Err(ref error) = result {
            if !(error.kind() == io::ErrorKind::Interrupted && w.cancel.is_cancelled()) {
                let index = w.report.files.len();
                w.report
                    .files
                    .push((w.current.clone(), Outcome::Failed(error.to_string())));
                let _ = w.tx.send(Progress::Failed {
                    index,
                    name: w.current.display().to_string(),
                    error: error.to_string(),
                });
                return Some(w.report);
            }
        }
        let terminal = match result {
            Ok(()) => Progress::Completed {
                report: w.report.clone(),
            },
            Err(_) => Progress::Cancelled {
                files_done: w.report.files.len(),
                report: w.report.clone(),
            },
        };
        let _ = w.tx.send(terminal);
        // Always hand the (possibly partial) report to the joiner so completed
        // transfers are never lost on cancel or failure.
        Some(w.report)
    });
    (h, rx)
}

fn subtree_len(e: &Entry) -> u64 {
    match &e.children {
        Some(children) => children.iter().map(subtree_len).sum(),
        None => e.len,
    }
}

fn subtree_files(e: &Entry) -> usize {
    match &e.children {
        Some(children) => children.iter().map(subtree_files).sum(),
        None => 1,
    }
}

struct Worker {
    tx: Sender<Progress>,
    cancel: CancellationToken,
    volume: fn(&Path, &Path) -> bool,
    policy: ConflictPolicy,
    moving: bool,
    total: usize,
    size: u64,
    bytes: u64,
    report: ConflictReport,
    current: PathBuf,
}
struct Entry {
    src: PathBuf,
    len: u64,
    children: Option<Vec<Entry>>,
}

fn metadata(p: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        r => r.map(Some),
    }
}
fn reject_link(m: &fs::Metadata) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("Reparse points are unsupported"));
        }
    }
    if m.is_symlink() {
        return Err(io::Error::other("Symbolic links are unsupported"));
    }
    Ok(())
}
impl Worker {
    fn scan(&mut self, src: PathBuf) -> io::Result<Entry> {
        self.cancel.check()?;
        self.current = src.clone();
        let m = fs::symlink_metadata(&src)?;
        reject_link(&m)?;
        let children = if m.is_dir() {
            let mut entries = Vec::new();
            for child in fs::read_dir(&src)? {
                entries.push(self.scan(child?.path())?)
            }
            Some(entries)
        } else if m.is_file() {
            self.total += 1;
            self.size = self
                .size
                .checked_add(m.len())
                .ok_or_else(|| io::Error::other("Transfer too large"))?;
            None
        } else {
            return Err(io::Error::other("Unsupported file type"));
        };
        Ok(Entry {
            src,
            len: m.len(),
            children,
        })
    }
    fn run(&mut self, job: Job) -> io::Result<()> {
        self.cancel.check()?;
        let dir = job.dest_dir.canonicalize()?;
        if !dir.is_dir() {
            return Err(io::Error::other("Destination must be a directory"));
        }
        let mut roots = Vec::new();
        for path in job.sources {
            self.current = path.clone();
            reject_link(&fs::symlink_metadata(&path)?)?;
            let src = path.canonicalize()?;
            if dir.starts_with(&src) || src.file_name().is_none() {
                return Err(io::Error::other("Invalid destination or source root"));
            }
            roots.push(self.scan(src)?);
        }
        for root in roots {
            self.transfer(&root, &dir, false)?;
        }
        Ok(())
    }
    fn progress(&self, done: usize) {
        let _ = self.tx.send(Progress::Bytes {
            files_done: done,
            files_total: self.total,
            bytes_done: self.bytes,
            bytes_total: self.size,
        });
    }
    fn begin(&self, e: &Entry) {
        let _ = self.tx.send(Progress::FileStarted {
            index: self.report.files.len(),
            total: self.total,
            name: e.src.file_name().unwrap().to_string_lossy().into_owned(),
        });
    }
    fn finish(&mut self, e: &Entry, dst: &Path, renamed: bool, skip: bool, weight: usize) {
        let index = self.report.files.len();
        let outcome = if skip {
            Outcome::Skipped
        } else if renamed {
            Outcome::RenamedTo(dst.into())
        } else {
            Outcome::Copied(dst.into())
        };
        // Identity and manifest are captured now, at commit time, on this
        // worker thread - never re-stated after the job joins.
        let committed = if skip {
            None
        } else {
            Some(Committed {
                src: e.src.clone(),
                dst: dst.to_owned(),
                identity: identity_of(dst),
                manifest: if e.children.is_some() {
                    Some(manifest_of(dst))
                } else {
                    None
                },
            })
        };
        self.report.files.push((e.src.clone(), outcome));
        self.progress(index + weight);
        let _ = self.tx.send(Progress::FileDone { index, committed });
    }
    // A whole directory was renamed or skipped as a unit. A renamed directory
    // moves as one rename operation, so it is recorded as a single root entry:
    // leaf records would point into a parent directory that no longer exists
    // at the source and could not be restored individually.
    fn record_tree(&mut self, e: &Entry, dst: &Path, renamed: bool, skip: bool) {
        if renamed && e.children.is_some() {
            self.begin(e);
            self.bytes += subtree_len(e);
            self.finish(e, dst, true, false, subtree_files(e));
            return;
        }
        if let Some(children) = &e.children {
            for child in children {
                self.record_tree(
                    child,
                    &dst.join(child.src.file_name().unwrap()),
                    renamed,
                    skip,
                )
            }
        } else {
            self.begin(e);
            if !skip {
                self.bytes += e.len
            }
            self.finish(e, dst, renamed, skip, 1)
        }
    }
    // Returns false if skipped descendants must remain in the source directory.
    fn transfer(&mut self, e: &Entry, dir: &Path, mut renamed: bool) -> io::Result<bool> {
        self.cancel.check()?;
        self.current = e.src.clone();
        let mut dst = dir.join(e.src.file_name().unwrap());
        let mut existing = metadata(&dst)?;
        if let Some(m) = &existing {
            match self.policy {
                ConflictPolicy::Skip => {
                    self.record_tree(e, &dst, false, true);
                    return Ok(false);
                }
                ConflictPolicy::Rename => {
                    dst = variant(&dst, e.children.is_some())?;
                    existing = None;
                    renamed = true;
                }
                ConflictPolicy::Replace => {
                    reject_link(m)?;
                    if dst.canonicalize()? == e.src || m.is_dir() != e.children.is_some() {
                        return Err(io::Error::other(
                            "Cannot replace the source itself or a different file type",
                        ));
                    }
                }
            }
        }
        if self.moving && existing.is_none() && (self.volume)(&e.src, dir) {
            // Atomic non-replacing move (undo::move_non_replacing): a single
            // kernel call that refuses to replace an existing destination,
            // for files and directories alike. No reserve file and no
            // by-pathname error cleanup remain, so a foreign object appearing
            // at dst between the conflict check and the move is never
            // overwritten or deleted - the move simply fails with
            // ERROR_ALREADY_EXISTS and the source stays in place.
            #[cfg(test)]
            fire_move_hook(&dst);
            match move_non_replacing(&e.src, &dst) {
                Ok(()) => {
                    // A successful rename(2) moves the whole subtree as one
                    // unit, with or without a conflict-chosen name. Directories
                    // must be recorded as a single root entry: leaf records
                    // would point into source parents that no longer exist and
                    // could not be restored individually (review must-fix:
                    // directory undo).
                    self.record_tree(e, &dst, renamed || e.children.is_some(), false);
                    return Ok(true);
                }
                Err(err) if is_cross_volume(&err) => {}
                Err(err) => return Err(err),
            }
        }
        if let Some(children) = &e.children {
            if existing.is_none() {
                fs::create_dir(&dst)?
            }
            let mut complete = true;
            for child in children {
                complete &= self.transfer(child, &dst, renamed)?;
            }
            self.current = e.src.clone();
            if complete && self.moving {
                fs::remove_dir(&e.src)?
            }
            return Ok(complete);
        }
        self.begin(e);
        self.copy(e, &dst, existing.is_some())?;
        // Record the commit before removing the source: if the removal
        // fails, the destination still exists and must be journaled.
        self.finish(e, &dst, renamed, false, 1);
        if self.moving {
            fs::remove_file(&e.src)?
        }
        Ok(true)
    }
    fn copy(&mut self, e: &Entry, dst: &Path, replace: bool) -> io::Result<()> {
        let mut input = File::open(&e.src)?;
        let (path, mut out) = if replace {
            temporary(dst)?
        } else {
            (dst.to_owned(), File::create_new(dst)?)
        };
        let result = (|| {
            let mut buf = vec![0; CHUNK];
            let mut len = 0;
            loop {
                self.cancel.check()?;
                let n = input.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                len += n as u64;
                if len > e.len {
                    return Err(io::Error::other("Source grew during transfer"));
                }
                out.write_all(&buf[..n])?;
                self.bytes += n as u64;
                self.progress(self.report.files.len());
            }
            out.flush()?;
            if len != e.len || out.metadata()?.len() != len {
                return Err(io::Error::other("Copy length mismatch"));
            }
            drop(out);
            self.cancel.check()?;
            if replace {
                fs::rename(&path, dst)?
            }
            Ok(())
        })();
        if result.is_err() {
            fs::remove_file(path)?
        }
        result
    }
}
fn temporary(dst: &Path) -> io::Result<(PathBuf, File)> {
    static ID: AtomicU64 = AtomicU64::new(0);
    loop {
        let p = dst.with_file_name(format!(
            ".explorer-{}-{}.tmp",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        match File::create_new(&p) {
            Ok(f) => return Ok((p, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}
fn variant(dst: &Path, directory: bool) -> io::Result<PathBuf> {
    let mut n = 2u64;
    loop {
        let mut name = if directory {
            dst.file_name()
        } else {
            dst.file_stem()
        }
        .unwrap()
        .to_owned();
        name.push(format!(" ({n})"));
        if !directory {
            if let Some(ext) = dst.extension() {
                name.push(".");
                name.push(ext)
            }
        }
        let candidate = dst.with_file_name(name);
        if metadata(&candidate)?.is_none() {
            return Ok(candidate);
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap()
        }
    }
    impl Fixture {
        fn new() -> Self {
            static ID: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "explorer-test-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).unwrap();
            let f = Self(p);
            fs::create_dir(f.path("out")).unwrap();
            fs::write(f.path("name.txt"), b"abc").unwrap();
            f
        }
        fn path(&self, s: &str) -> PathBuf {
            self.0.join(s)
        }
        fn job(&self, policy: ConflictPolicy, is_move: bool) -> Job {
            Job {
                sources: vec![self.path("name.txt")],
                dest_dir: self.path("out"),
                policy,
                is_move,
            }
        }
    }
    fn collect((h, rx): (JoinHandle<Option<ConflictReport>>, Receiver<Progress>)) -> Vec<Progress> {
        let events: Vec<_> = rx.into_iter().collect();
        h.join().unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|p| matches!(
                    p,
                    Progress::Completed { .. }
                        | Progress::Cancelled { .. }
                        | Progress::Failed { .. }
                ))
                .count(),
            1
        );
        events
    }
    fn run(job: Job) -> ConflictReport {
        let mut events = collect(start_job(job, CancellationToken::new()));
        match events.pop() {
            Some(Progress::Completed { report }) => report,
            p => panic!("{p:?}"),
        }
    }
    #[test]
    fn same_volume_move() {
        let f = Fixture::new();
        let events = collect(start_job(
            f.job(ConflictPolicy::Skip, true),
            CancellationToken::new(),
        ));
        assert!(matches!(events.last(), Some(Progress::Completed { .. })));
        assert!(!events
            .iter()
            .any(|p| matches!(p, Progress::Bytes { files_done: 0, .. })));
        assert!(!f.path("name.txt").exists());
        assert_eq!(fs::read(f.path("out/name.txt")).unwrap(), b"abc");
    }
    #[test]
    fn recursive_copy() {
        let f = Fixture::new();
        fs::create_dir_all(f.path("tree/sub")).unwrap();
        fs::write(f.path("tree/sub/data"), b"1234").unwrap();
        let mut job = f.job(ConflictPolicy::Skip, false);
        job.sources.push(f.path("tree"));
        let events = collect(start_job(job, CancellationToken::new()));
        assert!(events.iter().any(|p| matches!(
            p,
            Progress::Bytes {
                files_done: 2,
                bytes_done: 7,
                bytes_total: 7,
                ..
            }
        )));
        assert_eq!(fs::read(f.path("out/tree/sub/data")).unwrap(), b"1234");
    }
    #[test]
    fn rename_conflict() {
        let f = Fixture::new();
        fs::write(f.path("out/name.txt"), b"old").unwrap();
        let r = run(f.job(ConflictPolicy::Rename, false));
        assert!(matches!(r.files[0].1, Outcome::RenamedTo(_)));
        assert_eq!(fs::read(f.path("out/name.txt")).unwrap(), b"old");
        assert_eq!(fs::read(f.path("out/name (2).txt")).unwrap(), b"abc");
    }
    #[test]
    fn skip_conflict() {
        let f = Fixture::new();
        fs::write(f.path("out/name.txt"), b"old").unwrap();
        let r = run(f.job(ConflictPolicy::Skip, true));
        assert!(matches!(r.files[0].1, Outcome::Skipped));
        assert_eq!(fs::read(f.path("out/name.txt")).unwrap(), b"old");
        assert!(f.path("name.txt").exists());
    }
    #[test]
    fn replace_conflict() {
        let f = Fixture::new();
        fs::write(f.path("out/name.txt"), b"old").unwrap();
        run(f.job(ConflictPolicy::Replace, false));
        assert_eq!(fs::read(f.path("out/name.txt")).unwrap(), b"abc");
        assert_eq!(fs::read_dir(f.path("out")).unwrap().count(), 1);
    }
    #[test]
    fn cancel_mid_copy() {
        let f = Fixture::new();
        File::create(f.path("name.txt"))
            .unwrap()
            .set_len(32 * 1024 * 1024)
            .unwrap();
        let c = CancellationToken::new();
        let (h, rx) = start_job(f.job(ConflictPolicy::Skip, false), c.clone());
        assert!(matches!(rx.recv().unwrap(), Progress::FileStarted { .. }));
        assert!(matches!(
            rx.recv().unwrap(),
            Progress::Bytes {
                bytes_done: 262144,
                ..
            }
        ));
        c.cancel();
        let events: Vec<_> = rx.into_iter().collect();
        // The handle must return the partial report so completed transfers
        // are never lost on cancellation (review must-fix).
        let report = h.join().unwrap().expect("partial report on cancel");
        assert!(matches!(
            events.last(),
            Some(Progress::Cancelled { files_done: 0, .. })
        ));
        assert!(!f.path("out/name.txt").exists());
        assert!(report.files.is_empty(), "no file completed before cancel");
    }

    #[test]
    fn cancel_after_first_file_keeps_its_report() {
        let f = Fixture::new();
        fs::write(f.path("a.txt"), b"aaa").unwrap();
        File::create(f.path("b.txt"))
            .unwrap()
            .set_len(32 * 1024 * 1024)
            .unwrap();
        let c = CancellationToken::new();
        let job = Job {
            sources: vec![f.path("a.txt"), f.path("b.txt")],
            dest_dir: f.path("out"),
            policy: ConflictPolicy::Skip,
            is_move: false,
        };
        let (h, rx) = start_job(job, c.clone());
        // Wait until the small file has completed, then cancel during b.txt.
        let mut saw_a = false;
        while let Ok(p) = rx.recv() {
            if let Progress::FileDone { index: 0, .. } = p {
                saw_a = true;
                c.cancel();
                break;
            }
        }
        assert!(saw_a);
        let events: Vec<_> = rx.into_iter().collect();
        let report = h.join().unwrap().expect("partial report on cancel");
        assert!(matches!(
            events.last(),
            Some(Progress::Cancelled { .. })
        ));
        // The completed first file is present on disk AND in the report.
        assert_eq!(fs::read(f.path("out/a.txt")).unwrap(), b"aaa");
        assert!(!f.path("out/b.txt").exists(), "partial file removed");
        assert!(
            report
                .files
                .iter()
                .any(|(src, o)| src.ends_with("a.txt") && matches!(o, Outcome::Copied(_))),
            "completed file missing from partial report: {:?}",
            report.files
        );
    }
    #[test]
    fn cross_volume_progress() {
        let f = Fixture::new();
        let data = vec![42; CHUNK * 2 + 1];
        fs::write(f.path("name.txt"), &data).unwrap();
        let events = collect(spawn(
            f.job(ConflictPolicy::Skip, true),
            CancellationToken::new(),
            |_, _| false,
        ));
        let counts: Vec<_> = events
            .iter()
            .filter_map(|p| {
                if let Progress::Bytes { bytes_done, .. } = p {
                    Some(*bytes_done)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(counts, [262144, 524288, 524289, 524289]);
        assert!(matches!(events.last(), Some(Progress::Completed { .. })));
        assert!(!f.path("name.txt").exists());
        assert_eq!(fs::read(f.path("out/name.txt")).unwrap(), data);
    }
    #[test]
    fn missing_source() {
        let f = Fixture::new();
        fs::remove_file(f.path("name.txt")).unwrap();
        let events = collect(start_job(
            f.job(ConflictPolicy::Skip, false),
            CancellationToken::new(),
        ));
        assert!(matches!(events.last(), Some(Progress::Failed { .. })));
    }

    /// Locks a file against write/delete sharing (so a move of it fails)
    /// while still allowing reads.
    fn lock_file(p: &Path) -> File {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(p)
            .unwrap()
    }

    /// I-A: a foreign file appearing at dst immediately before the
    /// same-volume move must survive with its content; the move fails
    /// safely, the source stays, and nothing is committed for the file.
    #[test]
    fn same_volume_move_foreign_destination_survives() {
        let f = Fixture::new();
        let dst = f.path("out/name.txt");
        arm_move_hook(dst.clone(), 1);
        let (h, rx) = start_job(f.job(ConflictPolicy::Skip, true), CancellationToken::new());
        let events: Vec<_> = rx.into_iter().collect();
        let report = h.join().unwrap().expect("report on failed move");
        assert!(
            events.iter().any(|p| matches!(p, Progress::Failed { .. })),
            "move must fail safely: {events:?}"
        );
        assert_eq!(fs::read(&dst).unwrap(), b"foreign");
        assert_eq!(fs::read(f.path("name.txt")).unwrap(), b"abc");
        assert_eq!(fs::read_dir(f.path("out")).unwrap().count(), 1);
        assert_eq!(report.files.len(), 1);
        assert!(
            matches!(report.files[0].1, Outcome::Failed(_)),
            "failed move must not be committed: {:?}",
            report.files
        );
    }

    /// I-B: with the source locked so the move must fail, a foreign file at
    /// dst must survive; the old unconditional by-pathname cleanup deleted it.
    #[test]
    fn same_volume_move_failed_move_never_deletes_foreign_destination() {
        let f = Fixture::new();
        let src = f.path("name.txt");
        let dst = f.path("out/name.txt");
        let lock = lock_file(&src);
        arm_move_hook(dst.clone(), 1);
        let (h, rx) = start_job(f.job(ConflictPolicy::Skip, true), CancellationToken::new());
        let events: Vec<_> = rx.into_iter().collect();
        let report = h.join().unwrap().expect("report on failed move");
        assert!(
            events.iter().any(|p| matches!(p, Progress::Failed { .. })),
            "locked source must fail the move: {events:?}"
        );
        assert_eq!(fs::read(&dst).unwrap(), b"foreign");
        assert_eq!(fs::read(&src).unwrap(), b"abc");
        assert_eq!(fs::read_dir(f.path("out")).unwrap().count(), 1);
        assert!(matches!(report.files[0].1, Outcome::Failed(_)));
        drop(lock);
    }

    /// Directory variant: a foreign non-empty directory at dst survives a
    /// failed same-volume directory move; the source tree stays intact.
    #[test]
    fn same_volume_move_directory_foreign_destination_survives() {
        let f = Fixture::new();
        fs::create_dir(f.path("tree")).unwrap();
        fs::write(f.path("tree/data.txt"), b"data").unwrap();
        let mut job = f.job(ConflictPolicy::Skip, true);
        job.sources = vec![f.path("tree")];
        let dst = f.path("out/tree");
        arm_move_hook(dst.clone(), 2);
        let (h, rx) = start_job(job, CancellationToken::new());
        let events: Vec<_> = rx.into_iter().collect();
        let report = h.join().unwrap().expect("report on failed move");
        assert!(
            events.iter().any(|p| matches!(p, Progress::Failed { .. })),
            "foreign directory must block the move: {events:?}"
        );
        assert_eq!(fs::read(dst.join("foreign.txt")).unwrap(), b"foreign");
        assert_eq!(fs::read(f.path("tree/data.txt")).unwrap(), b"data");
        assert!(matches!(report.files[0].1, Outcome::Failed(_)));
    }
}
