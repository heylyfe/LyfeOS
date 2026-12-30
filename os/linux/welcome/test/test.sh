# Part of test-iso.sh, outside the virtual PC: the welcome screen is open after
# the first sign-in, and someone picks the light look, Brave, Heroic, uv and T3
# Code. guest.sh checks that they arrive. KDE and XFCE put the window at other
# heights, so a click aims at the middle of a card and Enter goes on.
echo "== The welcome screen sets up what was picked"
click 924 320; sleep 12; picture 6-welcome-light
press ret; sleep 2; picture 6-welcome-browser
press ret; sleep 2; click 597 362; sleep 2; picture 6-welcome-games
press ret; sleep 2; picture 6-welcome-apps
press ret; sleep 2; click 917 579; sleep 2; picture 6-welcome-coding
press ret; sleep 2; click 597 303; sleep 2; picture 6-welcome-ai
press ret; sleep 2; picture 6-welcome-windows
press ret; sleep 2; picture 6-welcome-ready
press ret; sleep 10; picture 6-welcome-busy
wait_for TEST-WELCOME-WORKED 16
sleep 3; picture 6-welcome-done
press ret
wait_for TEST-WELCOME-CLOSED 2
sleep 2; picture 6-desktop-set-up
