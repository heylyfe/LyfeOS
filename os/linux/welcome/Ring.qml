import QtQuick

Rectangle {
    required property Item around
    anchors.fill: around
    anchors.margins: -4
    radius: around.background.radius + 4
    color: "transparent"
    border { width: 2; color: root.link }
    visible: around.visualFocus
}
