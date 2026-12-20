#!/usr/bin/env bash
# Real Linux CPU end-to-end run: speech clip -> TinyASR worker -> JARVIS Core
# with LFM3 1.7B via llama-server -> eSpeak NG worker -> WAV.
# Downloads nothing. Prerequisites (all outside Git, hash-verified):
#   benchmarks/voice/fetch-assets.sh               (TinyASR models, VAD, 8 clips)
#   target/real-inference/ + SHA256SUMS            (llama.cpp b13541, LFM3 GGUF; see docs/jarvis/VERIFICATION.md)
#   cargo build --release in services/voice-tinyasr, services/voice-espeak
#   cargo build --release --features corpus-codecs --bins in apps/jarvis-voice-bridge
set -euo pipefail
repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)
t="$repo/target"
out="${OUT:-$t/e2e}"
mkdir -p "$out"
(cd "$t/real-inference" && sha256sum --check --quiet SHA256SUMS)
key="$t/real-inference/jarvis-e2e-key"
[[ -f "$key" ]] || { (umask 077; openssl rand -hex 32 > "$key"); }

e2e="$repo/apps/jarvis-voice-bridge/target/release/jarvis-voice-e2e"
asr="$repo/services/voice-tinyasr/target/release/tinyasr-worker"
tts="$repo/services/voice-espeak/target/release/espeak-ng-worker"
models="$t/voice-models"

run_clip() {
    local clip=$1 language=$2 name
    name=$(basename "${clip%.*}")
    local peak_file="$out/$name.${language:-auto}.peak-rss"
    # Independent 50 ms sampler: sum RSS (KiB) of llama-server + voice workers.
    ( set +e; peak=0; while :; do
        now=$(ps -C llama-server,tinyasr-worker,espeak-ng-worke -o rss= 2>/dev/null | awk '{s+=$1} END {print s+0}')
        if (( now > peak )); then peak=$now; echo "$peak" > "$peak_file"; fi
        sleep 0.05; done ) &
    local sampler=$!
    local args=()
    [[ -n "$language" ]] && args+=(--language "$language")
    set +e
    "$e2e" \
        --llama-server "$t/real-inference/llama-b13541/llama-server" \
        --llama-model "$t/real-inference/LFM3-1.7B-Q4_K_M.gguf" \
        --api-key-file "$key" --threads 4 --context-tokens 1024 \
        --asr-worker "$asr" \
        --asr-arg --model --asr-arg "$models/en-ru-uk.tzf" \
        --asr-arg --french-model --asr-arg "$models/fr-de.tzf" \
        --asr-arg --vad --asr-arg "$models/silero_vad.onnx" \
        --asr-arg --decode-mode --asr-arg finished_recording \
        --tts-worker "$tts" \
        --input "$clip" "${args[@]}" --output-wav "$out/$name.${language:-auto}.reply.wav" \
        > "$out/$name.${language:-auto}.json" 2> "$out/$name.${language:-auto}.stderr"
    local status=$?
    set -e
    kill "$sampler" 2>/dev/null || true; wait "$sampler" 2>/dev/null || true
    echo "$name exit=$status peak_rss_kib=$(cat "$peak_file" 2>/dev/null || echo 0)"
    # Rough intelligibility check: transcribe the spoken reply with the same ASR
    # worker. The finished-recording decoder returns empty text for eSpeak's
    # formant voice, so this uses the streaming decoder; treat it as indicative only.
    if [[ $status -eq 0 ]]; then
        "$asr" --one-shot --input "$out/$name.${language:-auto}.reply.wav" --language "$language" \
            --model "$models/$([[ $language == fr ]] && echo fr-de || echo en-ru-uk).tzf" \
            --vad "$models/silero_vad.onnx" --decode-mode streaming \
            > "$out/$name.${language}.reply-asr.txt" 2>&1 || true
    fi
}

for clip in "$t"/voice-corpus/en-*.flac; do run_clip "$clip" en; done
for clip in "$t"/voice-corpus/fr-*.opus; do run_clip "$clip" fr; done
# Negative case: no language hint. TinyASR has no language identification, so the
# final transcript is `unknown` and Core must refuse it before routing.
run_clip "$t/voice-corpus/en-6930-75918-0000.flac" ""

# Cancellation during the real Core model turn: ASR finishes in about 0.5 s, so
# cancelling at 1.5 s lands inside LFM3 generation. Expect `cancelled` and the
# llama-server child gone afterwards.
"$e2e" \
    --llama-server "$t/real-inference/llama-b13541/llama-server" \
    --llama-model "$t/real-inference/LFM3-1.7B-Q4_K_M.gguf" \
    --api-key-file "$key" --threads 4 --context-tokens 1024 \
    --asr-worker "$asr" \
    --asr-arg --model --asr-arg "$models/en-ru-uk.tzf" \
    --asr-arg --french-model --asr-arg "$models/fr-de.tzf" \
    --asr-arg --vad --asr-arg "$models/silero_vad.onnx" \
    --asr-arg --decode-mode --asr-arg finished_recording \
    --tts-worker "$tts" --input "$t/voice-corpus/fr-1406_1028_000000.opus" --language fr \
    --cancel-after-ms 1500 > "$out/cancel-during-core.json" 2> "$out/cancel-during-core.stderr" \
    && echo "cancel-during-core exit=0" || echo "cancel-during-core exit=$?"
sleep 0.5
echo "llama-server processes after cancel: $(pgrep -c -x llama-server || true)"
