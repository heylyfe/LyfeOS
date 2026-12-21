# Gaming health history and Monitor text design

Status: **implemented in this draft PR; physical validation pending**. Nothing for this history change has run on Windows in the sandbox or on a physical Windows PC. Probing remains explicit, user-targeted, and low-rate; history adds no scheduler, network operation, telemetry upload, or implicit file.

## Goals and non-goals

Add an opt-in local history of gaming health snapshots and a read-only command that answers “was my connection good, unstable, bad, or unknown at time X?” Add a single-line plain-language explanation for each state so a Monitor UI can display current or historical health.

The default retention is **seven days or 8 MiB, whichever is reached first**. The size cap can therefore retain less than seven days at the default two-second probe interval; this is intentional and must be shown in the documentation rather than promising a full seven days. Operators may select a smaller retention/byte limit, but not retention longer than seven days or a file larger than the absolute 64 MiB loader limit.

No history file is created or written unless the caller explicitly supplies a path and appends a snapshot. Query mode never creates a file and never probes. Live gaming mode records only when `--history-file PATH` is present, only after an explicit poll, and only to the selected path. Deleting or disabling history does not change probing or network settings.

## Time model and query semantics

`GamingHealthSnapshot.observed_at` remains a monotonic duration used for rate and freshness checks. It is not a wall-clock timestamp and is not sufficient for persistent queries.

Each `HealthHistoryEntry` adds `recorded_at_unix_seconds`, supplied by the caller when the snapshot is appended. The live CLI reads `SystemTime` after the explicit poll. Tests supply fixed timestamps. Wall-clock timestamps must be nondecreasing within one history file; a backward clock step returns an error instead of silently reordering history.

The query accepts exactly `YYYY-MM-DDTHH:MM:SSZ` (UTC, seconds, no offset or fractional component). It selects the latest entry **at or before** the requested time, provided that entry is no more than **five minutes** older. It never interpolates or uses a future snapshot. If there is no qualifying entry, the answer is `unknown`, not good or bad. The default five-minute lookback can be shortened but not lengthened beyond the configured retention.

The result contains a simple line such as `At 2026-01-01T00:02:30Z, connection health was bad for 192.0.2.10.` plus structured evidence containing the selected record's actual timestamp, sequence, target, and explanation. A timeout remains a loss indicator, not proof of loss or of a particular cause.

## File format and safety

The file is UTF-8, versioned tab-separated text with header `NETWORK-HEALTH-HISTORY\t1`. Each record stores the Unix timestamp, sequence, monotonic observation time, display target, optional resolved IP, optional state, freshness, reason, outcome counts, RTT/p95/jitter, separate timeout/error ratios, last outcome, and optional last error. Strings are percent-encoded byte-wise so tabs, newlines, controls, and non-ASCII text cannot inject records. The Monitor explanation is derived from state/reason rather than trusted as a stored field.

Loading is fail-closed: an unsupported header/version, malformed number, invalid IP/state/ratio, wrong field count, missing final newline, noncanonical encoding, invalid UTF-8, or file above 64 MiB returns an error. No malformed line is silently skipped. Nondecreasing timestamps are required when appending. Durations must fit the stored microsecond representation, and ratios use a shortest round-trip representation; overflow or precision loss is rejected rather than silently saturated.

Appends use the append fast path until retention or size requires pruning. Expired entries are removed first. If the byte cap is exceeded, the oldest entries are removed in chunks of at least one tenth of the current history to amortize rewrites. A single entry that cannot fit is rejected. Rewrites use a new temporary file in the same directory, `create_new`, `sync_all`, and replacement:

- Non-Windows: `std::fs::rename` over the destination.
- Windows: `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`. [Microsoft API](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw)

Temporary files use a process ID and per-writer sequence; cleanup is attempted on failure only when this call created them; a `create_new` collision never removes the pre-existing file. Unix temporary files request mode `0600`; Windows inherits the parent directory ACL, so the owner must choose a user-private directory. Directory-sync durability and multi-writer coordination are not claimed. A failed append is reported. After any write-side failure the writer clears its entries and refuses further appends/queries as poisoned until the caller explicitly reloads the file, so a partial write or uncertain sync cannot be silently followed by more records.

History can contain selected hostnames, adapter IDs, resolved IP addresses, and error text. It is local diagnostic data, not telemetry. Owners must redact it before sharing and must not place credentials or tokens in target/error fields.

## Monitor explanation contract

`GamingHealthState::monitor_explanation()` provides one static line for `good`, `unstable`, and `bad`. `GamingHealthSnapshot::monitor_line()` and `HealthHistoryEntry::monitor_line()` append the specific evidence reason, collapse whitespace/control characters, and cap the result at 320 Unicode characters. `None` (insufficient, stale, or unavailable data) has an explicit `Unknown:` line and never borrows a good/bad explanation.

The line is printed by the gaming CLI and exposed as a computed `NetworkHealthSignalV1::monitor_line()` method for consumers, leaving the version-1 struct layout unchanged. **There is no Monitor app directory in this `vibe/main` base**, so this PR provides and tests the display-ready contract but does not claim a Monitor UI integration, screenshot, accessibility result, or physical rendering test.

## Commands

- `gaming-ping --live --target TARGET --history-file PATH`: existing explicit live probe plus opt-in append after each completed attempt. Existing target/rate restrictions are unchanged.
- `network-history --demo PATH`: create a new synthetic history at an explicitly supplied, previously nonexistent path; no probing or Windows network API. Used by Linux/CI smoke tests.
- `network-history --file PATH --at YYYY-MM-DDTHH:MM:SSZ`: read-only query and simple summary. A missing/corrupt file returns a nonzero exit and does not create a replacement.

## Validation and owner gate

Linux tests cover opt-in creation, round trips, all Monitor lines, control-character handling, UTC/leap-date parsing, query boundaries and unknown results, nonmonotonic timestamps, seven-day pruning, byte-cap pruning, corrupt-file rejection, missing-file behavior, and atomic-temp cleanup. CLI tests invoke the real `network-history` binary with synthetic files. GNU/MSVC targets are compile checks only in the agent sandbox.

The owner runbook adds a fresh synthetic file, good/unstable/bad/unknown queries, retention/size inspection, an explicit live opt-in recording, redaction, and a query for the recorded UTC time. The owner must record actual Windows results as `NOT RUN` until they execute those steps. No physical Windows result is inferred from Linux tests, cross-compilation, or a GitHub runner.
