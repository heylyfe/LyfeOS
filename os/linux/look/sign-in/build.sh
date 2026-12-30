#!/usr/bin/bash
# Compiles KDE's sign-in screen with our layout (greeter.patch), from the source
# package of the very version in this image. Its layout is part of the program,
# so unlike the lock screen's it can't be changed afterwards. Runs as root inside
# the image build, from look/build.sh, which takes the tools out again.
# When anything here fails, nothing is replaced and KDE's own screen stays.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

source=$(rpm -q --qf '%{SOURCERPM}' plasma-login-manager)
dnf5 -y download --source "${source%.src.rpm}"
dnf5 -y builddep "./$source"
rpm2cpio "$source" | cpio -idm --quiet
tar xf plasma-login-manager-*.tar.xz
cd plasma-login-manager-*/
git apply -p1 "$here/greeter.patch"
cmake -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr -DKDE_INSTALL_LIBEXECDIR=/usr/libexec \
    -DBUILD_TESTING=OFF -DPAM_OS_CONFIGURATION=fedora
cmake --build build -j"$(nproc)" --target plasma-login-greeter

# It has to start, and to draw its window, before it takes the place of KDE's.
new=build/bin/plasma-login-greeter
result=0
XDG_RUNTIME_DIR=$work QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_FORCE_STDERR_LOGGING=1 \
    timeout 10 "$new" --test > log 2>&1 || result=$?
cat log
[ $result = 124 ]
# A broken layout doesn't end the program, it only complains about its files.
if grep -q qrc:/qt/qml/org/kde/plasma/login/ log; then exit 1; fi

install -m755 "$new" /usr/libexec/plasma-login-greeter
