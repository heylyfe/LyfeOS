#!/usr/bin/bash
# A Windows drive for a virtual PC that BitLocker locked, which only Windows can
# make. This one is from cryptsetup's own tests, which blanked everything in it
# but the lock: https://gitlab.com/cryptsetup/cryptsetup, GPL-2.0-or-later, used
# here only. So the made-up Windows goes in, through its recovery key.
#   drives.sh FOLDER RECOVERY-KEY
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$1"
curl -fsSL --retry 3 -o bitlocker.tar.xz https://gitlab.com/cryptsetup/cryptsetup/-/raw/v2.8.4/tests/bitlk-images.tar.xz
sha256sum -c <<< "68bf5669f777668112d497234ebe2166b5feaf0e33b206b095b917f82937bd30  bitlocker.tar.xz"
tar xf bitlocker.tar.xz --no-same-owner --strip-components=1 bitlk-images/bitlk-aes-xts-128.img
# BitLocker keeps its own notes from 33.6 MB on, so the drive ends before them.
truncate -s 33M windows.img
mkfs.ntfs -Q -F windows.img > /dev/null
mkdir mounted
ntfs-3g windows.img mounted
bash "$here/fill-windows.sh" mounted
umount mounted
key=$(fold -w6 <<< "$2" | paste -sd-)
printf %s "$key" | cryptsetup open --type bitlk --key-file=- bitlk-aes-xts-128.img lyfeos-test-drive
dd if=windows.img of=/dev/mapper/lyfeos-test-drive bs=1M conv=fsync status=none
cryptsetup close lyfeos-test-drive
