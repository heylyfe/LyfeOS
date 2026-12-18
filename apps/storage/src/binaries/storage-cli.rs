//! Command-line driver for the storage engine: scan, export, cache queries,
//! MFT-image parsing, USN query and treemap layout timing.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use lyfe_storage::engine::{ScanSummary, StorageEngine};
use lyfe_storage::mft::MftTable;
use lyfe_storage::model::{Metric, Tree};
use lyfe_storage::treemap::{squarify, Rect};
use lyfe_storage::usn;
use lyfe_storage::walk::Progress;

fn usage() {
    eprintln!(
        "storage-cli <command>\n\
         \n\
         scan <path> [--threads N] [--out CSV] [--cache FILE] [--cancel-after-ms N]\n\
         parse-mft <file> [--record-size N] [--sector-size N] [--root PATH]\n\
         folder-size <cache> <path> [--metric logical|allocated|physical]\n\
         largest <cache> <path> [N]\n\
         usn <path>\n\
         treemap [N]"
    );
}

fn u64_arg(args: &[String], i: usize, default: u64) -> u64 {
    args.get(i).and_then(|s| s.parse().ok()).unwrap_or(default)
}

fn metric(name: &str) -> Metric {
    match name {
        "allocated" => Metric::Allocated,
        "physical" => Metric::Physical,
        _ => Metric::Logical,
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    match cmd {
        "scan" => cmd_scan(&args),
        "parse-mft" => cmd_parse_mft(&args),
        "folder-size" => cmd_folder_size(&args),
        "largest" => cmd_largest(&args),
        "usn" => cmd_usn(&args),
        "treemap" => cmd_treemap(&args),
        other => {
            eprintln!("unknown command: {other}");
            usage();
            std::process::ExitCode::from(2)
        }
    }
}

fn cmd_scan(args: &[String]) -> std::process::ExitCode {
    let Some(path) = args.get(1).map(PathBuf::from) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    let mut threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let mut out: Option<PathBuf> = None;
    let mut cache: Option<PathBuf> = None;
    let mut cancel_after: Option<u64> = None;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--threads" => {
                threads = u64_arg(args, i + 1, threads as u64) as usize;
                i += 2;
            }
            "--out" => {
                out = args.get(i + 1).map(PathBuf::from);
                i += 2;
            }
            "--cache" => {
                cache = args.get(i + 1).map(PathBuf::from);
                i += 2;
            }
            "--cancel-after-ms" => {
                cancel_after = Some(u64_arg(args, i + 1, 0));
                i += 2;
            }
            other => {
                eprintln!("unknown option: {other}");
                return std::process::ExitCode::from(2);
            }
        }
    }
    let cancel = Arc::new(AtomicBool::new(false));
    if let Some(ms) = cancel_after {
        let flag = Arc::clone(&cancel);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            flag.store(true, Ordering::Relaxed);
        });
    }
    let progress = Arc::new(Progress::default());
    let mut engine = StorageEngine::new();
    let summary = engine.scan_path(&path, Arc::clone(&cancel), Arc::clone(&progress), threads);
    print_summary("scan", &summary);
    let tree = engine.tree().expect("scan produced a tree");
    println!(
        "tree: nodes={} dirs={} files={} memory={} MiB",
        tree.len(),
        tree.dirs(0),
        tree.files(0),
        tree.memory() / (1 << 20)
    );
    if let Some(c) = cache {
        match engine.save_cache(&c) {
            Ok(()) => println!("cache: saved {}", c.display()),
            Err(e) => eprintln!("cache: {e}"),
        }
    }
    if let Some(o) = out {
        let started = Instant::now();
        match export_csv(tree, &o) {
            Ok((rows, bytes)) => println!(
                "export: rows={rows} bytes={bytes} elapsed={:.3}s",
                started.elapsed().as_secs_f64()
            ),
            Err(e) => eprintln!("export: {e}"),
        }
    }
    if summary.cancelled {
        std::process::ExitCode::from(130)
    } else {
        std::process::ExitCode::SUCCESS
    }
}

fn print_summary(label: &str, s: &ScanSummary) {
    println!(
        "{label}: entries={} bytes={} elapsed={:.3}s walk={:.3}s assemble={:.3}s index={:.3}s skipped={} cancelled={} orphans={}",
        s.entries,
        s.bytes,
        s.elapsed.as_secs_f64(),
        s.walk.as_secs_f64(),
        s.assemble.as_secs_f64(),
        s.index.as_secs_f64(),
        s.skipped,
        s.cancelled,
        s.orphans
    );
}

fn cmd_parse_mft(args: &[String]) -> std::process::ExitCode {
    let Some(file) = args.get(1).map(PathBuf::from) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    let mut record_size = 1024usize;
    let mut sector_size = 512usize;
    let mut root = PathBuf::from("C:\\");
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--record-size" => {
                record_size = u64_arg(args, i + 1, 1024) as usize;
                i += 2;
            }
            "--sector-size" => {
                sector_size = u64_arg(args, i + 1, 512) as usize;
                i += 2;
            }
            "--root" => {
                root = args.get(i + 1).map(PathBuf::from).unwrap_or(root);
                i += 2;
            }
            other => {
                eprintln!("unknown option: {other}");
                return std::process::ExitCode::from(2);
            }
        }
    }
    let data = match std::fs::read(&file) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("cannot read {}: {e}", file.display());
            return std::process::ExitCode::from(2);
        }
    };
    let table = MftTable::parse_image(&data, record_size, sector_size);
    let used = table.entries.iter().filter(|e| e.in_use).count();
    let dirs = table
        .entries
        .iter()
        .filter(|e| e.in_use && e.is_dir)
        .count();
    let size: u64 = table
        .entries
        .iter()
        .filter(|e| e.in_use && !e.is_dir)
        .map(|e| e.size)
        .sum();
    let alloc: u64 = table
        .entries
        .iter()
        .filter(|e| e.in_use && !e.is_dir)
        .map(|e| e.allocated)
        .sum();
    println!(
        "mft: records={} used={used} dirs={dirs} files={} size={size} allocated={alloc} skipped={}",
        table.record_count(),
        used - dirs,
        table.skipped
    );
    let mut engine = StorageEngine::new();
    let s = engine.scan_mft_image(
        &data,
        record_size,
        sector_size,
        &root,
        &AtomicBool::new(false),
    );
    print_summary("mft-tree", &s);
    std::process::ExitCode::SUCCESS
}

fn cmd_folder_size(args: &[String]) -> std::process::ExitCode {
    let (Some(cache), Some(path)) = (args.get(1), args.get(2)) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    let mut m = Metric::Logical;
    let mut repeat = 1u64;
    let mut i = 3;
    while i < args.len() {
        match args[i].as_str() {
            "--metric" => {
                m = args.get(i + 1).map(|s| metric(s)).unwrap_or(m);
                i += 2;
            }
            "--repeat" => {
                repeat = u64_arg(args, i + 1, 1).max(1);
                i += 2;
            }
            other => {
                m = metric(other);
                i += 1;
            }
        }
    }
    let mut engine = StorageEngine::new();
    if let Err(e) = engine.load_cache(Path::new(cache)) {
        eprintln!("cache: {e}");
        return std::process::ExitCode::from(2);
    }
    let started = Instant::now();
    let mut size = None;
    for _ in 0..repeat {
        size = engine.folder_size(Path::new(path), m);
    }
    let elapsed = started.elapsed();
    match size {
        Some(size) => {
            println!("{size}");
            if repeat > 1 {
                println!(
                    "repeat={repeat} avg={:.3} us",
                    elapsed.as_secs_f64() * 1e6 / repeat as f64
                );
            }
            std::process::ExitCode::SUCCESS
        }
        None => {
            eprintln!("path not in cache: {path}");
            std::process::ExitCode::from(1)
        }
    }
}

fn cmd_largest(args: &[String]) -> std::process::ExitCode {
    let (Some(cache), Some(path)) = (args.get(1), args.get(2)) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    let n = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
    let mut engine = StorageEngine::new();
    if let Err(e) = engine.load_cache(Path::new(cache)) {
        eprintln!("cache: {e}");
        return std::process::ExitCode::from(2);
    }
    for (p, size) in engine.largest_files(Path::new(path), n, Metric::Logical) {
        println!("{size}\t{}", p.display());
    }
    std::process::ExitCode::SUCCESS
}

fn cmd_usn(args: &[String]) -> std::process::ExitCode {
    let Some(path) = args.get(1) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    match usn::query(Path::new(path)) {
        Some(j) => {
            println!("journal: id={} first={} next={}", j.id, j.first, j.next);
            match usn::changed_folders(Path::new(path), j.id, j.next, 1024) {
                Ok((folders, next)) => println!(
                    "folders changed since next: {} (next={next})",
                    folders.len()
                ),
                Err(e) => println!("read: {e:?}"),
            }
            std::process::ExitCode::SUCCESS
        }
        None => {
            println!("no USN journal available for {path}");
            std::process::ExitCode::from(1)
        }
    }
}

fn cmd_treemap(args: &[String]) -> std::process::ExitCode {
    let n = args
        .get(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10_000usize);
    let weights: Vec<u64> = (0..n)
        .map(|i| ((n - i) as u64) * 37 + (i as u64 % 11))
        .collect();
    let bounds = Rect::new(0.0, 0.0, 1600.0, 900.0);
    // warm-up + repeat
    let _ = squarify(&weights, bounds);
    let reps = 20;
    let started = Instant::now();
    let mut area = 0.0f64;
    for _ in 0..reps {
        let rects = squarify(&weights, bounds);
        area += rects.iter().map(|r| r.area() as f64).sum::<f64>();
    }
    let elapsed = started.elapsed().as_secs_f64() / reps as f64;
    println!(
        "treemap: items={n} reps={reps} avg={:.3} ms area={:.0}",
        elapsed * 1000.0,
        area / reps as f64
    );
    std::process::ExitCode::SUCCESS
}

// ---------------------------------------------------------------------------
// CSV export (no CSV is used for internal display)
// ---------------------------------------------------------------------------

fn csv_quote<W: Write>(w: &mut W, s: &str) -> io::Result<()> {
    w.write_all(b"\"")?;
    for ch in s.chars() {
        if ch == '"' {
            w.write_all(b"\"\"")?;
        } else {
            let mut buf = [0u8; 4];
            w.write_all(ch.encode_utf8(&mut buf).as_bytes())?;
        }
    }
    w.write_all(b"\"")
}

fn write_u64<W: Write>(w: &mut W, mut v: u64) -> io::Result<()> {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    w.write_all(&buf[i..])
}

struct Exporter<'a, W: Write> {
    tree: &'a Tree,
    out: W,
    path: String,
    rows: u64,
}

impl<'a, W: Write> Exporter<'a, W> {
    fn visit(&mut self, id: u32) -> io::Result<()> {
        let base = self.path.len();
        let name = self.tree.name(id);
        if !name.is_empty() {
            if !self.path.ends_with('\\') && !self.path.ends_with(':') {
                self.path.push('\\');
            }
            self.path.push_str(&name);
        }
        let is_dir = self.tree.is_dir(id);
        if is_dir && !self.path.ends_with('\\') {
            self.path.push('\\');
        }
        csv_quote(&mut self.out, &self.path)?;
        self.out.write_all(b",")?;
        write_u64(&mut self.out, self.tree.weight(id, Metric::Logical))?;
        self.out.write_all(b",")?;
        write_u64(&mut self.out, self.tree.weight(id, Metric::Allocated))?;
        self.out.write_all(b",")?;
        write_u64(&mut self.out, self.tree.weight(id, Metric::Physical))?;
        self.out.write_all(b",")?;
        write_u64(&mut self.out, self.tree.modified(id) as u64)?;
        self.out.write_all(b",")?;
        write_u64(&mut self.out, self.tree.flags(id) as u64)?;
        if is_dir {
            self.out.write_all(b",")?;
            write_u64(&mut self.out, self.tree.files(id) as u64)?;
            self.out.write_all(b",")?;
            write_u64(&mut self.out, self.tree.dirs(id) as u64)?;
        } else {
            self.out.write_all(b",,")?;
        }
        self.out.write_all(b"\n")?;
        self.rows += 1;
        if is_dir {
            let kids: Vec<u32> = self.tree.children(id).collect();
            for c in kids {
                self.visit(c)?;
            }
        }
        self.path.truncate(base);
        Ok(())
    }
}

/// Exports the tree as CSV in depth-first path order. Returns (rows, bytes).
pub fn export_csv(tree: &Tree, path: &Path) -> io::Result<(u64, u64)> {
    let file = std::fs::File::create(path)?;
    let mut out = io::BufWriter::with_capacity(1 << 20, file);
    out.write_all(b"Path,Size,Allocated,Physical,Modified,Flags,Files,Folders\n")?;
    let mut e = Exporter {
        tree,
        out,
        path: tree.root().to_string_lossy().into_owned(),
        rows: 0,
    };
    e.visit(0)?;
    e.out.flush()?;
    let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Ok((e.rows, bytes))
}
