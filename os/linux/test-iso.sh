#!/usr/bin/bash
# Installs LyfeOS from the ISO onto a virtual PC with Secure Boot on, starts it,
# and checks it. Needs root, KVM, qemu, OVMF and socat.
#   test-iso.sh LyfeOS.iso folder-for-pictures-and-logs
set -euo pipefail

iso=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
work=$(mktemp -d /var/tmp/lyfeos-test.XXXX)
qemu=
trap '[ -z "$qemu" ] || kill "$qemu" 2>/dev/null || true; rm -rf "$work"' EXIT

cp /usr/share/OVMF/OVMF_VARS_4M.ms.fd "$work/vars.fd"
truncate -s 64G "$work/disk.img"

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
    -device virtio-blk-pci,drive=disk,bootindex=2 \
    -smbios type=11,path="$work/test.sh" \
    -smbios type=11,path="$work/systemd.extra-unit.lyfeos-test.service" \
    -smbios type=11,path="$work/systemd.unit-dropin.graphical.target~test" \
    -device virtio-vga -display none -device qemu-xhci -device usb-tablet -nic user,model=virtio-net-pci \
    -serial file:"$log" -monitor unix:"$work/monitor",server,nowait "$@" &
  qemu=$!
}
credential() { echo -n "io.systemd.credential.binary:$1=$(base64 -w0)" > "$work/$1"; }
monitor() { echo "$1" | socat - "unix-connect:$work/monitor" > /dev/null; }
picture() { monitor "screendump $work/screen.ppm"; sleep 2; pnmtopng "$work/screen.ppm" > "$out/$1.png" 2> /dev/null; }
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
stick=(-drive if=none,id=stick,format=raw,readonly=on,file="$iso" -device usb-storage,drive=stick,bootindex=1)

echo "== The stick starts and opens the installer"
cat > "$work/look.sh" <<'E1'
until pgrep -f slitherer > /dev/null; do sleep 3; done
sleep 60
mokutil --sb-state
echo TEST-READY
E1
start stick "$work/look.sh" "${stick[@]}"
wait_for "SecureBoot enabled" 15
wait_for TEST-READY 1
picture 1-installer
kill $qemu; wait $qemu || true

echo "== The installer installs"
cat > "$work/install.sh" <<'E2'
rm /etc/xdg/autostart/liveinst.desktop
{
  cat /usr/share/anaconda/interactive-defaults.ks
  cat <<'KS'
lang en_US.UTF-8
keyboard us
timezone Europe/Paris
rootpw --lock
user --name=test --password=test --groups=wheel
zerombr
clearpart --all --initlabel --disklabel=gpt
autopart --type=btrfs
KS
} > /tmp/test.ks
# A person starts it from the desktop, which has a session bus.
HOME=/root dbus-run-session -- anaconda --liveinst --cmdline --noninteractive --kickstart=/tmp/test.ks < /dev/null
code=$?
if [ $code != 0 ]; then tail -n 150 /tmp/anaconda.log /tmp/program.log; echo TEST-FAILED $code; exit; fi
echo TEST-INSTALLED
sync
systemctl poweroff
E2
start install "$work/install.sh" "${stick[@]}"
wait_for TEST-INSTALLED 40
wait $qemu || true

echo "== The PC asks once to trust Bazzite's kernel, then LyfeOS starts"
cat > "$work/check.sh" <<'E3'
sleep 45
. /etc/os-release
echo "$PRETTY_NAME, $(uname -r)"
mokutil --sb-state
bootc status
findmnt -t btrfs
systemctl --failed --no-pager
free -m
bootc status --json | jq -e '.status.booted.image.image.image == "ghcr.io/heylyfe/lyfeos-linux:stable"' &&
  [ "$PRETTY_NAME" = LyfeOS ] && id test && echo TEST-STARTED || echo TEST-FAILED
E3
start installed "$work/check.sh"
sleep 25
picture 2-key-question
press ret; sleep 3
press down ret; sleep 2         # Enroll MOK
press down ret; sleep 2         # Continue
press down ret; sleep 2         # Yes
press l y f e o s ret; sleep 2
picture 3-key-accepted
press ret                       # Reboot
for second in 08 12 16 20; do sleep 2; picture "4-starting-$second"; done
wait_for TEST-STARTED 15
picture 5-sign-in
press t e s t ret
sleep 60
picture 6-desktop
grep -a "SecureBoot enabled" "$log"
echo "== All of it worked"
