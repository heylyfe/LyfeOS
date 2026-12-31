# Sourced by ../../test-iso.sh, with LyfeOS signed in: opens a Windows installer
# with a double-click and starts its program from the menu. guest.sh is the other half.
echo "== A Windows installer opens, and its program is in the menu"
cp "$programs"/*.nsi "$work"
makensis -V2 "$work/app.nsi"
makensis -V2 "$work/setup.nsi"
truncate -s 8M "$work/programs.img"
mkfs.vfat -n PROGRAMS "$work/programs.img" > /dev/null
mcopy -i "$work/programs.img" "$work"/*.exe "$agents"/{claude,page.html} ::
monitor "drive_add 0 if=none,id=programs,format=raw,readonly=on,file=$work/programs.img"
monitor "device_add usb-storage,drive=programs"
# KDE opens "Disks & Devices" for the stick, which took the Enter meant for the question.
sleep 9; click 640 150
wait_for TEST-ASKED 2
sleep 3; picture 9-question
press ret
wait_for TEST-SETUP-OPEN 3
sleep 4; picture 9-installer
press ret; sleep 4; picture 9-installed
press ret
wait_for TEST-IN-MENU 2
sleep 8
press meta_l; sleep 4
press t e a c u p; sleep 4; picture 9-menu
press ret
wait_for TEST-FROM-MENU 2
sleep 4; picture 9-program
press ret

echo "== The same as a game, with Proton from the internet"
wait_for TEST-GAME-ASKED 2
sleep 3
press tab ret
for _ in {1..60}; do
  if grep -aq "TEST-GAME-.*OPEN" "$log"; then break; fi
  sleep 15
  press shift                   # Keeps the screen from locking
done
sleep 5; picture 9-game
grep -aq TEST-GAME-OPEN "$log" || echo "::warning::Proton did not open the program. See 9-game.png and installed.log."
press ret
