import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import QtQuick.Window
import org.kde.kirigami as Kirigami

// The first questions of a new PC, one page at a time, in the look of the
// installer: the steps and the rose at the left, one column at the right.
Window {
    id: root

    readonly property var browsers: [
        { id: "com.brave.Browser", name: "Brave", about: "Blocks ads and trackers by itself.", tag: "Suggested" },
        { id: "org.mozilla.firefox", name: "Firefox", about: "Made by a non-profit, with its own engine." },
        { id: "com.vivaldi.Vivaldi", name: "Vivaldi", about: "Nearly everything in it can be changed." },
        { id: "app.zen_browser.zen", name: "Zen", about: "Built on Firefox, with the tabs at the side." }
    ]
    readonly property var launchers: [
        { id: "steam", name: "Steam", about: "Open it from the bar and sign in.", here: true },
        { id: "lutris", name: "Lutris", about: "Battle.net, EA, Ubisoft and older games.", here: true },
        { id: "com.heroicgameslauncher.hgl", name: "Heroic", about: "Epic Games, GOG and Amazon." }
    ]
    readonly property var tools: [
        { id: "visual-studio-code-linux", brew: "ublue-os/tap/visual-studio-code-linux", name: "Visual Studio Code", about: "The editor most people use." },
        { id: "node", name: "Node.js", about: "Runs JavaScript, with npm." },
        { id: "claude-code", name: "Claude Code", about: "Type claude in the terminal." },
        { id: "codex", name: "Codex", about: "Type codex in the terminal." },
        { id: "mistral-vibe", name: "Mistral Vibe", about: "Type vibe in the terminal." },
        { id: "gh", name: "GitHub CLI", about: "Type gh in the terminal." }
    ]

    readonly property var steps: [
        { page: look, name: "Look" },
        { page: browserPage, name: "Browser" },
        { page: gamesPage, name: "Games" },
        { page: codePage, name: "Coding" }
    ].concat(pc.canMoveIn ? [{ page: movePage, name: "From Windows" }] : [], [{ page: setupPage, name: "Set up" }])
    property int step: 0
    readonly property bool last: step === steps.length - 1

    property bool dark: pc.ask(["look"]) !== "light"
    readonly property var installed: pc.ask(["installed"]).split("\n")
    property string browser: browsers.some(b => installed.includes(b.id)) ? "" : browsers[0].id
    property var ticked: ({})

    // What the last page does, from the first to the last.
    property var jobs: []
    property int job: -1
    readonly property bool busy: job >= 0
    readonly property bool finished: jobs.length > 0 && jobs.every(j => j.state === "done")
    readonly property bool failed: !busy && jobs.some(j => j.state === "failed")
    property real part: 0
    property bool offline: false
    property bool stopped: false

    function go(to) {
        if (busy || to < 0 || to >= steps.length)
            return;
        step = to;
        if (last)
            jobs = plan();
        next.forceActiveFocus();
    }
    function plan() {
        const all = browsers.filter(b => b.id === browser).map(b => ({ what: "browser", name: b.name, id: b.id }))
            .concat(launchers.filter(l => ticked[l.id]).map(l => ({ what: "app", name: l.name, id: l.id })),
                    tools.filter(t => ticked[t.id]).map(t => ({ what: "tool", name: t.name, id: t.brew ?? t.id })));
        const done = jobs.filter(j => j.state === "done").map(j => j.id);
        return all.map(j => Object.assign(j, { state: done.includes(j.id) ? "done" : "waiting" }));
    }
    function mark(n, state) {
        jobs = jobs.map((j, i) => i === n ? Object.assign({}, j, { state: state }) : j);
    }
    function run() {
        offline = stopped = false;
        jobs = jobs.map(j => j.state === "done" ? j : Object.assign({}, j, { state: "waiting" }));
        nextJob();
    }
    function nextJob() {
        part = 0;
        job = stopped || offline ? -1 : jobs.findIndex(j => j.state === "waiting");
        if (job >= 0) {
            mark(job, "busy");
            pc.start([jobs[job].what, jobs[job].id]);
        } else {
            next.forceActiveFocus();
            if (visibility === Window.Minimized)
                alert(0);
        }
    }

    Connections {
        target: pc
        // "Installing 2/5… ███ 47%  25.2 MB/s"
        function onSaid(line) {
            const of = line.match(/(\d+)\/(\d+)…/);
            const percent = line.match(/(\d+)%/);
            if (percent)
                root.part = Math.max(root.part, of ? (of[1] - 1 + percent[1] / 100) / of[2] : percent[1] / 100);
        }
        function onDone(ok) {
            if (!ok && !root.stopped)
                root.offline = pc.ask(["online"]) !== "yes";
            root.mark(root.job, ok ? "done" : root.stopped ? "waiting" : "failed");
            root.nextJob();
        }
    }

    onClosing: close => {
        if (busy) {
            close.accepted = false;
            showMinimized();
        }
    }

    title: "Welcome"
    width: 960
    height: 640
    minimumWidth: 820
    minimumHeight: 560
    // KDE puts it in the middle by itself, XFCE does not.
    x: Screen.virtualX + (Screen.width - width) / 2
    y: Screen.virtualY + (Screen.height - height) / 3
    visible: true
    color: paper
    Component.onCompleted: next.forceActiveFocus()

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

    component Words: Text {
        color: root.ink
        font.family: "Inter"
        font.pixelSize: root.px(15)
        wrapMode: Text.WordWrap
        textFormat: Text.PlainText
        lineHeight: 1.2
    }

    component Ring: Rectangle {
        required property Item around
        anchors.fill: around
        anchors.margins: -4
        radius: around.background.radius + 4
        color: "transparent"
        border { width: 2; color: root.link }
        visible: around.visualFocus
    }

    component Push: T.Button {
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

    // A row to pick: one of them (round) or as many as wanted (a tick).
    component Choice: T.AbstractButton {
        id: choice
        required property var item
        property bool on: false
        property bool round: false
        readonly property bool here: item.here ?? root.installed.includes(item.id)
        enabled: !here
        Layout.fillWidth: true
        Layout.fillHeight: true
        padding: 16
        implicitHeight: words.implicitHeight + 28
        onVisualFocusChanged: if (visualFocus) view.show(this)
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

    component Tick: Canvas {
        property color color
        anchors.fill: parent
        onColorChanged: requestPaint()
        onPaint: {
            const c = getContext("2d");
            c.reset();
            c.strokeStyle = color;
            c.lineWidth = 2;
            c.lineCap = c.lineJoin = "round";
            c.moveTo(width * 0.26, height * 0.52);
            c.lineTo(width * 0.44, height * 0.7);
            c.lineTo(width * 0.75, height * 0.32);
            c.stroke();
        }
    }

    component Page: ColumnLayout {
        property string heading
        property string about
        spacing: 12
        Words {
            Layout.fillWidth: true
            text: parent.heading
            font.pixelSize: root.px(28)
            font.weight: Font.DemiBold
            Accessible.role: Accessible.Heading
        }
        Words {
            Layout.fillWidth: true
            Layout.bottomMargin: 12
            text: parent.about
            visible: text.length > 0
            color: root.muted
        }
    }

    Component {
        id: look
        Page {
            heading: "Dark or light?"
            about: "The whole desktop changes right away. You can switch later in Settings."
            RowLayout {
                spacing: 16
                Repeater {
                    model: [{ name: "Dark", theme: "org.lyfeos.desktop" }, { name: "Light", theme: "org.lyfeos.light.desktop" }]
                    T.AbstractButton {
                        id: shade
                        required property var modelData
                        readonly property bool on: root.dark === (modelData.name === "Dark")
                        Layout.fillWidth: true
                        padding: 8
                        implicitHeight: contentItem.implicitHeight + 16
                        Accessible.role: Accessible.RadioButton
                        Accessible.name: modelData.name
                        Accessible.checkable: true
                        Accessible.checked: on
                        onClicked: if (!on) {
                            root.dark = !root.dark;
                            pc.look(root.dark ? "dark" : "light");
                        }
                        contentItem: ColumnLayout {
                            spacing: 8
                            Image {
                                Layout.fillWidth: true
                                Layout.preferredHeight: width * 676 / 1200
                                source: "file:///usr/share/plasma/look-and-feel/" + shade.modelData.theme + "/contents/previews/preview.png"
                                mipmap: true
                            }
                            Words {
                                Layout.leftMargin: 8
                                Layout.bottomMargin: 4
                                text: shade.modelData.name
                                font.weight: Font.DemiBold
                            }
                        }
                        background: Rectangle {
                            radius: 16
                            color: shade.hovered ? root.raised : root.surface
                            border { width: shade.on ? 2 : 1; color: shade.on ? root.link : root.line }
                        }
                        Ring { around: shade }
                    }
                }
            }
        }
    }

    Component {
        id: browserPage
        Page {
            heading: "Which browser do you want?"
            about: "Every link opens in the one you pick. You can add others later from the app store."
            Repeater {
                model: root.browsers
                Choice {
                    required property var modelData
                    item: modelData
                    round: true
                    on: root.browser === item.id
                    onClicked: root.browser = item.id
                }
            }
        }
    }

    Component {
        id: gamesPage
        Page {
            heading: "Where are your games?"
            about: "Steam and Lutris came with LyfeOS. Tick Heroic if you have games there."
            Repeater { model: root.launchers; Ticked {} }
        }
    }

    Component {
        id: codePage
        Page {
            heading: "Do you write code?"
            about: "Tick what you use. Git is already here. If you don't code, skip this."
            GridLayout {
                columns: 2
                uniformCellWidths: true
                rowSpacing: 12
                columnSpacing: 12
                Repeater { model: root.tools; Ticked {} }
            }
        }
    }
    component Ticked: Choice {
        required property var modelData
        item: modelData
        on: root.ticked[item.id] ?? false
        onClicked: root.ticked = Object.assign({}, root.ticked, { [item.id]: !on })
    }

    Component {
        id: movePage
        Page {
            heading: "Bring your things from Windows?"
            about: "It copies files from a Windows drive in this PC. Nothing on that drive changes, and you can do it later from the menu."
            Push { text: "Bring my files"; onClicked: pc.moveIn() }
        }
    }

    Component {
        id: setupPage
        Page {
            heading: root.finished ? "Your PC is ready"
                   : root.busy ? "Setting up"
                   : root.failed ? "Not everything worked"
                   : root.jobs.length ? "Ready to set up" : "Nothing to add"
            about: root.finished ? "Everything is in the menu. This screen is there too, under Welcome."
                 : root.busy ? "You can use the PC meanwhile. Closing this window only makes it small."
                 : root.failed && root.offline ? "There is no internet. Connect at the right of the bar, then try again."
                 : root.failed ? "What has a red mark did not install. Try again, or get it later from the app store."
                 : root.jobs.length ? "This downloads what you picked." : "Go back to pick something, or start using your PC."
            Rectangle {
                Layout.fillWidth: true
                visible: root.jobs.length > 0
                implicitHeight: list.implicitHeight + 24
                radius: 16
                color: root.surface
                border { width: 1; color: root.line }
                ColumnLayout {
                    id: list
                    anchors { fill: parent; margins: 12; leftMargin: 20; rightMargin: 20 }
                    spacing: 0
                    Repeater {
                        model: root.jobs.length
                        RowLayout {
                            id: row
                            required property int index
                            readonly property var it: root.jobs[index] ?? { name: "", state: "" }
                            readonly property bool now: it.state === "busy"
                            Layout.preferredHeight: root.px(36)
                            spacing: 14
                            Item {
                                implicitWidth: 20
                                implicitHeight: 20
                                Tick { visible: row.it.state === "done"; color: root.good }
                                Rectangle {
                                    visible: row.it.state !== "done"
                                    anchors.centerIn: parent
                                    width: 8
                                    height: 8
                                    radius: 4
                                    color: row.it.state === "failed" ? root.danger : row.now ? root.rose : root.line
                                    SequentialAnimation on opacity {
                                        running: row.now && root.quick > 0
                                        loops: Animation.Infinite
                                        onStopped: parent.opacity = 1
                                        NumberAnimation { to: 0.3; duration: 700 }
                                        NumberAnimation { to: 1; duration: 700 }
                                    }
                                }
                            }
                            Words { text: row.it.name; font.weight: row.now ? Font.DemiBold : Font.Normal }
                            Words {
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignRight
                                color: row.it.state === "failed" ? root.danger : root.muted
                                font.pixelSize: root.px(14)
                                text: ({ done: "Installed", failed: "Did not install" })[row.it.state]
                                    ?? (!row.now ? "" : root.part > 0 ? Math.floor(root.part * 100) + "%" : "Getting it…")
                            }
                        }
                    }
                }
            }
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Always dark, like the rose's picture.
        Rectangle {
            Layout.fillHeight: true
            implicitWidth: 240
            color: "#17171B"

            // It opens with every step, and fully when all is done.
            Item {
                id: bloom
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                height: Math.min(300, parent.height - path.height - path.y - 16)
                clip: true
                property int frame: root.finished ? 12 : 1 + Math.round(root.step * 8 / (root.steps.length - 1))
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

            Words {
                x: 28
                y: 24
                text: "LyfeOS"
                color: "#F5F5F2"
                font.pixelSize: root.px(20)
                font.weight: Font.DemiBold
            }

            Column {
                id: path
                y: 80
                anchors { left: parent.left; right: parent.right; margins: 12 }
                spacing: 2
                Repeater {
                    model: root.steps
                    T.AbstractButton {
                        id: place
                        required property var modelData
                        required property int index
                        readonly property bool current: index === root.step
                        width: parent.width
                        height: root.px(40)
                        enabled: !root.busy
                        Accessible.name: modelData.name
                        Accessible.selected: current
                        onClicked: root.go(index)
                        contentItem: Item {
                            // The bookmark marks this page, a tick the ones before.
                            Canvas {
                                visible: place.current
                                x: 16
                                anchors.verticalCenter: parent.verticalCenter
                                width: 8
                                height: 20
                                onPaint: {
                                    const c = getContext("2d");
                                    c.fillStyle = root.rose;
                                    c.moveTo(0, 0);
                                    c.lineTo(8, 0);
                                    c.lineTo(8, 20);
                                    c.lineTo(4, 15.6);
                                    c.lineTo(0, 20);
                                    c.fill();
                                }
                            }
                            Item {
                                visible: place.index < root.step
                                x: 12
                                anchors.verticalCenter: parent.verticalCenter
                                width: 16
                                height: 16
                                Tick { color: "#A6ADBD" }
                            }
                            Words {
                                x: 40
                                anchors.verticalCenter: parent.verticalCenter
                                text: place.modelData.name
                                color: place.index <= root.step ? "#F5F5F2" : "#A6ADBD"
                                font.weight: place.current ? Font.DemiBold : Font.Normal
                            }
                        }
                        background: Rectangle {
                            radius: 12
                            color: place.current ? "#2E2E36" : place.hovered ? "#232329" : "transparent"
                            border { width: place.visualFocus ? 2 : 0; color: "#A6C9F5" }
                        }
                    }
                }
            }

            Rectangle {
                visible: root.dark
                anchors { top: parent.top; bottom: parent.bottom; right: parent.right }
                width: 1
                color: root.line
            }
        }

        ColumnLayout {
            Layout.margins: 40
            Layout.topMargin: 36
            Layout.bottomMargin: 28
            spacing: 24

            Flickable {
                id: view
                Layout.fillWidth: true
                Layout.fillHeight: true
                // Room for the ring around what has the focus.
                Layout.margins: -8
                leftMargin: 8
                rightMargin: 8
                topMargin: 8
                bottomMargin: 8
                clip: true
                contentWidth: width - 16
                contentHeight: page.height
                boundsBehavior: Flickable.StopAtBounds
                function show(item) {
                    const top = item.mapToItem(contentItem, 0, 0).y - 8;
                    contentY = Math.max(Math.min(contentY, top), top + item.height + 16 - height);
                }
                Loader {
                    id: page
                    width: Math.min(parent.width, 672)
                    sourceComponent: root.steps[root.step].page
                    onLoaded: {
                        view.contentY = -8;
                        arrive.restart();
                    }
                    NumberAnimation on opacity { id: arrive; from: 0; to: 1; duration: root.quick }
                }
            }

            RowLayout {
                Layout.maximumWidth: 672
                spacing: 12
                Push {
                    text: "Back"
                    visible: root.step > 0 && !root.busy && !root.finished
                    onClicked: root.go(root.step - 1)
                }
                Push {
                    id: next
                    readonly property bool start: root.last && root.jobs.length > 0 && !root.finished
                    main: true
                    visible: !root.busy
                    text: !root.last ? "Next" : !start ? "Done" : root.failed ? "Try again" : "Set up"
                    onClicked: !root.last ? root.go(root.step + 1) : start ? root.run() : root.close()
                }
                Push {
                    text: "Stop"
                    visible: root.busy
                    onClicked: {
                        root.stopped = true;
                        pc.stop();
                    }
                }
                Item { Layout.fillWidth: true }
                Push {
                    text: root.last ? "Not now" : "Skip"
                    quiet: true
                    visible: root.last ? next.start && !root.busy : root.step > 0
                    onClicked: {
                        const at = root.steps[root.step].page;
                        if (at === browserPage)
                            root.browser = "";
                        else if (at === gamesPage || at === codePage) {
                            const kept = Object.assign({}, root.ticked);
                            for (const item of at === gamesPage ? root.launchers : root.tools)
                                delete kept[item.id];
                            root.ticked = kept;
                        }
                        root.last ? root.close() : root.go(root.step + 1);
                    }
                }
            }
        }
    }
}
