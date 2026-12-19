//! LyfeOS storage-analysis engine.
//!
//! Read-only scan of a folder or NTFS volume into a compact struct-of-arrays
//! tree, with logical, allocated and physical (hard-link de-duplicated) size
//! metrics, a binary snapshot cache, a squarified treemap layout and an
//! incremental USN reader.
//!
//! The streaming MFT reader and SoA tree are adapted from RustyFiles
//! (MIT, https://github.com/gelenmedya/rustyfiles). See NOTICE.md.

pub mod cache;
pub mod changes;
pub mod engine;
pub mod explorer;
pub mod mft;
pub mod model;
pub mod treemap;
pub mod usn;
pub mod walk;
pub mod feed;
