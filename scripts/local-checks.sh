#!/usr/bin/env bash
# Local checks for every crate in the rust.yml CRATES list, for when GitHub
# Actions is off. Runs from the repository root, in Git Bash on Windows or bash
# on Linux. No network beyond crates.io; no models; no GPU.
#
#   scripts/local-checks.sh                 # every crate, every check
#   CRATES="apps/audio apps/network" scripts/local-checks.sh
#   CHECKS="test clippy" scripts/local-checks.sh
#
# Checks (all with --locked):
#   test       cargo test (default features)
#   test-all   cargo test --all-features
#   clippy     cargo clippy --all-targets --all-features -- -D warnings
#   fmt        cargo fmt --check
#   msvc       cargo check --all-targets --all-features --target x86_64-pc-windows-msvc
#   gnu        cargo check --all-targets --all-features --target x86_64-pc-windows-gnu
#   clippy-msvc  clippy -D warnings for the Windows target (lints Windows-only
#              code such as Storage, Search and Explorer from Linux)
#   deny       cargo deny check (licences, known vulnerabilities, sources) with
#              the repository's deny.toml; needs `cargo install cargo-deny`
#   audit      cargo audit on the crate's Cargo.lock (vulnerabilities, and
#              unmaintained or yanked crates as warnings); needs
#              `cargo install cargo-audit`
# On Windows the msvc check is the host build, so "test" already covers it.
#
# Output: one line per crate and check in $OUT (default target/local-checks/
# results.tsv), plus a log per check next to it. Exit code 1 if anything failed.
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
OUT_DIR="${OUT_DIR:-$root/target/local-checks}"
mkdir -p "$OUT_DIR"
OUT="$OUT_DIR/results.tsv"
: > "$OUT"
if [ -z "${CRATES:-}" ]; then
  CRATES="$(sed -n 's/.*"path": "\([^"]*\)"}.*/\1/p' .github/workflows/rust.yml)"
fi
CHECKS="${CHECKS:-test test-all clippy fmt msvc gnu clippy-msvc deny audit}"
# third_party/echo-gate's parity tests need Echo's 11 MB gate_cases.json, which
# stays out of Git. Cargo already downloads it with Desktop Agent's pinned git
# dependency, so point ECHO_GATE_FIXTURE at that checkout unless it is set.
if [ -z "${ECHO_GATE_FIXTURE:-}" ] && [ -f apps/desktop-agent/Cargo.toml ]; then
  cargo fetch --locked --manifest-path apps/desktop-agent/Cargo.toml >/dev/null 2>&1 || true
  fixture="$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/git/checkouts/echo-*/7b57c7d/clients/brain/gate/tests/fixtures/gate_cases.json 2>/dev/null | head -n 1)"
  [ -n "$fixture" ] && export ECHO_GATE_FIXTURE="$fixture"
fi
TIMEOUT="${TIMEOUT:-1500}"
fail=0
for crate in $CRATES; do
  for check in $CHECKS; do
    case "$check" in
      test)     cmd=(cargo test --locked --no-fail-fast) ;;
      test-all) cmd=(cargo test --locked --no-fail-fast --all-features) ;;
      clippy)   cmd=(cargo clippy --locked --all-targets --all-features -- -D warnings) ;;
      fmt)      cmd=(cargo fmt --check) ;;
      msvc)     cmd=(cargo check --locked --all-targets --all-features --target x86_64-pc-windows-msvc) ;;
      gnu)      cmd=(cargo check --locked --all-targets --all-features --target x86_64-pc-windows-gnu) ;;
      clippy-msvc) cmd=(cargo clippy --locked --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings) ;;
      deny)     cmd=(cargo deny --manifest-path Cargo.toml --config "$root/deny.toml" check) ;;
      # RUSTSEC-2026-0620: see deny.toml (AVX-512 backend is nightly-only).
      audit)    cmd=(cargo audit --file Cargo.lock --ignore RUSTSEC-2026-0620) ;;
      *) echo "unknown check $check"; exit 2 ;;
    esac
    log="$OUT_DIR/$(tr '/' '_' <<< "$crate")-$check.log"
    start=$(date +%s)
    (cd "$crate" && timeout "$TIMEOUT" "${cmd[@]}") > "$log" 2>&1
    status=$?
    secs=$(( $(date +%s) - start ))
    passed="$(sed 's/\x1b\[[0-9;]*m//g' "$log" | sed -n 's/^test result: [a-zA-Z]*\. \([0-9]*\) passed.*/\1/p' | awk '{s+=$1} END {print s+0}')"
    failed="$(sed 's/\x1b\[[0-9;]*m//g' "$log" | sed -n 's/^test result: [a-zA-Z]*\. [0-9]* passed; \([0-9]*\) failed.*/\1/p' | awk '{s+=$1} END {print s+0}')"
    if [ $status -eq 0 ]; then r=ok; else r=FAIL; fail=1; fi
    case "$check" in test|test-all) extra="passed=$passed failed=$failed" ;; *) extra="" ;; esac
    printf '%s\t%s\t%s\t%ss\t%s\n' "$crate" "$check" "$r" "$secs" "$extra" | tee -a "$OUT"
  done
done
exit $fail
