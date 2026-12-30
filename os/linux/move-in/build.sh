#!/usr/bin/bash
# Adds "Move in from Windows". Runs as root inside the image build, from ../build.sh.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

# hivex reads the Windows registry, which knows where Documents and the others are.
dnf5 -y install --setopt=install_weak_deps=False hivex
rm -rf /var/cache/libdnf5
cp -r --no-preserve=ownership "$here/files/." /

# XFCE has nothing of its own that asks for the password when a program needs an
# administrator. KDE's does it for both.
sed -i 's/^OnlyShowIn=KDE;$/OnlyShowIn=KDE;XFCE;/' /etc/xdg/autostart/polkit-kde-authentication-agent-1.desktop

# Stop the build if something this counts on is gone.
grep -qx 'OnlyShowIn=KDE;XFCE;' /etc/xdg/autostart/polkit-kde-authentication-agent-1.desktop
command -v cryptsetup file flock gawk getfattr hivexget kdialog mount.ntfs-3g nmcli pkexec \
    plasma-apply-wallpaperimage qdbus-qt6 rsync xfconf-query xmllint xrandr xxd > /dev/null
modinfo -k "$(ls /usr/lib/modules)" -F filename ntfs3 dm-crypt
