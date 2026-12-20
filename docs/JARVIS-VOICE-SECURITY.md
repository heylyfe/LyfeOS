# Voice security, privacy, and reliability limitations

## Current safeguards

- Local in-process pipeline; no cloud fallback, telemetry, account, or paid API in the real TinyASR/eSpeak path.
- No raw audio in contract events and no recording retention by default. WAV/output files and benchmark assets exist only at explicit paths under ignored `target/` or a user-selected location.
- Native-process temporary directories use unique creation and are removed on drop. Unix permissions are restricted to `0700`.
- eSpeak NG installs its compile-time English/French data into the same temporary-directory mechanism; provider drop removes it. No runtime model download is performed.
- Native programs are started directly with argument arrays, never through an implicit shell. Argument placeholders do not evaluate shell syntax.
- Child stdout/stderr retention is capped at approximately 1 MiB per stream while continuing to drain the pipes.
- Segment and speech queues are bounded and now block submitters to apply backpressure instead of silently dropping work. Real-time CPAL capture retains a separate bounded try-send queue and stops with an error on overflow.
- Speech interruption uses generation invalidation as well as cancellation tokens, preventing stale queued utterances from starting.
- Explicit asset fetching pins model revisions and verifies compressed/decompressed model and clip SHA-256 hashes. Existing assets can be reverified offline. Temporary signed clip URLs are not committed or printed.
- Mock Core exposes no tools. Real action authorization remains outside the voice subsystem.

## Limitations and required follow-up

- Text passed through `{text}` in a process argument can be visible in the host process list to other local users. Prefer a verified native stdin/IPC interface for sensitive transcripts.
- Temporary-file confidentiality on Windows depends on the user profile ACL; it has not been tested.
- Native executables, libraries and models are trusted inputs. Their provenance, sandboxing, network behavior and licences require separate audit. Process adapters and in-process TinyASR/eSpeak providers are not security sandboxes; a malicious model/native dependency runs with application privileges.
- Hash pins detect changes from the recorded artifacts but do not prove that the original model, dataset, crate or dataset API was trustworthy. Initial fetches still trust the configured HTTPS sources.
- Cancellation is cooperative. A native library stuck inside one inference call cannot be interrupted until its next check. TinyASR checks between input chunks/decoder iterations and eSpeak checks during its synthesis callback; neither provides hard real-time preemption.
- Only a direct native child process is killed; descendants can survive, and reader threads are detached on cancellation rather than waited on indefinitely. Windows Job Objects or process groups are required for hard process-tree cancellation and deterministic memory reclamation.
- Canonical STT/TTS traits mirror Core's `&mut self` shape. Concurrent `cancel_session`/`cancel_speech` cannot currently be called during a mutable borrow; in-flight cancellation relies on external tokens/provider checks. Already emitted events cannot be retracted, and canonical TTS does not own a separate Core player.
- The CPAL input callback hands audio through a bounded queue. Overflow stops capture with an error rather than silently losing speech.
- CPAL output uses a small mutex-protected playback state and allocates a callback buffer. Lock contention can produce silence, and the renderer is not verified real-time-safe. WASAPI behavior and physical playback remain untested.
- Whole-file WAV/FLAC/Opus decoding buffers the entire recording before chunking and has no file-size/duration cap. Use trusted, bounded corpus files or add streaming decode and limits before opening untrusted input.
- Opus decoding is limited to mono/stereo family-0 streams at 16 kHz. It handles pre-skip but not final granule trimming or multistream/chained logical streams; it is a curated-corpus decoder, not a general production Opus stack.
- Energy VAD can false-trigger on tones, music and noise and can split utterances, as the four-segment French demo illustrates. Neural VAD/end-of-turn evaluation is required.
- Wake-word scores are not calibrated probabilities. False accepts, false rejects, idle CPU and performance across accents/noise have not been measured with a real wake model.
- No global physical stop hotkey, visible microphone indicator, authenticated Core IPC, adaptive model unloader or gaming-mode resource manager is implemented.
- Canonical error mapping is context-free and direct Core `CancelToken`/`CoreError` mapping is absent. Integration tests must verify that errors and cancellation are not misreported across the boundary.
- Benchmark RSS is sampled process-tree RSS, not private commit. Linux high-water marks include earlier harness activity and values within one process are not additive. GPU fields are null unless separately measured.
- The SBOM/dependency inventory is not a vulnerability scan, licence audit or binary-specific distribution manifest.
- No screen capture, password-field access, elevation, shell tool, anti-cheat interaction or autonomous consequential action is part of this branch.

Before integration, add authenticated per-user Core IPC, explicit microphone consent and activity UI, a physical stop path, independent model workers, resource-pressure policy, hard cancellation, and Windows security tests. Resolve the GPL/notice packaging blockers in [the dependency inventory](JARVIS-VOICE-DEPENDENCIES.md) before distribution.
