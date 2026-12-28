import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid
import org.kde.plasma.private.kicker as Kicker

PlasmoidItem {
    id: home

    readonly property alias model: root
    readonly property alias found: runner
    property var allApps: null

    Plasmoid.icon: "lyfeos"
    toolTipMainText: i18n("Apps")
    toolTipSubText: ""
    hideOnWindowDeactivate: true
    preferredRepresentation: compactRepresentation
    activationTogglesExpanded: true

    compactRepresentation: MouseArea {
        Layout.minimumWidth: height
        Layout.maximumWidth: height
        hoverEnabled: true
        Accessible.name: i18n("Apps")
        Accessible.role: Accessible.Button
        onClicked: home.expanded = !home.expanded

        Kirigami.Icon {
            anchors.centerIn: parent
            width: Math.round(Math.min(parent.width, parent.height) * 0.86)
            height: width
            source: Plasmoid.icon
            scale: parent.pressed ? 0.92 : parent.containsMouse ? 1.06 : 1
            Behavior on scale { NumberAnimation { duration: Kirigami.Units.shortDuration; easing.type: Easing.OutCubic } }
        }
    }

    fullRepresentation: Menu {
        launcher: home
    }

    Kicker.RootModel {
        id: root
        autoPopulate: false
        appletInterface: home
        appNameFormat: 0
        flat: true
        sorted: true
        showSeparators: false
        showTopLevelItems: true
        showAllApps: true
        showAllAppsCategorized: false
        showRecentApps: false
        showRecentDocs: false
        showRecentFolders: false
        showPowerSession: false

        onRefreshed: home.allApps = modelForRow(0)

        Component.onCompleted: {
            favoritesModel.initForClient("org.lyfeos.launcher.pinned-" + Plasmoid.id);
            if (!Plasmoid.configuration.pinnedOnce) {
                favoritesModel.portOldFavorites(["preferred://browser", "applications:org.kde.dolphin.desktop",
                    "applications:steam.desktop", "applications:io.github.kolunmi.Bazaar.desktop",
                    "applications:systemsettings.desktop", "applications:org.kde.konsole.desktop"]);
                Plasmoid.configuration.pinnedOnce = true;
            }
            systemFavoritesModel.favorites = ["lock-screen", "logout", "suspend", "reboot", "shutdown"];
        }
    }

    Kicker.RunnerModel {
        id: runner
        appletInterface: home
        favoritesModel: root.favoritesModel
        mergeResults: true
    }

    Component.onCompleted: root.refresh()
}
