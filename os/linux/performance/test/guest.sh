# Part of test-iso.sh, inside the virtual PC: test.sh opens Performance and picks
# Gaming, then this goes through the other modes. $shell is the desktop.
# SELinux does not let the person's side have this script's output, not even for its
# errors, so the answers come through files.
person() {
  local code=0
  rm -f /var/home/test/.cache/said{,-wrong}
  systemd-run --user -M test@ --quiet --wait --expand-environment=no \
    bash -c '"$@" > ~/.cache/said 2> ~/.cache/said-wrong' - "$@" < /dev/null 2> /dev/null || code=$?
  cat /var/home/test/.cache/said
  cat /var/home/test/.cache/said-wrong >&2
  return $code
}
profile() { busctl get-property org.freedesktop.UPower.PowerProfiles /org/freedesktop/UPower/PowerProfiles org.freedesktop.UPower.PowerProfiles ActiveProfile | tr -d '"' | cut -d' ' -f2; }
# Goes on after a failure, because one run takes an hour. The end says if all worked.
failed=
modes_failed() { failed=1; echo "FAILED: $1"; }
modes_end() {
  [ "$failed" ] || { echo TEST-MODES-WORKED; return; }
  person lyfeos-mode status
  ausearch -m avc -ts recent | tail -n 20
  journalctl -b --no-pager | grep -vE "audit\[|lyfeos-(windows|welcome)" | grep -iE "lyfeos-|scx|polkit|tuned" | tail -n 60
  echo TEST-FAILED
  exit
}
# must WHAT command...: within ten seconds.
must() {
  local what=$1
  shift
  for _ in {1..20}; do "$@" > /dev/null 2>&1 && return; sleep 0.5; done
  modes_failed "$what"
}
is() { [ "$("${@:2}")" = "$1" ]; }
mode() { person lyfeos-mode "$@" || modes_failed "lyfeos-mode $*"; }
quiet() {
  if [ "$shell" = plasmashell ]; then
    person busctl --user get-property org.freedesktop.Notifications /org/freedesktop/Notifications org.freedesktop.Notifications Inhibited | grep true
  else person xfconf-query -c xfce4-notifyd -p /do-not-disturb | grep true; fi
}
moves() { person gsettings get org.gnome.desktop.interface enable-animations; }
awake() { person busctl --user call org.freedesktop.PowerManagement /org/freedesktop/PowerManagement/Inhibit org.freedesktop.PowerManagement.Inhibit HasInhibit | grep true; }
not() { ! "$@"; }

# The Windows game of the part before asks "Keep Teacup?" a few seconds after it
# closes, and that window would take the keys meant for the menu.
pkill -u test -x kdialog
echo TEST-MODES-READY
for _ in {1..60}; do pgrep -u test -f "lyfeos-welcome --performance" > /dev/null && break; sleep 1; done
pgrep -u test -f "lyfeos-welcome --performance" > /dev/null || { modes_failed "The window did not open"; modes_end; }
usual=$(profile)
echo TEST-MODE-WINDOW
for _ in {1..60}; do is gaming person lyfeos-mode && break; sleep 1; done
must "A click on Gaming did nothing" is gaming person lyfeos-mode
must "Messages are not quiet" quiet
must "Gaming should not touch the scheduler by itself" is disabled cat /sys/kernel/sched_ext/state
echo TEST-MODE-GAMING
sleep 8

mode scheduler on
must "The gaming scheduler does not run" is enabled cat /sys/kernel/sched_ext/state
cat /sys/kernel/sched_ext/root/ops
mode full-power on
must "The processor is not at full power" is performance profile
mode saver
must "The gaming scheduler still runs" is disabled cat /sys/kernel/sched_ext/state
must "Messages are still quiet" not quiet
must "Not saving power" is power-saver profile
must "Things still move" is false moves
mode normal
must "The power is not as it was" is "$usual" profile
must "Things do not move again" is true moves
echo "Memory before Minimal:"; free -m
mode minimal
must "Things still move in Minimal" is false moves
must "The on-screen keyboard still runs" not pgrep -u test -x plasma-keyboard
sleep 5; echo "Memory in Minimal:"; free -m
mode ai
[ "$shell" != plasmashell ] || must "The on-screen keyboard is not back" pgrep -u test -x plasma-keyboard
must "The PC may still go to sleep" awake
# Whatever ends it, all goes back.
mode gaming
pkill -9 -u test -x lyfeos-hold
must "Still in Gaming" is normal person lyfeos-mode
must "Messages stay quiet" not quiet
must "The gaming scheduler stays" is disabled cat /sys/kernel/sched_ext/state
must "The PC may never sleep again" not awake
person systemctl --no-ask-password start sshd && modes_failed "Anyone may start any service"
[ ! -e /var/home/test/.local/state/lyfeos/mode-undo ] || modes_failed "Something is left to undo"
mode scheduler off; mode full-power off; mode normal
pkill -u test -f "lyfeos-welcome --performance"
modes_end
