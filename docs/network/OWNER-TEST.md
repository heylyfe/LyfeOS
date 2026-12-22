# Windows owner test checklist

Status: **not yet run on a physical Windows PC**. Nothing in the Network window or the earlier history/Monitor changes has run on Windows in the sandbox. **Nothing ran on Windows.** Do not mark any item as passed from Linux tests, cross-compilation, CI, or synthetic output; every Windows result below remains `NOT RUN` until the owner records it.

## Safety and scope

- Use a standard, non-elevated terminal. Do not run as administrator.
- The `--fake`, `insights`, and `gaming-ping --fake` commands below are synthetic: they call no Windows network APIs and send no network traffic. They do not change adapter, DNS, route, QoS, or firewall settings. `network-history --demo` and `--file` likewise use fixed synthetic records and only read/write the explicitly named local file; query mode never creates or rewrites it.
- Inspector live mode reads local diagnostics and can send two DNS queries for `example.com`, one per sample. Gaming live mode requires `--live` plus an explicit target and sends ICMP echo requests only to that target; a chosen hostname also requires name resolution. Neither mode opens a browser, collects portal credentials, or changes settings.
- Live output can contain adapter names, selected targets, resolved addresses, and IP addresses. Redact them before posting results publicly.

## Network window in this PR

### Safety and active-network disclosure

- Use a standard, non-elevated terminal and do not approve an administrator prompt. The app requests no elevation and contains no connect, disconnect, repair, reset, registry, firewall, DNS, route, QoS, or adapter-configuration operation.
- Opening the window runs no diagnostic sample. One valid button click reads local state, sends one DNS A query for the entered hostname, and can send up to three 32-byte IPv4 ICMP echo requests with 750 ms timeouts: the selected router, Cloudflare public DNS `1.1.1.1`, and the entered website. Local evidence can stop the external probes early.
- These are active diagnostic packets, not a cloud backend or results upload. They necessarily reveal the PC's network source to the disclosed destinations. The app sends no HTTP request/page content, saves no history, and has no telemetry/result-upload path.
- The check is synchronous and can briefly pause the window. It creates no worker thread, timer, service, startup entry, or background monitor. Closing the window must leave no `network` process.
- Verdicts are heuristics from one DNS sample and at most one echo per target. `No single cause is proven` is a valid result for healthy, mixed, blocked, or contradictory evidence. `Provider` means the internet path beyond the router; Cloudflare is not identified as the ISP. ICMP timeouts can mean blocking rather than loss.
- Live output can contain adapter names, hostnames, IP addresses, resolved targets, and OS error text. Redact it before sharing.

### A. Check out and run automated checks without live probes

From the repository root in PowerShell:

```powershell
git fetch origin vibe/network-window-eaeeaa
git checkout -b network-window-owner-test FETCH_HEAD
rustup show active-toolchain
cargo fmt --manifest-path apps/network/Cargo.toml -- --check
cargo test --locked --manifest-path apps/network/Cargo.toml check::tests
cargo test --locked --manifest-path apps/network/Cargo.toml
cargo clippy --locked --manifest-path apps/network/Cargo.toml --all-targets -- -D warnings
cargo check --locked --manifest-path apps/network/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
```

Expected:

- The active toolchain ends in `x86_64-pc-windows-msvc`; otherwise record that limitation instead of substituting another target.
- Formatting, all tests, strict Clippy, and the MSVC check exit 0. The filtered slow-check run contains 16 tests covering Wi-Fi, router, provider, website, inconclusive/healthy evidence, timeouts, errors, invalid input, exact targets, and probe bounds.
- The tests use fake diagnostics/probes. They do not open the window, take a live sample, resolve a real hostname, or send DNS/ICMP traffic. A compile/check result is not a physical Windows or GUI pass.

Record the actual test count and every command result verbatim; do not copy the sandbox's results into the Windows column.

### B. Build the window and validate Setup registration

```powershell
cargo build --locked --release --manifest-path apps/network/Cargo.toml --bin network
$component = Get-Content -Raw apps/network/setup-component.json | ConvertFrom-Json
if ($component.id -ne "network" -or $component.exe -ne "network/network.exe") {
    throw "Unexpected Network Setup component"
}
$component
```

Expected: `network.exe` builds and links with the normal MSVC toolchain, and the component reports `id=network`, `name=Network`, no dependencies, and `exe=network/network.exe`. Record any missing SDK/`lib.exe` or linker error verbatim. The sandbox performed `cargo check`, not this release link.

To exercise the complete pack, use a disposable per-user output/key location:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-pack.ps1 `
  -Version "0.1.0-network-test" `
  -Out "$env:USERPROFILE\LyfeOS-pack-test" `
  -Key "$env:USERPROFILE\LyfeOS-keys\release-key.txt"
```

This builds **all** registered windowed apps, not just Network, and creates a release key if the named key is absent. Keep the key private. Run the resulting `setup.exe` without elevation, follow its prompts to install Network, and record the actual install location and result. The pack script and installer have not run in the sandbox. Authenticode/SmartScreen behavior and third-party notice inclusion remain release checks; see `apps/network/SBOM.md`.

### C. Owner-only manual window and live-network checks

Perform these steps yourself on your PC; no agent should open or automate the owner's desktop.

1. Start `network.exe` from the built `release` folder or the Setup install location. Before clicking, confirm the title, hostname field, one **Why is it slow?** button, one answer area, and the read-only evidence panel. Leave it open for 30 seconds: the answer must remain `Ready when you are.` and no history file or background process must appear.
2. Enter `https://example.com` and click once. Expected: `Check not run.` with hostname guidance. This input must be rejected before DNS sampling or ICMP probing.
3. Enter only an authorized hostname such as `example.com` and click once. Record the one-line answer and all evidence. Expected network activity is limited to the disclosed DNS query, router probe, `1.1.1.1` probe, and website resolution/echo, with early stop possible. A healthy or inconclusive result is not a failure. Stop and report any unexpected destination, upload prompt, settings prompt, or administrator request.
4. Compare read-only before/after state manually; the app must not change it:

   ```powershell
   Get-NetAdapter | Select-Object Name, Status, LinkSpeed
   Get-DnsClientServerAddress | Select-Object InterfaceAlias, ServerAddresses
   ```

5. Optionally reproduce a local failure only by changing your own network manually (for example, disconnect Wi-Fi), then click once and record the evidence/answer. Do not require a router/provider/website verdict on a network where that fault is not actually present. Restore your own connection manually afterwards.
6. Close the window and run:

   ```powershell
   Get-Process network -ErrorAction SilentlyContinue
   ```

   Expected: no matching process remains. Record any CPU/background activity observed while open; none is intended before or after a click.

### D. Keyboard, screen-reader, DPI, and contrast checks

- Unplug or ignore the mouse: Tab through the hostname, button, and evidence; focusing the button must not start a check, Space must activate it, and the read-only evidence must remain selectable/copyable. Record Enter-key behavior rather than assuming it.
- With Narrator or your usual screen reader, verify the window title, hostname label, button name/state, one-line answer, and evidence are announced in a useful order. Record actual speech/output; do not infer accessibility from control types alone.
- Check 100% and 150% DPI, dark/light theme, and Windows high contrast. Text must remain readable, controls must not overlap/clip, and the answer/evidence must remain visible. No animation is used.
- Record any focus, repaint, synchronous-pause, or high-contrast issue as a failure rather than hiding it.

### E. Network-window report template

```text
Windows edition/build: NOT RUN
Active Rust toolchain: NOT RUN
16 fake slow-check tests: NOT RUN
Full test count/result: NOT RUN
fmt / strict Clippy / MSVC all-target check: NOT RUN
Release build and linker result: NOT RUN
Setup component and full pack/install: NOT RUN
Invalid URL rejected before network activity: NOT RUN
Live answer, metrics, and exact observed targets: NOT RUN
Before/after adapter and DNS state: NOT RUN
Background process after close: NOT RUN
Keyboard and screen-reader output: NOT RUN
100%/150% DPI and dark/light/high-contrast result: NOT RUN
Unexpected prompts, destinations, uploads, or settings changes: NOT RUN
Redacted notes/attachment: NOT RUN
```

## Earlier Network core/history/Monitor checklist

### 1. Check out the PR and confirm the toolchain

From the repository root in PowerShell:

```powershell
git fetch origin vibe/network-history-9016cf
git checkout -b network-owner-test FETCH_HEAD
rustup show active-toolchain
```

Expected:

- `git checkout` reports `Switched to a new branch 'network-owner-test'`. If that local branch already exists, stop and choose an unused branch name rather than overwriting it.
- The active toolchain ends in `x86_64-pc-windows-msvc`. If it does not, stop and record the toolchain instead of substituting a GNU result.

### 2. Run automated Windows/MSVC checks

```powershell
cargo fmt --manifest-path apps/network/Cargo.toml -- --check
cargo test --locked --manifest-path apps/network/Cargo.toml --target x86_64-pc-windows-msvc
cargo clippy --locked --manifest-path apps/network/Cargo.toml --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo check --locked --manifest-path apps/network/Cargo.toml --target x86_64-pc-windows-msvc --examples
```

Expected:

- Formatting, Clippy, and the example check exit with code 0 and no warnings.
- All 49 platform-neutral tests (11 diagnostics, 13 insight, 11 gaming, 12 history, and two history-CLI tests) and four Windows-only unit/constructor/parser tests pass (53 total).
- The Windows tests open/close PDH, reject invalid DNS/gaming targets before network access, and check ICMP reply-header offsets/lengths; they do not take a live network sample.

Record any linker or runtime failure verbatim. A Linux `cargo check` is not evidence that this step passed.

### 3. Verify every synthetic finding, insight, and gaming state

Run each command exactly as written. Every command must exit with code 0 and print `mode=synthetic; no Windows APIs or network queries were used`.

```powershell
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake healthy
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake no-adapter
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake no-gateway
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake dns-not-configured
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake dns-failing
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake captive-portal
cargo run --locked --manifest-path apps/network/Cargo.toml --example insights
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --fake good
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --fake unstable
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --fake bad
```

| Scenario | Expected `headline=` | Expected evidence line |
|---|---|---|
| `healthy` | `No targeted network fault was detected in this sample.` | No evidence line. |
| `no-adapter` | `No network adapter was reported in this snapshot.` | `Evidence: observed adapter count: 0.` |
| `no-gateway` | `No gateway is configured on any connected adapter.` | `Evidence: up adapters: Fake Wi-Fi (fake-adapter); gateway count: 0.` |
| `dns-not-configured` | `No DNS server is configured on any connected adapter.` | `Evidence: up adapters with no DNS servers: Fake Wi-Fi (fake-adapter).` |
| `dns-failing` | `DNS query for example.com failed with status 9003.` | `Evidence: query name: example.com; raw DNS status: 9003.` |
| `captive-portal` | `Captive portal suspected, but upstream, routing, firewall, or NLM detection failures are also possible.` | `Evidence: NLM flags: 0x30; gateways: 192.168.1.1; successful DNS query: example.com.` |

The captive-portal result is a heuristic test, not proof that a portal exists.

The `insights` command must print this exact synthetic output (apart from Cargo's own build messages):

```text
mode=synthetic; no Windows APIs or network queries were used
latency (peak RTT): ▃▅??▆█
loss (X=timeout E=error !=mixed): ..XE..
latency advice: Possible packet loss or blocked probes; compare Wi-Fi, the router, and target/firewall behavior before changing settings.
latency evidence: 1/5 probes timed out (20.0%), with 1 probe errors excluded; replies=4, timeouts=1, errors excluded=1, mean RTT=25.0 ms, jitter=10.0 ms, p95 RTT=40.0 ms
Browser [#####-----] 45.0% bytes_sent=650 bytes_received=250
Chat [#---------] 10.0% bytes_sent=100 bytes_received=100
Unattributed [#####-----] 45.0% bytes_sent=250 bytes_received=650
usage advice: Some usage is unattributed; do not assign those bytes to the listed apps.
usage evidence: aggregate=2000 bytes, attributed=1100 bytes, unattributed=900 bytes (45.0%), top app=Browser (45.0%)
```

These fixed values test arithmetic and rendering only. They are not measurements from the owner's PC, and the timeout advice does not prove packet loss.

The gaming fake commands must finish with `sequence=10 observed_at=18.000s` and these states:

| Scenario | Expected state | Expected evidence |
|---|---|---|
| `good` | `state=good fresh=true` | `replies=10 timeouts=0 errors=0`, `jitter=2.0ms`, `p95_rtt=22.0ms`. |
| `unstable` | `state=unstable fresh=true` | `jitter=40.0ms`; reason says jitter is at or above 20 ms. |
| `bad` | `state=bad fresh=true` | `replies=9 timeouts=1 errors=0`, `timeout_ratio=10.00%`; reason says this is not a proven cause. |

#### Synthetic history and Monitor checks

These commands use four fixed synthetic records (good, unstable, bad, and unknown) and a local temporary file. They send no network traffic and change no network settings. The demo refuses to overwrite an existing file, so remove only the named temporary file before starting and afterwards.

```powershell
$history = Join-Path $env:TEMP "lyfe-network-history-owner.tsv"
Remove-Item $history -ErrorAction SilentlyContinue
cargo run --locked --manifest-path apps/network/Cargo.toml --bin network-history -- --demo $history
cargo run --locked --manifest-path apps/network/Cargo.toml --bin network-history -- --file $history --at 2026-01-01T00:00:30Z
cargo run --locked --manifest-path apps/network/Cargo.toml --bin network-history -- --file $history --at 2026-01-01T00:01:30Z
cargo run --locked --manifest-path apps/network/Cargo.toml --bin network-history -- --file $history --at 2026-01-01T00:02:30Z
cargo run --locked --manifest-path apps/network/Cargo.toml --bin network-history -- --file $history --at 2026-01-01T00:10:00Z
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --fake good
Remove-Item $history
```

Expected:

- The demo exits 0, reports `retained=4`, creates the file, and prints bad, recorded-unknown, and no-nearby-data-unknown examples. Running `--demo` again without removing it must fail rather than overwrite it.
- The `00:00:30Z` and `00:01:30Z` queries exit 0 and say `connection health was good` and `connection health was unstable`, with sequences 1 and 2 respectively.
- The `00:02:30Z` query exits 0 and says `connection health was bad`, selects the synthetic `2026-01-01T00:02:00Z` record, and includes `synthetic bad evidence` and `sequence=3`.
- The `00:10:00Z` query exits 0 and says `connection health was unknown` because the latest record is outside the five-minute lookback. It must not guess or interpolate a state.
- The fake good command includes a single-line `monitor=` beginning `Good:` and ending with its evidence-based reason. Fake unstable/bad commands begin `Unstable:`/`Bad:`; insufficient or stale data begins `Unknown:`.
- Querying a missing or corrupt file fails without creating or rewriting it. An invalid `--at` value fails; the accepted format is exactly `YYYY-MM-DDTHH:MM:SSZ`.

### 4. Run one live baseline without changing settings

1. Connect to a known-working network and record whether a VPN, hotspot, or filtered DNS service is in use. Do not change the configuration for this test.
2. In PowerShell, capture read-only references:

   ```powershell
   Get-NetAdapter
   ipconfig /all
   typeperf "\Network Interface(*)\Bytes Received/sec" -si 2 -sc 2
   ```

   On a non-English system, `typeperf` may require localized counter names; record that result rather than treating it as a core failure.

3. Run the live inspector:

   ```powershell
   cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect
   ```

Expected:

- The command prints `mode=live; each sample may send a DNS query for example.com`, then `live sample 1` and `live sample 2` approximately two seconds apart, and exits with code 0.
- Adapter names, up/down states, IP addresses, gateways, and DNS servers are consistent with `Get-NetAdapter` and `ipconfig /all`. IPv6 scope IDs are currently not modeled; record that known limitation separately.
- On the known-working connection, `internet=true` and DNS `outcome=Success` are expected. A different result is evidence to investigate, not something to hide.
- First-sample `bytes_received_per_second` and `bytes_sent_per_second` are `None`. Second-sample rates should be nonnegative numbers when the PDH instance is available; rates sampled less than one second apart must remain `None` rather than produce an error.
- `output_queue_length` and second-sample rates may be `None` with an explicit `issue` when Windows cannot resolve the friendly-name counter instance. Missing data must never appear as zero.
- Compare the PDH instance names printed by `typeperf` with the adapter names and any `PdhAddEnglishCounterW`/`PdhCollectQueryData` issues. Different instance names indicate a mapping limitation to fix, not a successful test.
- With Internet connectivity, a successful DNS probe, and a gateway present, no captive-portal finding is expected. A suspicion on this known-working baseline is a false positive to report.

Fail and report any panic, collector `DiagnosticError`, MSVC linker error, incorrect adapter/address association, or unexplained zero counter. Record counter availability limitations separately from those failures.

### 5. Opt-in gaming ping and integration checks

#### 5.1 Verify the read-only adapters with fakes

From the repository root, run:

```powershell
cargo test --locked --manifest-path apps/resource-engine/Cargo.toml --features network-adapter
cargo test --locked --manifest-path apps/automation/Cargo.toml --features test-workers,network-trigger -- --test-threads=1
```

Expected:

- Resource Engine passes 18 tests, including two network-adapter tests. Adapter reads do not increase the fake probe call count, and unknown/stale states remain unknown.
- Automation passes 51 tests with `test-workers,network-trigger` on the standard runner, including three network-trigger tests; any pre-existing owner-only test remains ignored rather than being forced. Events are limited to `entered-unstable`, `entered-bad`, and `recovered-good`, and reading a trigger does not increase the fake probe call count.
- The new network tests send no ICMP or DNS traffic and execute no automation action. Pre-existing worker tests retain their temporary-file/process boundaries. A `UserTrigger` remains plan data subject to dry run and explicit approval.

#### 5.2 Run explicit live target checks

Use a standard, non-elevated terminal. Choose only targets you are authorized to measure. Each command below sends real ICMP traffic; a hostname command can also send name-resolution traffic. Do not run these commands from CI or delegate them to an agent. No command changes network, QoS, firewall, adapter, route, DNS, or game settings.

1. **Owner-chosen IPv4 or game hostname.** Replace the example value with your chosen IPv4 address or hostname, then run:

   ```powershell
   $env:GAMING_TARGET = "OWNER_CHOSEN_IPV4_OR_HOSTNAME"
   cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --live --target $env:GAMING_TARGET --count 10
   ```

2. **Chosen adapter gateway.** First record the adapter GUID and gateway read-only:

   ```powershell
   Get-NetAdapter | Select-Object Name, InterfaceGuid, Status
   Get-NetIPConfiguration | Select-Object InterfaceAlias, IPv4DefaultGateway
   ```

   Choose one up adapter with exactly one IPv4 gateway, replace the placeholder with its `InterfaceGuid`, and run:

   ```powershell
   cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --live --gateway "OWNER_ADAPTER_INTERFACE_GUID" --count 10
   ```

   An unknown adapter, down adapter, no IPv4 gateway, or multiple distinct IPv4 gateways must produce `errors=1` and `last_error=...` rather than probing a fallback. Probe errors are samples, so the example can finish with exit code 0 after recording them; do not misreport that as a successful measurement. Use `--target` with an explicit IPv4 address instead if needed.

3. **Explicit public DNS provider.** Only if you choose to measure Cloudflare, run:

   ```powershell
   cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --live --public-dns cloudflare --count 10
   ```

   `google` and `quad9` are the other explicit choices. There is no default public target. A provider blocking ICMP is a possible result, not proof of loss or game performance.

4. **IPv6 rejection without a probe.** This validation command should exit with code 2 and `IPv6 gaming probes are not supported in this version` before any network call:

   ```powershell
   cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --live --target "::1" --count 1
   ```

For every live run, record the full redacted output and verify:

- The command prints `mode=live; only the explicitly selected target will be probed`, the exact `selected_target=`, and sequences 1 through 10. `target=` and every successful `resolved_target=` must correspond to that choice. Stop and report any unexpected destination; `resolved_target=unknown` is acceptable after an error.
- `observed_at` is monotonic and consecutive completed attempts are at least two seconds apart. The first nine measured probes produce a baseline reason; a verdict requires ten measured probes, so errors can correctly leave `state=unknown` after ten attempts.
- Successful replies update RTT, jitter, and p95. Documented timeouts increment `timeouts` and `timeout_ratio`; resolution/API/other ICMP failures increment `errors`, appear in `last_error`, and do not increment timeouts. A timeout is not proof of packet loss.
- `good`, `unstable`, and `bad` include a plain-language reason tied to the printed metrics. Section 5.1 separately verifies that stale/unknown data never remains good through the fake-backed adapter tests.
- No settings were changed and no target other than the selected one appeared. Record actual load/performance observations separately; the two-second/32-byte design is not proof of zero noticeable load.

#### 5.3 Opt in to history on one explicit live run

This is optional and sends another real probe series only to the target you already chose. Pick a new, unused local path; do not delete or overwrite an existing history file. The earlier live commands had no `--history-file` and must not have created this path.

```powershell
$history = Join-Path $env:USERPROFILE "Desktop\lyfe-network-history-owner.tsv"
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --live --target $env:GAMING_TARGET --count 10 --history-file $history
```

Expected:

- Every completed poll still goes only to `$env:GAMING_TARGET`, at the same low rate. Each successful append prints `history=` with retained/removed/byte counts and a `recorded_at=` UTC timestamp. A history I/O error is reported and must not be hidden or misreported as a successful append.
- The file is created only because `--history-file` was supplied. Without that option, no history file is created. Records can contain the chosen hostname/IP, resolved address, and OS error text; keep the file private and redact it before sharing.
- Replace the placeholder below with one printed `recorded_at=` value and run the read-only query promptly (within five minutes):

  ```powershell
  cargo run --locked --manifest-path apps/network/Cargo.toml --bin network-history -- --file $history --at "RECORDED_RFC3339_UTC_TIME"
  ```

  It must select the latest record at or before that time and print its good/unstable/bad/unknown state, plain-language line, and evidence. A time before the first record, or more than five minutes after the latest record, must print `unknown`, not invent a result.
- The design retains at most seven days **or 8 MiB**, whichever prunes first, so the byte cap can retain less than seven days. Do not claim the owner verified long-term retention unless you actually observed it. Delete the owner-created file when finished if you do not want to retain this data.

### 6. Optional live captive-portal check

Only use an owner-approved guest network; do not share or record credentials.

1. Before the owner manually completes portal sign-in, run the live inspector command above.
2. Expected possible result: local connectivity with `internet=false`, a gateway, successful DNS, and the captive-portal suspicion. Other results are possible; absence of suspicion does not disprove a portal.
3. After the owner manually completes sign-in, run it again. Expected result on a working portal: `internet=true` and no captive-portal finding.
4. Record NLM flags and DNS outcome, not passwords, cookies, portal URLs, or tokens.

### 7. Report results

Copy this template into the PR and replace each `NOT RUN` only with an observed result:

```text
Windows edition/build: NOT RUN
Active Rust toolchain: NOT RUN
Network/VPN context: NOT RUN
Automated MSVC checks (53 tests, fmt, Clippy, examples): NOT RUN
Six inspector scenarios plus synthetic insights and three gaming fakes: NOT RUN
Synthetic history good/unstable/bad/unknown queries and Monitor lines: NOT RUN
Resource Engine adapter tests (18 expected): NOT RUN
Automation tests (51 expected with test-workers,network-trigger; three network-trigger tests): NOT RUN
Gaming target/resolved target and observed_at intervals: NOT RUN
Gaming states/reasons, timeouts versus errors, and actual load observations: NOT RUN
Live history opt-in append/query, redaction, and cleanup: NOT RUN
Live sample exit codes and timestamps: NOT RUN
Adapter/IP comparison with Get-NetAdapter and ipconfig: NOT RUN
NLM flags and DNS outcomes: NOT RUN
First/second PDH values and collection issues: NOT RUN
typeperf instance comparison: NOT RUN
Panics, linker errors, or false positives: NOT RUN
Redacted output or attachment: NOT RUN
```
