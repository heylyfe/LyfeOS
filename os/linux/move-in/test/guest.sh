# The part of the move-in test that runs inside the virtual PC, after
# ../../test-iso.sh's own check. test.sh opens the program and answers it.
home=$(getent passwd test | cut -d: -f6)
stop() {
  echo "$1"
  ps -u test -o args | grep -i "kdialog\|move-in\|polkit"
  lsblk -o NAME,FSTYPE,RO,MOUNTPOINTS
  journalctl -b --no-pager | tail -n 40
  find "$home" -newer /tmp/before -type f -not -path '*/.*'
  cat "$home"/Not*
  echo TEST-FAILED
  exit
}
# dialog KIND NAME SECONDS: waits for a question and says so.
dialog() {
  local end=$((SECONDS + $3))
  until pgrep -u test -f "^kdialog.* --$1 " > /dev/null; do ((SECONDS < end)) || stop "No $2"; sleep 1; done
  echo "TEST-MOVE-$2"
}
windows=($(blkid -t TYPE=ntfs -o device; blkid -t TYPE=BitLocker -o device))
# How much was ever written to each of them.
written() { for drive in "${windows[@]}"; do awk '{ print $7 }' "/sys/class/block/${drive##*/}/stat"; done; }
touch /tmp/before

dialog yesno ASKED 900
before=$(written)
until pgrep -x pkexec > /dev/null; do sleep 1; done
echo TEST-MOVE-PASSWORD
if blkid -t TYPE=BitLocker; then dialog inputbox KEY 60; fi
dialog checklist PICK 120
findmnt -o TARGET,SOURCE,FSTYPE,OPTIONS | grep /run/lyfeos-move-in
[ "$(findmnt -rno TARGET | grep -c /run/lyfeos-move-in/)" = ${#windows[@]} ] || echo "Not every Windows drive opened: ${windows[*]}"
dialog msgbox DONE 120
until ! pgrep -f lyfeos-windows-drives > /dev/null; do sleep 1; done

[ "$(cat "$home/Documents/été/lettre & [1]*.txt")" = "the letter" ] || stop "The letter is not there"
[ "$(cat "$home/Desktop/ todo #1.txt")" = todo ] || stop "The desktop's note is not there"
[ "$(stat -c '%s %U' "$home/Downloads/setup.exe")" = "3145728 test" ] || stop "The download is not there"
[ -d "$home/Downloads/empty" ] || stop "The empty folder is not there"
[ -z "$(find "$home" -path "$home/.*" -prune -o \( -name 'online.*' -o -name 'Game.lnk' -o -name secret.txt \) -print)" ] || stop "Something came along that should not"
grep -x Dokumente/online.pdf "$home/Not copied from Windows.txt" || stop "The files in OneDrive are not in the list"
[ "$(nmcli -e no -s -g 802-11-wireless-security.psk connection show 'Café home')" = ' two  spaces \ & more' ] || stop "The Wi-Fi password is not there"
nmcli connection show Station > /dev/null || stop "The open Wi-Fi is not there"
for _ in {1..20}; do grep -rl "Windows wallpaper.png" "$home/.config" && break; sleep 1; done
grep -rq "Windows wallpaper.png" "$home/.config" || stop "The wallpaper is not set"
[ "$(written)" = "$before" ] || stop "Something was written to Windows"
[ "$(findmnt -rno TARGET | grep -c /run/lyfeos-move-in)" = 0 ] || stop "A Windows drive is still open"
losetup | grep -E "$(IFS='|'; echo "${windows[*]}")" && stop "A Windows drive is still held"
echo TEST-MOVED
