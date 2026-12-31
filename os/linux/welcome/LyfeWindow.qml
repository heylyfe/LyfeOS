import QtQuick
import QtQuick.Window
import org.kde.kirigami as Kirigami

// What our windows share. The parts beside this file (Words, Push, Choice...) take
// their colours from the window they are in, which has to call itself "root".
Window {
    property bool dark
    // Names of what is on the PC already.
    property var installed: []
    // What Enter does on a choice, and how one that has the focus comes into view.
    function enter(choice) { choice.click(); }
    function show(choice) {}

    // KDE puts it in the middle by itself, XFCE does not.
    x: Screen.virtualX + (Screen.width - width) / 2
    y: Screen.virtualY + (Screen.height - height) / 3
    visible: true
    color: paper

    // The same colours as the apps and the installer (crates/design-tokens). Not
    // asked from the desktop, because XFCE has no answer for a Qt program.
    readonly property color paper: dark ? "#17171B" : "#F5F5F2"
    readonly property color surface: dark ? "#232329" : "#FFFFFF"
    readonly property color raised: dark ? "#2E2E36" : "#EBEBE6"
    readonly property color ink: dark ? "#F5F5F2" : "#17171B"
    readonly property color muted: dark ? "#A6ADBD" : "#565D6D"
    readonly property color line: dark ? "#3A3A44" : "#D8D8D2"
    readonly property color link: dark ? "#A6C9F5" : "#1845F5"
    readonly property color danger: dark ? "#F28B95" : "#C0283F"
    readonly property color good: dark ? "#8FD4A4" : "#1E7A46"
    readonly property color cobalt: "#1845F5"
    readonly property color rose: "#D96C8A"

    readonly property int quick: Kirigami.Units.longDuration > 1 ? 160 : 0
    // Grows with the text size of the desktop's settings.
    function px(size) { return Math.round(size * Math.max(1, Qt.application.font.pointSize / 10)); }
}
