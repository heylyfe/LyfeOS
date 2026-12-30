#!/usr/bin/bash
# Compiles and installs the welcome screen. Runs as root inside the image build,
# from look/build.sh while its compiler is there.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)

cmake -S "$here" -B "$work" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
cmake --build "$work"
cmake --install "$work"
rm -rf "$work"
cp -r --no-preserve=ownership "$here/files/." /

# Ours takes the place of Bazzite's own welcome app.
rpm -e bazzite-portal krunner-yafti

# Stop the build if something this screen calls is gone.
for program in flatpak plasma-apply-lookandfeel kreadconfig6 xfconf-query gsettings xdg-settings nmcli gio; do
    command -v $program > /dev/null
done
test -f /usr/lib/systemd/system/brew-setup.service
test -f /usr/share/plymouth/themes/lyfeos/startup-animation-0012.png
test -f /usr/share/plasma/look-and-feel/org.lyfeos.light.desktop/contents/previews/preview.png
