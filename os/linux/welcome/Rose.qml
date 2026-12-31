import QtQuick

// The rose of the startup, from the bud (1) to fully open (12).
Item {
    id: bloom
    property int frame
    clip: true
    Behavior on frame { NumberAnimation { duration: root.quick * 3 } }
    Repeater {
        model: 12
        Image {
            required property int index
            anchors.fill: parent
            fillMode: Image.PreserveAspectCrop
            mipmap: true
            visible: index + 1 === bloom.frame
            source: "file:///usr/share/plymouth/themes/lyfeos/startup-animation-00" + String(index + 1).padStart(2, "0") + ".png"
        }
    }
}
