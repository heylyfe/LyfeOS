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
welcome=$(dirname "$(realpath "$0")")/welcome/test
movein=$(dirname "$(realpath "$0")")/move-in/test
work=$(mktemp -d /var/tmp/lyfeos-test.XXXX)
shell=xfce4-panel
[ "$mode" != beside-windows ] || shell=plasmashell
password=(l y f e o s 1 2 3)
qemu=
trap '[ -z "$qemu" ] || kill "$qemu" 2>/dev/null || true; rm -rf "$work"' EXIT

cp /usr/share/OVMF/OVMF_VARS_4M.ms.fd "$work/vars.fd"
other=()
if [ "$mode" = beside-windows ]; then
  "$(dirname "$(realpath "$0")")/test-windows-drive.sh" make "$work/disk.img" "$iso"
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

# start NAME SCRIPT [qemu options]: runs SCRIPT inside the virtual PC, as root,
# through systemd credentials, so the ISO and the disk stay as they are.
start() {
  local name=$1 script=$2
  shift 2
  credential test.sh < "$script"
  credential systemd.extra-unit.lyfeos-test.service <<'UNIT'
[Unit]
Before=display-manager.service
[Service]
ImportCredential=test.sh
ExecStart=/usr/bin/bash %d/test.sh
StandardOutput=file:/dev/ttyS0
StandardError=inherit
UNIT
  credential systemd.unit-dropin.graphical.target~test <<<$'[Unit]\nWants=lyfeos-test.service'
  log=$out/$name.log
  : > "$log"
  qemu-system-x86_64 -enable-kvm -cpu host -smp "$(nproc)" -m 8G -machine q35,smm=on \
    -global driver=cfi.pflash01,property=secure,value=on \
    -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.ms.fd \
    -drive if=pflash,format=raw,file="$work/vars.fd" \
    -drive if=none,id=disk,format=raw,cache=unsafe,discard=unmap,file="$work/disk.img" \
    -device virtio-blk-pci,drive=disk,bootindex=2 "${other[@]}" \
    -smbios type=11,path="$work/test.sh" \
    -smbios type=11,path="$work/systemd.extra-unit.lyfeos-test.service" \
    -smbios type=11,path="$work/systemd.unit-dropin.graphical.target~test" \
    -device virtio-vga -display none -device qemu-xhci -device usb-tablet -nic user,model=virtio-net-pci \
    -serial file:"$log" -monitor unix:"$work/monitor",server,nowait \
    -qmp unix:"$work/qmp",server,nowait "$@" &
  qemu=$!
}
credential() { echo -n "io.systemd.credential.binary:$1=$(base64 -w0)" > "$work/$1"; }
monitor() { echo "$1" | socat - "unix-connect:$work/monitor" > /dev/null; }
picture() { monitor "screendump $work/screen.ppm"; sleep 2; pnmtopng "$work/screen.ppm" > "$out/$1.png" 2> /dev/null; }
# click X Y: on the 1280x800 screen.
click() {
  {
    echo '{"execute":"qmp_capabilities"}'
    echo '{"execute":"input-send-event","arguments":{"events":[
      {"type":"abs","data":{"axis":"x","value":'$(($1 * 32767 / 1280))'}},
      {"type":"abs","data":{"axis":"y","value":'$(($2 * 32767 / 800))'}}]}}'
    sleep 0.3
    for down in true false; do
      echo '{"execute":"input-send-event","arguments":{"events":[{"type":"btn","data":{"button":"left","down":'$down'}}]}}'
      sleep 0.2
    done
  } | socat - "unix-connect:$work/qmp" > /dev/null
}
next() { click 456 754; sleep 6; }
press() { for key in "$@"; do monitor "sendkey $key"; sleep 1; done; }

# wait_for TEXT MINUTES: until the virtual PC says TEXT.
wait_for() {
  local end=$((SECONDS + $2 * 60))
  until grep -aq "$1" "$log"; do
    if ((SECONDS > end)) || ! kill -0 $qemu || grep -aq TEST-FAILED "$log"; then
      picture stopped-here || true
      tail -n 80 "$log"
      echo "No '$1' from the virtual PC"
      exit 1
    fi
    sleep 5
  done
}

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
cat "$welcome/guest.sh" "$movein/guest.sh" "$programs/guest.sh" >> "$work/check.sh"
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
press "${password[@]}" ret
wait_for TEST-DESKTOP 4
sleep 45
picture 6-desktop
. "$welcome/test.sh"
press meta_l; sleep 4; picture 6-launcher
press esc meta_l-l; sleep 6; press shift; sleep 2; picture 6-locked
press "${password[@]}" ret; sleep 6; picture 6-unlocked
grep -a "SecureBoot enabled" "$log"
. "$movein/test.sh"
. "$programs/test.sh"

if [ "$mode" = beside-windows ]; then
  echo "== Windows is in the start menu, and starts"
  monitor system_powerdown
  for _ in {1..60}; do kill -0 $qemu 2>/dev/null || break; sleep 2; done
  kill $qemu 2>/dev/null || true
  wait $qemu || true
  start windows "$work/check.sh"
  for _ in {1..60}; do grep -aq "GRUB version" "$log" && break; sleep 0.5; done
  picture 7-start-menu
  press end ret
  wait_for FAKE-WINDOWS-STARTED 3
  picture 8-windows
  kill $qemu; wait $qemu || true
  echo "== Every file of Windows is the same"
  "$(dirname "$(realpath "$0")")/test-windows-drive.sh" check "$work/disk.img"
fi
echo "== All of it worked"
