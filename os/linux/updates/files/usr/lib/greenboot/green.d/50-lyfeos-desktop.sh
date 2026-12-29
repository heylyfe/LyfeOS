#!/usr/bin/bash
# Runs before greenboot forgets that this version was on trial.
grub2-editenv /boot/grub2/grubenv list | grep -q '^greenboot_next_deployment_id=' || exit 0
systemctl start --no-block lyfeos-desktop-check
