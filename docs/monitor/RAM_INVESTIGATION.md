# Monitor RAM investigation · 19 December 2026

**The previous 43.8 MB excess at 1 s did not reproduce.** Its cause remains open. The earlier report has no private-memory breakdown. Here, the largest first-minute working set was at 2 s. At 60 s its 104.7 MiB included 39.2 private resident MiB, versus 90.3 and 36.8 at 1 s. Thus 12.0 of the 14.4 MiB difference was outside private residency. Mapped or shareable pages can change the total without corresponding heap growth. This explains most of this pair's difference, and cannot establish what happened in the previous run.

## Scope and method

Used only D:/LyfeOS/private/argus-target/release/argus.exe, 60,093,440 bytes, verified SHA256 2BFFAB271A93223C7C541C7E6A11877DB3C0D2927B730BACC759C0342EE9E87A. The startup log identifies 0.9.1+5.gcdf4dad. All Argus line references use cdf4dad. Checkout HEAD at start was 44c373d, so these results exclude the later manual profiles. No build or installed-app comparison.

Windows 11 build 26300.10251, standard user, live desktop workload, sequential fresh identifiers dev.argus.taskmanager.lyfeos.ram8fd{y1,y2,y3,y5,y0,z1}. A bounded hidden --help invocation produced no usage text and started the app. An initial --test pilot was discarded after discovering that settings use APPDATA and history uses LOCALAPPDATA (src-gpui/src/native_runtime.rs:62–66, src-gpui/src/lib.rs:240). For measured runs the launching shell scoped APPDATA to LOCALAPPDATA for its children. Each identifier had settings.json with interval, minimizedInterval, trayInterval in ms and history true except y0. Also seeded preferences.json values.interval for foreground (src-gpui/src/frontend.rs:532). Verified tray cadence via the 60 s activity log. No global changes.

PowerShell Start-Process -WindowStyle Hidden with --hidden --identifier <id> --stop-after 305 for the first two runs and 75 otherwise. Refreshed the returned Process once per second against a stopwatch. Discarded 10 s, averaged WorkingSet64 and PrivateMemorySize64 over seconds 11–70 and additionally 11–300 for long runs. CPU is 100 × change in TotalProcessorTime / elapsed seconds over each window. One core is 100%. Memory in MiB. Earlier figures retain the MB label from [FORK_CANDIDATE.md](FORK_CANDIDATE.md). No concurrent test instances. The long runs include the sweep windows.

|Cadence and history|End s|WS mean|min|max|Mean private commit|CPU %|Earlier WS mean/max MB|
|---|---:|---:|---:|---:|---:|---:|---|
|1 on|70|91.28|89.68|96.65|60.72|2.005|137.5/142.8|
|2 on|70|105.32|104.12|109.70|59.56|1.224|93.7/98.4|
|3 on|70|93.60|92.48|98.69|59.54|0.911|94.4/98.8|
|5 on|70|93.35|91.96|97.84|59.40|0.729|94.6/99.7|
|1 off|70|93.28|91.93|98.27|59.76|2.057|—|
|1 on repeat|70|93.99|92.63|98.74|60.09|1.692|—|
|1 on|300|92.46|15.67|96.65|62.14|2.004|—|
|2 on|300|105.80|104.12|109.70|61.25|0.975|—|

### Working set / private commit at elapsed seconds

|Run|1|10|30|70|120|180|240|300|
|---|---|---|---|---|---|---|---|---|
|1|98.0/65.2|89.9/59.9|90.3/60.2|95.6/62.7|95.5/62.7|95.4/62.5|95.5/62.6|16.1/62.6|
|2|84.7/47.3|104.4/58.9|104.6/59.2|108.1/61.8|105.9/61.8|105.9/61.8|105.7/61.6|105.8/61.6|
|3|89.0/58.7|92.5/58.9|92.6/58.9|98.0/61.5|—|—|—|—|
|5|95.6/64.8|92.5/58.9|92.7/59.0|97.1/61.3|—|—|—|—|
|1 off|95.2/64.9|91.9/59.0|92.3/59.2|98.3/62.3|—|—|—|—|
|1 repeat|94.7/64.0|92.7/59.1|93.3/59.7|95.7/62.5|—|—|—|—|

From 70 to 300 s private commit changed by −0.1 and −0.2 MiB respectively, about −0.03 and −0.05 MiB/min by endpoints. The late 1 s residency drop had no matching commit drop. Its trigger is unknown. The default hidden release timer is ten minutes (src-gpui/src/frontend.rs:91, frontend/backend.rs:901–934). Neither run reached it or the full recent-history horizon.

### Built-in 60 s diagnostics

|Run|Samples|WS|Private WS|Commit|Rust live|Timeline|Recent count|.hist bytes after exit|
|---|---:|---:|---:|---:|---:|---:|---:|---:|
|1|60|90.3|36.8|60.4|12.8|0.6|60|5186|
|2|30|104.7|39.2|59.7|12.6|0.4|30|4782|
|3|20|92.8|39.0|59.2|12.5|0.2|20|2319|
|5|12|92.0|38.7|59.1|12.3|0.2|12|2389|
|1 off|59|92.4|39.1|59.3|12.6|0.7|0|absent|
|1 repeat|59|93.5|39.6|59.8|12.8|0.7|59|2962|

The file column covers only .hist, excluding sidecars. Gauges are rounded estimates and overlap other accounting. At exit the two long runs had 305/152 recent entries (0.1/0.0 MiB), timelines of 0.8/0.7 MiB and Rust live memory of 13.1/12.9 MiB. At baseline all runs logged zero draws and presents. History-off had no recorder gauges and averaged just 0.71 MiB below the adjacent repeat, within the 2.71 MiB spread between history-on tests. No evidence supports a 44 MB history cost.

## Code evidence and ranked experiments

Paths below are relative to the Argus fork. Rankings reflect possible savings and evidence quality. No changes implemented.

1. **Measure and defer hidden GPUI initialization where feasible.** src-gpui/src/lib.rs:479–495 and src-gpui/src/frontend/backend.rs:901–923. A main window existed with zero draws, 10 MiB local graphics usage and about 47 MiB between process commit and live Rust allocations. That gap includes unrelated native allocations and allocator slack. GPU usage cannot be added to WS. Largest plausible fixed-cost opportunity, potentially several MiB, savings unquantified. High risk to first-open latency, accessibility, graphics recovery and tray lifecycle. First compare matched hidden starts with module and heap attribution. Avoid forced trimming as a savings metric (src-gpui/src/memory_pressure.rs:146–190).
2. **Reduce redundant hidden timeline work while preserving graph fidelity.** crates/argus-app/src/sampler.rs:113–122,470–484,677–683 publishes samples and records each tick. src-gpui/src/frontend/backend.rs:785–800 pushes chart data and replaces the current snapshot. crates/argus-view-logic/src/model/timeline.rs:470–498,681–713,756–779 keeps roughly 64 intervals plus boundary data and shrinks capacity. The 60 s gauge scales with sample count, then converges. Expected savings under 1 MiB for these timelines. Medium risk to restored graphs and per-process continuity. sampler/away.rs:5–49 keeps cadence metadata only. Prefer the existing 2 s cadence where acceptable for CPU savings alone.
3. **Profile recent-history packing before changing retention.** crates/argus-app/src/sampler.rs:621–627,679–682,757–775 gates recording through StorageController. crates/argus-core/src/history/mod.rs:42,149–150 and history/recorder.rs:379–384 use five-second slots. history/recorder/recent.rs:507–538 evicts beyond ten minutes or 2,401 entries. At 1 s the time bound normally wins. Observed window about 0.1 MiB and queue empty at baseline. Likely fractional MiB here, medium risk to detail and recording continuity. Keep history enabled.
4. **Leave icons and tray formatting low priority.** src-gpui/src/frontend/process_icons.rs:13–22,124–132,166–210 limits decoded entries to 128 visible and 24 hidden, separately from indexed icons. Icon gauge at most 0.1 MiB at baseline. src-gpui/src/frontend/tray.rs:1634–1660 formats temperatures and memory from existing GPU data. frontend/tray/detail.rs:18–36 defines flyout layout limits. No hover was exercised. No measured large hidden saving, with risk of repeated decode work or delayed flyouts.

A stronger follow-up would randomize repeated 1/2 s pairs, track private residency and mapped images through startup, and extend beyond ten minutes. These runs cannot exclude later growth or explain the historical outlier.

## Cleanup

All measured instances exited on their timers. The discarded pilot was stopped by exact executable and identifier. No candidate remained. Removed only run-specific local and automatically created roaming directories (120,014 logical bytes across test files). Both prefix checks returned zero. No Cargo, service control, source edits or commits. Only this report persists. Whole-volume free space varied independently during concurrent work.