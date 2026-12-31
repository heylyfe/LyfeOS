# Part of test-iso.sh, inside the virtual PC: an agent works in its box, on its own
# screen. The browser comes from the welcome screen's part. $shell is the desktop.
agent_files=$(findmnt -no TARGET /dev/disk/by-label/PROGRAMS)
person_env=()
while IFS= read -r -d '' part; do
  case $part in DISPLAY=* | XAUTHORITY=* | WAYLAND_DISPLAY=* | XDG_CURRENT_DESKTOP=* | XDG_DATA_DIRS=* | XDG_SESSION_TYPE=*) person_env+=(-E "$part") ;; esac
done < "/proc/$(pgrep -u test -x $shell | head -n 1)/environ"
# Through the person's own systemd, so that SELinux treats it as something they started.
as_person() { systemd-run --user -M test@ --quiet "${person_env[@]}" "$@" < /dev/null > /dev/null 2>&1; }
agent_failed() {
  echo "$1"
  cat "$tea/result"
  ausearch -m avc -ts recent | tail -n 20
  journalctl -b --no-pager | grep -iE "lyfeos-agent|pasta|bwrap" | tail -n 30
  echo TEST-FAILED
  exit
}
pkill -u test -x kdialog
tea=/var/home/test/Tea
install -d -o test -g test "$tea"
install -m 644 -o test -g test "$agent_files/page.html" "$tea/page.html"
install -m 755 -o test -g test "$agent_files/claude" /home/linuxbrew/.linuxbrew/bin/claude
runuser -u test -- touch /var/home/test/private
socat TCP-LISTEN:8123,fork,reuseaddr SYSTEM:"echo hello" &
sleep 1
timeout 3 bash -c "< /dev/tcp/127.0.0.1/8123" || agent_failed "The test's own service does not answer"
terminal=(xfce4-terminal --disable-server -x)
[ "$shell" != plasmashell ] || terminal=(konsole -e)
as_person "${terminal[@]}" lyfeos-agent run claude "$tea"
for _ in {1..180}; do grep -qx "done" "$tea/result" 2> /dev/null && break; sleep 1; done
cat "$tea/result"
for line in "no files of the person" "no way to this PC's own services" "no way to the person's screen" internet "The agent typed matcha.*"; do
  grep -qx "$line" "$tea/result" || agent_failed "MISSING: $line"
done
as_person lyfeos-agent watch claude
for _ in {1..20}; do pgrep -u test -x vncviewer > /dev/null && break; sleep 1; done
pgrep -u test -x vncviewer > /dev/null || agent_failed "The window to watch it did not open"
sleep 5
echo TEST-AGENT-WATCHED
sleep 15
as_person --wait lyfeos-agent stop claude || agent_failed "Stop did not work"
sleep 2
if pgrep -u test -f "^(Xvnc :1|pasta) "; then agent_failed "Something is left after Stop"; fi
echo TEST-AGENT-WORKED
