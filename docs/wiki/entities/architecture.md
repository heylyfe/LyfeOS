# Architecture (proposed)

Status: proposal on `main`. Partly in use on `vibe/main` (checked at b9d5e7a).

- [verified] docs/ARCHITECTURE.md proposes `apps/`, `shared/ui/`, `shared/core/`, `services/`, `tests/`, `benchmarks/`, `docs/` and `tools/`.
- [verified] It proposes independently installable apps, versioned interfaces and on-demand services.
- [verified] It asks for native C#/WinUI/WPF and Rust prototypes to be compared before a stack is chosen.
- [verified] `main` tracks no source, build or test files. `vibe/main` uses `apps/`, `services/`, `tests/`, `benchmarks/` and `docs/`, and puts shared code in `crates/` rather than the proposed `shared/`.
- [verified] The apps are mostly Rust. Most windowed apps draw directly with Win32; Clipboard and Preview use eframe/egui; Terminal is C++.
- [open] The shared UI framework has not been chosen. `docs/design/UI-FRAMEWORK-EVALUATION.md` on `vibe/main` says "no framework is selected" and that nothing has been measured on the target PC. The choice needs those measurements, then the owner's decision and a decision record.
