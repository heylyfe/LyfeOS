#!/usr/bin/bash
# Runs once, as root, inside the installer's image build. /ctx is this folder.
set -euo pipefail

dnf versionlock clear

# The stick starts with Fedora's own kernel: a PC with Secure Boot on trusts it
# at once. Bazzite's kernel needs its key accepted first, which the installer
# arranges for the installed system (see lyfeos.ks).
dnf -y --setopt=protect_running_kernel=False remove 'kernel*'
rm -rf /usr/lib/modules/*
dnf -y --repo=fedora,updates --setopt=tsflags=noscripts install kernel kernel-modules-extra
kernel=$(ls /usr/lib/modules)
depmod "$kernel"

# The installer pulls in another edition's fedora-release, which brings its own
# name. Put ours back.
cp /usr/lib/os-release /etc/system-release /tmp/
dnf -y install --allowerasing \
  anaconda-live anaconda-install-env-deps livesys-scripts dracut-live grub2-efi-x64-cdboot
dnf clean all
cat /tmp/os-release > /usr/lib/os-release
cat /tmp/system-release > /etc/system-release
rm /tmp/{os,system}-release

cp -r --no-preserve=ownership /ctx/files/. /

# The installer's pages, in our look, with the startup's rose.
cmp /tmp/webui/VERSION.txt /usr/share/cockpit/anaconda-webui/VERSION.txt
rm -r /usr/share/cockpit/anaconda-webui
mv /tmp/webui /usr/share/cockpit/anaconda-webui
mkdir /usr/share/cockpit/anaconda-webui/rose
for i in {1..12}; do
  cp "/usr/share/plymouth/themes/lyfeos/startup-animation-$(printf %04d "$i").png" "/usr/share/cockpit/anaconda-webui/rose/$i.png"
done

cat /ctx/lyfeos.ks >> /usr/share/anaconda/interactive-defaults.ks
cp /usr/share/applications/liveinst.desktop /etc/xdg/autostart/
# The welcome screen is for the installed system.
rm /etc/xdg/autostart/org.lyfeos.welcome.desktop
sed -i 's/^livesys_session=.*/livesys_session="kde"/' /etc/sysconfig/livesys

# These set up, update or judge an installed system, not a stick.
systemctl disable bazzite-hardware-setup bazzite-flatpak-manager bazzite-iwd-migration \
  brew-setup greenboot-healthcheck greenboot-set-rollback-trigger bootloader-update \
  flatpak-add-fedora-repos uupd.timer rpm-ostree-countme.timer
systemctl --global disable bazzite-user-setup
systemctl enable var-tmp.mount

DRACUT_NO_XATTR=1 dracut --force --zstd --no-hostonly --reproducible \
  --add dmsquash-live "/usr/lib/modules/$kernel/initramfs.img" "$kernel"

# make-iso.sh puts the system to install here.
mkdir -p /usr/lib/containers/storage

. /usr/lib/os-release
[ "$NAME" = LyfeOS ]
