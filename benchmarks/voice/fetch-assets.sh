#!/usr/bin/env bash
set -euo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(cd -- "$script_dir/../.." && pwd)
models="$repo_root/target/voice-models"
corpus="$repo_root/target/voice-corpus"
mkdir -p "$models" "$corpus"

for command in curl jq gzip sha256sum; do
    command -v "$command" >/dev/null || {
        printf 'required command is missing: %s\n' "$command" >&2
        exit 1
    }
done

verify() {
    local file=$1
    local expected=$2
    if ! printf '%s  %s\n' "$expected" "$file" | sha256sum --check --status -; then
        printf 'SHA-256 mismatch: %s\n' "$file" >&2
        return 1
    fi
    printf 'verified %s\n' "${file#"$repo_root"/}"
}

download() {
    local url=$1
    local destination=$2
    local expected=$3
    if [[ ! -f "$destination" ]]; then
        local partial="$destination.partial"
        curl --fail --location --silent --show-error --retry 2 --output "$partial" "$url"
        verify "$partial" "$expected"
        mv "$partial" "$destination"
    fi
    verify "$destination" "$expected"
}

revision=27a9038d667b49350b529dfcadb45c210f98be75
base="https://raw.githubusercontent.com/dkaraush/tinyasr/$revision/models"

download "$base/en-ru-uk.tzf.gz" "$models/en-ru-uk.tzf.gz" 5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53
download "$base/fr-de.tzf.gz" "$models/fr-de.tzf.gz" bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226
download "$base/silero_vad.onnx.gz" "$models/silero_vad.onnx.gz" 4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13

decompress() {
    local asset=$1
    local expected=$2
    local destination="$models/$asset"
    if [[ ! -f "$destination" ]]; then
        local partial="$destination.partial"
        gzip -dc "${destination}.gz" > "$partial"
        verify "$partial" "$expected"
        mv "$partial" "$destination"
    fi
    verify "$destination" "$expected"
}

decompress en-ru-uk.tzf 78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69
decompress fr-de.tzf 18d414e8063fc51930fde88790432d1072043f8a23962c494371471d3cdbb4dc
decompress silero_vad.onnx f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31

fetch_row() {
    local dataset=$1
    local config=$2
    local split=$3
    local language=$4
    local row_id=$5
    local extension=$6
    local expected=$7
    local row_offset=$8
    local destination="$corpus/$language-$row_id.$extension"
    local response
    local url
    local actual_id
    local actual_offset
    if [[ -f "$destination" ]]; then
        verify "$destination" "$expected"
        return
    fi
    response=$(curl --fail --silent --show-error --retry 3 --get 'https://datasets-server.huggingface.co/rows' \
        --data-urlencode "dataset=$dataset" \
        --data-urlencode "config=$config" \
        --data-urlencode "split=$split" \
        --data-urlencode "offset=$row_offset" \
        --data-urlencode 'length=1')
    actual_id=$(printf '%s' "$response" | jq -r '.rows[0].row.id')
    actual_offset=$(printf '%s' "$response" | jq -r '.rows[0].row_idx')
    if [[ "$actual_id" != "$row_id" || "$actual_offset" != "$row_offset" ]]; then
        printf 'dataset row mismatch for %s: expected %s at offset %s, got %s at offset %s\n' \
            "$language" "$row_id" "$row_offset" "$actual_id" "$actual_offset" >&2
        return 1
    fi
    printf '%s' "$response" | jq --arg dataset "$dataset" --arg config "$config" --arg split "$split" \
        '{dataset:$dataset,config:$config,split:$split,row_idx:.rows[0].row_idx,row:(.rows[0].row|del(.audio,.file,.original_path))}' \
        > "$corpus/$language-$row_id.metadata.json"
    url=$(printf '%s' "$response" | jq -r '.rows[0].row.audio[0].src')
    local partial="$destination.partial"
    curl --fail --location --silent --show-error --retry 2 \
        --output "$partial" "$url"
    unset url response
    verify "$partial" "$expected"
    mv "$partial" "$destination"
}

fetch_row openslr/librispeech_asr clean test en 6930-75918-0000 flac 9ce35224156f071ab58eb7feb8a5ceae600f6f9f353da2a6cbf797b6b1ac8a23 0
fetch_row openslr/librispeech_asr clean test en 260-123288-0018 flac 0ed15058018063a7fc8c7707fc24686919c0dfbfe8cc21276e5d121a4ff9f7d9 250
fetch_row openslr/librispeech_asr clean test en 8455-210777-0029 flac 289ad7e37196db91419a006a00b121b4ccb7eba5980b02be4941e174c3d201c4 1001
fetch_row openslr/librispeech_asr clean test en 1580-141083-0051 flac 3f7d90044d1a1ec56c95e9f0ec7a5bd1f1914259b6441148ea2991a341950b77 2000
fetch_row facebook/multilingual_librispeech french test fr 1406_1028_000000 opus d23790461cd6c2d451c00385fc960db094ca0628754c56f991b507d2b63fcdc1 0
fetch_row facebook/multilingual_librispeech french test fr 1406_1028_000019 opus c5e9b36ba07460b15c226a1f572790627543af6c647785dbaca05dfc25fa2c63 19
fetch_row facebook/multilingual_librispeech french test fr 296_1028_000005 opus 22f4b9815684f199c685dea6ba152338745154f32aac696e950b018b40b2ab9e 69
fetch_row facebook/multilingual_librispeech french test fr 296_1028_000028 opus e5e29c05305c667aca82ace757cdd7954aa91259f38e0fde59daa79edebacc87 92

printf 'Assets are ready outside Git. TinyASR/models: GPL-3.0-or-later; Silero VAD: MIT; speech clips: CC-BY-4.0.\n'
printf 'Build the separate GPL workers, then run the default-features voice-bench with corpus-codecs.\n'
