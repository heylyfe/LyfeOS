# Part of test-iso.sh, outside the virtual PC: the welcome screen is open after
# the first sign-in, and someone picks the light look, Brave, Heroic and the
# GitHub CLI. guest.sh checks that they arrive.
echo "== The welcome screen sets up what was picked"
click 924 320; sleep 12; picture 6-welcome-light
press ret; sleep 2; picture 6-welcome-browser
press ret; sleep 2; click 900 415; sleep 2; picture 6-welcome-games
click 572 654; sleep 2; click 900 440; sleep 2; picture 6-welcome-coding
click 572 654; sleep 2; picture 6-welcome-ready
press ret; sleep 10; picture 6-welcome-busy
wait_for TEST-WELCOME-WORKED 16
sleep 3; picture 6-welcome-done
press ret
wait_for TEST-WELCOME-CLOSED 2
sleep 2; picture 6-desktop-set-up
