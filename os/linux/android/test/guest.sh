# Part of test-iso.sh, inside the virtual PC: sets up Android, installs an app from
# an .apk, uses both, and takes it all off again. test.sh does the clicks and types
# the password. $shell is the desktop.
person=/var/home/test
person_env=()
while IFS= read -r -d '' part; do
  case $part in DISPLAY=* | XAUTHORITY=* | WAYLAND_DISPLAY=* | XDG_CURRENT_DESKTOP=* | XDG_DATA_DIRS=* | XDG_SESSION_TYPE=*) person_env+=(-E "$part") ;; esac
done < "/proc/$(pgrep -u test -x $shell | head -n 1)/environ"
# Through the person's own systemd, so that the PC knows who is sitting at it.
# It counts as running until all it started has ended.
as_person() { systemd-run --user -M test@ --quiet -p ExitType=cgroup "${person_env[@]}" "$@" < /dev/null > /dev/null 2>&1; }
android_failed() {
  echo "$1"
  ps -u test -o args | grep -E "kdialog|lyfeos|waydroid|cage"
  timeout 20 waydroid status; tail -n 40 /var/lib/waydroid/waydroid.log
  timeout 20 waydroid logcat -d 2> /dev/null > /tmp/logcat
  grep -E " [EF] " /tmp/logcat | tail -n 40; grep -E "ActivityTaskManager: (START|Displayed)|boot_completed" /tmp/logcat | tail -n 20
  timeout 20 waydroid shell -- dumpsys activity activities | grep -E "ResumedActivity"
  journalctl -b --no-pager | grep -iE "lyfeos-android|waydroid" | tail -n 40
  ausearch -m avc -ts recent | grep -iE "waydroid|lxc|binder|dnsmasq" | tail -n 20
  findmnt | grep waydroid
  echo TEST-FAILED
  exit
}
# android_until SECONDS WHAT-IS-WRONG command...
android_until() {
  local end=$((SECONDS + $1)) wrong=$2
  shift 2
  until "$@" > /dev/null 2>&1; do ((SECONDS < end)) || android_failed "$wrong"; sleep 1; done
}
entry_of() { [ -e "$person/.local/share/applications/waydroid.$1.desktop" ]; }
asked() { pgrep -u test -x kdialog; }
gone() { ! "$@"; }
# Android's programs are in this PC's own list too.
android_app() { pgrep -f "^$1"; }
# android_front NAME: it is the one in front, or its question is.
android_front() { timeout 20 waydroid shell -- dumpsys activity activities | grep -E "topResumedActivity=.*($1|permissioncontroller)/"; }
android_up() { systemctl --user -M test@ is-active lyfeos-android 2> /dev/null; }
set_up() { [ -d /var/lib/waydroid/rootfs ]; }

android_test() {
  pkill -u test -x kdialog; sleep 1
  as_person lyfeos-android
  android_until 30 "Nothing asked before setting up Android" asked
  echo TEST-ANDROID-ASKED
  # Android comes from the internet, so a failure of that does not stop the test.
  for _ in {1..900}; do
    { set_up && [ -s /var/lib/waydroid/lxc/waydroid/config ]; } || pgrep -u test -f "kdialog.*--error" > /dev/null && break
    sleep 1
  done
  if ! set_up; then
    journalctl -b --no-pager | grep -iE "pkexec|polkit" | tail -n 10
    echo TEST-ANDROID-NOT-DOWNLOADED
    return
  fi
  echo TEST-ANDROID-DOWNLOADED
  android_until 480 "F-Droid is not in the menu" entry_of org.fdroid.fdroid
  android_until 120 "F-Droid did not open" android_app org.fdroid.fdroid
  sleep 40
  free -m; du -sh /var/lib/waydroid $person/.local/share/waydroid
  cat /var/lib/waydroid/waydroid.cfg /var/lib/waydroid/waydroid_base.prop
  # Hangs while Android sleeps.
  timeout 30 waydroid shell -- sh -c 'getprop persist.waydroid.multi_windows; getprop waydroid.keyboard_layout; curl -sI https://f-droid.org | head -n 1'
  echo TEST-ANDROID-STORE

  # A small app from its .apk, with a double-click.
  app=org.billthefarmer.notes
  version=$(curl -s https://f-droid.org/api/v1/packages/$app | jq .suggestedVersionCode)
  curl -fsSo $person/Notes.apk "https://f-droid.org/repo/${app}_$version.apk"
  if [ -s $person/Notes.apk ]; then
    chown test:test $person/Notes.apk
    opener=(gio open); [ $shell != plasmashell ] || opener=(kioclient exec)
    as_person "${opener[@]}" $person/Notes.apk
    android_until 30 "Nothing asked about the .apk" asked
    echo TEST-APK-ASKED
    android_until 120 "The app of the .apk is not in the menu" entry_of $app
    android_until 60 "The app of the .apk did not open" android_app $app
    android_until 60 "The app of the .apk is not in front" android_front $app
    sleep 15
    echo TEST-APK-OPEN
    sleep 10
  else
    echo TEST-APK-ASKED TEST-APK-OPEN; sleep 30
  fi

  if [ $shell != plasmashell ]; then
    echo TEST-ANDROID-CLOSE
    android_until 60 "Closing the window does not stop Android" gone android_up
    # Starts again from a menu entry, like any app.
    as_person gio launch $person/.local/share/applications/waydroid.org.fdroid.fdroid.desktop
    android_until 180 "F-Droid did not start from the menu" android_app org.fdroid.fdroid
    sleep 20
    android_until 10 "F-Droid is not in front" android_front org.fdroid.fdroid
  fi
  echo TEST-ANDROID-AGAIN
  sleep 10
  as_person lyfeos-android
  android_until 30 "The window of Android apps did not open" asked
  echo TEST-ANDROID-MENU
  android_until 120 "Android is still there after removing it" gone set_up
  sleep 5
  if android_up || [ -e /var/lib/waydroid ] || [ -e $person/.local/share/waydroid ] || ls $person/.local/share/applications/waydroid.*; then
    android_failed "Something of Android is left"
  fi
  echo TEST-ANDROID-REMOVED
}
android_test
