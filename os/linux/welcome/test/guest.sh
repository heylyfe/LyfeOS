# Part of test-iso.sh, inside the virtual PC: what was clicked in the welcome
# screen (test.sh) has to be on it. $shell is the desktop.
picked() {
  local has home=/var/home/test
  has=$(flatpak list --app --columns=application)
  grep -q com.brave.Browser <<< "$has" && grep -q com.heroicgameslauncher.hgl <<< "$has" &&
    [ -x /home/linuxbrew/.linuxbrew/bin/uv ] && [ -x "$home/Applications/T3 Code.AppImage" ] &&
    grep -q "x-scheme-handler/https=com.brave.Browser.desktop" $home/.config/mimeapps.list &&
    if [ "$shell" = plasmashell ]; then
      grep -rq "LookAndFeelPackage=org.lyfeos.light.desktop" $home/.config/kdeglobals $home/.config/kdedefaults
    else
      cmp $home/.config/lyfeos/xfce/kdeglobals /usr/share/lyfeos/xfce/light/kdeglobals &&
      grep -q '"ThemeName" type="string" value="LyfeOS"' $home/.config/xfce4/xfconf/xfce-perchannel-xml/xsettings.xml
    fi
}
welcome_failed() {
  flatpak list --app; ls /home/linuxbrew/.linuxbrew/bin /var/home/test/.config; cat /var/home/test/.config/mimeapps.list
  journalctl -b --no-pager | grep -iE "welcome|flatpak|brew" | tail -n 60
  echo TEST-FAILED
  exit
}
for _ in {1..300}; do picked 2> /dev/null && break; sleep 3; done
picked || welcome_failed
echo TEST-WELCOME-WORKED
# The window writes the file just before it is gone, so wait for both.
closed() { [ -e /var/home/test/.config/lyfeos/welcome-seen ] && ! pgrep -u test -x lyfeos-welcome > /dev/null; }
for _ in {1..30}; do closed && break; sleep 2; done
closed || welcome_failed
echo TEST-WELCOME-CLOSED
