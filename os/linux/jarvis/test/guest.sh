# Part of test-iso.sh, inside the virtual PC: what the talk key (test.sh) did.
jarvis_until() {
  for _ in {1..120}; do "$@" > /dev/null 2>&1 && return; sleep 1; done
  echo "JARVIS: no '$*'"
  ps -u test -o args | grep -i jarvis
  journalctl -b --no-pager | grep -i jarvis | tail -n 40
  echo TEST-FAILED
  exit
}
jarvis_is_off() { ! pgrep -u test -f /usr/lib/lyfeos-jarvis/; }

jarvis_until jarvis_is_off      # Nothing of it runs before someone asks.
echo TEST-JARVIS-WAITS
jarvis_until pgrep -u test -f lyfeos-jarvis/jarvis-settings-window
sleep 10
echo TEST-JARVIS-SETUP
sleep 15
# Echo reads the window in front: the way it takes to the screen works here.
echo_sees() {
  runuser -u test -- env XDG_RUNTIME_DIR=/run/user/"$(id -u test)" systemd-run --user --wait -q \
    -p "StandardOutput=file:/run/user/$(id -u test)/echo-sees" /usr/lib/lyfeos-jarvis/desktop-agent look 1
  grep "things in" /run/user/"$(id -u test)"/echo-sees
}
jarvis_until echo_sees
echo TEST-ECHO-SEES
jarvis_until curl -fs -X POST 127.0.0.1:5199/api/setup/complete
pkill -u test -f lyfeos-jarvis/jarvis-settings-window
sleep 3
echo TEST-JARVIS-READY
jarvis_until pgrep -u test -f voice/tinyasr-worker
echo TEST-JARVIS-LISTENS
sleep 10
ps -u test -o rss=,args= | grep -i jarvis
runuser -u test -- env XDG_RUNTIME_DIR=/run/user/"$(id -u test)" lyfeos-jarvis stop
jarvis_until jarvis_is_off
echo TEST-JARVIS-OFF
