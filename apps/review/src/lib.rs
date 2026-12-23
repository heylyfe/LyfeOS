//! Reads what changed in a Git folder, so that you can check the work of an
//! agent: file by file, with ticks and comments to copy back to it.
//!
//! It never changes the folder, and runs no program that the folder asks for.

pub mod diff;
pub mod git;
pub mod notes;
