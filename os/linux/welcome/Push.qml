import QtQuick
import QtQuick.Templates as T

T.Button {
    id: push
    property bool main: false
    property bool quiet: false
    implicitWidth: contentItem.implicitWidth + 40
    implicitHeight: Math.max(44, contentItem.implicitHeight + 20)
    Accessible.name: text
    Keys.onReturnPressed: click()
    Keys.onEnterPressed: click()
    contentItem: Words {
        text: push.text
        font.weight: Font.Medium
        color: push.main ? "#F5F5F2" : push.quiet ? root.link : root.ink
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.NoWrap
    }
    background: Rectangle {
        radius: 12
        color: push.main ? Qt.darker(root.cobalt, push.down ? 1.3 : push.hovered ? 1.15 : 1)
             : push.quiet ? (push.hovered ? root.raised : "transparent")
             : push.hovered ? root.line : root.raised
        Behavior on color { ColorAnimation { duration: root.quick } }
    }
    Ring { around: push }
}
