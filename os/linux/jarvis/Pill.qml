import QtQuick
import QtQuick.Window
import org.kde.kirigami as Kirigami
import org.kde.layershell as LayerShell

// The black pill at the top of the screen, as on Windows (docs/jarvis/WAKE-PILL.md):
// what JARVIS is doing, and under it what was heard and answered. Clicks go
// through it, it never takes the keyboard, and a full-screen game covers it.
Window {
    id: root

    readonly property bool busy: jarvis.state !== "Hidden"
    readonly property int quick: Kirigami.Units.longDuration > 1 ? 200 : 0
    readonly property color accent: jarvis.state === "Error" ? "#F28B95"
                                  : jarvis.guest ? "#E3B341" : jarvis.state === "Done" ? "#8FD4A4" : "#D96C8A"
    readonly property string words: jarvis.message || ({
        Listening: "Listening", Thinking: "Thinking", Acting: "Working on it", Speaking: jarvis.guest || "JARVIS",
        Done: "Done", Timer: "Timer", Error: "Something went wrong"
    }[jarvis.state] ?? jarvis.guest) || "JARVIS"
    // A running timer keeps the pill, but not the words of a while ago.
    readonly property bool active: ["Listening", "Thinking", "Acting", "Speaking"].includes(jarvis.state)
    property bool reading: false
    readonly property bool shown: busy || (reading && jarvis.answer !== "")

    onActiveChanged: active ? (rest.stop(), reading = true) : rest.restart()
    Connections {
        target: jarvis
        function onAnswered() {
            root.reading = true;
            if (!root.active)
                rest.restart();
        }
    }
    // Long enough to read the answer, also in quiet hours, when nobody says it.
    Timer {
        id: rest
        interval: Math.min(12000, 2500 + 40 * jarvis.answer.length)
        onTriggered: root.reading = false
    }

    width: 480
    height: 260
    x: Screen.virtualX + (Screen.width - width) / 2
    y: Screen.virtualY
    color: "transparent"
    flags: Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.WindowDoesNotAcceptFocus
         | Qt.WindowTransparentForInput | Qt.Tool
    visible: shown || pill.opacity > 0
    title: "JARVIS"

    LayerShell.Window.scope: "lyfeos-jarvis"
    LayerShell.Window.layer: LayerShell.Window.LayerTop
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone

    Rectangle {
        id: pill
        anchors.horizontalCenter: parent.horizontalCenter
        y: 8
        width: Math.min(root.width, column.implicitWidth + 36)
        height: column.implicitHeight + 22
        radius: Math.min(20, height / 2)
        color: "#17171B"
        border { width: jarvis.guest ? 2 : 1; color: jarvis.guest ? root.accent : "#3A3A44" }
        opacity: root.shown ? (jarvis.dimmed ? 0.7 : 1) : 0
        Behavior on opacity { NumberAnimation { duration: root.quick } }
        Behavior on width { NumberAnimation { duration: root.quick; easing.type: Easing.OutCubic } }
        Behavior on height { NumberAnimation { duration: root.quick; easing.type: Easing.OutCubic } }
        clip: true
        Accessible.role: Accessible.AlertMessage
        Accessible.name: root.words + ". " + jarvis.answer

        Column {
            id: column
            x: 18
            y: 11
            spacing: 6

            Row {
                spacing: 10
                Rectangle {
                    width: 10
                    height: 10
                    radius: 5
                    color: root.accent
                    anchors.verticalCenter: parent.verticalCenter
                }
                Words {
                    text: root.words
                    font.weight: Font.Medium
                    maximumLineCount: 3
                    width: Math.min(implicitWidth, root.width - 60)
                }
            }
            Words {
                visible: root.reading && text
                text: jarvis.heard
                color: "#A6ADBD"
                maximumLineCount: 2
            }
            Words {
                visible: root.reading && text
                text: jarvis.answer
                maximumLineCount: 6
            }
        }
    }

    component Words: Text {
        width: Math.min(implicitWidth, root.width - 40)
        color: "#F5F5F2"
        font.family: "Inter"
        font.pixelSize: Math.round(14 * Math.max(1, Qt.application.font.pointSize / 10))
        wrapMode: Text.Wrap
        elide: Text.ElideRight
        textFormat: Text.PlainText
    }
}
