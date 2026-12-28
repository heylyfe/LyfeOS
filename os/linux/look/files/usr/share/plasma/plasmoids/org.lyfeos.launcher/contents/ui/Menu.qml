import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import org.kde.coreaddons as KCoreAddons
import org.kde.kirigami as Kirigami
import org.kde.plasma.extras as PlasmaExtras

FocusScope {
    id: menu

    required property Item launcher
    readonly property bool searching: search.text.trim().length > 0
    readonly property int tile: 116

    Layout.preferredWidth: tile * 6 + 2 * 24
    Layout.preferredHeight: 640
    Layout.minimumWidth: Layout.preferredWidth
    Layout.maximumWidth: Layout.preferredWidth
    Layout.minimumHeight: 600

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false

    function start(model, row) {
        model.trigger(row, "", null);
        launcher.expanded = false;
    }

    PlasmaExtras.Menu {
        id: choices
        property string app
        readonly property var pins: menu.launcher.model.favoritesModel
        PlasmaExtras.MenuItem {
            readonly property bool pinned: choices.app.length > 0 && choices.pins.count >= 0 && choices.pins.isFavorite(choices.app)
            text: pinned ? i18n("Unpin") : i18n("Pin")
            icon: pinned ? "window-unpin" : "window-pin"
            onClicked: pinned ? choices.pins.removeFavorite(choices.app) : choices.pins.addFavorite(choices.app)
        }
    }

    Connections {
        target: menu.launcher
        function onExpandedChanged() {
            if (menu.launcher.expanded) {
                search.clear();
                grid.currentIndex = -1;
                grid.positionViewAtBeginning();
                search.forceActiveFocus();
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 16
        spacing: 16

        T.TextField {
            id: search
            Layout.fillWidth: true
            Layout.preferredHeight: 48
            leftPadding: 52
            rightPadding: 24
            verticalAlignment: TextInput.AlignVCenter
            font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.2
            color: Kirigami.Theme.textColor
            placeholderText: i18n("Search apps, files and settings")
            selectionColor: Kirigami.Theme.highlightColor
            selectedTextColor: Kirigami.Theme.highlightedTextColor
            focus: true
            onTextChanged: menu.launcher.found.query = text.trim()
            Keys.onReturnPressed: menu.first()
            Keys.onEnterPressed: menu.first()
            Keys.onDownPressed: menu.enter()
            Keys.onTabPressed: menu.enter()
            Keys.onEscapePressed: text.length > 0 ? clear() : menu.launcher.expanded = false

            background: Rectangle {
                radius: height / 2
                color: field.backgroundColor
                border.width: search.activeFocus ? 2 : 1
                border.color: search.activeFocus ? Kirigami.Theme.focusColor
                                                 : Qt.alpha(Kirigami.Theme.textColor, 0.16)
                QtObject {
                    id: field
                    readonly property color backgroundColor: viewColors.Kirigami.Theme.backgroundColor
                }
                Item {
                    id: viewColors
                    Kirigami.Theme.colorSet: Kirigami.Theme.View
                    Kirigami.Theme.inherit: false
                }
            }

            Kirigami.Icon {
                x: 18
                anchors.verticalCenter: parent.verticalCenter
                width: 20
                height: 20
                source: "search-symbolic"
                fallback: "search"
                color: Kirigami.Theme.disabledTextColor
                isMask: true
            }
            Text {
                visible: search.text.length === 0
                x: search.leftPadding
                anchors.verticalCenter: parent.verticalCenter
                text: search.placeholderText
                font: search.font
                color: Kirigami.Theme.disabledTextColor
            }
        }

        GridView {
            id: grid
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !menu.searching
            clip: true
            cellWidth: Math.floor(width / 6)
            cellHeight: 112
            currentIndex: -1
            keyNavigationEnabled: true
            boundsBehavior: Flickable.StopAtBounds
            model: menu.launcher.allApps
            Keys.onReturnPressed: if (currentIndex >= 0) menu.start(model, currentIndex)
            Keys.onEnterPressed: if (currentIndex >= 0) menu.start(model, currentIndex)
            Keys.onUpPressed: event => {
                if (currentIndex >= 6) {
                    event.accepted = false;
                } else {
                    currentIndex = -1;
                    search.forceActiveFocus();
                }
            }
            Keys.onPressed: event => menu.type(event)

            header: Column {
                width: grid.width
                // Pins arrive a moment after the first opening.
                onHeightChanged: Qt.callLater(grid.positionViewAtBeginning)
                bottomPadding: 8
                Heading { text: i18n("Pinned"); visible: pinned.count > 0 }
                Flow {
                    width: parent.width
                    Repeater {
                        id: pinned
                        model: menu.launcher.model.favoritesModel
                        delegate: App {
                            width: grid.cellWidth
                            height: grid.cellHeight
                            source: menu.launcher.model.favoritesModel
                        }
                    }
                }
                Heading { text: i18n("All apps"); topPadding: 12 }
            }
            delegate: App {
                width: grid.cellWidth
                height: grid.cellHeight
                source: grid.model
                chosen: GridView.isCurrentItem && grid.activeFocus
            }
        }

        ListView {
            id: results
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: menu.searching
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: menu.searching && menu.launcher.found.count > 0 ? menu.launcher.found.modelForRow(0) : null
            onCountChanged: currentIndex = count > 0 ? 0 : -1
            Keys.onReturnPressed: menu.first()
            Keys.onEnterPressed: menu.first()
            Keys.onUpPressed: currentIndex > 0 ? decrementCurrentIndex() : search.forceActiveFocus()
            Keys.onPressed: event => menu.type(event)

            delegate: T.ItemDelegate {
                id: result
                required property int index
                required property var model
                readonly property bool chosen: ListView.isCurrentItem
                width: ListView.view.width
                height: 56
                hoverEnabled: true
                Accessible.name: model.display
                onClicked: menu.start(results.model, index)
                background: Rectangle {
                    radius: 16
                    color: Qt.alpha(Kirigami.Theme.textColor, result.chosen ? 0.1 : result.hovered ? 0.06 : 0)
                    Shiori { visible: result.chosen }
                }
                contentItem: Item {
                    Kirigami.Icon {
                        id: icon
                        x: 24
                        anchors.verticalCenter: parent.verticalCenter
                        width: 36
                        height: 36
                        source: result.model.decoration
                    }
                    Column {
                        anchors { left: icon.right; leftMargin: 14; right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                        Text {
                            width: parent.width
                            text: result.model.display
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            font: Kirigami.Theme.defaultFont
                            color: Kirigami.Theme.textColor
                        }
                        Text {
                            width: parent.width
                            visible: text.length > 0 && text !== result.model.display
                            text: result.model.description ?? ""
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            font: Kirigami.Theme.smallFont
                            color: Kirigami.Theme.disabledTextColor
                        }
                    }
                }
            }
            Text {
                anchors.centerIn: parent
                width: parent.width - 80
                visible: results.count === 0 && !menu.launcher.found.querying
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: i18n("Nothing here is called “%1”. Try fewer letters.", search.text.trim())
                textFormat: Text.PlainText
                font: Kirigami.Theme.defaultFont
                color: Kirigami.Theme.disabledTextColor
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 4
            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 8
                text: user.fullName.length > 0 ? user.fullName : user.loginName
                textFormat: Text.PlainText
                elide: Text.ElideRight
                font: Kirigami.Theme.defaultFont
                color: Kirigami.Theme.disabledTextColor
                KCoreAddons.KUser { id: user }
            }
            Repeater {
                model: menu.launcher.model.systemFavoritesModel
                delegate: T.AbstractButton {
                    id: power
                    required property int index
                    required property var model
                    implicitWidth: 44
                    implicitHeight: 44
                    hoverEnabled: true
                    Accessible.name: model.display
                    T.ToolTip.visible: hovered
                    onClicked: menu.start(menu.launcher.model.systemFavoritesModel, index)
                    Keys.onReturnPressed: clicked()
                    background: Rectangle {
                        radius: height / 2
                        color: Qt.alpha(Kirigami.Theme.textColor, power.down ? 0.16 : power.hovered ? 0.1 : 0)
                        border.width: power.visualFocus ? 2 : 0
                        border.color: Kirigami.Theme.focusColor
                    }
                    contentItem: Item {
                        Kirigami.Icon {
                            anchors.centerIn: parent
                            width: 20
                            height: 20
                            source: power.model.decoration
                            isMask: true
                            color: Kirigami.Theme.textColor
                        }
                    }
                }
            }
        }
    }

    function first() {
        if (searching && results.count > 0) {
            start(results.model, Math.max(results.currentIndex, 0));
        }
    }
    function enter() {
        if (searching) {
            results.forceActiveFocus();
            results.incrementCurrentIndex();
        } else {
            grid.forceActiveFocus();
            grid.currentIndex = 0;
        }
    }
    /// A letter typed anywhere goes to the search field.
    function type(event) {
        if (event.key === Qt.Key_Escape) {
            launcher.expanded = false;
        } else if (event.key === Qt.Key_Backspace) {
            search.forceActiveFocus();
            search.remove(search.length - 1, search.length);
        } else if (event.text.length > 0 && event.text.charCodeAt(0) > 32) {
            search.forceActiveFocus();
            search.insert(search.length, event.text);
        } else {
            event.accepted = false;
            return;
        }
        event.accepted = true;
    }

    component Heading: Text {
        leftPadding: 12
        bottomPadding: 4
        font.family: Kirigami.Theme.defaultFont.family
        font.pointSize: Kirigami.Theme.defaultFont.pointSize
        font.weight: Font.DemiBold
        color: Kirigami.Theme.textColor
    }

    /// The rose bookmark of the active thing.
    component Shiori: Rectangle {
        x: 10
        anchors.verticalCenter: parent.verticalCenter
        width: 4
        height: 20
        radius: 2
        color: "#D96C8A"
    }

    component App: T.AbstractButton {
        id: app
        required property int index
        required property var model
        property var source
        property bool chosen: false
        hoverEnabled: true
        Accessible.name: model.display
        onClicked: menu.start(source, index)

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.RightButton
            onPressed: mouse => {
                if (app.model.favoriteId) {
                    choices.app = app.model.favoriteId;
                    choices.visualParent = app;
                    choices.open(mouse.x, mouse.y);
                }
            }
        }
        background: Rectangle {
            anchors.fill: parent
            anchors.margins: 4
            radius: 20
            color: Qt.alpha(Kirigami.Theme.textColor, app.down ? 0.14 : app.hovered || app.chosen ? 0.08 : 0)
            border.width: app.chosen ? 2 : 0
            border.color: Kirigami.Theme.focusColor
        }
        contentItem: Item {
            Kirigami.Icon {
                id: logo
                anchors.horizontalCenter: parent.horizontalCenter
                y: 14
                width: 56
                height: 56
                source: app.model.decoration
                scale: app.down ? 0.94 : 1
                Behavior on scale { NumberAnimation { duration: Kirigami.Units.shortDuration } }
            }
            Text {
                anchors { top: logo.bottom; topMargin: 6; left: parent.left; right: parent.right; margins: 10 }
                horizontalAlignment: Text.AlignHCenter
                text: app.model.display
                textFormat: Text.PlainText
                elide: Text.ElideRight
                font: Kirigami.Theme.defaultFont
                color: Kirigami.Theme.textColor
            }
        }
    }
}
