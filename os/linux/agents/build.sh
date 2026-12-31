#!/usr/bin/bash
# Adds "AI agents": Claude Code and Codex in a closed box, on a screen of their own.
# Runs as root inside the image build, from ../build.sh, after the look, which
# brings XFCE's window frames. Nothing here runs until someone starts an agent.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

# A screen without a monitor, and the window to look at it.
dnf5 -y install --setopt=install_weak_deps=False tigervnc tigervnc-x11-server
rm -rf /var/cache/libdnf5
cp -r --no-preserve=ownership "$here/files/." /
desktop-file-edit --set-key=NoDisplay --set-value=true /usr/share/applications/vncviewer.desktop

# Stop the build if something this counts on is gone.
command -v bwrap dbus-daemon import jq kdialog konsole magick pasta systemd-run vncviewer \
    xdg-mime xdotool xfce4-terminal xfwm4 Xvnc > /dev/null
test -f /usr/share/wallpapers/LyfeOS-Bloom/contents/images/3840x2160.png
# Not grep -q: it hangs up early, and pipefail then fails the build now and then.
Xvnc -help 2>&1 | grep rfbunixpath > /dev/null
