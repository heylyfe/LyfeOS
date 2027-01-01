#!/usr/bin/bash
# Builds FreeRDP's window program with our change (freerdp.patch), from Fedora's own
# source package. Everything else of FreeRDP comes from Fedora, in the same version.
#   freerdp.sh FILE    in a container of the same Fedora
# https://github.com/FreeRDP/FreeRDP, Apache-2.0
set -euo pipefail

out=$1
here=$(dirname "$(realpath "$0")")
dnf -y install --setopt=install_weak_deps=False rpm-build ninja-build git-core 'dnf5-command(download)' 'dnf5-command(builddep)'
mkdir /tmp/freerdp
cd /tmp/freerdp
dnf download --source freerdp
dnf -y builddep --setopt=install_weak_deps=False ./freerdp-*.src.rpm
rpmbuild -rp --define "_topdir $PWD" ./freerdp-*.src.rpm
cd "$(dirname "$(find BUILD -name xf_rail.c)")/../.."
git apply "$here/freerdp.patch"
# Fedora's own switches, from its recipe. Ours come last and win.
CFLAGS=$(rpm -E '%{build_cflags}') LDFLAGS=$(rpm -E '%{build_ldflags}')
export CFLAGS LDFLAGS
rpmspec -P /tmp/freerdp/SPECS/freerdp.spec --define "_topdir /tmp/freerdp" | grep -oE '^ +-D[A-Z0-9_]+(:[A-Z]+)?=\S+' | xargs \
    cmake -B build -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr -DCMAKE_SKIP_RPATH=ON -DBUILD_TESTING=OFF
ninja -C build xfreerdp
install -Ds -m 755 "$(find build -name xfreerdp -type f)" "$out"
