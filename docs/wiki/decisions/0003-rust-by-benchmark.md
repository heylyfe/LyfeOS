# Decision 0003: Rust first, but decided by benchmarks

Status: owner-documented principle, not a final stack decision.

- [verified] docs/RUST_CANDIDATES.md: "Rust is not automatically faster." Measure CPU, RAM, startup, UI responsiveness and file integrity against native alternatives on the same machine.
- [verified] docs/RUST_CANDIDATES.md: "Rust-first, not Rust-only." Choose by benchmark and Windows interoperability.
- [open] The shared UI framework has not been chosen. See [architecture](../entities/architecture.md).
