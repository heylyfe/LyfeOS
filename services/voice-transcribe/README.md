# Speech worker for Dictation and JARVIS

`transcribe-worker` turns one recording into text, offline, and speaks the `services/voice` protocol on stdin/stdout.

```
transcribe-worker --model MODEL.gguf --vad SILERO.gguf [--threads N] [--backend cpu|vulkan] [--serve]
```

- The voice detector runs first. Without speech the speech model is not run and there is no transcript.
- With speech, the model gets the whole recording. The detector misses quiet beginnings and ends: cut to what it found, Cohere Nano got 171 of 320 spoken commands right instead of 189, and Parakeet Ultra 149 instead of 188.
- The language must be `en` or `fr`; there is no guessing. Parakeet models take no language and decide alone.
- `--serve` is what JARVIS uses: the model stays loaded, and every line `{"input": "a.wav", "language": "en"}` gets one line back, `{"text": "..."}` or `{"error": "..."}`.
- Vulkan needs `--features vulkan` and the Vulkan SDK at build time. Asking for it without support is an error.
- Recordings are at most 60 seconds, 16 kHz mono, in memory only. Over 30 seconds they are cut in a pause.

Model files, versions and licences: [Dictation's inventory](../../apps/dictation/THIRD_PARTY.md). Not tested on Windows.
