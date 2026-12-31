import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

// A row to pick: one of them (round) or as many as wanted (a tick).
T.AbstractButton {
    id: choice
    required property var item
    property bool on: false
    property bool round: false
    readonly property bool here: item.here ?? root.installed.includes(item.id)
    enabled: !here
    Layout.fillWidth: true
    Layout.fillHeight: true
    padding: 16
    topPadding: 13
    bottomPadding: 13
    implicitHeight: words.implicitHeight + 26
    onVisualFocusChanged: if (visualFocus) root.show(choice)
    Keys.onReturnPressed: root.enter(choice)
    Keys.onEnterPressed: root.enter(choice)
    Accessible.role: round ? Accessible.RadioButton : Accessible.CheckBox
    Accessible.name: item.name + ". " + item.about + (here ? " Already here." : "")
    Accessible.checkable: true
    Accessible.checked: on || here
    contentItem: RowLayout {
        spacing: 14
        Rectangle {
            Layout.alignment: Qt.AlignTop
            Layout.topMargin: 1
            implicitWidth: 20
            implicitHeight: 20
            radius: choice.round ? 10 : 6
            color: choice.on ? root.cobalt : "transparent"
            border { width: choice.on || choice.here ? 0 : 2; color: root.muted }
            Rectangle {
                visible: choice.round && choice.on
                anchors.centerIn: parent
                width: 8
                height: 8
                radius: 4
                color: "#F5F5F2"
            }
            Tick {
                visible: choice.here || !choice.round && choice.on
                color: choice.here ? root.good : "#F5F5F2"
            }
        }
        ColumnLayout {
            id: words
            Layout.alignment: Qt.AlignTop
            Layout.fillWidth: true
            spacing: 2
            RowLayout {
                spacing: 10
                Words { text: choice.item.name; font.weight: Font.DemiBold }
                Words {
                    text: choice.here ? "Already here" : choice.item.tag ?? ""
                    visible: text.length > 0
                    color: choice.here ? root.good : root.link
                    font.pixelSize: root.px(13)
                }
            }
            Words {
                Layout.fillWidth: true
                text: choice.item.about
                color: root.muted
                font.pixelSize: root.px(14)
            }
        }
    }
    background: Rectangle {
        radius: 16
        color: choice.hovered && !choice.here ? root.raised : root.surface
        border { width: choice.on ? 2 : 1; color: choice.on ? root.link : root.line }
        Behavior on color { ColorAnimation { duration: root.quick } }
    }
    Ring { around: choice }
}
