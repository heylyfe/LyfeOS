# Canonical design-token snapshot

`design-tokens.json` is a byte-for-byte snapshot of the canonical file from draft PR #18, **Shared design tokens**:

- Source: [PR #18](https://github.com/heylyfe/LyfeOS/pull/18), `crates/design-tokens/design-tokens.json`
- Source commit: `af1105cef96996c75ed9f2e6cdee05fbd063550f`
- Git blob: `74f4cf38ce3eecea4aa35f3961a4a1ddc6debc82`
- SHA-256: `5c510a57f051a670a9eacaa64087fbf5397f18e25d6b8bf4898ce0a20afd2a36`
- Size: 10,450 bytes

The standalone clipboard crate does not use a path or Git dependency on PR #18. That draft has no root Cargo workspace, so its subdirectory crate is not a clean standalone Cargo dependency. A reviewed snapshot keeps this crate offline-buildable and prevents an open PR branch from silently changing the popup. The JSON is embedded at compile time; the application performs no network access to load it.

The snapshot was verified against the source Git blob with `cmp`, `git hash-object`, and `sha256sum`. Updating tokens is an explicit change: review the new canonical commit, replace the JSON and the source constants in `src/theme.rs`, update this record, and run the mapping/contrast tests and both target compile-checks.
