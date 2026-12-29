#!/usr/bin/bash
# Adds Wine and what opens an .exe or .msi with a double-click. Runs as root
# inside the image build, from ../build.sh. Steam, Proton's launcher (umu) and
# the controller drivers are Bazzite's own; this only checks that they are there.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

# Wine in parts: its "desktop" part would open .exe files without asking and add ten
# tools to the menu. Mono is for .NET programs. Without wine-common the first start
# never ends, and nothing else asks for it.
dnf5 -y install --setopt=install_weak_deps=False \
    wine-core wine-common wine-mono wine-winefonts wine-pulseaudio wine-cms wine-ldap wine-smartcard
rm -rf /var/cache/libdnf5

# Fedora leaves the debugging parts in. They are three quarters of Wine, and each
# Windows program gets a copy of these files: 370 MB without them, 860 MB with.
find /usr/lib64/wine-wow64/wine/*-windows -type f -print0 |
    xargs -0 -n 100 -P "$(nproc)" strip --strip-all

# Windows code is changed while it loads. SELinux allows that only for files with
# this label, and Fedora's rule for it misses the folders Fedora now uses. Written
# as /usr/lib, because SELinux reads /usr/lib64 as that.
semanage fcontext -a -t textrel_shlib_t '/usr/lib/wine-wow64/wine/.+-windows/.+'
semanage fcontext -a -t textrel_shlib_t '/usr/share/wine/mono/.+\.(dll|exe)'
matchpathcon /usr/lib64/wine-wow64/wine/i386-windows/ntdll.dll | grep textrel_shlib_t
ls /usr/share/wine/mono/*/bin/*.dll | xargs matchpathcon | grep textrel_shlib_t

cp -r --no-preserve=ownership "$here/files/." /
update-desktop-database /usr/share/applications

# Stop the build if something this counts on is gone.
command -v steam lutris umu-run wine kdialog wrestool icotool strings notify-send > /dev/null
test -d /usr/share/wine/winmd
if ls /usr/lib/binfmt.d/wine* 2> /dev/null; then exit 1; fi
kernel=$(ls /usr/lib/modules)
# Xbox by cable and by its own dongle, PlayStation, Nintendo, Steam, and what lets
# Steam make a controller of its own.
modinfo -k "$kernel" -F filename xpad xone_gip xone_dongle hid-microsoft hid-playstation hid-nintendo hid-steam uinput
ls /usr/lib/firmware/xone_dongle_* /usr/lib/udev/rules.d/60-steam-input.rules
