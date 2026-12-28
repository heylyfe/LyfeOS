import QtQuick
import org.kde.kirigami as Kirigami

// The rose of the sign-in lets go of its petals while the desktop loads. The
// desktop never waits for it: Plasma closes this as soon as it is ready.
Rectangle {
    id: splash

    property int stage
    property int frame: 0
    readonly property int frames: 30

    color: "#17171B"

    Repeater {
        model: splash.frames
        Image {
            required property int index
            anchors.centerIn: parent
            // One dot of the picture is one dot of the screen, in whole steps.
            scale: Math.max(1, Math.round(splash.height * Screen.devicePixelRatio / 1080)) / Screen.devicePixelRatio
            smooth: false
            visible: index === splash.frame
            source: "images/away-" + String(index).padStart(2, "0") + ".png"
        }
    }

    // On a slow start the petals come back and go again, so it never looks stuck.
    SequentialAnimation on frame {
        running: Kirigami.Units.longDuration > 1
        loops: Animation.Infinite
        NumberAnimation { from: 0; to: splash.frames - 1; duration: 2000 }
        PauseAnimation { duration: 300 }
        NumberAnimation { from: splash.frames - 1; to: 0; duration: 1600; easing.type: Easing.OutCubic }
        PauseAnimation { duration: 700 }
    }
}
