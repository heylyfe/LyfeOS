//! Owner test tool.
//!   cargo run --example workspaces -- check <file.toml>
//!   cargo run --example workspaces -- list            (Windows)
//!   cargo run --example workspaces -- apply <file.toml> (Windows)
use workspaces_core::Workspace;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let load = |i: usize| {
        let path = args.get(i).expect("give a workspace .toml path");
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| fail(&format!("{path}: {e}")));
        Workspace::from_toml(&text).unwrap_or_else(|e| fail(&e.to_string()))
    };
    match args.first().map(String::as_str) {
        Some("check") => println!("ok: {}", load(1).name),
        #[cfg(windows)]
        Some("list") => list(),
        #[cfg(windows)]
        Some("apply") => apply(&load(1)),
        _ => fail(
            "usage: check <file.toml> | list | apply <file.toml>  (list and apply need Windows)",
        ),
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(2)
}

#[cfg(windows)]
fn list() {
    use workspaces_core::{Desktop, WindowsDesktop};
    let d = WindowsDesktop::new();
    println!(
        "exclusive fullscreen game running: {:?}",
        d.exclusive_fullscreen_active()
    );
    for m in d.monitors().unwrap_or_else(|e| fail(&e.to_string())) {
        println!(
            "monitor {:?}\n  bounds {:?}\n  work   {:?}\n  dpi {} primary {}",
            m.device_path, m.bounds, m.work_area, m.dpi, m.primary
        );
    }
    for w in d.windows().unwrap_or_else(|e| fail(&e.to_string())) {
        println!(
            "window {:?} exe={:?} class={:?} title={:?} frame={:?} fullscreen={} elevated={}",
            w.id.0, w.exe, w.class, w.title, w.frame, w.fullscreen, w.elevated
        );
    }
}

#[cfg(windows)]
fn apply(ws: &Workspace) {
    use workspaces_core::{apply, DenyList, WindowsDesktop};
    let r = apply(ws, &mut WindowsDesktop::new(), &DenyList::default())
        .unwrap_or_else(|e| fail(&e.to_string()));
    println!("{r:#?}");
    println!("all placed: {}", r.all_placed());
}
