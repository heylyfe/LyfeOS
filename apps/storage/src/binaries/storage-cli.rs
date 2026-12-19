//! Command-line driver for the storage engine: scan, export, cache queries,
//! MFT-image parsing, USN query and treemap layout timing.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lyfe_storage::engine::{ScanSummary, StorageEngine};
use lyfe_storage::explorer::{now_filetime, ExplorerStorage};
use lyfe_storage::mft::MftTable;
use lyfe_storage::model::{Metric, Tree};
use lyfe_storage::treemap::{squarify, Rect};
use lyfe_storage::usn;
use lyfe_storage::walk::Progress;

fn usage() {
    eprintln!(
        "storage-cli <command>\n\
         \n\
         scan <path> [--threads N] [--out CSV] [--cache FILE] [--cancel-after-ms N] [--queue-cap N] [--priority normal|below] [--ads] [--profile]\n\
         parse-mft <file> [--record-size N] [--sector-size N] [--root PATH]\n\
         folder-size <cache> <path> [--metric logical|allocated|physical] [--repeat N]\n\
         largest <cache> <path> [N]\n\
         refresh-status <cache> <path>\n\
         refresh <cache> <path>\n\
         changes <old-cache> <new-cache> [--threshold BYTES] [--material-only]\n\
         demo <cache> <path> [logical|allocated|physical]\n\
         usn <path>\n\
         mft-scan <drive-letter> --allow-raw-volume   (requires approval + elevation)\n\
         treemap [N]"
    );
}

fn u64_arg(args: &[String], i: usize, default: u64) -> u64 {
    args.get(i).and_then(|s| s.parse().ok()).unwrap_or(default)
}

/// Timer overshoot samples: how much later than requested a 5 ms sleep wakes.
/// A foreground-responsiveness proxy, not a UI frame-time measurement.
fn latency_samples(duration: Duration, stop: Option<&AtomicBool>) -> Vec<u64> {
    let start = Instant::now();
    let mut v = Vec::new();
    while start.elapsed() < duration && stop.map_or(true, |s| !s.load(Ordering::Relaxed)) {
        let t = Instant::now();
        std::thread::sleep(Duration::from_millis(5));
        v.push(
            t.elapsed()
                .saturating_sub(Duration::from_millis(5))
                .as_micros() as u64,
        );
    }
    v.sort_unstable();
    v
}

fn percentile(v: &[u64], p: f64) -> Option<u64> {
    if v.is_empty() {
        None
    } else {
        Some(v[((v.len() as f64 * p) as usize).min(v.len() - 1)])
    }
}

fn print_latency(name: &str, v: &[u64]) {
    if let (Some(p50), Some(p99)) = (percentile(v, 0.5), percentile(v, 0.99)) {
        println!(
            "{name}: samples={} p50={p50}us p99={p99}us max={}us",
            v.len(),
            v.last().copied().unwrap_or(0)
        );
    }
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
        "mft-scan" => cmd_mft_scan(&args),
        "refresh-status" => cmd_refresh_status(&args),
        "refresh" => cmd_refresh(&args),
        "changes" => cmd_changes(&args),
        "demo" => cmd_demo(&args),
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
        .map(|n| n.get().min(8))
        .unwrap_or(4);
    let mut out: Option<PathBuf> = None;
    let mut cache: Option<PathBuf> = None;
    let mut cancel_after: Option<u64> = None;
    let mut queue_cap = 2048usize;
    let mut below_normal = true;
    let mut ads = false;
    let mut profile = false;
    let mut latency_probe = false;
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
            "--queue-cap" => {
                queue_cap = u64_arg(args, i + 1, queue_cap as u64) as usize;
                i += 2;
            }
            "--priority" => {
                below_normal = args.get(i + 1).map(|s| s != "normal").unwrap_or(true);
                i += 2;
            }
            "--ads" => {
                ads = true;
                i += 1;
            }
            "--profile" => {
                profile = true;
                i += 1;
            }
            "--latency-probe" => {
                latency_probe = true;
                i += 1;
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
    let opts = lyfe_storage::walk::WalkOptions {
        threads,
        queue_cap,
        below_normal,
        ads,
    };
    let idle_latency = if latency_probe {
        let v = latency_samples(std::time::Duration::from_millis(400), None);
        print_latency("latency idle", &v);
        Some(v)
    } else {
        None
    };
    let stop = Arc::new(AtomicBool::new(false));
    let probe = if latency_probe {
        let stop = Arc::clone(&stop);
        Some(std::thread::spawn(move || {
            latency_samples(std::time::Duration::from_secs(3600), Some(&stop))
        }))
    } else {
        None
    };
    let summary = engine.scan_path_opts(&path, Arc::clone(&cancel), Arc::clone(&progress), opts);
    stop.store(true, Ordering::Relaxed);
    if let Some(h) = probe {
        let during = h.join().unwrap_or_default();
        print_latency("latency during scan", &during);
        if let Some(idle) = idle_latency {
            if let (Some(a), Some(b)) = (percentile(&idle, 0.5), percentile(&during, 0.5)) {
                println!("latency median delta: {} us", b.saturating_sub(a));
            }
        }
    }
    print_summary("scan", &summary);
    if profile {
        println!(
            "profile: dir_calls={} wof_queries={} max_queue={} max_local={} threads={threads} queue_cap={queue_cap} priority={} ads={ads}",
            summary.dir_calls,
            summary.wof_queries,
            summary.max_queue,
            summary.max_local,
            if below_normal { "below-normal" } else { "normal" }
        );
    }
    if let Some(c) = cache {
        match engine.save_cache(&c) {
            Ok(()) => println!("cache: saved {}", c.display()),
            Err(e) => eprintln!("cache: {e}"),
        }
    }
    let tree = engine.tree().expect("scan produced a tree");
    println!(
        "tree: nodes={} dirs={} files={} memory={} MiB",
        tree.len(),
        tree.dirs(0),
        tree.files(0),
        tree.memory() / (1 << 20)
    );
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

fn cmd_refresh_status(args: &[String]) -> std::process::ExitCode {
    let (Some(cache), Some(path)) = (args.get(1), args.get(2)) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    let mut engine = StorageEngine::new();
    if let Err(e) = engine.load_cache(Path::new(cache)) {
        eprintln!("cache: {e}");
        return std::process::ExitCode::from(2);
    }
    println!("{:?}", engine.cache_state(Path::new(path)));
    std::process::ExitCode::SUCCESS
}

fn cmd_refresh(args: &[String]) -> std::process::ExitCode {
    let (Some(cache), Some(path)) = (args.get(1), args.get(2)) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    let mut engine = StorageEngine::new();
    if let Err(e) = engine.load_cache(Path::new(cache)) {
        eprintln!("cache: {e}");
        return std::process::ExitCode::from(2);
    }
    let outcome = engine.refresh_from_journal(
        Path::new(path),
        Arc::new(AtomicBool::new(false)),
        Arc::new(Progress::default()),
        lyfe_storage::walk::WalkOptions::default(),
    );
    println!("{outcome:?}");
    if matches!(
        outcome,
        lyfe_storage::engine::RefreshOutcome::Applied { .. }
            | lyfe_storage::engine::RefreshOutcome::UpToDate
    ) {
        if let Err(e) = engine.save_cache(Path::new(cache)) {
            eprintln!("cache: {e}");
            return std::process::ExitCode::from(2);
        }
        println!("cache updated: {cache}");
    }
    std::process::ExitCode::SUCCESS
}

/// Read-only comparison of two snapshot caches. Never writes anything.
fn cmd_changes(args: &[String]) -> std::process::ExitCode {
    let (Some(old), Some(new)) = (args.get(1), args.get(2)) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    let mut threshold = lyfe_storage::changes::DEFAULT_THRESHOLD_BYTES;
    let mut material_only = false;
    let mut i = 3;
    while i < args.len() {
        match args[i].as_str() {
            "--threshold" => {
                threshold = u64_arg(args, i + 1, threshold);
                i += 2;
            }
            "--material-only" => {
                material_only = true;
                i += 1;
            }
            other => {
                eprintln!("unknown option: {other}");
                return std::process::ExitCode::from(2);
            }
        }
    }
    let set = match lyfe_storage::changes::compare_caches(Path::new(old), Path::new(new)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("changes: {e}");
            return std::process::ExitCode::from(1);
        }
    };
    let stdout = io::stdout();
    let mut lock = stdout.lock();
    if let Err(e) = write_changes_report(&mut lock, &set, threshold, material_only) {
        eprintln!("changes: {e}");
        return std::process::ExitCode::from(1);
    }
    std::process::ExitCode::SUCCESS
}

/// Renders the comparison report. Exactly one view is used for all output:
/// the material view when `material_only`, otherwise the full ChangeSet, so
/// entry lines, PHYS lines and summary counts can never disagree.
fn write_changes_report<W: Write>(
    out: &mut W,
    set: &lyfe_storage::changes::ChangeSet,
    threshold: u64,
    material_only: bool,
) -> io::Result<()> {
    use lyfe_storage::changes::{ChangeKind, EntryChange, ObjectPhysicalChange};

    let material = if material_only {
        Some(set.material(threshold))
    } else {
        None
    };
    let (entries, objects): (&[EntryChange], &[ObjectPhysicalChange]) = match &material {
        Some(m) => (&m.entries, &m.object_physical),
        None => (&set.entries, &set.object_physical),
    };

    writeln!(
        out,
        "scope: root={} source={:?} ads={}",
        set.scope.root, set.scope.source, set.scope.ads_enabled
    )?;
    writeln!(
        out,
        "net: logical={} allocated={} physical={}",
        set.net.logical, set.net.allocated, set.net.physical
    )?;
    let count = |k: ChangeKind| entries.iter().filter(|e| e.kind == k).count();
    writeln!(
        out,
        "changes: added={} deleted={} modified={} moved={} object_physical={} stable_moves={} zero_id={} ambiguous={}",
        count(ChangeKind::Added),
        count(ChangeKind::Deleted),
        count(ChangeKind::Modified),
        count(ChangeKind::Moved),
        objects.len(),
        set.stable_move_detection,
        set.zero_identity_entries,
        set.ambiguous_objects
    )?;
    for e in entries {
        let tag = match e.kind {
            ChangeKind::Added => "ADD",
            ChangeKind::Deleted => "DEL",
            ChangeKind::Modified => "MOD",
            ChangeKind::Moved => "MOVE",
        };
        match &e.from_path {
            Some(from) => writeln!(
                out,
                "{tag} {:>12} {:>12} {:>12} {} -> {}",
                e.delta.logical,
                e.delta.allocated,
                e.delta.physical,
                from.display(),
                e.path.display()
            )?,
            None => writeln!(
                out,
                "{tag} {:>12} {:>12} {:>12} {}",
                e.delta.logical,
                e.delta.allocated,
                e.delta.physical,
                e.path.display()
            )?,
        }
    }
    for o in objects {
        writeln!(
            out,
            "PHYS {:>12} id={} {} -> {}",
            o.delta,
            o.file_id,
            o.old_paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(","),
            o.new_paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(",")
        )?;
    }
    if let Some(m) = &material {
        writeln!(
            out,
            "material: threshold={} shown={} omitted_entries={} omitted_objects={}",
            threshold,
            m.entries.len(),
            m.omitted_entries,
            m.omitted_objects
        )?;
    }
    Ok(())
}

fn cmd_usn(args: &[String]) -> std::process::ExitCode {
    let Some(path) = args.get(1) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    match usn::query(Path::new(path)) {
        Some(j) => {
            println!("journal: id={} first={} next={}", j.id, j.first, j.next);
            println!("journal check: {:?}", usn::journal_check(j, j.id, j.next));
            match usn::changed_folders(
                Path::new(path),
                j.id,
                j.next,
                1024,
                u32::MAX,
                &AtomicBool::new(false),
            ) {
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

fn cmd_demo(args: &[String]) -> std::process::ExitCode {
    let (Some(cache), Some(path)) = (args.get(1), args.get(2)) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    let m = args.get(3).map(|s| metric(s)).unwrap_or(Metric::Logical);
    let mut engine = StorageEngine::new();
    if let Err(e) = engine.load_cache(Path::new(cache)) {
        eprintln!("cache: {e}");
        return std::process::ExitCode::from(2);
    }
    let ex = ExplorerStorage::from_engine(engine, PathBuf::from("."));
    let p = Path::new(path);
    let Some(s) = ex.folder_summary(p) else {
        eprintln!("path not in cache: {path}");
        return std::process::ExitCode::from(1);
    };
    println!(
        "folder: {}\n  logical={} allocated={} physical={} files={} folders={}",
        s.path.display(),
        s.logical,
        s.allocated,
        s.physical,
        s.files,
        s.folders
    );
    println!("children ({m:?}, largest first):");
    for c in ex.children(p, m).into_iter().take(8) {
        println!(
            "  {:>14} {} {}",
            c.size,
            if c.is_dir { "dir " } else { "file" },
            c.name
        );
    }
    let cells = ex.treemap(p, Rect::new(0.0, 0.0, 800.0, 400.0), m, 2.0, 200);
    println!("treemap: {} cells", cells.len());
    for c in cells.iter().take(5) {
        println!(
            "  ({:.0},{:.0},{:.0},{:.0}) {} {}",
            c.rect.x,
            c.rect.y,
            c.rect.w,
            c.rect.h,
            if c.is_dir { "dir " } else { "file" },
            c.name
        );
    }
    println!("date groups (UTC offset 0; Explorer passes the local offset and first weekday):");
    for (g, items) in ex.group_children_by_date(p, m, now_filetime(), 0, 0) {
        if !items.is_empty() {
            println!("  {}: {}", g.label(), items.len());
        }
    }
    std::process::ExitCode::SUCCESS
}

fn cmd_mft_scan(args: &[String]) -> std::process::ExitCode {
    let Some(letter) = args.get(1).and_then(|s| s.chars().next()) else {
        usage();
        return std::process::ExitCode::from(2);
    };
    if !args.iter().any(|a| a == "--allow-raw-volume") {
        eprintln!(
            "refusing raw volume access: pass --allow-raw-volume after explicit user approval"
        );
        return std::process::ExitCode::from(2);
    }
    let mut engine = StorageEngine::new();
    match engine.scan_ntfs_volume(letter, Arc::new(AtomicBool::new(false)), true) {
        Ok(s) => {
            print_summary("mft-scan", &s);
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("mft-scan: {e}");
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

#[cfg(test)]
mod tests {
    use super::*;
    use lyfe_storage::changes::{compare, ChangeSet};
    use lyfe_storage::model::{Chunk, RawEntry, Tree};
    use std::ffi::OsString;

    fn file(name: &str, size: u64, alloc: u64, counted: u64, id: u64, mtime: i64) -> RawEntry {
        RawEntry {
            name: OsString::from(name),
            is_dir: false,
            size,
            allocated: alloc,
            counted_allocated: counted,
            ads_allocated: 0,
            file_id: id,
            mtime,
            flags: 0,
        }
    }

    fn build(root: &str, entries: Vec<RawEntry>) -> Tree {
        let total = entries.len() as u32 + 1;
        Tree::assemble(
            PathBuf::from(root),
            total,
            vec![Chunk {
                base: 1,
                parent: 0,
                entries,
            }],
            0,
            false,
        )
    }

    /// Old: a.txt (id 1) 100/4096, gone.txt (id 2) 50/256.
    /// New: a.txt grown to 1100/8192 (MOD magnitude 4096, PHYS +4096),
    /// new.txt added 100/512 (ADD magnitude 100, PHYS +512),
    /// gone.txt deleted (DEL magnitude 50, PHYS -256).
    fn fixture() -> ChangeSet {
        let old = build(
            "C:\\data",
            vec![
                file("a.txt", 100, 4096, 4096, 1, 1),
                file("gone.txt", 50, 256, 256, 2, 1),
            ],
        );
        let new = build(
            "C:\\data",
            vec![
                file("a.txt", 1100, 8192, 8192, 1, 2),
                file("new.txt", 100, 512, 512, 3, 1),
            ],
        );
        compare(&old, &new).unwrap()
    }

    fn report(set: &ChangeSet, threshold: u64, material_only: bool) -> String {
        let mut buf: Vec<u8> = Vec::new();
        write_changes_report(&mut buf, set, threshold, material_only).unwrap();
        String::from_utf8(buf).unwrap()
    }

    fn count_lines(out: &str, prefix: &str) -> usize {
        out.lines().filter(|l| l.starts_with(prefix)).count()
    }

    /// CLI-level regression: with --material-only, below-threshold entry and
    /// PHYS lines must be absent and the omission counts must match the lines
    /// actually printed; without it, the full records must appear.
    #[test]
    fn material_only_output_is_consistent_with_its_counts() {
        let set = fixture();
        assert_eq!(set.entries.len(), 3);
        assert_eq!(set.object_physical.len(), 3);

        // Threshold 1000: only a.txt's MOD (magnitude 4096) and its PHYS
        // (+4096) qualify; the ADD (100), DEL (50) and PHYS +512/-256 do not.
        let out = report(&set, 1000, true);
        assert_eq!(count_lines(&out, "MOD "), 1, "{out}");
        assert_eq!(count_lines(&out, "ADD "), 0, "{out}");
        assert_eq!(count_lines(&out, "DEL "), 0, "{out}");
        assert_eq!(count_lines(&out, "MOVE "), 0, "{out}");
        assert_eq!(count_lines(&out, "PHYS "), 1, "{out}");
        assert!(out.contains("id=1 "), "{out}");
        assert!(out.contains("shown=1"), "{out}");
        assert!(out.contains("omitted_entries=2"), "{out}");
        assert!(out.contains("omitted_objects=2"), "{out}");
        // The counts line must describe the same view that was printed.
        assert!(
            out.contains("added=0 deleted=0 modified=1 moved=0 object_physical=1"),
            "{out}"
        );

        // Without --material-only the full records are printed, no material line.
        let full = report(&set, 1000, false);
        assert_eq!(count_lines(&full, "MOD "), 1, "{full}");
        assert_eq!(count_lines(&full, "ADD "), 1, "{full}");
        assert_eq!(count_lines(&full, "DEL "), 1, "{full}");
        assert_eq!(count_lines(&full, "PHYS "), 3, "{full}");
        assert!(full.contains("added=1 deleted=1 modified=1"), "{full}");
        assert!(!full.contains("material:"), "{full}");

        // Threshold 0 with --material-only includes everything.
        let zero = report(&set, 0, true);
        assert_eq!(count_lines(&zero, "PHYS "), 3, "{zero}");
        assert_eq!(count_lines(&zero, "ADD "), 1, "{zero}");
        assert_eq!(count_lines(&zero, "DEL "), 1, "{zero}");
        assert!(zero.contains("omitted_entries=0"), "{zero}");
        assert!(zero.contains("omitted_objects=0"), "{zero}");
    }
}
