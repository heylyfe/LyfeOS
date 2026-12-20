//! Framework-neutral design tokens for LyfeOS.
//!
//! The canonical source is [`EMBEDDED_JSON`], a plain JSON file that any
//! framework or tool can read directly. This crate parses it, resolves
//! `{pointer.to.token}` aliases, and exposes WCAG contrast math so tests and
//! consumers can enforce accessibility invariants.

mod color;
mod tokens;

pub use color::{ParseColorError, Rgb};
pub use tokens::{ContrastPair, TokenError, TokenSet};

/// Canonical design tokens, shared by every framework consumer.
pub const EMBEDDED_JSON: &str = include_str!("../design-tokens.json");
