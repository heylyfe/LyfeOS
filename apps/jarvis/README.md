# JARVIS Core prototype

Clean-room Rust prototype for the owner-authorised JARVIS exception. It provides a real text-to-policy-to-tool-to-verification path, deterministic English/French routes, a working model-provider abstraction, resource-aware residency, scoped file tools, and voice interfaces. It is not a complete offline assistant and not a Windows product integration.

## Verification status

| Area | Status |
|---|---|
| Deterministic router, context, policy, confirmation, audit, scoped metadata/folder tools, text CLI | Linux-tested; 36 integration tests passed |
| ModelProvider/ModelManager and resource governor | Linux-tested with scripted providers and synthetic usage |
| Search, Monitor and launcher ports | Mock-tested; default adapters return explicit unavailable errors |
| Real inference and model files | Not implemented; no model downloaded or loaded |
| ASR, TTS and audio devices | Traits/contract only; transcript and TTS mocks tested |
| `NativeLauncher` (`ShellExecuteW`, `cfg(windows)`) | Static analysis only; not Windows-compiled or tested |
| Cross-compilation | Not performed |
| Windows, RX 9060 XT, VRAM, gaming and owner-PC RAM targets | Not verified |
| `rustfmt` and Clippy | Blocked: components are absent from the sandbox toolchain |

See [verification evidence](../../docs/jarvis/VERIFICATION.md), [architecture](../../docs/jarvis/ARCHITECTURE.md), and [voice contract](../../docs/jarvis/VOICE-CONTRACT.md).

## Build and test

```bash
cd apps/jarvis
RUSTFLAGS='-D warnings' cargo check --all-targets --locked
cargo test --all-targets --locked
cargo build --release --locked --bins
```

The crate uses Rust 2021, `serde` and `serde_json`; `Cargo.lock` is included. No Python runtime, model runtime, Chromium, service, or upstream application code is required for the deterministic prototype.

## Text interaction

Run interactively with no path access by default:

```bash
cargo run --locked --bin jarvis
```

Allow one explicit root for metadata inspection:

```bash
cargo run --locked --bin jarvis -- --allow-root /absolute/test-root
```

Enable folder creation or launching independently:

```bash
cargo run --locked --bin jarvis -- \
  --allow-root /absolute/test-root \
  --enable-write \
  --enable-launch
```

Write and launch tools always require confirmation. At the prompt, use `:confirm <id>` or `:deny <id>`. Other commands are `:status`, `:normal`, `:gaming`, `:pressure`, `:standby`, `:stop`, `:help`, and `:quit`.

One-shot examples:

```bash
cargo run --locked --bin jarvis -- \
  --allow-root /absolute/test-root \
  --once 'file info /absolute/test-root/example.txt'

cargo run --locked --bin jarvis -- --once 'monitor cpu'
```

The second command fails visibly until a real Monitor adapter is connected. One-shot errors exit nonzero.

## Synthetic demonstration

```bash
cargo run --locked --bin jarvis -- --demo \
  --once 'please find the synthetic report'

cargo run --locked --bin jarvis -- --demo --once 'monitor cpu'
```

`--demo` installs a scripted model and synthetic Search, Monitor and launcher adapters. It also enables write/launch policy, but explicit `--allow-root` roots and confirmation are still required. Demo output labels synthetic data; it is not evidence of application integration or inference.

Natural routes include:

- `find <query>` / `recherche <query>`
- `file info <absolute-path>` / `info fichier <absolute-path>`
- `create folder <absolute-path>` / `crée dossier <absolute-path>`
- `open <absolute-path>` / `ouvre <absolute-path>`
- `monitor cpu|memory|gpu` / `utilisation cpu`

Shell and destructive requests are refused. Unmatched input goes to a registered model or returns a no-action response.

## Benchmark

```bash
cargo run --release --locked --bin jarvis-bench -- 2000
```

The benchmark measures deterministic mock-Search turns and scripted-model no-op turns. It reports latency percentiles and Linux `/proc/self/status` RSS/virtual memory for the current process. It does not measure real inference, private commit, child processes, VRAM, GPU spill, or gaming impact.

## Scope and limitations

- Search, Monitor and Explorer remain on separate feature branches. Their ports are integration contracts, not operational integrations.
- The model provider is a working abstraction with scripted implementations, not a llama.cpp/Strata/Unsloth adapter.
- Resource samples are supplied by the caller. DXGI, Windows commit, foreground detection and Monitor telemetry are not connected.
- Shared host bytes are reported by providers and summed, but have no independent budget yet. Private bytes and dedicated/shared/total VRAM budgets are enforced.
- Language identification is heuristic and can return `unknown`; final voice transcripts must have English or French explicitly identified.
- Leading/trailing command whitespace is trimmed. Internal whitespace is preserved so repeated spaces in paths are not altered.
- No arbitrary shell, elevation, destructive tool, autonomous multi-step workflow, raw audio/screen retention, cloud fallback, or persistent service exists.
