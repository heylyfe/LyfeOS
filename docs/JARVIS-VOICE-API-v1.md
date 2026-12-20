# JARVIS voice ↔ Core API contract v1.0.0

Status: proposed stable interface for Core-agent review. At the 2026-12-20 audit, no `Jarvis` branch or Core implementation was visible in the remote refs or open PRs. This document is the coordination artifact; it is not evidence that the Core agent has accepted the contract.

The Rust traits are in `services/voice/src/core.rs`, `asr/mod.rs`, `tts.rs`, `io.rs`, and `wake_word.rs`. JSON types are in `services/voice/src/contract.rs`. `VOICE_CONTRACT_VERSION` is `1.0.0`.

## Design rules

- Voice supplies events and speech requests, not permission to execute actions.
- Core remains responsible for intent routing, policy, approvals, tool execution, and verification.
- All providers are local/offline by default. No automatic cloud fallback is permitted.
- English (`en`), French (`fr`), and automatic selection (`auto`) are explicit. Unsupported languages must return an error, not silent translation.
- Nullable confidence fields mean “not supplied by this provider”; they must not be replaced with invented values.
- Raw audio is not included in events and is not retained by default.

## Envelope

Every UI/Core event has one `direction` and one `type`:

```json
{
  "direction": "input",
  "type": "listening_started",
  "contract_version": "1.0.0",
  "mode": "continuous"
}
```

`direction` is `input` or `output`. Input types are `listening_started`, `listening_stopped`, `wake_word`, `segment_started`, `transcription_partial`, `transcription_final`, `cancelled`, and `error`. Output types are `synthesis_started`, `playback_started`, `playback_finished`, `cancelled`, and `error`.

`listening_started.mode` is `continuous`, `push_to_talk`, or `wake_word`. `listening_stopped.reason` is diagnostic text such as `capture_ended` or `cancelled`.

## Voice input events

### Wake word

```json
{
  "direction": "input",
  "type": "wake_word",
  "contract_version": "1.0.0",
  "event": {
    "name": "jarvis",
    "score": 0.82,
    "timestamp_ms": 12340
  }
}
```

The score is provider-specific. It is not a calibrated probability.

### Segment start

```json
{
  "direction": "input",
  "type": "segment_started",
  "contract_version": "1.0.0",
  "segment_id": 42,
  "start_ms": 12110
}
```

### Partial and final transcription

```json
{
  "direction": "input",
  "type": "transcription_final",
  "contract_version": "1.0.0",
  "transcription": {
    "contract_version": "1.0.0",
    "segment_id": 42,
    "text": "Ouvrir l’explorateur",
    "language": "fr",
    "detected_language": "fr",
    "language_confidence": null,
    "confidence": null,
    "words": [
      {
        "text": "Ouvrir",
        "start_ms": 12220,
        "end_ms": 12480,
        "confidence": null
      }
    ],
    "start_ms": 12110,
    "end_ms": 14210,
    "is_final": true,
    "provider": "tinyasr/0.1.0"
  }
}
```

| Field | Meaning |
|---|---|
| `segment_id` | Monotonic ID for one captured segment; text input uses a separate high ID range |
| `text` | Current partial hypothesis or final transcript |
| `language` | Requested language: `en`, `fr`, or `auto` |
| `detected_language` | Provider-selected language, or `null` when unavailable |
| `language_confidence` | Provider language-score metadata, or `null` |
| `confidence` | Overall recognition confidence, or `null` |
| `words` | Available word text/timings; empty when unsupported |
| `start_ms`, `end_ms` | Segment bounds on the capture timeline; text input uses zero |
| `is_final` | `false` for partials and `true` for final results |
| `provider` | Provider name and version where available |

Partial text can change. Final text for a segment is emitted once by the pipeline. `send_partials_to_core` is false by default; enabling it lets Core handle partial events on the processing worker.

### Cancellation and errors

```json
{
  "direction": "input",
  "type": "cancelled",
  "contract_version": "1.0.0",
  "segment_id": 42,
  "reason": "transcription cancelled"
}
```

```json
{
  "direction": "input",
  "type": "error",
  "contract_version": "1.0.0",
  "error": {
    "code": "audio_input",
    "message": "audio input: capture queue overflow; audio was dropped",
    "segment_id": null,
    "recoverable": true
  }
}
```

Error codes are `invalid_config`, `audio_input`, `audio_output`, `asr`, `tts`, `wake_word`, `core`, `model`, `io`, `wav`, `cancelled`, `queue_full`, and `disconnected`.

## Core adapter

```rust
pub trait CoreAdapter: Send + Sync {
    fn name(&self) -> &str;
    fn handle_event(
        &self,
        event: &VoiceInputEvent,
        cancel: &CancellationToken,
    ) -> VoiceResult<CoreDirective>;
}

pub enum CoreDirective {
    None,
    Speak(TtsRequest),
    CancelSpeech { reason: String },
}
```

Core implementations must be thread-safe and return promptly. Normal audio events are handled on the processing worker, not the real-time capture callback. `submit_text` calls the adapter on its caller thread. A slow Core implementation can therefore apply backpressure to segment processing; bounded queues drop and report overflow instead of blocking microphone capture indefinitely.

`MockCoreAdapter` only produces an English/French echo response. It performs no action and is the documented fallback until Core is ready.

## TTS request

```json
{
  "contract_version": "1.0.0",
  "request_id": 7,
  "segment_id": 42,
  "text": "J’ai bien reçu : Ouvrir l’explorateur",
  "language": "fr",
  "voice": "estelle",
  "interrupt_previous": true
}
```

- `request_id` is unique within the producing Core adapter instance.
- `segment_id` links speech to the source segment when applicable.
- `language` must be `en` or `fr` for synthesis; `auto` is rejected.
- `voice` is optional and provider-specific. No voice cloning or impersonation is implied.
- Text is limited to 8,000 Unicode scalar values and must not be empty.
- `interrupt_previous: true` invalidates active and queued older speech before enqueueing the new request. `false` uses the bounded FIFO queue.

## Audio output events

`synthesis_started` and `playback_started` include `request_id`. `playback_started` also includes `sample_rate` and `duration_ms`. `playback_finished` and `cancelled` include `request_id`. Output `error` additionally contains the structured `ErrorInfo`.

The current process TTS adapter returns complete WAV audio, so it does not emit true first-audio streaming events. `PlaybackStarted` means synthesized audio is about to be sent to the output provider, not that the first sample has already been heard.

## Cancellation and shutdown

- `CancellationToken` is cooperative. Native child processes are killed on cancellation; TinyASR checks between audio chunks; CPAL playback checks on its control thread.
- `VoicePipeline::cancel` stops capture and invalidates current speech.
- `SpeechQueue::cancel_all` advances a generation counter, preventing stale queued requests from starting.
- `VoicePipeline::drain_speech` and normal end-of-capture shutdown drain accepted work. Dropping the queue cancels instead.
- A `VoicePipeline` run is one-shot. Create a new pipeline for a new capture session after shutdown.
- A global physical stop hotkey and authenticated Core IPC are not implemented in this branch.

## Versioning and integration

1. Core implements `CoreAdapter` without changing the voice branch.
2. Core validates `contract_version` and rejects unknown required fields.
3. Add contract round-trip tests for every event used by Core.
4. Test final/partial ordering, empty transcripts, `auto` language, unsupported language, cancellation, queue overflow, and TTS interruption.
5. Keep action execution and approvals in Core; do not add shell or automation directives to this voice contract.
6. Breaking field/type changes require a new major version. Additive optional fields may use a minor version with explicit default handling.
