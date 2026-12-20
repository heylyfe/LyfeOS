# Packages benchmark owner runbook

Use this runbook on the owner’s Windows 11 PC. It is intentionally copy/paste oriented. The benchmark is read-only with respect to package installation: it never runs a real install, upgrade, or uninstall. WinGet reads can still refresh WinGet’s own source cache, and the optional index step uses an owner-supplied extracted copy; those side effects are called out below.

Do not run these commands on `main`, do not merge any PR, and do not run them against the JARVIS branches. Use the draft PR branch `vibe/packages-performance-deep-dive-c2378f` or the exact commit supplied with the PR.

## 1. Record the environment and stop conditions

Open a **non-elevated** Windows PowerShell. COM activation and installer behavior can differ under elevation; if the owner intentionally uses an elevated shell, record that fact and do not compare it directly with the non-elevated run. If the checkout is elsewhere, change only the `Set-Location` path to the PR checkout.

```powershell
Set-Location C:\LyfeOS
git checkout vibe/packages-performance-deep-dive-c2378f
git status --short
git rev-parse HEAD
$PSVersionTable.PSVersion
rustc --version
cargo --version
winget --version
Get-CimInstance Win32_OperatingSystem | Select-Object Caption, Version, BuildNumber
Get-Module -ListAvailable Microsoft.WinGet.Client | Select-Object Name, Version, Path | Format-List
where.exe winget
where.exe curl.exe
where.exe sqlite3
winget source list --name winget --disable-interactivity
Get-Process winget,WindowsPackageManagerServer,UniGetUI -ErrorAction SilentlyContinue |
  Select-Object Id, ProcessName
```

Paste the output back with the results. `where.exe sqlite3` is allowed to report that SQLite is unavailable; do not install anything just to complete the benchmark. If `Microsoft.WinGet.Client` is absent, the PowerShell/COM probes will be skipped or fail and that is a valid result to report.

**Stop conditions:**

- If `winget source list` shows a pending source/package agreement, stop before structured source reads. Do not add `--accept-source-agreements`, do not set `AcceptSourceAgreements = $true`, and do not change execution policy.
- If another package operation is active, ask the owner to finish it normally; do not kill a process or cancel an installer for a benchmark.
- If the owner is not comfortable attesting that all required source agreements are already accepted, omit `--assume-source-agreements-accepted`. Structured source samples will then be marked `skipped`; CLI can still be measured with `--disable-interactivity`.
- Do not use a REST URL containing a username, password, token, key, signature, query string, or fragment. The crate rejects these. Do not paste credentials into the results.

## 2. Build the crate

From the PR checkout:

```powershell
cargo build --release --locked --manifest-path apps/packages-bench/Cargo.toml
cargo test --locked --manifest-path apps/packages-bench/Cargo.toml
```

The tests are fixture tests, not Windows performance results. For the required cross-check on a machine with the MSVC target installed:

```powershell
cargo check --locked --manifest-path apps/packages-bench/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
```

## 3. Run the core CLI / PowerShell / COM comparison

First run without the attestation if the owner wants to see the safety skips:

```powershell
cargo run --release --locked --manifest-path apps/packages-bench/Cargo.toml -- `
  --runs 7 --query Microsoft.PowerShell --id Microsoft.PowerShell --source winget `
  --approaches cli,powershell,com --output packages-bench-safety-skips.json
```

After the preflight in section 1 is clean **and the owner explicitly confirms that the required source agreements are already accepted**, run the full core comparison:

```powershell
cargo run --release --locked --manifest-path apps/packages-bench/Cargo.toml -- `
  --runs 7 --query Microsoft.PowerShell --id Microsoft.PowerShell --source winget `
  --approaches cli,powershell,com --assume-source-agreements-accepted `
  --output packages-bench-core.json 2>&1 | Tee-Object packages-bench-core.txt
```

The flag is an owner attestation, not an agreement-acceptance flag. The COM script explicitly sets `AcceptSourceAgreements = $false`; the PowerShell script receives no `-AcceptSourceAgreements` parameter. The reviewed PowerShell documentation warns that non-interactive agreement behavior can vary by module version, so a skipped run is preferable to an unreviewed write.

The command runs six operations × three approaches × seven repetitions sequentially. It can take a while on a slow/offline source; the default per-probe safety timeout is 120 seconds. Do not interrupt a real installer—none is started by this command. If a probe fails, the JSON is still written and the command returns a nonzero status; paste the failure rather than rerunning blindly.

The install/uninstall rows are only:

- CLI `install --help` / `uninstall --help`;
- COM `CreateInstallOptions` / `CreateUninstallOptions`;
- PowerShell `Get-Command Install-WinGetPackage` / `Get-Command Uninstall-WinGetPackage`.

They are start-up proxies, not installer timings. PowerShell `show` is labelled reduced `find-metadata`; do not treat it as full CLI `show` parity.

The default COM probe is the reviewed PowerShell-host script. `--com-probe PATH` is optional and disabled by default; use it only for an owner-reviewed read-only executable that accepts `--operation`, `--query`, `--id`, and `--source` and emits the same JSON envelope. Do not point it at an installer, a shell command, or an unreviewed binary. An external probe can measure a persistent/in-process host differently, but its methodology must be included in the paste-back.

## 4. Optional REST measurement

Use this only for an owner-approved `Microsoft.Rest` source. **Do not substitute `https://winget.azureedge.net/cache` or `https://cdn.winget.microsoft.com/cache`:** those are pre-indexed source locations, not the reference REST API. No public REST endpoint is contacted by default.

Set the variable to the owner-approved base URL, without credentials or a query string, then run:

```powershell
$restBase = 'https://owner-rest.example/api'
cargo run --release --locked --manifest-path apps/packages-bench/Cargo.toml -- `
  --runs 7 --query Microsoft.PowerShell --id Microsoft.PowerShell --source winget `
  --approaches cli,rest --rest-base-url $restBase --rest-api-version 1.4.0 `
  --output packages-bench-rest.json 2>&1 | Tee-Object packages-bench-rest.txt
```

The REST probe uses only `GET packageManifests/{id}` and the read-only search operation `POST manifestSearch`; it does not call create/update/delete endpoints and does not follow redirects. List-installed, check-updates, and installer start-up are reported `unsupported` because a remote catalog cannot provide those local semantics. If no approved REST source exists, paste `REST not configured` instead of inventing a result.

## 5. Optional direct SQLite index measurement

### 5.1 Supply an existing extracted copy

The safest default is to use an **existing owner-approved `index.db` copy**. Do not download a full source index as part of this benchmark. Set `$index` to that existing file and verify it:

```powershell
$index = 'D:\owner-approved\index.db'
Test-Path -LiteralPath $index -PathType Leaf
where.exe sqlite3
```

If the owner only has `source.msix`, stop here and obtain explicit approval for a temporary extraction. With that approval, the following is the only extraction step; it writes to the owner’s temp directory and does not modify the source file:

```powershell
$sourceMsix = 'D:\owner-approved\source.msix'
$indexDir = Join-Path $env:TEMP 'packages-bench-index'
New-Item -ItemType Directory -Force -Path $indexDir | Out-Null
Expand-Archive -LiteralPath $sourceMsix -DestinationPath $indexDir -Force
$index = Get-ChildItem -LiteralPath $indexDir -Filter *.db -Recurse |
  Select-Object -First 1 -ExpandProperty FullName
$index
```

Record the source argument, file path (redacted if desired), file size, and last-write time. A file timestamp is not proof of freshness. Do not use an untrusted or modified index.

### 5.2 Discover and review the schema

```powershell
sqlite3 -readonly -json $index `
  "SELECT name, sql FROM sqlite_master WHERE type='table' ORDER BY name;" |
  Tee-Object packages-index-schema.json
```

Review the pasted schema before running the default templates. The included `probes/index/search.sql` and `show.sql` assume the reviewed `manifest`/`ids`/`names`/`versions` join shape. If the owner’s index has a different schema, do not run the default query and call the result a comparison. Supply corrected read-only `search.sql` and `show.sql` files in an owner-approved directory and pass `--index-sql-dir`.

The crate accepts only one `SELECT`/`WITH` statement, uses SQLite `-readonly`, and rejects writes, multiple statements, comments, `PRAGMA`, attachment, extension loading, and transaction control. Query/ID/source placeholders must be inside single-quoted literals. This is a guardrail, not proof that an arbitrary owner-supplied query is semantically equivalent.

### 5.3 Measure, then separately approve the decision candidate

Run the measurement without decision approval first:

```powershell
cargo run --release --locked --manifest-path apps/packages-bench/Cargo.toml -- `
  --runs 7 --query Microsoft.PowerShell --id Microsoft.PowerShell --source winget `
  --approaches cli,index --index-path $index `
  --output packages-bench-index.json 2>&1 | Tee-Object packages-bench-index.txt
```

Only after reviewing schema compatibility, result parity, snapshot freshness, source trust/signature provenance, delta/baseline implications, and fallback behavior may the owner rerun with:

```powershell
cargo run --release --locked --manifest-path apps/packages-bench/Cargo.toml -- `
  --runs 7 --query Microsoft.PowerShell --id Microsoft.PowerShell --source winget `
  --approaches cli,index --index-path $index --approve-index-direct `
  --output packages-bench-index-approved.json 2>&1 | Tee-Object packages-bench-index-approved.txt
```

`--approve-index-direct` changes decision eligibility only; it does not make the query faster or prove freshness. Without it, the decision rule retains CLI even if the index numbers are lower. List-installed, check-updates, and installer start-up remain `unsupported` for index-only reads.

## 6. What to paste back

Paste the following into the PR or the owner handoff, with credentials and unnecessary personal paths redacted:

1. The exact branch and `git rev-parse HEAD` output.
2. The section 1 environment, module, source, and process output.
3. `packages-bench-core.txt` and `packages-bench-core.json` (and the safety-skips JSON if collected).
4. REST/index table and JSON files only for approaches actually run, plus `packages-index-schema.json` for an index run.
5. Every failed/skipped/unsupported reason and any remaining `winget`, `WindowsPackageManagerServer`, PowerShell, curl, or sqlite3 processes noticed afterward.
6. The owner’s source-agreement attestation status and index approval status. Do not paste agreement text, tokens, cookies, or private source credentials.

The JSON intentionally contains counts and normalized hashes rather than raw package rows. It does contain the configured query, package ID, source, and some error/path text; redact those fields if they are sensitive.

## 7. Apply the decision rule

Use the `decisions` array in the JSON together with [`PERFORMANCE-DEEP-DIVE.md`](PERFORMANCE-DEEP-DIVE.md#7-benchmark-design-and-decision-rule), not just the fastest table row:

- Require a successful cold run, at least five successful warm runs, no hidden skipped/unsupported runs, failure rate ≤5%, and matching core normalized result hashes; review name/publisher/detail differences separately.
- Require warm p95 improvement of at least 20% **and** 50 ms over CLI, with successful cold runs and cold p95 no more than 1.25× CLI.
- Select per operation only; otherwise retain CLI.
- Require the separate owner index approval before index-direct can win. REST is not an automatic candidate for the default pre-indexed source.
- Never use these read timings to bypass install/uninstall consent, pin checks, publisher/source review, or rollback limits.

If the results are inconclusive, paste them as inconclusive. Retaining CLI is the intended default, not a failed benchmark.
