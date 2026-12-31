import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

// The five modes, two extras to try in Gaming, and the Radeon card's limit. Every
// pick counts right away; lyfeos-mode does it and says how things are.
LyfeWindow {
    id: root

    readonly property var modes: [
        { id: "normal", name: "Normal", about: "Everything as usual.", rose: 5 },
        { id: "gaming", name: "Gaming", about: "Messages wait silently, and new files turn up in search later.", rose: 12 },
        { id: "saver", name: "Saver", about: "Uses less power. Programs run slower, and nothing glides or fades.", rose: 2 },
        { id: "minimal", name: "Minimal", about: "Less in the background. " + (is.xfce ? "Nothing glides or fades" : "No gliding, no on-screen keyboard")
            + ", and new files turn up in search later.", rose: 1 },
        { id: "ai", name: "AI", about: "The PC does not go to sleep by itself, so long jobs can finish.", rose: 9 }
    ]

    // How the PC is now, and what was clicked but is not done yet.
    property var is: status()
    property var wanted: []
    property string problem: ""
    readonly property bool busy: wanted.length > 0
    readonly property string mode: wanted.length === 1 && wanted[0] !== "lact" ? wanted[0] : is.mode ?? "normal"
    readonly property bool radeon: is.watts?.length === 2

    function status() { return JSON.parse(pc.ask(["status"]) || "{}"); }
    function on(name) { return wanted[0] === name ? wanted[1] === "on" : is[name] ?? false; }
    function change(what) {
        if (busy)
            return;
        problem = "";
        wanted = what;
        pc.start(what);
    }
    function turn(name) { change([name, on(name) ? "off" : "on"]); }
    Connections {
        target: pc
        function onDone(ok) {
            if (!ok)
                root.problem = root.wanted[0] === "lact" ? "LACT did not install. Is there internet?" : "That did not work, so your PC runs as before.";
            root.is = root.status();
            root.wanted = [];
        }
    }
    // The menu or the terminal may have changed it meanwhile.
    onActiveChanged: if (active && !busy) is = status()
    function show(choice) { view.show(choice); }

    dark: is.look !== "light"
    title: "Performance"
    width: 880
    height: 660
    minimumWidth: 720
    minimumHeight: 480

    component Heading: Words {
        Layout.fillWidth: true
        Layout.topMargin: 20
        font.weight: Font.DemiBold
        font.pixelSize: root.px(18)
        Accessible.role: Accessible.Heading
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Always dark, like the rose's picture. How far it is open goes with the mode.
        Rectangle {
            Layout.fillHeight: true
            implicitWidth: 200
            color: "#17171B"
            Words {
                x: 28
                y: 24
                text: "LyfeOS"
                color: "#F5F5F2"
                font.pixelSize: root.px(20)
                font.weight: Font.DemiBold
            }
            Rose {
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                height: 260
                frame: root.modes.find(m => m.id === root.mode).rose
            }
            Rectangle {
                visible: root.dark
                anchors { top: parent.top; bottom: parent.bottom; right: parent.right }
                width: 1
                color: root.line
            }
        }

        Flickable {
            id: view
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentHeight: page.height + 68
            boundsBehavior: Flickable.StopAtBounds
            T.ScrollBar.vertical: T.ScrollBar {
                policy: T.ScrollBar.AlwaysOn
                visible: view.contentHeight > view.height
                implicitWidth: 6
                contentItem: Rectangle {
                    radius: 3
                    color: parent.pressed || parent.hovered ? root.muted : root.line
                }
            }
            function show(item) {
                const top = item.mapToItem(contentItem, 0, 0).y - 8;
                contentY = Math.max(0, Math.min(contentY, top), top + item.height + 16 - height);
            }

            ColumnLayout {
                id: page
                x: 40
                y: 36
                width: Math.min(view.width - 80, 672)
                spacing: 10

                Words {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 12
                    text: "How should your PC run?"
                    font.pixelSize: root.px(28)
                    font.weight: Font.DemiBold
                    Accessible.role: Accessible.Heading
                }
                Words {
                    Layout.fillWidth: true
                    visible: root.problem.length > 0
                    text: root.problem
                    color: root.danger
                    Accessible.role: Accessible.AlertMessage
                }
                Repeater {
                    model: root.modes
                    Choice {
                        required property var modelData
                        item: modelData
                        round: true
                        on: root.mode === item.id
                        onClicked: if (!on) root.change([item.id])
                    }
                }

                Heading { text: "Try in Gaming"; visible: root.mode === "gaming" }
                Words {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 4
                    visible: root.mode === "gaming"
                    color: root.muted
                    text: "Off, because nobody has measured them on this PC. Keep one only if your games run better with it."
                }
                Choice {
                    visible: root.mode === "gaming"
                    item: ({ id: "full-power", name: "Processor at full power", about: "It never slows down to save power. More heat and noise." })
                    on: root.on("full-power")
                    onClicked: root.turn("full-power")
                }
                Choice {
                    visible: root.mode === "gaming"
                    item: ({ id: "scheduler", name: "Game first", about: !root.busy && root.is.scheduler && !root.is.scheduled
                        ? "This did not start, so Linux shares the processor as usual."
                        : "Shares the processor so that a game waits less (scx_lavd)." })
                    on: root.on("scheduler")
                    onClicked: root.turn("scheduler")
                }

                Heading { text: "Radeon card"; visible: root.radeon }
                Choice {
                    visible: root.radeon
                    enabled: !root.is.lactd
                    item: ({ id: "cooler", name: "Cooler and quieter", about: root.is.lactd
                        ? "LACT looks after your card now. Set the power limit there."
                        : `The card takes at most ${root.is.watts?.[0]} W instead of ${root.is.watts?.[1]} W. Heavy games may run a little slower.` })
                    on: root.on("cooler")
                    onClicked: root.turn("cooler")
                }
                RowLayout {
                    visible: root.radeon
                    Layout.topMargin: 6
                    spacing: 16
                    Words {
                        Layout.fillWidth: true
                        color: root.muted
                        text: "For the fan and the voltage there is LACT, made by others. Take small steps: too far can crash the PC."
                    }
                    Push {
                        text: root.wanted[0] === "lact" ? "Getting it…" : root.is.lact ? "Open LACT" : "Get LACT"
                        onClicked: root.is.lact ? pc.openApp("io.github.ilya_zlobintsev.LACT") : root.change(["lact"])
                    }
                }
            }
        }
    }
}
