# Search core API

The narrow, typed API for a future Jarvis/assistant integration. Everything
here is real, current code in `apps/search/src` — the Win32 launcher
(`lyfe-search` binary) is simply the first consumer; the library was split
out so an assistant can use the same engine without linking any window code
(`src/lib.rs` module docs).

## The boundary

- **No AI dependency.** `search_core` is plain deterministic Rust: parse,
  match, rank, return. Any assistant logic lives in the caller.
- **No voice, no network, no telemetry.** The crate contains no audio, no
  HTTP and no socket code; the only IPC is optional WM_COPYDATA to an
  already-running Everything instance.
- **No permissions model inside the crate.** The caller decides which roots
  and catalogs to configure (`CatalogConfig` / `FileScanConfig` are fully
  injectable) and is responsible for any consent UX, sandboxing and
  auditing around the call.
- **The core never executes anything.** Activation returns an `Action`
  value; the caller executes it (the UI uses `ShellExecuteW`). This keeps
  tests and future callers in control (`src/model.rs`: "The UI executes it;
  the core never launches anything itself").
- **Every provider is cancellable** and reports partial results honestly via
  `ProviderStatus::Partial`.

## Types

```rust
use search_core::{
    Action, CancelToken, FileUpdate, SearchHit, SearchRequest, SearchService,
    Source, SourceMask,
};
use search_core::cancel::CancelSource;
use search_core::engine::{FileSearcher, FileSourceKind, SearchConfig};
```

- `SearchRequest { query, limit, sources }` — one immutable request;
  `SearchRequest::new("display").with_limit(20).with_sources(SourceMask::ALL)`
  (limit is clamped to ≥ 1; default 40).
- `SearchHit { item: SearchItem, score, ranges }` — a ranked item plus
  matched character ranges into `item.title` for highlighting.
  `SearchItem { id, title, subtitle, source, action, path, keywords }`.
- `Action::OpenPath(PathBuf)` / `Action::OpenUri(String)` — what activating a
  hit means; `action.target()` gives the display string.
- `Source::{App, Setting, File, Folder}` and `SourceMask` (`ALL`, `APPS`,
  `SETTINGS`, `FILES`, `NONE`, `toggle`, `contains`).
- `ProviderStatus::{Disabled, Unavailable, Idle, Scanning, Partial, Ready,
  Error}` with `label()` and `is_terminal()`.
- `FileUpdate` — streamed file-provider updates:
  `Hits(Vec<SearchHit>)`, `Status(ProviderStatus)`,
  `Done { status, scanned, elapsed_ms, source: FileSourceKind }`.
- `CancelSource` / `CancelToken` — generation-based cancellation:
  `CancelSource::new()`, `source.token()`, `source.cancel()` cancels every
  outstanding token; `CancelToken::never()` for "no cancellation".

## Example: local results (apps, settings, recents)

```rust
use search_core::{SearchRequest, SearchService, SourceMask};
use search_core::engine::SearchConfig;

let service = SearchService::new(SearchConfig::default());

let request = SearchRequest::new("display")
    .with_limit(20)
    .with_sources(SourceMask::ALL);

// Fast, synchronous: apps, settings and recent items only.
let hits: Vec<SearchHit> = service.search_local(&request);
for hit in &hits {
    println!("{} [{}] {}", hit.title(), hit.source().label(), hit.item.subtitle);
}
```

## Example: file results on a worker thread, with cancellation

`FileSearcher` is `Clone + Send`: hand a copy to a worker thread, keep the
catalog on your own thread. The sink runs on the worker thread.

```rust
use std::sync::Arc;
use search_core::cancel::CancelSource;
use search_core::engine::FileUpdate;
use search_core::{SearchRequest, SearchService};
use search_core::engine::SearchConfig;

let service = SearchService::new(SearchConfig::default());
// Optional: attach a running Everything index (nothing is bundled).
// let client = search_core::providers::everything::EverythingClient::connect();
// let service = service.with_everything(client.map(Arc::new));

let cancel = CancelSource::new();
let request = SearchRequest::new("report").with_limit(40);

let searcher = service.file_searcher();          // Clone + Send
let token = cancel.token();
let worker = std::thread::spawn(move || {
    let mut hits = Vec::new();
    let status = searcher.search(&request, &token, &mut |update| match update {
        FileUpdate::Hits(mut new) => hits.append(&mut new),
        FileUpdate::Status(_) => {}
        FileUpdate::Done { status, scanned, elapsed_ms, source } => {
            eprintln!("{source:?} {status:?} scanned={scanned} {elapsed_ms}ms");
        }
    });
    (hits, status)
});

// When the user types again or the request is abandoned:
cancel.cancel();                                  // worker stops at its next check
let (hits, status) = worker.join().unwrap();
```

Backend selection happens per query before any work starts
(`FileSearcher::source`): path-looking queries use path completion, then a
running Everything index if attached, then the bounded quick scan, else
`Disabled`. An empty query does no file work at all.

For callers that do not want their own worker,
`SearchService::search_files(&request, &cancel, &mut sink)` runs the same
stream synchronously.

## Example: activation

```rust
use search_core::{Action, SearchRequest, SearchService};
use search_core::engine::SearchConfig;

let mut service = SearchService::new(SearchConfig::default());
let hit = service
    .search_local(&SearchRequest::new("terminal"))
    .into_iter()
    .next()
    .expect("a hit");

// Records the launch in local history (ranking boost) and hands back the
// action. The caller decides when and how to execute it.
let action: Action = service.activate(&hit);
match action {
    Action::OpenPath(path) => { /* e.g. ShellExecuteW "open" on path */ }
    Action::OpenUri(uri)   => { /* e.g. ShellExecuteW "open" on the ms-settings: URI */ }
}
```

## Configuration surface

`SearchConfig::default()` is production-shaped; every path is injectable for
tests or sandboxed callers:

```rust
use search_core::catalog::CatalogConfig;
use search_core::engine::SearchConfig;
use search_core::providers::filescan::FileScanConfig;

let config = SearchConfig {
    catalog: CatalogConfig {
        app_roots: vec![/* Start Menu dirs */],
        path_dirs: vec![],
        recent_dir: None,
        history_path: None,          // None = in-memory history only
        include_path_apps: false,
        include_recent: false,
        recent_limit: 0,
    },
    files: FileScanConfig {
        roots: vec![/* allowed roots */],
        budget: std::time::Duration::from_millis(300),
        max_entries: 150_000,
        max_results: 40,
        workers: 4,
        max_depth: 24,
    },
    enable_everything: false,        // assistant may opt out of the index
    enable_file_scan: true,
    file_result_limit: 40,
};
```

Lower-level pieces are also public for callers that want them directly:
`Query::parse` (path hints, Everything syntax detection), `Matcher` /
`score_text` (the fuzzy matcher), `Catalog` (app/settings/recent catalog
with `search(&query, mask, limit)`), `EverythingClient` (`connect()`,
`with_ipc_window(hwnd)`, `available()`, `query(text, limit, &cancel)`), and
`providers::path` / `providers::filescan`.

## What the UI adds on top (not part of this API)

Global hotkey, tray, window management, the action strip (reveal/copy
choices are UI-level `Choice`s built from `SearchHit`), source filter chips,
footer status rendering, and the scripted GUI test driver. An assistant
integration replaces all of that with its own interaction model while
reusing every type above.

## Jarvis integration (deferred)

Jarvis does not exist in this repository yet, so nothing here integrates with
it. No AI model, voice assistant, network client or prompt handling is
implemented in Search, and this document is only the minimal typed contract
for when Jarvis exists:

```rust
// The caller builds a request and owns cancellation.
let request = SearchRequest::new(user_text)
    .with_limit(20)
    .with_sources(SourceMask::ALL);
let cancel = CancelSource::new();

// Fast synchronous portion (apps, settings, recents).
let local: Vec<SearchHit> = service.search_local(&request);

// File portion on a worker thread, streaming typed updates.
let searcher = service.file_searcher();          // Clone + Send
let token = cancel.token();
searcher.search(&request, &token, &mut |update: FileUpdate| { /* ... */ });

// Activation is a value, never an execution.
let action: Action = service.activate(&chosen_hit);
```

The contract: typed inputs (`SearchRequest`), typed outputs (`SearchHit`,
`FileUpdate`), cooperative cancellation (`CancelToken`), and `Action` values
the caller executes under its own permission, consent and audit model.
`search_core` stays deterministic and side-effect free; Jarvis would own the
conversation, permissions and logging layers.
