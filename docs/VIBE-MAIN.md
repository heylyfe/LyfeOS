# vibe/main

`vibe/main` is `main` plus all the draft PRs and feature branches from the vibe work, combined with normal merge commits so that everything builds and tests together. Created 2026-12-20 at Marie's request.

- `main` is untouched. Nothing was pushed to, merged into or changed on `main`.
- The original PRs (#13 to #25) are still open drafts, unchanged. `vibe/main` only reads their branches.
- No force pushes. Every merge is a `--no-ff` merge commit, so `git log --first-parent vibe/main` lists them in order.
- Base: `main` at `d763fa2`.

## What was merged, in order

| # | Source | Branch | Commit merged | Merge commit | Adds |
|---|---|---|---|---|---|
| 1 | PR #15 CI | `claude/project-thread-1b0zvk` | `d6ecd8d` | `9cec9d4` | `.github/workflows/rust.yml` |
| 2 | PR #17 ROADMAP | `claude/project-thread-gkb5km` | `61a0929` | `7f780c4` | Full roadmap in `ROADMAP.md` |
| 3 | PR #18 design tokens | `vibe/design-tokens-298350` | `af1105c` | `ed27ee4` | `crates/design-tokens`, `docs/design/` |
| 4 | PR #19 Archive | `vibe/archive-crate-ffbcc0` | `1de4926` | `71ba17d` | `apps/archive` |
| 5 | PR #21 Packages spec | `vibe/packages-spec-c2378f` | `cc2dd93` | `86e2884` | `docs/packages/SPEC.md` |
| 6 | PR #24 UI framework evaluation | `vibe/ui-framework-evaluation-c12998` | `d41979b` | `b808752` | `docs/design/UI-FRAMEWORK-EVALUATION.md` |
| 7 | Explorer, Search, Storage | `feature/storage-search-live` | `dc87098` | `eb42e84` | `apps/explorer`, `apps/search`, `apps/storage` |
| 8 | PR #20 review fixes | `vibe/review-storage-search-live-af5ee4` | `195272a` | `6579be3` | GUI test lock fix, dead code removal |
| 9 | PR #13 JARVIS Core | `vibe/jarvis-7c32a2` | **`409a001`** | `e8dd4cf` | `apps/jarvis`, `docs/jarvis/` |
| 10 | PR #14 Voice | `vibe/jarvis-voice-ab58a0` | `434bd43` | `a2686a9` | `services/voice`, `services/voice-espeak`, `services/voice-tinyasr` |
| 11 | PR #16 Core to Voice bridge | `claude/project-thread-mfo6so` | `a220eb1` | `916a4a0` | `apps/jarvis-voice-bridge` |
| 12 | PR #22 Clipboard | `vibe/clipboard-64f74d` | `0a7ebcd` | `4ba9975` | `apps/clipboard` |
| 13 | PR #23 Preview | `vibe/preview-crate-b9d737` | `4f643de` | `ce3821c` | `apps/preview` |
| 14 | PR #25 Packages core | `vibe/packages-core-c2378f` | `b68045d` | `33133f2` | `apps/packages` |
| 15 | PR #15 update | `claude/project-thread-1b0zvk` | `e99ac05` | `40f8cbc` | Bridge and Packages CI entries (superseded, see below) |

PR #25, Clipboard and Preview were requested after the first merges were done, so they were merged on top instead of rewriting history. They touch only their own folders (plus one line in `docs/THIRD_PARTY.md`), so the order makes no difference to the result.

The JARVIS Core merged is PR #13 head **`409a001`**. If the Core chat pushes its language fix after that, merge `vibe/jarvis-7c32a2` into `vibe/main` again (and then `claude/project-thread-mfo6so` if PR #16 is refreshed).

## Merge conflicts and how they were resolved

1. **`docs/DESIGN.md`** (feature/storage-search-live vs PR #18). Main said "Proposed palette cobalt, sky, paper, lilac, ink ... Three Explorer concepts before approval"; the branch replaced that with the owner-approved Explorer palette (2026-12-19) and approved layout. Kept the branch text, since the palette was approved after the proposal, and kept PR #18's link to the tokens package at the top.
2. **`ROADMAP.md`** (PR #13 vs PR #17). PR #13 said JARVIS was an isolated Core prototype pending the gate; PR #17 says JARVIS is active by owner decision (2026-12-20). Kept PR #17's newer wording and added PR #13's pointers to `apps/jarvis` and `docs/jarvis/`.
3. **`docs/THIRD_PARTY.md`** (PR #13 vs PR #19). Both added a section. Kept both (Archive, then JARVIS).
4. **`docs/THIRD_PARTY.md`** (PR #23 vs the above). Kept all sections and added Preview's "App audits" entry after them.
5. **`.gitignore`** (PR #14, then PR #16). Each added `!…/src/bin/` exceptions so `bin/` does not hide Rust binary sources. Kept every exception (JARVIS, Voice, bridge) next to the `bin/` rule and dropped a duplicate `target/` line.
6. **`.github/workflows/rust.yml`** (PR #15 update `e99ac05`). Kept the `vibe/main` version described below, which already covers the bridge and Packages crates.

## Changes made only on vibe/main

- **CI workflow.** On `vibe/main` every crate is in the tree, so the "build from the feature branch if missing" fallback was removed and each job builds from the current ref. The matrix now covers all 13 crates. Pushes to `vibe/main` trigger it (plus `main`, PRs, weekly schedule and manual dispatch, as before).
- **New CI job "Matrix covers every crate, no binaries or secrets".** Fails if any tracked `Cargo.toml` has no matrix entry, or if a binary, model, disk image, audio file, key or `.env` file is tracked.
- **`services/voice-tinyasr/tests/cli_args.rs`.** The TinyASR worker's only test needs real models and is ignored, so CI's "no tests ran" check failed it. Added five model-free tests of the worker's command line (missing arguments, unknown flags, bad values, missing model files). They run the real binary and need no assets.
- **`ROADMAP.md`.** Added a "Code on the vibe/main branch" section with what exists per app and its phase.

## Not merged, and why

- **`feature/monitor-argus-launcher`** (Argus audit, launcher scripts, fork records, 13 commits). Not part of the requested list and has no Rust crate; the Monitor app itself lives on Marie's PC. Can be merged later with no expected conflicts beyond `ROADMAP.md`.
- **PR #9 `docs/desktop-workflows`** (ROADMAP additions). Not a vibe PR and not in the list; PR #17 rewrote the same roadmap, so it needs a manual merge.
- **`feature/explorer-p0p1`, `feature/search`, `feature/storage-engine`, `dev`.** Already contained in `vibe/main` (via `feature/storage-search-live`), either as ancestors or as identical patches.

## Checks

- No binaries, models, secrets or Windows media: the hygiene job passes, and a scan for common key and token patterns found nothing. The largest tracked files are source and JSON benchmark results (under 240 KB).
- GPL: the eSpeak worker (`services/voice-espeak`) stays a separate worker process, as decided. CI only builds and tests it.

### Local tests (Linux, cargo 1.97)

Every crate that builds on Linux passed `cargo test --locked`: design tokens, Archive, Voice, JARVIS Core, Voice TinyASR worker, Voice eSpeak worker, bridge, Clipboard, Preview and Packages. Explorer, Search and Storage use Windows APIs and are tested in CI only.

### GitHub Actions (windows-latest)

| Run | Commit | Result |
|---|---|---|
| [50637431944](https://github.com/heylyfe/LyfeOS/actions/runs/50637431944) | `89c5a4a` | 12 of 13 crates passed; Voice TinyASR worker failed "No tests ran" (fixed next) |
| [50637547751](https://github.com/heylyfe/LyfeOS/actions/runs/50637547751) | `92ec409` | All 12 crate jobs and the hygiene job passed |
| [50638147147](https://github.com/heylyfe/LyfeOS/actions/runs/50638147147) | `beed810` | All 13 crate jobs (Packages included) and the hygiene job passed |

`rustfmt` and `clippy -D warnings` are report-only. In the `92ec409` run, rustfmt reported differences in Archive, Design tokens, Explorer, JARVIS Core, Search, Storage and all three Voice crates; clippy reported lints in Archive, Design tokens, Explorer, Search, Storage and all three Voice crates. Clipboard, Preview and the bridge are clean.

None of this is a Windows, GPU or anti-cheat result on real hardware. Physical testing on Marie's PC is still needed.
