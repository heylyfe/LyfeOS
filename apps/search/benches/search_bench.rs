//! Core benchmark harness (no external crates).
//!
//! Run with: `cargo bench --bench search_bench`
//! It prints Markdown tables for BENCHMARKS.md. Numbers are real measurements
//! from this machine; nothing is synthesised.

use std::hint::black_box;
use std::time::{Duration, Instant};

use search_core::cancel::CancelSource;
use search_core::catalog::settings;
use search_core::catalog::Catalog;
use search_core::matcher::Matcher;
use search_core::model::{Action, SearchItem, Source, SourceMask};
use search_core::providers::filescan::{self, FileScanConfig};
use search_core::query::Query;

const WORDS: &[&str] = &[
    "chrome", "display", "settings", "report", "project", "visual", "studio", "code", "terminal",
    "powershell", "notepad", "explorer", "monitor", "network", "wifi", "bluetooth", "camera",
    "documents", "downloads", "desktop", "budget", "invoice", "photo", "music", "video", "search",
];

fn synth_title(index: usize) -> String {
    let a = WORDS[index % WORDS.len()];
    let b = WORDS[(index / WORDS.len()) % WORDS.len()];
    format!("{a} {b} {index}")
}

fn synth_items(count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|i| {
            (
                synth_title(i),
                format!(r"C:\Program Files\Vendor{}\bin\app{}.exe", i % 97, i),
            )
        })
        .collect()
}

fn measure<F: FnMut()>(name: &str, iterations: usize, mut f: F) -> Duration {
    // Warm up once so the first allocation/cache fill is not reported.
    f();
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let started = Instant::now();
        f();
        samples.push(started.elapsed());
    }
    samples.sort();
    let p50 = samples[samples.len() / 2];
    let index = ((samples.len() as f64 * 0.95) as usize).min(samples.len() - 1);
    let p95 = samples[index];
    let min = samples[0];
    println!(
        "| {name} | {} | {} | {} |",
        fmt_us(min),
        fmt_us(p50),
        fmt_us(p95)
    );
    p50
}

fn fmt_us(duration: Duration) -> String {
    let us = duration.as_secs_f64() * 1_000_000.0;
    if us >= 1000.0 {
        format!("{:.2} ms", us / 1000.0)
    } else {
        format!("{us:.1} µs")
    }
}

fn main() {
    println!("# LyfeOS Search core benchmark\n");
    println!(
        "Platform: {} {} · lyfe-search {} · release build\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        env!("CARGO_PKG_VERSION")
    );

    println!("## Matcher throughput (score only, one query over N items)\n");
    println!("| Case | min | p50 | p95 |");
    println!("|---|---:|---:|---:|");
    for count in [1_000usize, 10_000, 100_000] {
        let items = synth_items(count);
        for query in ["chr", "display", "report pdf", "vsc"] {
            let tokens = Query::parse(query).local_tokens();
            let matcher = Matcher::new(&tokens);
            let iterations = match count {
                1_000 => 200,
                10_000 => 40,
                _ => 8,
            };
            measure(
                &format!("{count} items · {query:?}"),
                iterations,
                || {
                    let mut matched = 0usize;
                    for (title, path) in &items {
                        if matcher.score(black_box(title), Some(path)).is_some() {
                            matched += 1;
                        }
                    }
                    black_box(matched);
                },
            );
        }
    }

    println!("\n## Full catalog search (match + rank + clone, apps = N)\n");
    println!("| Case | min | p50 | p95 |");
    println!("|---|---:|---:|---:|");
    for count in [1_000usize, 10_000, 100_000] {
        let mut catalog = Catalog::empty();
        catalog.settings = settings::items();
        catalog.apps = synth_items(count)
            .into_iter()
            .enumerate()
            .map(|(i, (title, path))| {
                SearchItem::new(
                    format!("app:{i}"),
                    title,
                    "App".to_string(),
                    Source::App,
                    Action::OpenPath(path.into()),
                )
            })
            .collect();
        for query in ["display", "report pdf", "zzz"] {
            let request = Query::parse(query);
            measure(&format!("{count} apps · {query:?}"), 30, || {
                black_box(catalog.search(&request, SourceMask::ALL, 40));
            });
        }
    }

    println!("\n## Cancellation token overhead\n");
    println!("| Case | min | p50 | p95 |");
    println!("|---|---:|---:|---:|");
    let source = CancelSource::new();
    let token = source.token();
    measure("1M is_cancelled checks", 10, || {
        let mut live = 0usize;
        for _ in 0..1_000_000 {
            if !token.is_cancelled() {
                live += 1;
            }
        }
        black_box(live);
    });
    let cancelled = {
        let source = CancelSource::new();
        let token = source.token();
        source.cancel();
        token
    };
    measure("1M is_cancelled checks (cancelled)", 10, || {
        let mut stopped = 0usize;
        for _ in 0..1_000_000 {
            if cancelled.is_cancelled() {
                stopped += 1;
            }
        }
        black_box(stopped);
    });

    println!("\n## Bounded file scan\n");
    println!("| Case | min | p50 | p95 |");
    println!("|---|---:|---:|---:|");
    let tree = std::env::temp_dir().join(format!("lyfe-search-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tree);
    for dir in 0..40 {
        let path = tree.join(format!("d{dir}"));
        std::fs::create_dir_all(&path).unwrap();
        for file in 0..50 {
            std::fs::write(path.join(format!("file-{dir}-{file}.txt")), b"x").unwrap();
        }
    }
    let config = FileScanConfig {
        roots: vec![tree.clone()],
        budget: Duration::from_secs(5),
        max_entries: 1_000_000,
        max_results: 40,
        ..FileScanConfig::default()
    };
    let query = Query::parse("file");
    measure("2,000 files · 4 workers", 10, || {
        black_box(filescan::scan(&config, &query, &search_core::cancel::CancelToken::never()));
    });
    let _ = std::fs::remove_dir_all(&tree);
}
