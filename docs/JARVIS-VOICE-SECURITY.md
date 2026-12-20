# Voice security, privacy, and reliability limitations

## Current safeguards

- Local in-process pipeline; no cloud fallback, telemetry, account, or paid API.
- No raw audio in contract events and no recording retention by default.
- Explicit WAV output paths are required to retain demo audio.
- Native-process temporary directories use unique creation and are removed on drop. Unix permissions are restricted to `0700`.
- Native programs are started directly with argument arrays, never through an implicit shell. Argument placeholders do not evaluate shell syntax.
- Child stdout/stderr retention is capped at approximately 1 MiB per stream while continuing to drain the pipes.
- Segment and speech queues are bounded. Overflow is reported and counted.
- Speech interruption uses generation invalidation as well as cancellation tokens, preventing stale queued utterances from starting.
- Mock Core exposes no tools. Real action authorization remains outside the voice subsystem.

## Limitations and required follow-up

- Text passed through `{text}` in a process argument can be visible in the host process list to other local users. Prefer a verified native stdin/IPC interface for sensitive transcripts.
- Temporary-file confidentiality on Windows depends on the user profile ACL; it has not been tested.
- Native executables and models are trusted inputs. Their provenance, sandboxing, network behavior, and licenses require a separate audit. The process adapter is not a security sandbox.
- Cancellation is cooperative. A native library stuck inside one inference call cannot be interrupted until it returns. Only the direct native child is killed; descendants can survive, and reader threads are detached on cancellation rather than waited on indefinitely. Windows Job Objects or process groups are required for hard process-tree cancellation and deterministic memory reclamation.
- The CPAL input callback hands audio through a bounded queue. Overflow currently stops capture with an error rather than silently losing speech.
- CPAL output uses a small mutex-protected playback state and allocates a callback buffer. It is prototype code, not a verified real-time-safe Windows audio renderer.
- Energy VAD can false-trigger on tones, music, and noise. Neural VAD/end-of-turn evaluation is still required.
- Wake-word scores are not calibrated probabilities. False accepts, false rejects, idle CPU, and performance across accents/noise have not been measured.
- No global physical stop hotkey, visible microphone indicator, authenticated Core IPC, adaptive model unloader, or gaming-mode resource manager is implemented here.
- Benchmark RSS is sampled process-tree RSS, not private commit. Linux high-water marks include earlier harness activity. GPU fields are null unless separately measured.
- No screen capture, password-field access, elevation, shell tool, anti-cheat interaction, or autonomous consequential action is part of this branch.

Before integration, add authenticated per-user Core IPC, explicit microphone consent and activity UI, a physical stop path, independent model workers, resource-pressure policy, and Windows security tests.
