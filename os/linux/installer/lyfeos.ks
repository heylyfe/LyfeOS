bootc --source-imgref=containers-storage:ghcr.io/heylyfe/lyfeos-linux:stable --target-imgref=ghcr.io/heylyfe/lyfeos-linux:stable

%post --erroronfail
restorecon -RF /var/home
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
