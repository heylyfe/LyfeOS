# Sourced by ../../test-iso.sh, after the Windows programs: guest.sh does the work.
echo "== An AI agent works on a screen of its own"
press shift                     # Keeps the screen from locking
wait_for TEST-AGENT-WATCHED 8
press shift; picture 9-agent
wait_for TEST-AGENT-WORKED 2
