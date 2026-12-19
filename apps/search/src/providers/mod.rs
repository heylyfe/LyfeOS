//! Search providers. The catalog (apps/settings/recent) lives in
//! [`crate::catalog`]; these modules supply filesystem results.

pub mod everything;
pub mod filescan;
pub mod path;
