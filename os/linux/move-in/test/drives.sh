#!/usr/bin/bash
# Two more drives for a virtual PC: a small Windows one, and one that BitLocker
# locked, which only Windows can make. That one is from cryptsetup's own tests:
# https://gitlab.com/cryptsetup/cryptsetup, GPL-2.0-or-later, used here only.
#   drives.sh FOLDER
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "$1"
truncate -s 300M small-windows.img
mkfs.ntfs -Q -F small-windows.img > /dev/null
mkdir mounted
ntfs-3g small-windows.img mounted
bash "$here/fill-windows.sh" mounted
umount mounted
curl -fsSL --retry 3 -o bitlocker.tar.xz https://gitlab.com/cryptsetup/cryptsetup/-/raw/v2.8.4/tests/bitlk-images.tar.xz
sha256sum -c <<< "68bf5669f777668112d497234ebe2166b5feaf0e33b206b095b917f82937bd30  bitlocker.tar.xz"
tar xf bitlocker.tar.xz --no-same-owner --strip-components=1 bitlk-images/bitlk-aes-xts-128.img
