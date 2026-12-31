# Part of test-iso.sh, outside the virtual PC: the talk key opens setup the first
# time, and the microphone after it. No model is downloaded, and nobody speaks.
echo "== The talk key starts JARVIS"
wait_for TEST-JARVIS-WAITS 3
press ctrl-alt-j
wait_for TEST-JARVIS-SETUP 3
picture 9-jarvis-1-setup
wait_for TEST-ECHO-SEES 3
wait_for TEST-JARVIS-READY 3
press ctrl-alt-j
wait_for TEST-JARVIS-LISTENS 3
picture 9-jarvis-2-listening
wait_for TEST-JARVIS-OFF 3
