# The part of the restore point test that runs inside the virtual PC. test.sh opens
# the window and answers it.
restore_step() {
  local end=$((SECONDS + $3))
  until pgrep -u test -f "^kdialog.*Restore points.* --$1 " > /dev/null; do
    ((SECONDS < end)) || { ps -u test -o args; journalctl -b --no-pager | tail -n 40; echo TEST-FAILED; exit; }
    sleep 1
  done
  echo "TEST-RESTORE-$2"
}
restore_step inputbox NAME 900
until pgrep -x pkexec > /dev/null; do sleep 1; done
echo TEST-RESTORE-PASSWORD
restore_step msgbox MADE 120
ls -lZ /var/lib/lyfeos/restore/*
[ "$(cat /var/lib/lyfeos/restore/*/name)" = "Before a change" ] || { echo TEST-FAILED; exit; }
restore_step menu LIST 60
restore_step warningyesnocancel ASKED 60
while pgrep -u test -f lyfeos-restore-points > /dev/null; do sleep 1; done
echo TEST-RESTORE-CLOSED
