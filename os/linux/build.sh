#!/usr/bin/bash
# Runs once, as root, inside the image build. /ctx is this folder.
set -euo pipefail

image=ghcr.io/heylyfe/lyfeos-linux
site=https://github.com/heylyfe/LyfeOS

# The name. ID stays "bazzite", because Fedora's boot scripts and other
# programs look it up to know which system they are on.
sed -i \
  -e 's|^NAME=.*|NAME="LyfeOS"|' \
  -e 's|^PRETTY_NAME=.*|PRETTY_NAME="LyfeOS"|' \
  -e 's|^BOOTLOADER_NAME="Bazzite|BOOTLOADER_NAME="LyfeOS|' \
  -e 's|^DEFAULT_HOSTNAME=.*|DEFAULT_HOSTNAME="lyfeos"|' \
  -e "s|^BUG_REPORT_URL=.*|BUG_REPORT_URL=\"$site/issues\"|" \
  /usr/lib/os-release
sed -i -e 's|^Name=.*|Name=LyfeOS|' -e "s|^Website=.*|Website=$site|" /etc/xdg/kcm-about-distrorc

sed -i "s|^Bazzite |LyfeOS |" /etc/system-release

# Updates that undo themselves when they go wrong.
cp -r --no-preserve=ownership /ctx/updates/files/. /

# Restore points: the program and the part of it that runs as administrator.
cp -r --no-preserve=ownership /ctx/restore/files/. /

# Where this system came from. "image-name" stays: Bazzite's scripts compare it.
info=/usr/share/ublue-os/image-info.json
jq --arg ref "docker://$image" '."image-vendor" = "heylyfe" | ."image-ref" = $ref' $info > /tmp/info
cat /tmp/info > $info
rm /tmp/info

# Nothing opens by itself at the first sign-in. Steam and the Bazzite Portal
# stay in the menu.
rm /etc/skel/.config/autostart/{steam,bazzite-portal}.desktop /etc/xdg/autostart/bazzite-announcement.desktop

# Wine, and what opens an .exe.
bash /ctx/windows-programs/build.sh

# A real Windows for what Wine can't run, when someone asks for it.
bash /ctx/real-windows/build.sh

# Android apps, for who sets them up.
bash /ctx/android/build.sh

# The look: look/files goes over /, then the pictures that look/make-art.sh
# made before this build, then look/build.sh runs.
for folder in files made; do
  if [ -d /ctx/look/$folder ]; then cp -r --no-preserve=ownership /ctx/look/$folder/. /; fi
done
if [ -f /ctx/look/build.sh ]; then bash /ctx/look/build.sh; fi

# JARVIS. After the look, which brings XFCE.
bash /ctx/jarvis/build.sh

# Files, wallpaper and Wi-Fi from Windows. After the look, which brings XFCE.
bash /ctx/move-in/build.sh

# AI agents on a screen of their own. After the look too.
bash /ctx/agents/build.sh

sed -i 's|^LogoPath=.*|LogoPath=/usr/share/pixmaps/lyfeos.svg|' /etc/xdg/kcm-about-distrorc

# Bazzite's name and logo, everywhere else a person sees them.
bash /ctx/names/build.sh

# Stop the build if Bazzite renamed something this script counts on.
. /usr/lib/os-release
[ "$NAME $PRETTY_NAME $DEFAULT_HOSTNAME" = "LyfeOS LyfeOS lyfeos" ]
[[ $BOOTLOADER_NAME == LyfeOS* ]]
grep -qx Name=LyfeOS /etc/xdg/kcm-about-distrorc
grep -q "^LyfeOS release " /etc/system-release
jq -e --arg ref "docker://$image" '."image-ref" == $ref and ."image-name" == "bazzite"' $info > /dev/null
systemctl is-enabled greenboot-healthcheck greenboot-set-rollback-trigger uupd.timer > /dev/null
grep -q greenboot_next_deployment_id /usr/libexec/greenboot/greenboot
grep -q "No changes in:" /usr/bin/uupd
uupd config-dump | jq -e '.modules.system."bootc-binary" == "/usr/libexec/lyfeos-bootc"' > /dev/null
[ -x /usr/libexec/plasma-login-greeter ]
command -v ostree grub2-editenv jq kdialog qdbus-qt6 pkexec tar zstd > /dev/null
