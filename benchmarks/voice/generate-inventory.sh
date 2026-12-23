#!/usr/bin/env bash
set -euo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(cd -- "$script_dir/../.." && pwd)

for command in cargo jq sha256sum sed; do
    command -v "$command" >/dev/null || {
        printf 'required command is missing: %s\n' "$command" >&2
        exit 1
    }
done

mkdir -p "$repo_root/target"

write_inventory() {
    local package=$1
    local crate_dir=$2
    local tree_output=$3
    local sbom_output=$4
    local stem="$repo_root/target/voice-inventory-$package"
    local raw_tree="$stem.tree.txt"
    local keys="$stem.packages.json"
    local metadata="$stem.metadata.json"
    local lock_sha256

    cd "$crate_dir"
    cargo tree --locked --edges normal,build --prefix none --format '{p}' > "$raw_tree"
    sed -E "s| \($repo_root/[^)]*\)| (local)|g" "$raw_tree" > "$tree_output"
    jq -Rn '[inputs | select(length > 0) | capture("^(?<name>[^ ]+) v(?<version>[^ ]+)") | {name,version}] | unique' \
        "$raw_tree" > "$keys"
    cargo metadata --locked --format-version 1 > "$metadata"
    lock_sha256=$(sha256sum Cargo.lock | awk '{print $1}')
    jq --arg lock_sha256 "$lock_sha256" --arg package "$package" --slurpfile keys "$keys" '{
        schema_version: "1.0.0",
        generator: "cargo tree --locked --edges normal,build + cargo metadata --locked --format-version 1",
        scope: "Host default-feature normal/build dependency graph; development, test, inactive optional and other-target packages are excluded. Not a binary-specific distribution manifest or vulnerability/licence audit.",
        cargo_lock_sha256: $lock_sha256,
        application: (.packages[] | select(.name == $package) | {
            name,
            version,
            license,
            features
        }),
        packages: [.packages[] as $candidate | select($keys[0] | any(.name == $candidate.name and .version == $candidate.version)) | $candidate | {
            name,
            version,
            source,
            license,
            repository,
            package_url: ("pkg:cargo/" + .name + "@" + .version)
        }] | sort_by(.name, .version)
    }' "$metadata" > "$sbom_output"

    printf 'Wrote %s and %s\n' "$tree_output" "$sbom_output"
}

write_inventory lyfe-voice "$repo_root/services/voice" \
    "$script_dir/dependency-tree.txt" "$script_dir/sbom.json"
write_inventory voice-tinyasr-worker "$repo_root/services/voice-tinyasr" \
    "$script_dir/dependency-tree-tinyasr-worker.txt" "$script_dir/sbom-tinyasr-worker.json"
write_inventory voice-transcribe-worker "$repo_root/services/voice-transcribe" \
    "$script_dir/dependency-tree-transcribe-worker.txt" "$script_dir/sbom-transcribe-worker.json"
write_inventory voice-espeak-worker "$repo_root/services/voice-espeak" \
    "$script_dir/dependency-tree-espeak-worker.txt" "$script_dir/sbom-espeak-worker.json"

printf 'Cargo may fetch missing locked crate archives for metadata; no models, speech clips, or executables are downloaded by this script.\n'
