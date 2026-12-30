bootc --source-imgref=containers-storage:ghcr.io/heylyfe/lyfeos-linux:stable --target-imgref=ghcr.io/heylyfe/lyfeos-linux:stable

%post --erroronfail
restorecon -RF /var/home
%end

# Someone who picked XFCE: the sign-in screen opens it, as if they had signed in
# to it before. After that it remembers what they pick there. KDE needs nothing.
%post --nochroot --erroronfail
if grep -qx xfce /run/lyfeos-desktop 2>/dev/null; then
  user=$(awk -F: '$3 == 1000 { print $1 }' /mnt/sysroot/etc/passwd)
  state=/mnt/sysroot/var/lib/plasmalogin/.local/state   # Its owner is set at every start.
  mkdir -p $state
  printf '[General]\nLastLoggedInUser=%s\nLastLoggedInSession={"%s":"xfce.desktop"}\n' "$user" "$user" \
    > $state/plasma-login-greeterstaterc
fi
%end

# On a PC with Secure Boot on: ask it to trust Bazzite's kernel. At the next start
# a blue screen asks for this password once. The password types the same on
# AZERTY, because that screen only knows QWERTY. Not in the new system's chroot,
# which cannot reach the PC's firmware.
%post --nochroot
key=/etc/pki/akmods/certs/akmods-ublue.der
if mokutil --sb-state | grep -q enabled; then
  mokutil --timeout -1
  printf 'lyfeos\nlyfeos\n' | mokutil --import "$key"
fi
%end

# With Windows on any drive: put it in the start menu, and wait 5 seconds there
# instead of 1. Windows' own files are only looked at, never changed. Not in the
# new system's chroot, where lsblk does not know what kind a partition is.
%post --nochroot
menu=
for part in $(lsblk -nrpo NAME,PARTTYPE | awk '$2 == "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" { print $1 }'); do
  mkdir -p /tmp/efi
  # The PC's own one is mounted already, so it can't be read-only here. Not by its
  # path, because the installer mounts /boot a second time on top of it.
  mount -o ro "$part" /tmp/efi 2>/dev/null || mount "$part" /tmp/efi || continue
  # The start menu counts every start after an update as a try, until LyfeOS is up.
  # Starting Windows is not one, so this entry gives the try back.
  if [ -f /tmp/efi/EFI/Microsoft/Boot/bootmgfw.efi ]; then
    uuid=$(blkid -s UUID -o value "$part")
    menu+="menuentry 'Windows' --id windows-$uuid {
  load_env boot_counter
  if [ -n \"\${boot_counter}\" ]; then
    insmod increment
    increment boot_counter
    save_env boot_counter
  fi
  insmod part_gpt
  insmod fat
  insmod chain
  search --no-floppy --fs-uuid --set=root $uuid
  chainloader /EFI/Microsoft/Boot/bootmgfw.efi
}
"
  fi
  umount /tmp/efi
done
if [ -n "$menu" ]; then
  for boot in /mnt/sysimage/boot /mnt/sysroot/boot; do
    if [ -f $boot/grub2/grub.cfg ]; then
      mount -o remount,rw $boot   # bootc leaves it read-only.
      printf 'set timeout=5\n%s' "$menu" > $boot/grub2/custom.cfg
      break
    fi
  done
fi
%end
