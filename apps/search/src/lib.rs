//! Search foundations for LyfeOS Search.
//!
//! This crate is the reusable, UI-independent half of the Search app:
//! typed request/result models, the matcher and ranker, the app/settings
//! catalog, optional Everything index integration and a bounded file scanner.
//! The Win32 UI lives in the `lyfe-search` binary, so a future assistant can
//! consume the same narrow API without linking any window code.
//!
//! Design constraints:
//! - no external crates and no Chromium/WebView;
//! - no background indexing of its own: Everything is used when present,
//!   otherwise a bounded, cancellable walk runs only while a query is active;
//! - every provider is cancellable and returns partial results honestly.

pub mod cancel;
pub mod catalog;
pub mod engine;
pub mod history;
pub mod matcher;
pub mod model;
pub mod providers;
pub mod query;
pub mod rank;
pub mod storage_feed;

pub use cancel::{CancelSource, CancelToken, Cancelled};
pub use engine::{FileUpdate, SearchConfig, SearchService};
pub use matcher::{score_text, Match};
pub use model::{
    Action, FileHit, ProviderStatus, SearchHit, SearchItem, SearchRequest, Source, SourceMask,
};
pub use query::Query;
