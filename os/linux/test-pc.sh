# shellcheck shell=bash
# A virtual PC with Secure Boot on, and hands to use it. For test-iso.sh and
# test-updates.sh, which set $work (its drive and firmware), $out (pictures and
# logs) and $other (more drives).
qemu=
from=0      # How much of the PC's log is old news.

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
  from=0
  qemu-system-x86_64 -enable-kvm -cpu host -smp "$(nproc)" -m 8G -machine q35,smm=on \
    -global driver=cfi.pflash01,property=secure,value=on \
    -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.ms.fd \
    -drive if=pflash,format=raw,file="$work/vars.fd" \
    -drive if=none,id=disk,format=raw,cache=unsafe,discard=unmap,file="$work/disk.img" \
    -device virtio-blk-pci,drive=disk,bootindex=2 "${other[@]}" \
    -smbios type=11,path="$work/test.sh" \
    -smbios type=11,path="$work/systemd.extra-unit.lyfeos-test.service" \
    -smbios type=11,path="$work/systemd.unit-dropin.graphical.target~test" \
    -audiodev none,id=sound -device intel-hda -device hda-duplex,audiodev=sound \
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
  until tail -c "+$((from + 1))" "$log" | grep -aq "$1"; do
    if ((SECONDS > end)) || ! kill -0 $qemu || grep -aq TEST-FAILED "$log"; then
      picture stopped-here || true
      tail -n 80 "$log"
      echo "No '$1' from the virtual PC"
      exit 1
    fi
    sleep 1
  done
}
# Only what the PC says from now on counts for wait_for.
from_now() { from=$(stat -c %s "$log"); }
turn_off() {
  monitor system_powerdown
  for _ in {1..60}; do kill -0 $qemu 2>/dev/null || break; sleep 2; done
  kill $qemu 2>/dev/null || true
  wait $qemu || true
}
