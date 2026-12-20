# packages-bench

`packages-bench` is a small, read-only benchmark harness for comparing WinGet access approaches on the owner’s Windows PC. It is intentionally independent of the unmerged Packages adapters in other PRs.

## Approaches and operations

The crate covers:

- `cli`: direct `winget` commands with fail-closed table/show parsing;
- `com`: `Microsoft.Management.Deployment` catalog calls through the reviewed PowerShell engine’s diagnostic COM factory, or an owner-supplied external COM JSON probe;
- `powershell`: `Microsoft.WinGet.Client` cmdlets through a new PowerShell host;
- `rest`: owner-approved `Microsoft.Rest` read endpoints through `curl.exe`;
- `index`: owner-supplied SQLite copies through `sqlite3.exe -readonly` and reviewed SQL templates.

Operations are `list-installed`, `search`, `show`, `check-updates`, `install-startup`, and `uninstall-startup`. The last two are help/options/cmdlet-discovery proxies only. REST and index return `unsupported` where a remote catalog cannot provide local installed state or start an installer; the harness does not invent a timing for those combinations.

UniGetUI is documented as a reference in `docs/packages/PERFORMANCE-DEEP-DIVE.md`, not timed through its GUI. The default COM/PowerShell probes include a new PowerShell host, so they are not pure in-process COM/runspace measurements.

## Safety defaults

- Live probes run only on Windows and sequentially; approach order alternates between repetitions.
- `--com-probe` is disabled by default. An external probe must be owner-reviewed, accept `--operation`, `--query`, `--id`, and `--source`, emit the documented JSON envelope, and perform read-only operations only; do not point it at an installer or arbitrary command.
- No real install, upgrade, or uninstall command is available. No installer is downloaded or cancelled.
- CLI reads use `--disable-interactivity`. Structured source reads are skipped until `--assume-source-agreements-accepted` is explicitly supplied after owner review. No acceptance flag is passed; the COM script sets `AcceptSourceAgreements = $false`.
- REST requires an owner-supplied HTTPS URL (or explicit loopback HTTP), rejects credentials/query strings/fragments, and does not follow redirects. The default pre-indexed community source is not treated as REST.
- Index reads require an owner-supplied file and use `-readonly`. SQL is limited to one read statement; writes, multiple statements, comments, `PRAGMA`, attachment, extension loading, and transaction control are rejected.
- `--approve-index-direct` is a separate owner attestation for schema, freshness, trust, and fallback review. It affects decision eligibility only.
- Child output is capped per stream, errors are sanitized, and reports contain counts/hashes rather than raw package rows or raw stdout/stderr.
- The standard-library timeout kills/waits for the direct child where possible; it is not a Windows job-object tree kill. Check for leftover processes after a timeout.

## Run

See [`docs/packages/BENCHMARK-RUNBOOK.md`](../../docs/packages/BENCHMARK-RUNBOOK.md) for the exact owner commands, preflight, optional REST/index setup, and paste-back checklist.

From the repository root on Windows:

```powershell
cargo run --release --locked --manifest-path apps/packages-bench/Cargo.toml -- `
  --runs 7 --approaches cli --output packages-bench-cli.json
```

Use `--help` for all flags. The program prints a table and writes pretty JSON. It returns a nonzero status if any probe failed, but still writes the report so failures remain visible.

## Statistics and decisions

The first process per operation/approach is labelled `cold`; later processes are `warm`. This is not a reboot or persistent COM/runspace measurement. Latency statistics use successful samples only; failure, unsupported, and skipped counts remain in the report. The p95 calculation uses the nearest-rank method and the median averages the two middle values for even-sized samples.

The default decision rule requires a successful cold run, five successful warm runs, failure rate ≤5%, matching core ID/version/source hashes, warm p95 improvement of at least 20% and 50 ms, and cold p95 no more than 1.25× CLI. Name/publisher/detail differences still need owner review. Index-direct also requires explicit owner approval. Otherwise CLI is retained. See `src/decision.rs` and the deep-dive for the exact rule and its limitations.

## Linux verification

```bash
cargo test --locked --manifest-path apps/packages-bench/Cargo.toml
cargo clippy --locked --manifest-path apps/packages-bench/Cargo.toml --all-targets -- -D warnings
cargo check --locked --manifest-path apps/packages-bench/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
```

Fixtures under `tests/fixtures` are synthetic recorded-shaped inputs and invented durations. They test parsing, hashing, statistics, report generation, safety validators, and decision arithmetic; they are not performance results. Live WinGet/COM/PowerShell/REST/SQLite timing remains owner-PC work.

## Dependencies and licence

The crate is MIT OR Apache-2.0 and forbids unsafe Rust. Its only direct dependencies are pinned `serde` and `serde_json` for structured output; process execution, parsing, statistics, hashing, and reporting are implemented in this crate. See [`THIRD_PARTY.md`](THIRD_PARTY.md) for the dependency/SBOM inventory and upstream notices. No GPL or Python code is included.
