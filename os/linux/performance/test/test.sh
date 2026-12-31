# Part of test-iso.sh, outside the virtual PC: someone opens Performance from the
# menu and picks Gaming. guest.sh checks that, and the rest, inside.
echo "== The performance modes"
wait_for TEST-MODES-READY 3
sleep 3
press meta_l; sleep 3; press p e r f o r m a n c e; sleep 3; picture 11-performance-menu; press ret
wait_for TEST-MODE-WINDOW 2
sleep 5; picture 11-performance-window
click 760 270        # Gaming, in KDE and in XFCE
wait_for TEST-MODE-GAMING 3
sleep 2; picture 11-performance-gaming
wait_for TEST-MODES-WORKED 6
