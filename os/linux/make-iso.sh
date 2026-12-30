#!/usr/bin/bash
# Builds the LyfeOS image and the ISO that installs it. Needs root, podman,
# squashfs-tools, xorriso, mtools, dosfstools and about 45 GB of free disk.
#   make-iso.sh LyfeOS.iso
# The ISO starts as Bazzite's own does: https://github.com/ublue-os/titanoboa
# shortcut: UEFI only, add grub2-pc if a PC from before 2012 matters.
set -euo pipefail

iso=$(realpath "$1")
here=$(dirname "$(realpath "$0")")
image=ghcr.io/heylyfe/lyfeos-linux:stable
work=${LYFEOS_WORK:-/var/tmp/lyfeos-iso}
mkdir -p "$work"

# This podman store goes on the stick as it is, so the installer needs no internet.
store=$work/store
podman="podman --root $store"
# Its own date, not Bazzite's: PCs use it to see which of two versions is newer.
$podman build --pull=newer --layers=false --tag "$image" \
  --label "org.opencontainers.image.created=$(date -u +%FT%TZ)" "$here"
$podman build --pull=never --layers=false --tag localhost/lyfeos-installer "$here/installer"

live=$($podman image mount localhost/lyfeos-installer)
trap 'umount "$live/usr/lib/containers/storage" 2>/dev/null || true; $podman image unmount localhost/lyfeos-installer > /dev/null || true' EXIT

tree=$work/tree
rm -rf "$tree"
mkdir -p "$tree"/{boot,LiveOS}
cp "$live"/usr/lib/modules/*/vmlinuz "$live"/usr/lib/modules/*/initramfs.img "$tree/boot/"

# The part of the stick that the PC starts from: Fedora's signed files.
efi=$work/efi.img
rm -f "$efi"
truncate -s 16M "$efi"
mkfs.vfat -n LYFEOS_EFI "$efi" > /dev/null
mmd -i "$efi" ::/EFI ::/EFI/BOOT
mcopy -i "$efi" "$live"/usr/lib/efi/shim/*/EFI/BOOT/BOOTX64.EFI ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$efi" "$live"/usr/lib/efi/shim/*/EFI/fedora/mmx64.efi ::/EFI/BOOT/mmx64.efi
mcopy -i "$efi" "$live"/usr/lib/efi/grub2/*/EFI/fedora/gcdx64.efi ::/EFI/BOOT/grubx64.efi
mcopy -i "$efi" "$here/installer/grub.cfg" ::/EFI/BOOT/grub.cfg

# mksquashfs keeps a file once that is in both the running system and the store.
# A plain bind mount leaves out the mounts inside the store, such as $live itself.
mount --bind "$store" "$live/usr/lib/containers/storage"
mksquashfs "$live" "$tree/LiveOS/squashfs.img" -comp zstd -Xcompression-level "${LYFEOS_ZSTD:-15}" \
  -b 1M -no-progress -wildcards -e 'sysroot/*' ostree
umount "$live/usr/lib/containers/storage"

xorriso -as mkisofs -R -V LYFEOS -iso-level 3 -partition_offset 16 -appended_part_as_gpt \
  -append_partition 2 C12A7328-F81F-11D2-BA4B-00A0C93EC93B "$efi" \
  -eltorito-alt-boot -e --interval:appended_partition_2:all:: -no-emul-boot \
  -o "$iso" "$tree"
rm -rf "$tree"
(cd "$(dirname "$iso")" && sha256sum "$(basename "$iso")" > "$(basename "$iso").sha256")
ls -lh "$iso"
