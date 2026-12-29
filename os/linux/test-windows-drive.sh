#!/usr/bin/bash
# A drive laid out as Windows does it, without any of Microsoft's files. Its
# "Windows" is a small start program that prints FAKE-WINDOWS-STARTED.
#   test-windows-drive.sh make DRIVE.img LyfeOS.iso
#   test-windows-drive.sh check DRIVE.img
set -euo pipefail

image=$(realpath "$2")
if [ "$1" = make ]; then
  truncate -s 160G "$image"
  sgdisk -n1:0:+100M -t1:ef00 -n2:0:+16M -t2:0c01 -n3:0:-700M -t3:0700 -c3:"Basic data partition" -n4:0:0 -t4:2700 "$image" > /dev/null
fi
mnt=$(mktemp -d)
parts=()
trap 'umount "$mnt" 2>/dev/null || true; losetup -d "${parts[@]}"; rmdir "$mnt"' EXIT
for i in 1 2 3 4; do
  read -r first last < <(sgdisk -i$i "$image" | awk '/^First sector/ { f = $3 } /^Last sector/ { print f, $3 }')
  parts[i]=$(losetup --find --show --offset $((first * 512)) --sizelimit $(((last - first + 1) * 512)) "$image")
done

if [ "$1" = make ]; then
  # Fedora's signed files from the stick, because Secure Boot is on.
  mkfs.vfat -F32 "${parts[1]}" > /dev/null
  esp=$(mktemp)
  dd if="$3" of="$esp" bs=512 status=none iflag=fullblock \
    skip="$(sgdisk -i2 "$3" | awk '/^First sector/ { print $3 }')" count=32768
  mmd -i "${parts[1]}" ::/EFI ::/EFI/Microsoft ::/EFI/Microsoft/Boot
  mcopy -i "$esp" ::/EFI/BOOT/BOOTX64.EFI - | mcopy -i "${parts[1]}" - ::/EFI/Microsoft/Boot/bootmgfw.efi
  mcopy -i "$esp" ::/EFI/BOOT/grubx64.efi - | mcopy -i "${parts[1]}" - ::/EFI/Microsoft/Boot/grubx64.efi
  printf 'echo FAKE-WINDOWS-STARTED\nsleep 300\n' | mcopy -i "${parts[1]}" - ::/EFI/Microsoft/Boot/grub.cfg
  rm "$esp"

  mkfs.ntfs -Q -F "${parts[3]}" > /dev/null
  mkfs.ntfs -Q -F "${parts[4]}" > /dev/null
  # Fill the first 110 GB, so that the files land where LyfeOS will go, and have
  # to be moved.
  ntfs-3g "${parts[3]}" "$mnt"
  touch "$mnt/filler"
  umount "$mnt"
  ntfsfallocate -l 110G "${parts[3]}" filler > /dev/null
  ntfs-3g "${parts[3]}" "$mnt"
  mkdir -p "$mnt/Windows" "$mnt/Users/someone/Pictures"
  for i in {1..300}; do head -c $((RANDOM * 60)) /dev/urandom > "$mnt/Users/someone/Pictures/picture $i.jpg"; done
  head -c 300M /dev/urandom > "$mnt/Windows/big.dll"
  printf 'wake' > "$mnt/hiberfil.sys"
  bash "$(dirname "$(realpath "$0")")/move-in/test/fill-windows.sh" "$mnt"
  # find can't look at the made-up OneDrive files, and says so.
  (cd "$mnt" && { find Users Windows -type f -print0 || true; } | xargs -0 sha256sum) > "$image.sums"
  rm "$mnt/filler"
  umount "$mnt"
else
  sgdisk -p "$image"
  ntfs-3g -o ro "${parts[3]}" "$mnt"
  (cd "$mnt" && sha256sum --quiet -c "$image.sums")
  wc -l < "$image.sums"
  mdir -i "${parts[1]}" -/ -b ::/EFI
fi
