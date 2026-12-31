#!/usr/bin/bash
# Adds "Real Windows": a hidden Windows PC for the programs Wine can't run. Runs as
# root inside the image build, from ../build.sh. The image gets only FreeRDP and our
# scripts. Windows itself comes from Microsoft, on the PC of who asks for it.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

dnf5 -y install --setopt=install_weak_deps=False freerdp
rm -rf /var/cache/libdnf5
cp -r --no-preserve=ownership "$here/files/." /
# Our FreeRDP needs the libraries of the same version. From ../Containerfile.
install -m 755 /freerdp/lyfeos-xfreerdp /usr/bin/
[ "$(lyfeos-xfreerdp --version)" = "$(xfreerdp --version)" ]

# An .exe keeps opening with Wine. This one is under "Open with".
defaults=/etc/xdg/mimeapps.list
[ -f $defaults ] || echo '[Default Applications]' > $defaults
grep -qx '\[Default Applications\]' $defaults
for type in application/x-msdownload application/vnd.microsoft.portable-executable application/x-dosexec application/x-msi; do
    sed -i "\#^$type=#d; /^\[Default Applications\]$/a $type=org.lyfeos.windows-open.desktop" $defaults
done
update-desktop-database /usr/share/applications

# Stop the build if something this counts on is gone.
command -v podman lyfeos-xfreerdp kdialog qdbus-qt6 flock notify-send xdg-user-dir systemd-run > /dev/null
