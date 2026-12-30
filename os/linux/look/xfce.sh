#!/usr/bin/bash
# Adds XFCE beside KDE, in the LyfeOS look. Runs as root inside the image build,
# from build.sh. Pick one of the two in the installer, or at the sign-in.
set -euo pipefail

# XFCE's own programs, and Xorg, which KDE does not need. Bazzite already has the
# drivers, the sound and the network for both.
dnf5 -y install --setopt=install_weak_deps=False \
    xfce4-session xfwm4 xfdesktop xfce4-panel xfce4-settings xfce4-appfinder \
    xfce4-whiskermenu-plugin xfce4-docklike-plugin xfce4-pulseaudio-plugin \
    xfce4-notifyd xfce4-power-manager xfce4-screensaver xfce4-screenshooter \
    xfce4-terminal xfce4-taskmanager Thunar thunar-volman thunar-archive-plugin \
    network-manager-applet blueman adw-gtk3-theme xorg-x11-server-Xorg xorg-x11-drv-libinput

# Ours were there first (files/etc/xdg/xfce4), so XFCE's own settings land beside them.
find /etc/xdg/xfce4 -name '*.rpmnew' -delete

# KDE's programs look like KDE outside it too when Qt is told to, and find their
# colours in a folder of their own: files/usr/libexec/lyfeos-xfce.
# shortcut: after a switch in XFCE's own settings they follow at the next sign-in.
for look in Dark:LyfeOS-dark Light:LyfeOS; do
    colours=${look%:*}
    globals=/usr/share/lyfeos/xfce/${colours,,}/kdeglobals
    install -Dm644 /usr/share/color-schemes/LyfeOS$colours.colors $globals
    kwriteconfig6 --file $globals --group Icons --key Theme ${look#*:}
    kwriteconfig6 --file $globals --group Sounds --key Theme LyfeOS
done
sed -i 's|^Exec=.*|Exec=/usr/libexec/lyfeos-xfce start|' /usr/share/xsessions/xfce.desktop
# The sign-in screen calls them what the installer calls them.
sed -i -e '/^Name\[/d' -e 's/^Name=.*/Name=KDE/' /usr/share/wayland-sessions/plasma.desktop
sed -i -e '/^Name\[/d' -e 's/^Name=.*/Name=XFCE/' /usr/share/xsessions/xfce.desktop

# Programs from the app store ask here for light or dark. KDE answers by itself.
echo "[org.gnome.desktop.interface:XFCE]
color-scheme='prefer-dark'" > /usr/share/glib-2.0/schemas/zz-lyfeos.gschema.override
glib-compile-schemas --strict /usr/share/glib-2.0/schemas

# The Windows key opens the launcher, with an arrow it puts a window on a side, and
# with L it locks.
keys=/etc/xdg/xfce4/xfconf/xfce-perchannel-xml/xfce4-keyboard-shortcuts.xml
sed -i -e 's|xfce4-popup-applicationsmenu|xfce4-popup-whiskermenu|' \
    -e 's|;KP_\(Left\|Right\|Up\|Down\)"|;\1"|' \
    -e '0,/<property name="default" type="empty">/s||&\n      <property name="Super_L" type="string" value="xfce4-popup-whiskermenu"/>\n      <property name="\&lt;Super\&gt;l" type="string" value="xflock4"/>|' $keys
[ "$(grep -c 'xfce4-popup-whiskermenu' $keys)" = 2 ]

# Neither desktop starts the other one's helpers or shows its programs twice.
rm /usr/share/dbus-1/services/org.xfce.{Thunar.FileManager1,xfce4-notifyd.Notifications}.service
apps=/usr/share/applications
hide() { # hide DESKTOP app...
    local where=$1 app
    shift
    for app in "$@"; do
        grep -q '^\(Only\|Not\)ShowIn=' "$apps/$app.desktop" ||
            sed -i "0,/^\[Desktop Entry\]/s//&\nNotShowIn=$where;/" "$apps/$app.desktop"
    done
}
hide KDE thunar thunar-bulk-rename thunar-settings xfce4-terminal xfce4-screenshooter xfce4-taskmanager xfce4-appfinder
hide KDE blueman-manager ../../../etc/xdg/autostart/blueman
hide XFCE org.kde.dolphin org.kde.konsole org.kde.spectacle org.kde.plasma-systemmonitor org.kde.kinfocenter
sed -i 's/^NotShowIn=KDE;/&XFCE;/' $apps/kdesystemsettings.desktop

# XFCE gives these parts of the bar a process and a window each. Such a window can
# not see through to the round island behind it, so they run in the bar itself.
sed -i 's/^X-XFCE-Internal=.*/X-XFCE-Internal=true/' /usr/share/xfce4/panel/plugins/*.desktop

# The pictures XFCE falls back on, for every screen that has none picked: the
# desktop's, and the one behind the password on the lock screen.
pictures=/usr/share/wallpapers/LyfeOS-Bloom
ln -sf $pictures/contents/images/3840x2160.png /usr/share/backgrounds/images/default.jxl
ln -sf $pictures-aside/contents/images/3840x2160.png /usr/share/backgrounds/xfce/xfce-x.svg
