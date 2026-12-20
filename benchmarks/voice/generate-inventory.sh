#!/usr/bin/env bash
set -euo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(cd -- "$script_dir/../.." && pwd)
voice_dir="$repo_root/services/voice"
metadata="$repo_root/target/voice-metadata.json"

for command in cargo jq sha256sum; do
    command -v "$command" >/dev/null || {
        printf 'required command is missing: %s\n' "$command" >&2
        exit 1
    }
done

mkdir -p "$repo_root/target"
cd "$voice_dir"
cargo tree --locked --all-features --edges normal,build --prefix none \
    > "$script_dir/dependency-tree.txt"
cargo metadata --locked --all-features --format-version 1 > "$metadata"
lock_sha256=$(sha256sum Cargo.lock | awk '{print $1}')
jq --arg lock_sha256 "$lock_sha256" '{
    schema_version: "1.0.0",
    generator: "cargo metadata --locked --all-features --format-version 1",
    scope: "All resolved Cargo packages for all features and targets, including development and target-specific packages; not a binary-specific distribution manifest.",
    cargo_lock_sha256: $lock_sha256,
    application: (.packages[] | select(.name == "lyfe-voice") | {
        name,
        version,
        license,
        features
    }),
    packages: [.packages[] | {
        name,
        version,
        source,
        license,
        repository,
        package_url: ("pkg:cargo/" + .name + "@" + .version)
    }] | sort_by(.name, .version)
}' "$metadata" > "$script_dir/sbom.json"

printf 'Wrote %s and %s\n' "$script_dir/dependency-tree.txt" "$script_dir/sbom.json"
printf 'Cargo may fetch missing locked crate archives for target-specific metadata; no models or executables are downloaded by this script.\n'
