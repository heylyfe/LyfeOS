# Windows owner test checklist

Status: **not yet run on a physical Windows PC**. Do not mark the live items as passed from cross-compilation or synthetic output.

## Safety and scope

- Use a standard, non-elevated terminal. Do not run as administrator.
- The `--fake` and `insights` commands below are synthetic: they call no Windows APIs and send no network traffic. They do not change adapter, DNS, route, or firewall settings.
- Live mode reads local diagnostics and can send two DNS queries for `example.com`, one per sample. It does not open a browser or collect portal credentials.
- Live output can contain adapter names and IP addresses. Redact them before posting results publicly.

## 1. Check out the PR and confirm the toolchain

From the repository root in PowerShell:

```powershell
git fetch origin pull/42/head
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
- All 24 platform-neutral tests (11 diagnostics and 13 insight tests) and both Windows constructor tests pass (26 total).
- The constructor tests open/close PDH and reject invalid DNS names; they do not take a live network sample.

Record any linker or runtime failure verbatim. A Linux `cargo check` is not evidence that this step passed.

## 3. Verify every synthetic finding and insight

Run each command exactly as written. Every command must exit with code 0 and print `mode=synthetic; no Windows APIs or network queries were used`.

```powershell
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake healthy
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake no-adapter
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake no-gateway
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake dns-not-configured
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake dns-failing
cargo run --locked --manifest-path apps/network/Cargo.toml --example inspect -- --fake captive-portal
cargo run --locked --manifest-path apps/network/Cargo.toml --example insights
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
latency evidence: 1/5 probes timed out (20.0%), with 1 probe errors excluded; replies=4, timeouts=1, errors excluded=1, mean RTT=25.0 ms, p95 RTT=40.0 ms
Browser [#####-----] 45.0% bytes_sent=650 bytes_received=250
Chat [#---------] 10.0% bytes_sent=100 bytes_received=100
Unattributed [#####-----] 45.0% bytes_sent=250 bytes_received=650
usage advice: Some usage is unattributed; do not assign those bytes to the listed apps.
usage evidence: aggregate=2000 bytes, attributed=1100 bytes, unattributed=900 bytes (45.0%), top app=Browser (45.0%)
```

These fixed values test arithmetic and rendering only. They are not measurements from the owner's PC, and the timeout advice does not prove packet loss.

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

## 5. Optional live captive-portal check

Only use an owner-approved guest network; do not share or record credentials.

1. Before the owner manually completes portal sign-in, run the live inspector command above.
2. Expected possible result: local connectivity with `internet=false`, a gateway, successful DNS, and the captive-portal suspicion. Other results are possible; absence of suspicion does not disprove a portal.
3. After the owner manually completes sign-in, run it again. Expected result on a working portal: `internet=true` and no captive-portal finding.
4. Record NLM flags and DNS outcome, not passwords, cookies, portal URLs, or tokens.

## 6. Report results

Copy this template into the PR and replace every `PENDING` with an observed result or `NOT RUN`:

```text
Windows edition/build:
Active Rust toolchain:
Network/VPN context:
Automated MSVC checks (26 tests, fmt, Clippy, examples):
Six inspector scenarios plus synthetic insights:
Live sample exit codes and timestamps:
Adapter/IP comparison with Get-NetAdapter and ipconfig:
NLM flags and DNS outcomes:
First/second PDH values and collection issues:
typeperf instance comparison:
Panics, linker errors, or false positives:
Redacted output or attachment:
```
