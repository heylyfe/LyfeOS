#!/usr/bin/bash
# Takes Bazzite's name and logo out of what a person sees. Runs as root inside the
# image build, from ../build.sh, after everything else is in place.
# What stays: the system's ID, which programs look up; names of files, commands and
# units, which scripts call; licences and copyright lines; and "Built on Bazzite"
# on the About page, as fair credit.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
site=https://github.com/heylyfe/LyfeOS
help=$site/blob/vibe/main/docs/linux/README.md
ublue=/usr/share/ublue-os
apps=/usr/share/applications
icons=/usr/share/icons/hicolor

# The system about itself. Fedora's name for its KDE edition goes too: this is also XFCE.
sed -i -E \
  -e "s#^(HOME|SUPPORT)_URL=.*#\1_URL=\"$site\"#" \
  -e "s#^DOCUMENTATION_URL=.*#DOCUMENTATION_URL=\"$help\"#" \
  -e 's#^LOGO=.*#LOGO=lyfeos#' \
  -e 's#^VERSION="([^"]*) \(Kinoite\)"#VERSION="\1"#' /usr/lib/os-release
sed -i 's/ (Kinoite)//' /etc/system-release
sed -i 's/^Variant=.*/Variant=Built on Bazzite/' /etc/xdg/kcm-about-distrorc

# The logo, also under Bazzite's name for it.
logo=/usr/share/pixmaps/lyfeos.svg
for name in lyfeos bazzite-logo bazzite-logo-white bazzite-logo-le; do
    install -Dm644 $logo $icons/scalable/places/$name.svg
done
find $icons -name 'bazzite-logo-icon.png' -delete
install -m644 $logo $ublue/bazzite/logo.svg
gtk-update-icon-cache -qf $icons

# The menu: help is ours, and Bazzite's forum is for Bazzite.
cat > $apps/bazzite-documentation.desktop <<END
[Desktop Entry]
Type=Application
Name=Help
Name[fr]=Aide
Comment=How to use LyfeOS
Comment[fr]=Comment utiliser LyfeOS
Exec=xdg-open $help
Icon=help-browser
Categories=Documentation;System;
Keywords=docs;manual;guide;help;
END
rm $apps/discourse.desktop
sed -i 's/^\(Keywords.*\)bazzite;/\1/' $apps/io.github.rfrench3.bazzite-updater.desktop

# The updater: its news are Bazzite's, so that page goes. The people who make
# Bazzite stay on its page about the system.
sed -i '/^rssFeed/d' /usr/share/bazzite-updater/config.ini
about=/usr/share/bazzite-updater/KAboutData_OS.json
jq '.shortDescription = "A calm desktop for games and everything else"
    | .otherText = "LyfeOS is built on Bazzite, by the people named here."' $about > /tmp/about
cat /tmp/about > $about
rm /tmp/about

# The terminal: the greeting, its tips, and the picture beside the facts.
sed -i -e '1s/Bazzite.*/LyfeOS/' -e '/discord\.bazzite\|bluesky\.bazzite/d' \
    -e "s|https://issues\.bazzite\.gg/|$site/issues|" -e "s|https://docs\.bazzite\.gg/|$help|" $ublue/motd/template*.md
find $ublue/motd/tips -name '*.md' -delete
install -m644 "$here/tips.md" $ublue/motd/tips/lyfeos.md
ln -s ../lyfeos.md $ublue/motd/tips/sv/lyfeos.md
rose=/usr/share/lyfeos/rose.txt
size=$(sed 's/\x1b\[[0-9;]*m//g' $rose | wc -lL | awk '{print "\"width\": "$2", \"height\": "$1}')
sed -i -e "s|\"type\": \"file\",|\"type\": \"file-raw\", $size,|" -e "s|$ublue/bazzite/logo.txt|$rose|" $ublue/bazzite/fastfetch.jsonc
sed -i 's/"image-name"/"image-vendor"/; s/\\(\.\["image-vendor"\])/lyfeos/' /usr/libexec/bazzite-fetch-image

# Pictures to pick as a background.
rm -r /usr/share/wallpapers/{bazzite,bazzite-blue.png,bazzite-glass.png,ublue.png}

# The app store's advice for Visual Studio Code offers another edition of Bazzite.
python3 - $ublue/bazaar/main.yaml <<'END'
import sys, yaml
path = sys.argv[1]
with open(path) as f:
    store = yaml.safe_load(f)
def tidy(part):
    if isinstance(part, dict):
        return {k: tidy(v) for k, v in part.items()}
    if isinstance(part, list):
        return [tidy(v) for v in part if not (isinstance(v, dict) and v.get("id") == "learn-dx")]
    if isinstance(part, str) and "Bazzite" in part:
        kept = [line for line in part.split("\n") if "DX" not in line]
        return "\n".join(kept).replace("Bazzite", "LyfeOS")
    return part
with open(path, "w") as f:
    yaml.safe_dump(tidy(store), f, allow_unicode=True, sort_keys=False, width=1000)
END

# `ujust` lists its commands: ours for the shell extras, and not the ones for
# Bazzite's release notes and for a Steam Deck add-on of that name.
sed -i -E -e 's/^bazzite-cli\b/lyfeos-cli/' -e 's/ujust bazzite-cli\b/ujust lyfeos-cli/g' \
    -e 's/^restore-bazzite-breeze-gtk-theme\b/restore-breeze-gtk-theme/' \
    -e 's/^(get-decky-bazzite-buddy|changelogs|changelogs-testing)\b.*:.*/[private]\n&/' $ublue/just/*.just

# What is left in messages, help texts and names of services. Copyright lines,
# links and that add-on's own name stay.
texts=($ublue/just/*.just /usr/libexec/{ntfs-exfat-monitor-script,bazzite-user-setup}
    /usr/bin/{bazzite-rollback-helper,switcherooctl,custom-resolution-helper}
    /usr/share/polkit-1/actions/org.bazzite.*.policy /usr/share/metainfo/io.github.rfrench3.bazzite-updater.metainfo.xml
    /usr/lib/systemd/system/bazzite-hardware-setup.service /usr/lib/systemd/user/bazzite-user-setup.service
    /usr/lib/tuned/profiles/*bazzite/tuned.conf)
sed -i -e 's/Use Bazzite Portal > Troubleshooting > Restart Pipe[Ww]ire or run/Run/' \
    -e 's/is available in \${bold}Bazzite Portal\${normal}/comes with ${bold}ujust setup-sunshine${normal}/' \
    -e "s|provide them to Bazzite Support for further help|add them to your report on $site/issues|" \
    -e 's/Bazzite Support/a report/; s/Bazzite Updater/System Updater/g' \
    -e "s|https://discord\.bazzite\.gg|$site/issues|" \
    -e '/Buddy\|Copyright\|SPDX\|reddit/!s/Bazzite/LyfeOS/g' "${texts[@]}"

# Bazzite moves things now and then. What this misses then is a name in the wrong
# place, not a broken system, so it only warns.
left=$(grep -lE '^(Name|GenericName|Comment|Keywords)(\[.*\])?=.*[Bb]azzite' $apps/*.desktop /etc/xdg/autostart/*.desktop || true
    grep -HnE 'Bazzite' "${texts[@]}" $ublue/motd/*.md $ublue/bazaar/main.yaml | grep -vE 'Buddy|Copyright|SPDX|reddit' || true)
[ -z "$left" ] || echo "::warning::Bazzite's name is still in:"$'\n'"$left"
just --justfile $ublue/justfile --summary > /dev/null
. /usr/lib/os-release
[ "$LOGO $HOME_URL $ID" = "lyfeos $site bazzite" ]
