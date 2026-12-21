# Windows owner test checklist

Status: **nothing ran on Windows for this change**. Every Windows step below is PENDING for the owner. Do not mark any item as passed from Linux tests, cross-compilation, synthetic output, or CI compilation.

## Safety and scope

- Use a standard, non-elevated terminal. Do not run as administrator.
- The `--fake`, `insights`, and `gaming-ping --fake` commands below are synthetic: they call no Windows network APIs and send no network traffic. They do not change adapter, DNS, route, QoS, or firewall settings. Adding `--history` writes only the explicitly named local JSONL file; history queries read that file, send no probes, and do not create a missing file.
- Inspector live mode reads local diagnostics and can send two DNS queries for `example.com`, one per sample. Gaming live mode requires `--live` plus an explicit target and sends ICMP echo requests only to that target; a chosen hostname also requires name resolution. Neither mode opens a browser, collects portal credentials, or changes settings.
- Live output can contain adapter names, selected targets, resolved addresses, and IP addresses. History files retain the selected target, wall-clock timestamps, health reasons, and metrics. Redact output and history before posting them publicly, and remove only the temporary files you created after recording results.

## 1. Check out the PR and confirm the toolchain

From the repository root in PowerShell:

```powershell
git fetch origin vibe/network-history-a34902
git checkout -b network-owner-test FETCH_HEAD
rustup show active-toolchain
```

Expected:

- `git checkout` reports `Switched to a new branch 'network-owner-test'`. If that local branch already exists, stop and choose an unused branch name rather than overwriting it.
- The active toolchain ends in `x86_64-pc-windows-msvc`. If it does not, stop and record the toolchain instead of substituting a GNU result.

## 2. Run automated Windows/MSVC checks

```powershell
cargo fmt --manifest-path apps/network/Cargo.toml -- --check
cargo test --locked --manifest-path apps/network/Cargo.toml --target x86_64-pc-windows-msvc
cargo clippy --locked --manifest-path apps/network/Cargo.toml --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo check --locked --manifest-path apps/network/Cargo.toml --target x86_64-pc-windows-msvc --examples
```

Expected:

- Formatting, Clippy, and the example check exit with code 0 and no warnings.
- All 44 platform-neutral tests (11 diagnostics, 13 insight, 12 gaming, six history integration, and two history unit tests) and four Windows-only unit/constructor/parser tests pass (48 total).
- The Windows tests open/close PDH, reject invalid DNS/gaming targets before network access, and check ICMP reply-header offsets/lengths; they do not take a live network sample.

Record any linker or runtime failure verbatim. A Linux `cargo check` is not evidence that this step passed.

## 3. Verify every synthetic finding, insight, and gaming state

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

Every gaming fake also prints one `explanation=` line for Monitor: good says the selected target looked healthy but does not prove game/Internet performance; unstable says warning signs were present and lists comparison steps; bad says the target looked unhealthy but does not prove packet loss or identify the cause. These lines must not be replaced by a claim of continuous connectivity.

## 4. Run one live baseline without changing settings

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

## 5. Opt-in gaming ping and integration checks

### 5.1 Verify the read-only adapters with fakes

From the repository root, run:

```powershell
cargo test --locked --manifest-path apps/resource-engine/Cargo.toml --features network-adapter
cargo test --locked --manifest-path apps/automation/Cargo.toml --features test-workers,network-trigger -- --test-threads=1
```

Expected:

- Resource Engine passes 18 tests, including two network-adapter tests. Adapter reads do not increase the fake probe call count, and unknown/stale states remain unknown.
- Automation passes 51 tests on the standard runner, including three network-trigger tests; any pre-existing owner-only test remains ignored rather than being forced. Events are limited to `entered-unstable`, `entered-bad`, and `recovered-good`, and reading a trigger does not increase the fake probe call count.
- The new network tests send no ICMP or DNS traffic and execute no automation action. Pre-existing worker tests retain their temporary-file/process boundaries. A `UserTrigger` remains plan data subject to dry run and explicit approval.

### 5.2 Run explicit live target checks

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

### 5.3 Verify opt-in history and time summaries with synthetic data

These commands send no network traffic. They create files only at the two explicit paths below. Run from the repository root:

```powershell
$history = Join-Path $env:TEMP "network-history-$PID.jsonl"
$missing = Join-Path $env:TEMP "network-missing-$PID.jsonl"
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --fake bad --history $history
$queried = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --history $history --at $queried
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --history $history --at $queried --target "192.0.2.10"
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --history $history --at 0
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --history $missing --at $queried
Test-Path $missing
(Get-Content $history).Count
```

Expected:

- The fake command prints `mode=synthetic`, ten `history_recorded_at=` lines, and the bad Monitor `explanation=`. The file has ten JSONL entries. Running any fake without `--history` prints no `history_recorded_at=` line.
- The first current-time query prints `mode=history; no probes or Windows network APIs were used`, `result=bad`, and `window_snapshots=10 good=0 unstable=0 bad=1 unknown=9`. The first nine fake snapshots are baseline/unknown; only the tenth has a bad verdict. The exact `--target "192.0.2.10"` query gives the same result.
- The query explains that nearby explicit samples do not prove causation or continuous coverage. It prints nearest timestamp/distance/reason and `skipped_lines=0` for this new file.
- The `--at 0` query returns `result=unknown`, `window_snapshots=0`, and a coverage-gap explanation. The missing-file query also returns `unknown`; `Test-Path $missing` returns `False`, proving the query did not create it.
- Seven-day retention, corrupt-line compaction, target isolation, and byte/entry caps are deterministic automated tests; the owner does not need to wait seven days or corrupt a real file. Record any difference in counts, target, timestamp, or exit code.

### 5.4 Optional explicit live history recording

Only after choosing an authorized target in section 5.2, run:

```powershell
$liveHistory = Join-Path $env:TEMP "network-live-history-$PID.jsonl"
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --live --target $env:GAMING_TARGET --count 10 --history $liveHistory
$liveQueryTime = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
cargo run --locked --manifest-path apps/network/Cargo.toml --example gaming-ping -- --history $liveHistory --at $liveQueryTime
```

Expected:

- Only the selected target is probed, consecutive completed attempts remain at least two seconds apart, and each completed attempt prints one `history_recorded_at=` line. History I/O must not cause an earlier probe or a different destination.
- The file contains the selected target and wall-clock timestamps but no resolved-address or raw-probe-error fields. Redact it before sharing.
- The query sends no additional probe and prints a same-target five-minute summary. `result` can be `good`, `unstable`, `bad`, or `unknown` depending on actual evidence; do not require a healthy result. Counts must account for every retained nearby snapshot, including baseline/unknown entries.
- Record actual states, counts, timestamps, exit codes, and any clock/file errors. A summary is not continuous proof. Remove only `$history`, `$missing` if created, and `$liveHistory` after saving redacted results.

## 6. Optional live captive-portal check

Only use an owner-approved guest network; do not share or record credentials.

1. Before the owner manually completes portal sign-in, run the live inspector command above.
2. Expected possible result: local connectivity with `internet=false`, a gateway, successful DNS, and the captive-portal suspicion. Other results are possible; absence of suspicion does not disprove a portal.
3. After the owner manually completes sign-in, run it again. Expected result on a working portal: `internet=true` and no captive-portal finding.
4. Record NLM flags and DNS outcome, not passwords, cookies, portal URLs, or tokens.

## 7. Report results

Copy this template into the PR and replace every `PENDING` with an observed result or `NOT RUN`:

```text
Windows edition/build:
Active Rust toolchain:
Network/VPN context:
Automated MSVC checks (48 tests, fmt, Clippy, examples):
Six inspector scenarios plus synthetic insights and three gaming fakes:
Resource Engine adapter tests (18 expected):
Automation tests (51 expected on standard runner, three network-trigger tests):
Gaming target/resolved target and observed_at intervals:
Gaming states/reasons/Monitor explanations, timeouts versus errors, and actual load observations:
Synthetic history record/query counts, coverage gaps, missing-file behavior, and file cleanup:
Optional live history target/timestamps/counts/errors and redacted output:
Live sample exit codes and timestamps:
Adapter/IP comparison with Get-NetAdapter and ipconfig:
NLM flags and DNS outcomes:
First/second PDH values and collection issues:
typeperf instance comparison:
Panics, linker errors, or false positives:
Redacted output or attachment:
```
