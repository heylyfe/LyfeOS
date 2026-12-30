#!/usr/bin/bash
# Puts the LyfeOS look into the image. Runs as root inside the image build,
# after files/ and made/ (see make-art.sh) are copied over /.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
shell=/usr/share/plasma/shells/org.kde.plasma.desktop/contents/lockscreen

# Text: Inter (OFL 1.1).
dnf5 -y install rsms-inter-fonts

# XFCE, the other desktop to pick, in the same look.
bash "$here/xfce.sh"

# Window frames and the welcome screen: compiled against this image's own KDE and
# Qt, then the compiler goes.
before=$(mktemp) after=$(mktemp) work=$(mktemp -d)
rpm -qa --qf '%{NAME}.%{ARCH}\n' | sort -u > "$before"
dnf5 -y install cmake gcc-c++ extra-cmake-modules kdecoration-devel kf6-kcoreaddons-devel qt6-qtdeclarative-devel
rpm -qa --qf '%{NAME}.%{ARCH}\n' | sort -u > "$after"
cmake -S "$here/windows" -B "$work" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr
cmake --build "$work"
cmake --install "$work"
bash "$here/../welcome/build.sh"
comm -13 "$before" "$after" | xargs -r dnf5 -y remove --no-autoremove
rm -rf /var/cache/libdnf5
rm -rf "$work" "$before" "$after"
test -f /usr/lib64/qt6/plugins/org.kde.kdecoration3/org.lyfeos.windows.so

# Lock screen: our layout around KDE's own password code. If KDE changed that
# file since, the patch stays out and the lock screen looks like KDE's, so an
# update can never lock anyone out.
if (cd "$shell" && sha256sum --status -c "$here/lock/upstream.sha256"); then
    (cd "$shell" && git apply -p1 "$here/lock/lockscreen.patch")
else
    echo "::warning::KDE's lock screen changed. Check lock/lockscreen.patch; using KDE's layout until then."
fi

# Sign-in: our picture behind KDE's own.
picture=file:///usr/share/wallpapers/LyfeOS-Bloom-aside
greeter=(--file /usr/lib/plasmalogin/defaults.conf --group Greeter --group Wallpaper --group org.kde.image --group General)
kwriteconfig6 "${greeter[@]}" --key Image "$picture"
kwriteconfig6 "${greeter[@]}" --key PreviewImage "$picture"

# The default look for new accounts, dark, with the light one beside it.
globals=(--file /etc/xdg/kdeglobals)
kwriteconfig6 "${globals[@]}" --group KDE --key LookAndFeelPackage org.lyfeos.desktop
kwriteconfig6 "${globals[@]}" --group KDE --key DefaultDarkLookAndFeel org.lyfeos.desktop
kwriteconfig6 "${globals[@]}" --group KDE --key DefaultLightLookAndFeel org.lyfeos.light.desktop
kwriteconfig6 "${globals[@]}" --group "Desktop Entry" --key DefaultProfile LyfeOS.profile
for font in font:10 menuFont:10 toolBarFont:9 smallestReadableFont:8; do
    kwriteconfig6 "${globals[@]}" --group General --key "${font%:*}" "Inter,${font#*:},-1,5,50,0,0,0,0,0"
done
# KDE centres its messages over our small island, which cuts them off at the screen's edge.
kwriteconfig6 --file /etc/xdg/plasmanotifyrc --group Notifications --key PopupPosition BottomRight
looks=/usr/share/plasma/look-and-feel
cp -r "$looks/org.lyfeos.desktop/contents/layouts" "$looks/org.lyfeos.light.desktop/contents/"

# KDE's Settings asks for "preferences-system", which also stands in for each of
# its pages. Its own name gets our logo without changing theirs.
sed -i 's/^Icon=preferences-system$/Icon=systemsettings/' /usr/share/applications/systemsettings.desktop

# The terminal's greeting: our name, and our page for problems.
sed -i -e '1s/Bazzite.*/LyfeOS/' -e '/discord\.bazzite\|bluesky\.bazzite/d' \
    -e 's|https://issues\.bazzite\.gg/|https://github.com/heylyfe/LyfeOS/issues|' /usr/share/ublue-os/motd/template*.md

for theme in LyfeOS LyfeOS-dark; do
    gtk-update-icon-cache -qf "/usr/share/icons/$theme"
done

# Startup: the bud. The small pictures for a disk password are Plymouth's.
cp /usr/share/plymouth/themes/spinner/{bullet,capslock,entry,keyboard,keymap-render,lock}.png /usr/share/plymouth/themes/lyfeos/
plymouth-set-default-theme lyfeos
kernel=$(rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}\n' kernel-core | tail -1)
dracut --no-hostonly --kver "$kernel" --reproducible --add ostree -f "/usr/lib/modules/$kernel/initramfs.img"
chmod 0600 "/usr/lib/modules/$kernel/initramfs.img"
