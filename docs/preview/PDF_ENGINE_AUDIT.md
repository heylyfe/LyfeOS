# PDF engine audit

## Decision

The PDF increment uses **`hayro` 0.10.0 exactly**, from crates.io, with its default `embed-fonts` and `embed-cmaps` features. This raises the Preview crate MSRV to **Rust 1.92**. Hayro is a pure-Rust, CPU-only page rasterizer; no PDFium DLL, external process, runtime download, JavaScript engine, or network service is added.

Default integration decisions:

- Page indices are zero-based in the renderer and worker protocol; the UI displays page + 1.
- Every open or page navigation starts a fresh worker. No document or render cache crosses requests.
- Only the requested page is rendered, downscale-only, onto a white background and returned as bounded straight-alpha RGBA8.
- `RenderContent::PAGE` excludes annotations. Links, forms, JavaScript, attachments, embedded files, and external actions are not invoked.
- Only hayro's embedded font and CMap resolvers are used. There is no file or network resolver.
- Glyph caching is disabled to avoid unbounded cross-glyph cache growth.
- The document cap is 1,000 pages. Source page axes use the existing conservative 16,384 image-dimension cap; output uses the existing thumbnail, pixel, and allocation caps.
- Invalid, encrypted, malformed, crashed, timed-out, and over-budget inputs fail closed to the UI fallback. There is no silent in-process fallback for untrusted files.

## License and redistribution

Hayro and its hayro sub-crates declare **Apache-2.0 OR MIT**:

- Project: https://github.com/LaurenzV/hayro
- License files: [Apache-2.0](https://github.com/LaurenzV/hayro/blob/main/LICENSE-APACHE) and [MIT](https://github.com/LaurenzV/hayro/blob/main/LICENSE-MIT)
- Upstream notices: https://github.com/LaurenzV/hayro/blob/main/NOTICE.md

For redistribution planning, the default is to choose the **Apache-2.0** branch for hayro crates and preserve the applicable license, copyright, and `NOTICE.md` attributions. The NOTICE records adaptations from PDFBox, pdf.js, and the png crate. Final packaging must include those notices and the notices for every other selected dependency branch.

`cargo metadata --locked` reports **196 packages**, including development and target-specific packages. No GPL, LGPL, AGPL, SSPL, or proprietary license is declared. The only MPL-2.0 packages remain the pre-existing `resvg` and `usvg`. This is metadata evidence, not legal advice or a vulnerability scan.

The pinned `hayro` and `hayro-interpret` crates forbid unsafe code at their own crate level. That does **not** make the entire transitive graph unsafe-free; the worker sandbox remains required.

## Exact binary-size measurement

Measurements use `x86_64-unknown-linux-gnu`, rustc 1.100.1, the locked dependency graph, and:

```bash
CARGO_INCREMENTAL=0
RUSTFLAGS='-C opt-level=z -C debuginfo=0 -C codegen-units=1 -C strip=symbols'
cargo build --release --locked --bin preview-worker
```

| Build | Worker bytes | MiB | SHA-256 |
|---|---:|---:|---|
| Baseline at `0866cb8`, before PDF | 3,625,848 | 3.458 | `a5c3f4d82860e3de2a002501c6fe5f336e02c35679a9af887b909b3af42ec7df` |
| PDF increment | 9,588,608 | 9.144 | `604d3d72ed3aa3cd09fb32128c07c1f5a4d54671a8b68bc55afc2afe5c438563` |
| **PDF-related delta** | **5,962,760** | **5.687** | Not applicable |

These are exact Linux worker measurements for this increment, not estimates and not a claim about final Windows size. No binary is committed. A Windows release binary must be measured separately after the Windows backend and UI increments.

## Alternatives reviewed

| Engine | License and size | Security/maintenance evidence | Decision |
|---|---|---|---|
| **hayro 0.10.0** | Apache-2.0 OR MIT; measured delta above | Pure Rust; pinned crate documentation reports 1,500+ regression PDFs. Robustness and security limitations are detailed below. | **Adopted only inside the existing disposable worker.** |
| PDFium with `pdfium-render` 0.9.x | PDFium is BSD-3-Clause; the Rust wrapper is MIT OR Apache-2.0. No binary was downloaded, so no exact PDFium size is claimed. | Chromium PDFium has an active security-response and fuzzing ecosystem, but repeated native memory-safety fixes and a large C++ attack surface. Common `bblanchon/pdfium-binaries` packages add third-party binary provenance and DLL redistribution requirements. | **Not adopted in this increment.** A pure-Rust engine fits the existing build and worker boundary without an external native runtime. |
| `pdf` 0.10.0 and similar pure-Rust parser crates | MIT for `pdf` 0.10.0 | Parsing alone does not provide the required complete page rasterizer. | **Rejected as a standalone rendering engine.** |
| MuPDF/AGPL | AGPL/commercial licensing | Copyleft is incompatible with the Preview binary policy. | **Rejected.** |

## Hayro security track record and limitations

This is a limited public-source review, not a guarantee that vulnerabilities are absent.

- The project has **no SECURITY.md and no published GitHub security advisories** at review time. Its own README says robustness work remains and that timeouts and OOM errors can still be triggered. The absence of advisories is not evidence of safety.
- The pinned crate documentation reports more than 1,500 regression PDFs and crate-level unsafe-code prohibitions for `hayro` and `hayro-interpret`.
- [Issue #1749](https://github.com/LaurenzV/hayro/issues/1749) reported unbounded lattice-row growth with `/VerticesPerRow 0` in 0.9.0; fix PR #1755 predates 0.10.0.
- [Issue #1864](https://github.com/LaurenzV/hayro/issues/1864) reported a cached-glyph integer overflow in 0.9.0; fix PR #1932 is listed in the 0.10.0 release notes. Preview additionally disables glyph caching.
- [Issue #1610](https://github.com/LaurenzV/hayro/issues/1610) reported exponential/quadratic inline-image parsing and stack exhaustion. Fix PR #1979 landed **after** 0.10.0. The PDF test suite reproduces stack exhaustion against the real worker and verifies that the parent contains the crash/timeout.
- [Issue #1971](https://github.com/LaurenzV/hayro/issues/1971) reported a negative-dash hang with hayro 0.10.0 and kurbo 0.13.1. Fix PR #1974 landed after 0.10.0. This lockfile selects **kurbo 0.13.2**, whose locked source clamps dash lengths with `max(0.0)`; the regression test renders successfully. This specific result must not be generalized to other hayro/kurbo versions.
- `cargo audit` is not installed and was not run. No RustSec-clean claim is made. Exact direct versions and the lockfile are mandatory; updates require a new security/license review and hostile tests.

The cooperative two-second parser deadline cannot interrupt hayro. The authoritative boundaries are the external five-second wall-clock kill/reap, five-second CPU limit, 512 MiB address-space limit, seccomp file/socket/process denial on Linux, and the future Windows restricted-token/Job Object/no-network backend. `LocalRenderer` remains trusted-input/test-only.

## Verification evidence

- Eight PDF tests pass, including real worker protocol v2 page navigation, active-content exclusion, malformed/truncated input, huge pages, page/pixel/allocation caps, huge inline images, inline-image stack containment, and the locked-Kurbo dash regression.
- The complete Linux suite passes: **62 tests**.
- `cargo check --locked --target x86_64-pc-windows-msvc --all-targets` passes. This is a compile-check, not Windows runtime or sandbox validation.
- Validation memory peaked at 956 MiB in the initial full debug build and 837 MiB in the final debuginfo-disabled Linux test build; both completed without an out-of-memory failure. The final MSVC compile-check peaked at 761 MiB.
