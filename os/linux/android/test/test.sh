# Sourced by ../../test-iso.sh, with LyfeOS signed in: the hands for guest.sh.
echo "== Android apps: set up, use, remove"
wait_for TEST-ANDROID-ASKED 3
sleep 3; picture 9-android-question
press ret; sleep 6; picture 9-android-password
press "${password[@]}" ret
sleep 30; picture 9-android-downloading
for _ in {1..70}; do
  if grep -aqE "TEST-ANDROID-(DOWNLOADED|NOT-DOWNLOADED)" "$log"; then break; fi
  sleep 15
  press shift                   # Keeps the screen from locking
done
if grep -aq TEST-ANDROID-NOT-DOWNLOADED "$log"; then
  picture 9-android-not-downloaded
  echo "::warning::Android could not be downloaded, so it was not tested. See installed.log."
else
  sleep 40; picture 9-android-first-start
  for _ in {1..45}; do press shift; sleep 15; ! grep -aqE "TEST-(ANDROID-STORE|FAILED)" "$log" || break; done
  wait_for TEST-ANDROID-STORE 1
  picture 9-android-store
  wait_for TEST-APK-ASKED 2
  sleep 3; picture 9-android-apk-question
  press ret
  wait_for TEST-APK-OPEN 4
  picture 9-android-apk-open
  if [ "$shell" != plasmashell ]; then
    wait_for TEST-ANDROID-CLOSE 1
    press alt-f4; sleep 3; picture 9-android-closed
  fi
  wait_for TEST-ANDROID-AGAIN 5
  press shift; picture 9-android-again
  wait_for TEST-ANDROID-MENU 2
  sleep 3; picture 9-android-menu
  press end ret; sleep 3; picture 9-android-remove
  press ret; sleep 5; picture 9-android-remove-password
  press "${password[@]}" ret
  wait_for TEST-ANDROID-REMOVED 4
  picture 9-android-removed
fi
