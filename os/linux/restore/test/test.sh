# Sourced by ../../test-iso.sh, with LyfeOS signed in: someone makes a restore
# point in the window. guest.sh is the other half. Going back to one, and to an
# older version, is in ../../test-updates.sh.
echo "== Someone makes a restore point"
press meta_l; sleep 3; press r e s t o r e spc p; sleep 3; picture 9-restore-menu; press ret
wait_for TEST-RESTORE-NAME 1
sleep 3; picture 9-restore-1-name; press ret
wait_for TEST-RESTORE-PASSWORD 1
sleep 5; picture 9-restore-2-password; press "${password[@]}" ret
wait_for TEST-RESTORE-MADE 2
sleep 3; picture 9-restore-3-made; press ret
wait_for TEST-RESTORE-LIST 1
sleep 3; picture 9-restore-4-list; press down ret
wait_for TEST-RESTORE-ASKED 1
sleep 3; picture 9-restore-5-go-back; press esc
sleep 3; press esc
wait_for TEST-RESTORE-CLOSED 1
