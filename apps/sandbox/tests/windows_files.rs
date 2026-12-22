//! Runs only on Windows, with the real `sandbox.exe`: needs no administrator.
//! Never run yet; see `docs/sandbox/OWNER-TESTS.md`.
#![cfg(windows)]

use sandbox_core::windows::check;
use std::path::Path;

/// One test, because both halves use the same folder.
#[test]
fn a_contained_program_cannot_reach_a_private_file_and_a_free_one_can() {
    let program = Path::new(env!("CARGO_BIN_EXE_sandbox"));
    assert_eq!(check::run(program, true), Ok(()));
    // The check must notice when there is no protection.
    let open = check::run(program, false).unwrap_err();
    assert!(open.contains("delete a private file"), "{open}");
}
