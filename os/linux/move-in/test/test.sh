# The move-in test, read by ../../test-iso.sh after someone signed in. guest.sh
# runs inside the virtual PC meanwhile.
echo "== Someone brings their things over from Windows"
press meta_l; sleep 3; press m o v e spc i n; sleep 3; picture 9-move-in-menu; press ret
wait_for TEST-MOVE-ASKED 1
sleep 3; picture 9-move-in-1-ask; press ret
wait_for TEST-MOVE-PASSWORD 1
sleep 5; picture 9-move-in-2-password; press "${password[@]}" ret
if [ "$mode" != beside-windows ]; then
  wait_for TEST-MOVE-KEY 1
  # The recovery key of the test drive, typed without dashes.
  sleep 3; for digit in $(fold -w1 <<< "$bitlocker_key"); do monitor "sendkey $digit"; sleep 0.3; done
  picture 9-move-in-3-key; press ret
fi
wait_for TEST-MOVE-PICK 2
sleep 3; picture 9-move-in-4-pick; press ret
wait_for TEST-MOVE-DONE 2
sleep 3; picture 9-move-in-5-done; press ret
wait_for TEST-MOVED 2
sleep 2; picture 9-move-in-6-desktop
