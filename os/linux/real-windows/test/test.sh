#!/usr/bin/bash
# Installs a real Windows with lyfeos-real-windows and uses it, on a machine with KVM.
# Not the whole LyfeOS: a virtual PC inside a virtual PC is too slow for that. So the
# questions are answered by a stand-in for kdialog, and SELinux is not in this test.
# Windows comes from Microsoft for this run and is deleted with the machine.
#   test.sh OUT
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(mkdir -p "$1" && cd "$1" && pwd)
root=$HOME/.local/share/lyfeos/real-windows
work=$(mktemp -d)
export PATH=$work/bin:$PATH DISPLAY=:7 LANG=en_US.UTF-8
failed=0

mkdir -p "$work/bin" ~/{Desktop,Documents,Downloads,Music,Pictures,Videos}
xdg-user-dirs-update --force
sudo cp -r "$here/../files/usr/share/lyfeos" /usr/share/
cp "$here/../files/usr/bin/lyfeos-real-windows" "$work/bin/"
cat > "$work/bin/kdialog" <<'S'
#!/usr/bin/bash
printf 'KDIALOG %s\n' "$*" >> ~/said
case $* in *--error*) exit 0 ;; *--progressbar*) echo no.bar /none ;; esac
S
printf '#!/usr/bin/bash\necho "TELL $*" >> ~/said\n' > "$work/bin/notify-send"
printf '#!/usr/bin/bash\ncase $* in *setLabelText*) echo "$4" > ~/progress ;; *) echo false ;; esac\n' > "$work/bin/qdbus-qt6"
# LyfeOS has Fedora's FreeRDP.
cat > "$work/bin/lyfeos-xfreerdp" <<'S'
#!/usr/bin/bash
cat <&3 > /tmp/rdp.args
sed '/^\/p:/d' /tmp/rdp.args >> ~/rdp.log
sed -i '/^\/sound$/d; /^\/microphone$/d; s/^\/log-level:.*/\/log-level:WARN/' /tmp/rdp.args
echo /log-filters:com.freerdp.client.x11:TRACE >> /tmp/rdp.args
podman run --rm --init --network host --userns keep-id -e DISPLAY -e HOME -v /tmp:/tmp -v "$HOME:$HOME" freerdp lyfeos-xfreerdp /args-from:file:/tmp/rdp.args >> ~/rdp.log 2>&1 &
trap "kill $!" TERM
wait $!; code=$?
[ $code -lt 128 ] || wait $!
echo "== $(date +%T) ended with $code" >> ~/rdp.log
exit $code
S
# The same virtual PC, with a socket to take pictures of its screen.
cat > "$work/bin/podman" <<'S'
#!/usr/bin/bash
[[ $* != *--device* ]] || set -- run -e MONITOR=/storage/monitor.sock "${@:2}"
exec /usr/bin/podman "$@"
S
chmod +x "$work/bin/"*
podman build -t freerdp -f - "$here/.." > "$out/freerdp.log" 2>&1 <<'S' &
FROM registry.fedoraproject.org/fedora:44
RUN dnf5 -y --setopt=install_weak_deps=False install freerdp
COPY freerdp.sh freerdp.patch /src/
RUN bash /src/freerdp.sh /usr/bin/lyfeos-xfreerdp
S
freerdp=$!

Xvfb $DISPLAY -screen 0 1600x1000x24 > /dev/null 2>&1 &
sleep 2
xfwm4 --compositor=on > /dev/null 2>&1 &
sleep 3
xsetroot -solid '#31456a'

picture() { import -window root "$out/$1.png"; }
machine_picture() {
    echo "screendump /storage/screen.ppm" | podman exec -i lyfeos-real-windows socat - UNIX-CONNECT:/storage/monitor.sock > /dev/null ||
        { ls -l "$root/disk"; echo "screendump /storage/screen.ppm" | socat - "UNIX-CONNECT:$root/disk/monitor.sock"; }
    sleep 2; convert "$root/disk/screen.ppm" "$out/$1.png"
}
windows() { xdotool search --onlyvisible --name "$1" 2> /dev/null; }
# until_ok SECONDS command...
until_ok() {
    local end=$((SECONDS + $1)); shift
    until "$@" > /dev/null 2>&1; do ((SECONDS < end)) || return; sleep 1; done
}
check() { # check NAME SECONDS command...
    local name=$1 from=$SECONDS; shift
    if until_ok "$@"; then echo "ok    $name ($((SECONDS - from)) s)"; else echo "WRONG $name"; failed=1; fi
}
# The X of this one is grey: it closes with its button.
close_teacup() {
    local id
    for id in $(windows "Teacup is open"); do
        # At once, as a person does: the click must not go to what was in front before.
        xdotool windowactivate --sync "$id" mousemove --window "$id" 371 267 click 1; sleep 3
    done
    check "Teacup closes with its button" 5 bash -c '! xdotool search --onlyvisible --name "Teacup is open"'
    [ -z "$(windows "Teacup is open")" ] && return
    picture stuck; cp ~/rdp.log ~/said "$out/"; exit 1
}
large() { # large NAME WIDTH HEIGHT: a window of at least that size
    local id WIDTH=0 HEIGHT=0
    for id in $(windows "$1"); do
        eval "$(xdotool getwindowgeometry --shell "$id")"
        ((WIDTH < $2 || HEIGHT < $3)) || return 0
    done
    return 1
}
# Windows overlooked a single Alt+F4 once, so this asks again, as a person would.
close_window() {
    local try id
    for try in 1 2 3; do
        for id in $(windows "$1"); do xdotool windowactivate --sync "$id"; sleep 1; xdotool key alt+F4; sleep 2; done
        [ -n "$(windows "$1")" ] || { echo "ok    $1 closes (try $try)"; return; }
    done
    echo "WRONG $1 closes"; failed=1; picture stuck; cp ~/rdp.log ~/said "$out/"; exit 1
}
entry() { grep -l "^Name=$1$" ~/.local/share/applications/lyfeos-real-*.desktop; }

echo "== Setup"
lyfeos-real-windows > "$out/setup.log" 2>&1 &
setup=$!
for i in {1..35}; do
    kill -0 $setup 2> /dev/null || break
    sleep 60
    ((i % 3)) || { machine_picture 1-setup-$i 2>&1 | tail -n 5; cat ~/progress; }
    journalctl --user -u lyfeos-real-windows --no-pager > "$out/machine.log" 2>&1
done
kill $setup 2> /dev/null && picture 1-setup-stuck
wait $freerdp || { echo "WRONG FreeRDP was not built"; tail -n 20 "$out/freerdp.log"; exit 1; }
cat ~/said
[ -e "$root/ready" ] || { echo "WRONG Windows is not ready"; tail -n 40 "$out/machine.log"; tail -n 60 ~/rdp.log; exit 1; }
echo "ok    Windows is ready after $((SECONDS / 60)) minutes"
du -sh "$root/disk"; cat "$root/shared/menu"

echo "== An installer"
makensis -V2 -NOCD "$here/../../windows-programs/test/app.nsi" > /dev/null
makensis -V2 -NOCD "$here/../../windows-programs/test/setup.nsi" > /dev/null
mv "Teacup Setup.exe" ~/Downloads/
lyfeos-real-windows open "$HOME/Downloads/Teacup Setup.exe" &
check "the installer opens" 240 windows "Teacup Setup"
sleep 3; picture 2-installer
free -m
xdotool search --onlyvisible --name "Teacup Setup" windowactivate key Return; sleep 6; picture 2-installed
xdotool search --onlyvisible --name "Teacup Setup" windowactivate key Return
check "it is in the menu" 60 entry Teacup
cp ~/rdp.log ~/said "$out/"
cat "$root/shared/menu" "$root/shared/log"
entry Teacup > /dev/null || exit 1
cat "$(entry Teacup)"; ls -l "$root/shared/icons"; cp "$root"/shared/icons/*.png "$out/" 2> /dev/null

echo "== From the menu, and two at once"
eval "$(sed -n 's/^Exec=//p' "$(entry Teacup)") &"
check "the program opens" 90 windows "Teacup is open"
cat > ~/Downloads/check.cmd <<'S'
@echo off
start notepad
powershell -NoProfile -Command "& { (Get-MpComputerStatus | Select AMServiceEnabled,RealTimeProtectionEnabled | Out-String); Confirm-SecureBootUEFI; (Get-Tpm).TpmReady; (Get-CimInstance Win32_OperatingSystem).Caption; (Get-ItemProperty HKLM:\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings | Out-String); (Get-Service wuauserv,TermService | Out-String); (Get-Culture).Name }" > \\tsclient\Documents\check.txt 2>&1
S
lyfeos-real-windows open ~/Downloads/check.cmd &
check "a second one opens beside it" 90 windows "Notepad"
check "it can write in Documents" 60 test -s ~/Documents/check.txt
sleep 10; picture 3-two-programs; cat ~/Documents/check.txt
xdotool search --onlyvisible --name "." getwindowname %@ 2> /dev/null; xprop -root _NET_CLIENT_LIST

echo "== Switching between them"
teacup=$(windows "Teacup is open" | head -n 1) notepad=$(windows "Notepad" | head -n 1)
xdotool windowactivate --sync "$teacup"; sleep 1
xdotool windowactivate --sync "$notepad" key h i; sleep 2; picture 3-typed
check "typing goes to the window in front" 5 windows "hi - Notepad"
xdotool mousemove --window "$notepad" 24 58 click 1; sleep 3; picture 3-menu
check "its menu opens" 1 large PopupHost 200 300
xdotool key Escape; sleep 1
cat > ~/Downloads/grow.cmd <<'S'
@powershell -NoProfile -Command "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = 'Growing'; $f.BackColor = 'Red'; $f.Width = 300; $f.Height = 200; $t = New-Object Windows.Forms.Timer; $t.Interval = 300; $t.add_Tick({ $f.Width = 700; $f.Height = 500; $t.Stop() }); $f.add_Shown({ $t.Start() }); $f.ShowDialog()"
S
lyfeos-real-windows open ~/Downloads/grow.cmd &
check "a window opens that grows at once" 60 windows "Growing"
check "all of it is there" 4 large Growing 650 450
picture 3-growing; close_window Growing

echo "== Closing them ends the connection, and later that PC"
close_teacup; sleep 2
close_window Notepad
sleep 5; cat "$root/shared/shown"; picture 3-all-closed; xdotool search --onlyvisible --name "." getwindowname %@ 2> /dev/null
check "FreeRDP ends" 240 bash -c '! pgrep -x lyfeos-xfreerdp'
sleep 5
eval "$(sed -n 's/^Exec=//p' "$(entry Teacup)") &"
check "a program opens again while Windows still runs" 60 windows "Teacup is open"
picture 4-again
close_teacup
check "FreeRDP ends again" 240 bash -c '! pgrep -x lyfeos-xfreerdp'

echo "== The whole desktop"
lyfeos-real-windows desktop &
check "the desktop opens" 200 windows "Real Windows"
sleep 40; picture 5-desktop
pkill -x lyfeos-xfreerdp
check "that PC is off after it" 130 bash -c '[ "$(systemctl --user is-active lyfeos-real-windows)" = inactive ]'
tail -n 5 ~/said

echo "== A program after the desktop, from a PC that is off"
eval "$(sed -n 's/^Exec=//p' "$(entry Teacup)") &"
check "the program opens" 300 windows "Teacup is open"
picture 6-after-desktop; sleep 3; cat "$root/shared/log"; grep "ended with" ~/rdp.log | tail -n 4
if [ $failed = 1 ]; then # What does that Windows show?
    pkill -x lyfeos-xfreerdp; pkill -f "lyfeos-real-windows start"; sleep 3
    lyfeos-real-windows desktop & sleep 40; picture 7-why; cp ~/rdp.log ~/said "$out/"; exit 1
fi
# What did that Windows do before it answered? It is slow the first time after a start.
cat > "$work/why.cmd" <<'S'
@powershell -NoProfile -Command "$from = (Get-Date).AddMinutes(-8); Get-CimInstance Win32_Process | Sort-Object CreationDate | ForEach-Object { '{0:HH:mm:ss.f} process {1} {2} {3} {4}' -f $_.CreationDate, $_.ProcessId, $_.ParentProcessId, $_.SessionId, $_.Name } | Out-File -Encoding ascii '\\tsclient\LyfeOS\why'; foreach ($name in 'Windows PowerShell', 'Microsoft-Windows-PowerShell/Operational', 'Microsoft-Windows-TerminalServices-LocalSessionManager/Operational', 'Microsoft-Windows-TerminalServices-RemoteConnectionManager/Operational', 'Microsoft-Windows-RemoteDesktopServices-RdpCoreTS/Operational', 'Application', 'System') { Get-WinEvent -FilterHashtable @{ LogName = $name; StartTime = $from } -ErrorAction SilentlyContinue | Sort-Object TimeCreated | ForEach-Object { '{0:HH:mm:ss.f} {1} {2} {3}' -f $_.TimeCreated, $name, $_.Id, ((-split $_.Message) -join ' ') } | Out-File -Append -Encoding ascii '\\tsclient\LyfeOS\why' }; 'end' | Out-File -Append -Encoding ascii '\\tsclient\LyfeOS\why'"
S
lyfeos-real-windows open "$work/why.cmd" &
until_ok 90 grep -q "^end" "$root/shared/why"; sort "$root/shared/why" > "$out/why.txt"; wc -l "$out/why.txt"
close_teacup
check "that PC turns off by itself" 700 bash -c '! systemctl --user -q is-active lyfeos-real-windows'
journalctl --user -u lyfeos-real-windows --no-pager > "$out/machine.log"
tail -n 5 "$out/machine.log"
du -sh "$root/disk"

echo "== Removing it"
lyfeos-real-windows remove
[ ! -e "$root" ] && ! entry Teacup && ! podman images | grep dockur && echo "ok    nothing is left" || { echo "WRONG something is left"; failed=1; }
cp ~/rdp.log ~/said "$out/"
exit $failed
