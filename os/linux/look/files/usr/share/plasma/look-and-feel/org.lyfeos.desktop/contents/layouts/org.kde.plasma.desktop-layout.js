// The first desktop of a new account: Bloom, and three round islands.

function island(alignment, widgets) {
    const panel = new Panel;
    panel.location = "bottom";
    panel.height = 52;
    panel.floating = true;
    panel.lengthMode = "fit";
    panel.alignment = alignment;
    return widgets.map(name => panel.addWidget(name));
}

for (const desktop of desktopsForActivity(currentActivity())) {
    desktop.wallpaperPlugin = "org.kde.image";
    desktop.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    desktop.writeConfig("Image", "file:///usr/share/wallpapers/LyfeOS-Bloom");
}

const [launcher] = island("left", ["org.lyfeos.launcher"]);
launcher.currentConfigGroup = ["Shortcuts"];
launcher.writeConfig("global", "Alt+F1");

const [tasks] = island("center", ["org.kde.plasma.icontasks"]);
tasks.currentConfigGroup = ["General"];
tasks.writeConfig("launchers", [
    "preferred://browser",
    "preferred://filemanager",
    "applications:steam.desktop",
    "applications:io.github.kolunmi.Bazaar.desktop",
    "applications:org.kde.konsole.desktop",
]);

const [tray, clock] = island("right", ["org.kde.plasma.systemtray", "org.kde.plasma.digitalclock"]);
clock.currentConfigGroup = ["Appearance"];
clock.writeConfig("showDate", false);
clock.writeConfig("autoFontAndSize", false);
clock.writeConfig("fontFamily", "Inter");
clock.writeConfig("fontSize", 12);
clock.writeConfig("fontWeight", 500);
