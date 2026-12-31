#!/usr/bin/bash
# Adds "Android apps". Waydroid (Android beside the desktop) and Cage (its window
# in XFCE) are Bazzite's own; this makes them easy to set up and to take off again.
# Runs as root inside the image build, from ../build.sh. Android itself is not in
# the image: it is downloaded when someone asks for it.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cp -r --no-preserve=ownership "$here/files/." /

# One entry in the menu instead of Waydroid's two.
for entry in Waydroid waydroid-container-restart; do
    desktop-file-edit --set-key=NoDisplay --set-value=true /usr/share/applications/$entry.desktop
done

# Waydroid puts each Android app in the menu. That entry has to go through our
# command, because Android needs starting first, and a window of its own in XFCE.
waydroid=/usr/lib/waydroid/tools/services/user_manager.py
sed -i 's/f"waydroid app /f"lyfeos-android run app /' $waydroid
sed -i 's/^Exec=waydroid app /Exec=lyfeos-android run app /' /usr/share/applications/waydroid.market.desktop
# With all of Android in one window, Waydroid would show the app alone and hide
# Android's buttons. That needs a new window, which Cage does not follow.
launcher=/usr/lib/waydroid/tools/actions/app_manager.py
sed -i '/^def launch(/,/^def list(/{
    s/"waydroid.active_apps", args.PACKAGE/"waydroid.active_apps", args.PACKAGE if platformService.getprop("persist.waydroid.multi_windows", "false") == "true" else "Waydroid"/
    s/"immersive.status=\*"/"null*"/
}' $launcher
update-desktop-database /usr/share/applications

# Stop the build if something this counts on is gone.
[ "$(grep -c 'f"lyfeos-android run app ' $waydroid)" = 2 ]
grep -q '^Exec=lyfeos-android' /usr/share/applications/waydroid.market.desktop
[ "$(sed -n '/^def launch(/,/^def list(/p' $launcher | grep -cE 'else "Waydroid"\)$|"null\*"\)$')" = 2 ]
python3 -m py_compile $waydroid $launcher
command -v cage curl kdialog lxc-start notify-send pkexec qdbus-qt6 setxkbmap systemd-run unzip waydroid xdotool xprop > /dev/null
test -x /usr/libexec/waydroid-container-stop
# This system's kernel has what Android needs.
grep -qx CONFIG_ANDROID_BINDERFS=y /usr/lib/modules/*/config
