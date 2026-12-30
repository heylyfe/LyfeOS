#!/usr/bin/bash
# Gives a made-up Windows drive (mounted with ntfs-3g) a person with things to
# bring over. Needs hivexsh and setfattr.
#   fill-windows.sh MOUNTED-DRIVE
set -euo pipefail
home=$1/Users/someone
themes=$home/AppData/Roaming/Microsoft/Windows/Themes
move=$home/AppData/Local/LyfeOS/move
mkdir -p "$home"/{Desktop,Documents,Downloads/empty,Music,Pictures,Videos,Zeichnungen,OneDrive/Dokumente/été} \
    "$themes" "$move" "$1"/Users/{Public,Default}
: > "$1/Users/Default/NTUSER.DAT"

echo "the letter" > "$home/OneDrive/Dokumente/été/lettre & [1]*.txt"
echo "old place" > "$home/Documents/left behind.txt"
echo "in the cloud folder" > "$home/OneDrive/notes.txt"
echo "sketch" > "$home/Zeichnungen/one.txt"
echo "secret" > "$home/AppData/Local/secret.txt"
echo "link" > "$home/Desktop/Game.lnk"
echo "todo" > "$home/Desktop/ todo #1.txt"
head -c 3M /dev/urandom > "$home/Downloads/setup.exe"
# Without a compiler in the way: a picture as Windows keeps the wallpaper, without
# an ending.
base64 -d > "$themes/TranscodedWallpaper" <<< iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==

# Two that OneDrive keeps online: the size is there, the contents are not. One is
# a short text, because small files are kept in another way.
truncate -s 5M "$home/OneDrive/Dokumente/online.pdf"
truncate -s 200K "$home/Pictures/online.jpg"
for file in "$home/OneDrive/Dokumente/online.pdf" "$home/Pictures/online.jpg"; do
    # The mark of a OneDrive file (tag 0x9000601a) with 8 bytes of its own.
    setfattr -h -n system.ntfs_reparse_data -v 0x1a600090080000000102030405060708 "$file"
done

# The person's part of the registry, as Windows writes it: an empty one, then what
# this test needs. Documents is in OneDrive under a German name, and Downloads on
# a drive that is not there.
truncate -s 8192 "$home/NTUSER.DAT"
xxd -r - "$home/NTUSER.DAT" << 'EMPTY'
00000000: 7265 6766 0001 0000 0001 0000 e088 d09d
00000010: 0da4 ca01 0100 0000 0500 0000 0000 0000
00000020: 0100 0000 2000 0000 0010 0000 0100 0000
00000030: 5c00 3f00 3f00 5c00 5500 4e00 4300 5c00
00000040: 7400 7200 6900 6300 6b00 5c00 7400 6d00
00000050: 7000 5c00 4400 4500 4600 4100 5500 4c00
00000060: 5400 0000 0000 0000 0000 0000 0000 0000
000001f0: 0000 0000 0000 0000 0000 0000 bf59 38fa
00001000: 6862 696e 0000 0000 0010 0000 0000 0000
00001010: 0000 0000 e088 d09d 0da4 ca01 0000 0000
00001020: a0ff ffff 6e6b 2c00 2027 4299 0da4 ca01
00001030: 0000 0000 c007 0000 0000 0000 0000 0000
00001040: ffff ffff ffff ffff 0000 0000 ffff ffff
00001050: 8000 0000 ffff ffff 0000 0000 0000 0000
00001060: 0000 0000 0000 0000 0000 0000 0c00 0000
00001070: 2424 2450 524f 544f 2e48 4956 0000 0000
00001080: c8fe ffff 736b 0000 8000 0000 8000 0000
00001090: 0100 0000 1c01 0000 0100 0494 0001 0000
000010a0: 1001 0000 0000 0000 1400 0000 0200 ec00
000010b0: 0a00 0000 0000 1800 1900 0200 0102 0000
000010c0: 0000 0005 2000 0000 2102 0000 000a 1800
000010d0: 0000 0080 0102 0000 0000 0005 2000 0000
000010e0: 2102 0000 0000 1800 1900 0200 0102 0000
000010f0: 0000 0005 2000 0000 2302 0000 000a 1800
00001100: 0000 0080 0102 0000 0000 0005 2000 0000
00001110: 2302 0000 0000 1800 3f00 0f00 0102 0000
00001120: 0000 0005 2000 0000 2002 0000 000a 1800
00001130: 0000 0010 0102 0000 0000 0005 2000 0000
00001140: 2002 0000 0000 1400 3f00 0f00 0101 0000
00001150: 0000 0005 1200 0000 000a 1400 0000 0010
00001160: 0101 0000 0000 0005 1200 0000 0000 1800
00001170: 3f00 0f00 0102 0000 0000 0005 2000 0000
00001180: 2002 0000 000a 1400 0000 0010 0101 0000
00001190: 0000 0003 0000 0000 0102 0000 0000 0005
000011a0: 2000 0000 2002 0000 0101 0000 0000 0005
000011b0: 1200 0000 0000 0000 480e 0000 0000 0000
EMPTY
hivexsh -w "$home/NTUSER.DAT" << 'REGISTRY'
add Software
cd Software
add Microsoft
cd Microsoft
add Windows
cd Windows
add CurrentVersion
cd CurrentVersion
add Explorer
cd Explorer
add User Shell Folders
cd User Shell Folders
setval 3
Personal
expandstring:%USERPROFILE%\OneDrive\Dokumente
Desktop
expandstring:%USERPROFILE%\Desktop
{374DE290-123F-4565-9164-39C4925E467B}
expandstring:E:\Downloads
cd \
add Control Panel
cd Control Panel
add Desktop
cd Desktop
setval 1
WallPaper
string:C:\Users\someone\Pictures\beach.png
commit
REGISTRY

# What "netsh wlan export profile key=clear" writes.
network() { # network NAME SECURITY ENCRYPTION PASSWORD
    cat > "$move/Wi-Fi-$1.xml" << XML
<?xml version="1.0"?>
<WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1">
	<name>$1</name>
	<SSIDConfig><SSID><hex>$(printf %s "$1" | xxd -p | tr a-f A-F)</hex><name>$1</name></SSID></SSIDConfig>
	<connectionType>ESS</connectionType>
	<connectionMode>auto</connectionMode>
	<MSM><security>
		<authEncryption><authentication>$2</authentication><encryption>$3</encryption><useOneX>false</useOneX></authEncryption>
		${4:+<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>$4</keyMaterial></sharedKey>}
	</security></MSM>
</WLANProfile>
XML
}
network "Café home" WPA2PSK AES ' two  spaces \ &amp; more'
network Station open none
network Work WPA2 AES
