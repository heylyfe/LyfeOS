#!/usr/bin/bash
# Installs LyfeOS from the ISO onto a virtual PC with Secure Boot on, starts it,
# and checks it. Needs root, KVM, qemu, OVMF, socat, netpbm, ntfs-3g, gdisk,
# mtools, dosfstools, hivexsh, setfattr, xxd, cryptsetup and nsis.
#   test-iso.sh LyfeOS.iso folder-for-pictures-and-logs [beside-windows]
# Without the last word LyfeOS gets an empty drive, and XFCE. With it, the drive
# looks like Windows made it, and everything on it has to be the same afterwards;
# LyfeOS gets KDE there.
set -euo pipefail

iso=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
mode=${3:-empty-drive}
programs=$(dirname "$(realpath "$0")")/windows-programs/test
agents=$(dirname "$(realpath "$0")")/agents/test
android=$(dirname "$(realpath "$0")")/android/test
performance=$(dirname "$(realpath "$0")")/performance/test
welcome=$(dirname "$(realpath "$0")")/welcome/test
movein=$(dirname "$(realpath "$0")")/move-in/test
restore=$(dirname "$(realpath "$0")")/restore/test
jarvis=$(dirname "$(realpath "$0")")/jarvis/test
work=$(mktemp -d /var/tmp/lyfeos-test.XXXX)
shell=xfce4-panel
[ "$mode" != beside-windows ] || shell=plasmashell
password=(l y f e o s 1 2 3)
here=$(dirname "$(realpath "$0")")
trap '[ -z "${qemu:-}" ] || kill "$qemu" 2>/dev/null || true; rm -rf "$work"' EXIT

cp /usr/share/OVMF/OVMF_VARS_4M.ms.fd "$work/vars.fd"
other=()
if [ "$mode" = beside-windows ]; then
  "$here/test-windows-drive.sh" make "$work/disk.img" "$iso"
  # A second drive, too small for LyfeOS.
  truncate -s 8G "$work/other.img"
  mkfs.ext4 -q "$work/other.img"
  other=(-drive "if=none,id=other,format=raw,cache=unsafe,file=$work/other.img" -device virtio-blk-pci,drive=other)
else
  truncate -s 64G "$work/disk.img"
fi
# Plugged in once LyfeOS is installed: a Windows that BitLocker locked.
windows=()
if [ "$mode" != beside-windows ]; then
  bitlocker_key=235818357951253979013365241120245575342914591910
  bash "$movein/drives.sh" "$work" $bitlocker_key
  windows=(-drive "if=none,id=locked,format=raw,file=$work/bitlk-aes-xts-128.img" -device virtio-blk-pci,drive=locked)
fi

. "$here/test-pc.sh"

echo "== The stick starts and opens the installer"
cat > "$work/install.sh" <<'E1'
until pgrep -f slitherer > /dev/null; do sleep 3; done
sleep 45
mokutil --sb-state
echo TEST-READY
# says TEXT SECONDS: waits until the installer has logged TEXT.
says() {
  local end=$((SECONDS + $2))
  until journalctl -b --no-pager | grep -q "$1"; do
    if ((SECONDS > end)); then
      journalctl -b --no-pager | tail -n 250
      echo TEST-FAILED
      exit
    fi
    sleep 3
  done
}
says "Queue started" 240
echo TEST-INSTALLING
# GitHub's machines need between 11 and more than 40 minutes for this.
says "Installation successfully finished" 4200
mokutil --list-new | grep "Subject:" || { echo "The kernel's key is not waiting for the next start"; echo TEST-FAILED; exit; }
if blkid -t TYPE=ntfs > /dev/null; then
  lsblk -o NAME,FSTYPE,PARTTYPE,MOUNTPOINTS
  cat /mnt/sys{image,root}/boot/grub2/custom.cfg | grep "menuentry 'Windows'" ||
    { echo "Windows is not in the start menu"; cat /tmp/ks-script-*.log; mount /dev/vda1 /tmp/efi && find /tmp/efi; echo TEST-FAILED; exit; }
fi
echo TEST-INSTALLED
sleep 20
systemctl poweroff
E1
start install "$work/install.sh" \
  -drive if=none,id=stick,format=raw,readonly=on,file="$iso" -device usb-storage,drive=stick,bootindex=1
wait_for TEST-READY 10
grep -a "SecureBoot enabled" "$log"

echo "== Someone clicks through the installer"
picture 1-language
click 365 754; sleep 6; picture 1-time      # No Back here, so Next is further left
next
[ $shell = plasmashell ] || click 594 215       # The second desktop
sleep 2; picture 1-desktop
next
if [ "$mode" = beside-windows ]; then
  picture 1-drives
  click 594 140; sleep 15        # The first drive
fi
picture 1-drive
next; picture 1-encryption
next
# A click on nothing, then Tab: the full name, the user name (filled in by
# itself), the password, the eye, the password again.
click 900 107
press tab t e s t tab; sleep 3
press tab "${password[@]}" tab tab "${password[@]}"; sleep 3
picture 1-account
next; sleep 5
picture 1-review
if [ "$mode" = beside-windows ]; then
  click 400 700; sleep 2; picture 1-agreed
fi
next
wait_for TEST-INSTALLING 5
sleep 30
picture 1-installing
wait_for TEST-INSTALLED 71
sleep 3
picture 1-installed
wait $qemu || true

echo "== The PC asks once to trust Bazzite's kernel, then LyfeOS starts"
echo "shell=$shell" > "$work/check.sh"
cat >> "$work/check.sh" <<'E3'
# The first start sets the PC up and may restart it once, which ends this
# script; it runs again on the next start.
# If Bazzite's part of that fails, say why and try again, as the next start would.
until systemctl is-active --quiet bazzite-hardware-setup && systemctl is-active --quiet display-manager; do
  sleep 3
  if systemctl is-failed --quiet bazzite-hardware-setup; then
    journalctl -b --no-pager -u bazzite-hardware-setup -u rpm-ostreed | tail -n 40
    sleep 20
    systemctl restart bazzite-hardware-setup
  fi
  ((SECONDS < 300 || SECONDS % 300 > 3)) || systemctl list-jobs --no-pager
done
sleep 45
. /etc/os-release
echo "$PRETTY_NAME, $(uname -r)"
rpm -V plasma-login-manager | grep -q /usr/libexec/plasma-login-greeter && echo "The sign-in screen is ours" || echo "The sign-in screen is KDE's"
ausearch -m avc -ts boot 2>/dev/null | grep greeter || true
mokutil --sb-state
bootc status
findmnt -t btrfs
lsblk -o NAME,SIZE,FSTYPE,MOUNTPOINTS
cat /boot/grub2/custom.cfg 2>/dev/null
systemctl --failed --no-pager
bootc status --json | jq -e '.status.booted.image.image.image == "ghcr.io/heylyfe/lyfeos-linux:stable"' &&
  [ "$PRETTY_NAME" = LyfeOS ] && id test && echo TEST-STARTED || { echo TEST-FAILED; exit; }
for _ in {1..60}; do
  pgrep -u test -x $shell > /dev/null && break
  sleep 3
done
pgrep -u test -x $shell > /dev/null || { ps -u test; echo TEST-FAILED; exit; }
echo TEST-DESKTOP
sleep 40
ps -u test -o comm=,rss= --sort=-rss | head -n 15
free -m
E3
cat "$welcome/guest.sh" "$movein/guest.sh" "$restore/guest.sh" "$jarvis/guest.sh" "$programs/guest.sh" "$performance/guest.sh" "$agents/guest.sh" "$android/guest.sh" >> "$work/check.sh"
start installed "$work/check.sh" "${windows[@]}"
sleep 25
picture 2-key-question
press down ret; sleep 2; picture 2-key-enroll       # Enroll MOK
press down ret; sleep 2; picture 2-key-sure         # Continue
press down ret; sleep 2; picture 2-key-password     # Yes
press l y f e o s ret; sleep 2
picture 3-key-accepted
press ret                       # Reboot
for second in 08 12 16 20; do sleep 2; picture "4-starting-$second"; done
wait_for TEST-STARTED 15
picture 5-sign-in
press "${password[@]}"
picture 5-sign-in-password
press ret
wait_for TEST-DESKTOP 4
sleep 45
picture 6-desktop
. "$welcome/test.sh"
press meta_l; sleep 4; picture 6-launcher
press esc meta_l-l; sleep 6; press shift; sleep 2; picture 6-locked
press "${password[@]}" ret; sleep 6; picture 6-unlocked
grep -a "SecureBoot enabled" "$log"
. "$movein/test.sh"
. "$restore/test.sh"
. "$jarvis/test.sh"
. "$programs/test.sh"
. "$performance/test.sh"
. "$agents/test.sh"
. "$android/test.sh"

if [ "$mode" = beside-windows ]; then
  echo "== Windows is in the start menu, and starts"
  turn_off
  start windows "$work/check.sh"
  for _ in {1..60}; do grep -aq "GRUB version" "$log" && break; sleep 0.5; done
  picture 7-start-menu
  press end ret
  wait_for FAKE-WINDOWS-STARTED 3
  picture 8-windows
  kill $qemu; wait $qemu || true
  "$here/test-updates.sh" "$work" "$out" beside-windows
  echo "== Every file of Windows is the same"
  "$here/test-windows-drive.sh" check "$work/disk.img"
fi
[ "$mode" = beside-windows ] || { turn_off; "$here/test-updates.sh" "$work" "$out"; }
echo "== All of it worked"
