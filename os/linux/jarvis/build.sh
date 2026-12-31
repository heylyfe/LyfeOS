#!/usr/bin/bash
# Adds JARVIS, which make.sh compiled into /jarvis. Runs as root inside the image
# build, from ../build.sh, after the look, which brings XFCE.
set -euo pipefail

cp -r --no-preserve=ownership /jarvis/. /

# The talk key. KDE reads it from usr/share/kglobalaccel.
keys=/etc/xdg/xfce4/xfconf/xfce-perchannel-xml/xfce4-keyboard-shortcuts.xml
sed -i '0,/<property name="default" type="empty">/s||&\n      <property name="\&lt;Primary\&gt;\&lt;Alt\&gt;j" type="string" value="lyfeos-jarvis talk"/>|' $keys
xmllint --noout $keys

# Stop the build if something this counts on is gone.
grep -q 'value="lyfeos-jarvis talk"' $keys
command -v lyfeos-jarvis busctl dbus-update-activation-environment > /dev/null
test -f /usr/lib64/qt6/qml/org/kde/layershell/qmldir
# The microphone and the speaker, through PipeWire.
test -f /usr/lib64/alsa-lib/libasound_module_pcm_pipewire.so
for program in /usr/lib/lyfeos-jarvis/{jarvis-*,desktop-agent} /usr/lib/lyfeos-jarvis/voice/*-worker /usr/libexec/lyfeos-jarvis-pill; do
    if ldd "$program" | grep "not found"; then exit 1; fi
done
