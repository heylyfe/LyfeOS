# The part of the Windows programs test that runs inside the virtual PC, after
# ../../test-iso.sh's own check. test.sh plugs in a stick to say it may start.
until [ -e /dev/disk/by-label/PROGRAMS ]; do sleep 1; done
sleep 15 # Until test.sh has closed what KDE opens for a new stick.
mkdir /tmp/programs
mount -o ro /dev/disk/by-label/PROGRAMS /tmp/programs
home=$(getent passwd test | cut -d: -f6)
install -D -o test -g test -t "$home/Downloads" /tmp/programs/*.exe
mapfile -t -d '' session < "/proc/$(pgrep -u test -x $shell)/environ"
# What a double-click in the file manager does.
opener=(gio open)
[ $shell != plasmashell ] || opener=(kioclient exec)
double_click() { runuser -u test -- env -i "${session[@]}" "${opener[@]}" "$home/Downloads/$1" > /tmp/opened.log 2>&1 & }
# until_ok SECONDS command...
until_ok() {
  local end=$((SECONDS + $1))
  shift
  until "$@" > /dev/null; do ((SECONDS < end)) || return; sleep 1; done
}
stop() { echo "$1"; cat /tmp/opened.log; ps -u test -o args; ausearch -m avc -ts boot | grep execmod; find "$home/.local/share/lyfeos" -maxdepth 4; echo TEST-FAILED; exit; }
window() { ps -u test -o args= | grep "^[A-Z]:.*$1"; }
entry() { compgen -G "$home/.local/share/applications/lyfeos-windows-*.desktop"; }

double_click "Teacup Setup.exe"
until_ok 30 pgrep -u test -x kdialog || stop "Nothing asked about the installer"
echo TEST-ASKED
until_ok 120 window "Teacup Setup.exe" || stop "The installer did not open"
echo TEST-SETUP-OPEN
until_ok 60 entry || stop "Teacup is not in the menu"
cat "$(entry)"
echo TEST-IN-MENU
until_ok 60 window 'Teacup\\Teacup.exe' || stop "The menu did not start Teacup"
echo TEST-FROM-MENU
sleep 20
du -sh "$home/.local/share/lyfeos/windows"/*

# Proton comes from the internet, so a failure here does not stop the test.
double_click Teacup.exe
until_ok 30 pgrep -u test -x kdialog || stop "Nothing asked about the game"
echo TEST-GAME-ASKED
game_ended() { window 'Teacup.exe' || pgrep -u test -f 'kdialog.*--error'; }
until_ok 900 game_ended
# GitHub answers each address only so often, and the test machines share theirs.
window 'Teacup.exe' && echo TEST-GAME-OPEN ||
  { cat /tmp/opened.log; ps -u test -o args; curl -s https://api.github.com/rate_limit | jq -c .rate; echo TEST-GAME-DID-NOT-OPEN; }
sleep 60 # Ending this script would close the game before its picture.
