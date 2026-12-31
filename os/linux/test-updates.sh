#!/usr/bin/bash
# Updates an installed LyfeOS on a virtual PC with good and broken versions, the
# way a real PC gets them, and checks that it ends up on a version that works, with
# the same files. test-iso.sh runs this on the drives it installed. Also needs
# podman, and the image that make-iso.sh built.
#   test-updates.sh folder-with-the-drive folder-for-pictures-and-logs [beside-windows]
set -euo pipefail

work=$1
out=$2
mode=${3:-empty-drive}
here=$(dirname "$(realpath "$0")")
image=ghcr.io/heylyfe/lyfeos-linux:stable
podman="podman --root ${LYFEOS_WORK:-/var/tmp/lyfeos-iso}/store"
password=(l y f e o s 1 2 3)
other=()
. "$here/test-pc.sh"
trap '[ -z "$qemu" ] || kill "$qemu" 2>/dev/null || true; $podman rm -f -v lyfeos-registry > /dev/null; [ -z "${web:-}" ] || kill "$web"' EXIT

# The PC asks here for something to do. 10.0.2.2 is this machine, seen from there.
mkdir -p "$work/web"
python3 -m http.server --bind 127.0.0.1 --directory "$work/web" 8000 2> /dev/null &
web=$!
$podman run -d --name lyfeos-registry --network host quay.io/libpod/registry:2.8.2 > /dev/null

# publish NAME: makes a version of LyfeOS and puts it where the PC looks for updates.
publish() {
  local change
  case $1 in
    good) change=true ;;
    # A window manager that starts and never draws anything: a black screen.
    no-screen) change='printf "#!/bin/sh\nexec sleep infinity\n" > /usr/bin/kwin_wayland' ;;
    # Stops long before the sign-in screen, and before the guard itself.
    hang) change='printf "[Unit]\nDefaultDependencies=no\nBefore=sysinit.target\n[Service]\nType=oneshot\nExecStart=/usr/bin/echo TEST-HANGS\nExecStart=/usr/bin/sleep infinity\nStandardOutput=file:/dev/ttyS0\n" > /usr/lib/systemd/system/hang.service &&
      ln -s ../hang.service /usr/lib/systemd/system/sysinit.target.wants/' ;;
    # The sign-in works, and then nothing comes.
    no-desktop) change='for i in plasmashell xfce4-panel; do [ ! -e /usr/bin/$i ] || ln -sf false /usr/bin/$i; done' ;;
  esac
  printf 'FROM %s\nRUN echo %s > /usr/share/lyfeos-test && { %s; }\n' $image "$1" "${change//$'\n'/ }" |
    $podman build --pull=never --label "org.opencontainers.image.created=$(date -u +%FT%TZ)" -t "localhost/lyfeos-test:$1" - > /dev/null
  $podman push --quiet --tls-verify=false "localhost/lyfeos-test:$1" docker://localhost:5000/lyfeos-linux:stable
}

# tell SCRIPT: runs it on the PC, as root, and waits until it is done.
job=0
tell() {
  job=$((job + 1))
  from_now
  printf 'id=%s\n%s\n' $job "$1" > "$work/web/new"
  mv "$work/web/new" "$work/web/job"
  wait_for "TEST-DID-$job\\." 25
}

cat > "$work/agent.sh" <<'E1'
echo "TEST-UP $(cat /usr/share/lyfeos-test 2>/dev/null || echo installed)."
until systemctl is-active --quiet greenboot-healthcheck; do sleep 1; done
grub2-editenv /boot/grub2/grubenv list
echo "TEST-HEALTHY"
last=/var/lib/lyfeos-test-last
while sleep 1; do
  curl -sf http://10.0.2.2:8000/job > /run/job || continue
  id=$(sed -n '1s/id=//p' /run/job)
  [ "$id" != "$(cat $last 2>/dev/null)" ] || continue
  echo "$id" > $last
  if bash -ex /run/job; then echo "TEST-DID-$id."; else
    journalctl -b --no-pager -u 'greenboot*' -u 'lyfeos*' -u 'uupd*' | tail -n 60
    echo TEST-FAILED
  fi
done
E1

# Takes the update that is published now, with the button's own program.
take='/usr/libexec/uupd-update | tail -n 25
bootc status --json | jq -e "[.status.staged, .status.booted, .status.rollback] | map(.image | [.version, .timestamp, .imageDigest])"
bootc status --json | jq -e "$staged"'
restart='systemd-run --on-active=2 systemctl reboot'
get() { tell "staged='.status.staged != null'; $take; $restart"; }
skip() { tell "staged='.status.staged == null'; $take"; }
came_up() { wait_for "TEST-UP $1\\." "$2"; wait_for TEST-HEALTHY 8; }
sign_in() { sleep 15; press shift; sleep 2; press "${password[@]}" ret; }
same_files='cd /home/test && sha256sum --quiet -c /var/lib/lyfeos-test-sums && wc -l < /var/lib/lyfeos-test-sums'
guard_done='if grub2-editenv /boot/grub2/grubenv list | grep -E "boot_counter|greenboot_next"; then exit 1; fi'
went_back="grep 'FALLBACK BOOT' /etc/motd.d/boot-status; $guard_done"

before=installed      # The version that has to be back after a bad update.

echo "== LyfeOS looks for updates on this machine"
start updates "$work/agent.sh"
came_up installed 15
tell 'cat > /etc/containers/registries.conf.d/lyfeos-test.conf <<E2
[[registry]]
prefix = "ghcr.io/heylyfe/lyfeos-linux"
location = "10.0.2.2:5000/lyfeos-linux"
insecure = true
E2
mkdir -p /home/test/Documents
set +x
for i in {1..200}; do head -c $((RANDOM * 30)) /dev/urandom > "/home/test/Documents/file $i"; done
chown -R test:test /home/test/Documents
cd /home/test && find Documents -type f -print0 | xargs -0 sha256sum > /var/lib/lyfeos-test-sums'
publish good

if [ "$mode" = beside-windows ]; then
  echo "== Starting Windows does not count as a failed start of the update"
  get
  for i in 1 2 3 4; do
    wait_for "GRUB version" 5
    sleep 1; press end ret
    wait_for FAKE-WINDOWS-STARTED 3
    from_now
    monitor system_reset
  done
  came_up good 15
  before=good
else
  echo "== A good update, after making a restore point"
  tell 'echo before > /etc/lyfeos-test; /usr/libexec/lyfeos-restore save "Before the update"'
  get
  came_up good 15
  picture 1-good
  tell "$same_files"
  echo "== Going back to the restore point, with today's accounts"
  tell 'echo after > /etc/lyfeos-test; touch /etc/lyfeos-test-new; useradd -r newcomer
systemd-run --on-active=2 /usr/libexec/lyfeos-restore go "$(ls /var/lib/lyfeos/restore | tail -n 1)"'
  came_up installed 15
  tell "$guard_done"'; [ "$(cat /etc/lyfeos-test)" = before ]; [ ! -e /etc/lyfeos-test-new ]; id newcomer
[ "$(matchpathcon -n /etc/shadow)" = "$(stat -c %C /etc/shadow)" ]; '"$same_files"
  sign_in; sleep 70; picture 1-restored
  echo "== Undoing that, and deleting the restore point"
  tell "bazzite-rollback-helper rollback -y; $restart"
  came_up good 15
  tell '[ "$(cat /etc/lyfeos-test)" = after ]
/usr/libexec/lyfeos-restore delete "$(ls /var/lib/lyfeos/restore | tail -n 1)"
[ "$(ostree refs --list lyfeos/restore | wc -l)" = "$(ls /var/lib/lyfeos/restore | wc -l)" ]'
  echo "== Going back by hand, and staying there"
  tell "bazzite-rollback-helper rollback -y; $restart"
  came_up installed 15
  skip

  echo "== An update with a black screen"
  publish no-screen
  get
  for i in 1 2 3; do
    wait_for "TEST-UP no-screen" 15
    sleep 60; picture "2-black-screen-$i"
    from_now
  done
  came_up installed 15
  tell "$went_back; $same_files"
  sign_in; sleep 70; picture 3-went-back
  skip

  echo "== An update that hangs"
  publish hang
  get
  for i in 1 2 3; do
    wait_for TEST-HANGS 10
    sleep 5; from_now
    monitor system_reset
  done
  came_up installed 15
  tell "$went_back; $same_files"
  skip
fi

echo "== An update without a desktop"
publish no-desktop
get
came_up no-desktop 15
sign_in; sleep 30; picture 4-no-desktop
came_up $before 15
tell "$went_back; $same_files"
sign_in; sleep 70; picture 5-went-back
skip
turn_off
