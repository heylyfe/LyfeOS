#!/usr/bin/bash
# Compiles JARVIS from heylyfe/jarvis into /out, in a build step of its own whose
# compilers never reach the image. Runs as root on the same Bazzite.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

# A new JARVIS on Linux LyfeOS is a new commit here.
source=https://github.com/heylyfe/jarvis
commit=3e697e3428bda2648db27716b8086a5cef276b24

dnf5 -y install --setopt=install_weak_deps=False cargo gcc-c++ cmake git-core unzip \
    alsa-lib-devel gtk3-devel webkit2gtk4.1-devel qt6-qtdeclarative-devel
work=$(mktemp -d)
git init -q "$work/jarvis"
cd "$work/jarvis"
git fetch -q --depth 1 $source $commit
git checkout -q FETCH_HEAD

export CARGO_TARGET_DIR=$work/target CARGO_HOME=$work/cargo JARVIS_COMMIT=$commit
build() { cargo build --release --locked --manifest-path "$1/Cargo.toml" "${@:2}"; }
build jarvis/apps/jarvis-settings
build jarvis/apps/jarvis-window
build jarvis/apps/jarvis-host --features native-audio
build jarvis/services/voice-tinyasr
build jarvis/services/voice-espeak
build echo/apps/desktop-agent

programs=/out/usr/lib/lyfeos-jarvis
made=$CARGO_TARGET_DIR/release
install -Dst $programs "$made"/{jarvis-{settings,settings-window,host},desktop-agent}
install -Dst $programs/voice "$made"/{tinyasr,espeak-ng}-worker

# What it needs to understand speech, from JARVIS's last release: Hugging Face,
# where it is from, often turns build machines away. The talking model is not
# here: JARVIS downloads the one that is picked.
curl -fsSL --retry 8 --retry-all-errors -o "$work/release.zip" $source/releases/download/v0.3.12/Jarvis-v0.3.12-linux-x64.zip
unzip -q "$work/release.zip" voice/en-ru-uk.tzf voice/silero_vad.onnx -d $programs
sha256sum -c <<END
78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69  $programs/voice/en-ru-uk.tzf
f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31  $programs/voice/silero_vad.onnx
END

# The two workers and TinyASR's model are GPL 3: programs of their own, with their
# licence, and the source is the public commit above.
licences=/out/usr/share/licenses/lyfeos-jarvis
install -Dm644 -t $licences packaging/licenses/* docs/THIRD_PARTY.md echo/ECHO-LICENSE
echo "JARVIS, built from $source/tree/$commit" > $licences/SOURCE

cmake -S "$here" -B "$work/pill" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
cmake --build "$work/pill"
DESTDIR=/out cmake --install "$work/pill"
cp -r --no-preserve=ownership "$here/files/." /out/
