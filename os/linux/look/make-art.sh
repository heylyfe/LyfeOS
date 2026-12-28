#!/usr/bin/env bash
# Draws everything the look needs into made/ (not in Git), before the image
# build. Give it a folder with the LyfeOS photos to add them as wallpapers.
set -euo pipefail
cd "$(dirname "$0")"
rm -rf made
cargo run --release --locked --manifest-path art/Cargo.toml -- made "$@"
