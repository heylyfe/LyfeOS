import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import QtQuick.Window
import org.kde.kirigami as Kirigami

// The first questions of a new PC, one page at a time, in the look of the
// installer: the steps and the rose at the left, one column at the right.
Window {
    id: root

    // Names with dots are apps from Flathub. "tool" is a name in Homebrew.
    readonly property var browsers: [
        { id: "com.brave.Browser", name: "Brave", about: "Blocks ads and trackers by itself.", tag: "Suggested" },
        { id: "org.mozilla.firefox", name: "Firefox", about: "Made by a non-profit." },
        { id: "io.gitlab.librewolf-community", name: "LibreWolf", about: "Firefox, set up to be private." },
        { id: "app.zen_browser.zen", name: "Zen", about: "Firefox, with tabs at the side." },
        { id: "com.vivaldi.Vivaldi", name: "Vivaldi", about: "Nearly all of it can be changed." },
        { id: "com.google.Chrome", name: "Chrome", about: "Syncs with your Google account." },
        { id: "com.microsoft.Edge", name: "Edge", about: "The one from Windows." },
        { id: "com.opera.Opera", name: "Opera", about: "Chats and music in a side bar." },
        { id: "com.opera.opera-gx", name: "Opera GX", about: "Opera, with a limit on memory." },
        { id: "net.mullvad.MullvadBrowser", name: "Mullvad Browser", about: "Hard to track, forgets each visit." }
    ]
    readonly property var games: [
        { title: "Game stores", items: [
            { id: "steam", name: "Steam", about: "Open it from the bar and sign in.", here: true },
            { id: "lutris", name: "Lutris", about: "Battle.net, EA and Ubisoft.", here: true },
            { id: "com.heroicgameslauncher.hgl", name: "Heroic", about: "Epic Games, GOG and Amazon." },
            { id: "org.prismlauncher.PrismLauncher", name: "Prism Launcher", about: "Minecraft, with mods." },
            { id: "org.vinegarhq.Sober", name: "Sober", about: "Plays Roblox. Not made by Roblox." },
            { id: "org.libretro.RetroArch", name: "RetroArch", about: "Games of old consoles." }
        ] },
        { title: "Play from another PC, and extras", items: [
            { id: "com.moonlight_stream.Moonlight", name: "Moonlight", about: "Streams games from your other PC." },
            { id: "com.parsecgaming.parsec", name: "Parsec", about: "Play together on one PC, from afar." },
            { id: "com.vysp3r.ProtonPlus", name: "ProtonPlus", about: "More Proton versions for Steam." },
            { id: "com.usebottles.bottles", name: "Bottles", about: "Windows programs, each in its own box." }
        ] }
    ]
    readonly property var apps: [
        { title: "Chat and mail", items: [
            { id: "com.discordapp.Discord", name: "Discord", about: "Voice, chat and servers." },
            { id: "com.rtosta.zapzap", name: "WhatsApp", about: "With ZapZap, made by fans." },
            { id: "org.telegram.desktop", name: "Telegram", about: "Chats on every device." },
            { id: "org.signal.Signal", name: "Signal", about: "Private chats and calls." },
            { id: "com.slack.Slack", name: "Slack", about: "Chat for work." },
            { id: "com.github.IsmaelMartinez.teams_for_linux", name: "Teams", about: "Microsoft Teams, made by fans." },
            { id: "us.zoom.Zoom", name: "Zoom", about: "Video calls." },
            { id: "org.mozilla.thunderbird", name: "Thunderbird", about: "Mail and calendar." }
        ] },
        { title: "Music and video", items: [
            { id: "org.videolan.VLC", name: "VLC", about: "Plays nearly any file." },
            { id: "com.spotify.Client", name: "Spotify", about: "Music and podcasts." },
            { id: "org.strawberrymusicplayer.strawberry", name: "Strawberry", about: "Your own music files." },
            { id: "com.stremio.Stremio", name: "Stremio", about: "Films and series in one place." },
            { id: "com.obsproject.Studio", name: "OBS Studio", about: "Records and streams your screen." },
            { id: "org.audacityteam.Audacity", name: "Audacity", about: "Records and cuts sound." },
            { id: "org.kde.kdenlive", name: "Kdenlive", about: "Edits video, with many tracks." },
            { id: "org.shotcut.Shotcut", name: "Shotcut", about: "Edits video, simpler." },
            { id: "fr.handbrake.ghb", name: "HandBrake", about: "Makes videos smaller." }
        ] },
        { title: "Pictures and 3D", items: [
            { id: "org.gimp.GIMP", name: "GIMP", about: "Edits photos, like Photoshop." },
            { id: "org.kde.krita", name: "Krita", about: "Drawing and painting." },
            { id: "com.github.PintaProject.Pinta", name: "Pinta", about: "Simple, like Paint.NET." },
            { id: "org.inkscape.Inkscape", name: "Inkscape", about: "Logos and other vector art." },
            { id: "org.darktable.Darktable", name: "darktable", about: "Raw photos, like Lightroom." },
            { id: "org.blender.Blender", name: "Blender", about: "3D models and films." },
            { id: "org.freecad.FreeCAD", name: "FreeCAD", about: "Designs real parts." },
            { id: "com.bambulab.BambuStudio", name: "Bambu Studio", about: "For Bambu Lab 3D printers." },
            { id: "com.prusa3d.PrusaSlicer", name: "PrusaSlicer", about: "For most 3D printers." }
        ] },
        { title: "Notes and documents", items: [
            { id: "md.obsidian.Obsidian", name: "Obsidian", about: "Notes that link to each other." },
            { id: "org.libreoffice.LibreOffice", name: "LibreOffice", about: "Text, sheets and slides." },
            { id: "org.onlyoffice.desktopeditors", name: "ONLYOFFICE", about: "Looks most like Microsoft Office." },
            { id: "com.notion.app.desktop.notion", name: "Notion", about: "Notes and plans, online." },
            { id: "net.cozic.joplin_desktop", name: "Joplin", about: "Notes that sync your way." },
            { id: "com.jgraph.drawio.desktop", name: "draw.io", about: "Diagrams." },
            { id: "com.calibre_ebook.calibre", name: "calibre", about: "Your e-books." },
            { id: "org.geogebra.GeoGebra", name: "GeoGebra", about: "Maths and graphs." }
        ] },
        { title: "Passwords, files and more", items: [
            { id: "com.bitwarden.desktop", name: "Bitwarden", about: "Passwords on every device." },
            { id: "org.keepassxc.KeePassXC", name: "KeePassXC", about: "Passwords in a file of yours." },
            { id: "me.proton.Pass", name: "Proton Pass", about: "Passwords and hidden mail names." },
            { id: "com.protonvpn.www", name: "Proton VPN", about: "Hides where you are." },
            { id: "org.qbittorrent.qBittorrent", name: "qBittorrent", about: "Torrents, without ads." },
            { id: "org.localsend.localsend_app", name: "LocalSend", about: "Sends files to a phone nearby." },
            { id: "com.dropbox.Client", name: "Dropbox", about: "Your Dropbox folder." },
            { id: "io.github.peazip.PeaZip", name: "PeaZip", about: "Opens zip, rar and 7z." },
            { id: "com.rustdesk.RustDesk", name: "RustDesk", about: "Use or fix a PC from afar." },
            { id: "com.anydesk.Anydesk", name: "AnyDesk", about: "The same, if a helper asks for it." },
            { id: "com.google.EarthPro", name: "Google Earth", about: "The whole world in 3D." },
            { id: "org.gnome.Boxes", name: "Boxes", about: "Tries other systems in a window." }
        ] }
    ]
    readonly property var coding: [
        { title: "Editors", items: [
            { id: "visual-studio-code-linux", name: "Visual Studio Code", about: "The editor most people use.", tool: "ublue-os/tap/visual-studio-code-linux" },
            { id: "grok-build-app", name: "Cursor", about: "Called Grok Build in the menu.", tool: "grok-build-app" },
            { id: "dev.zed.Zed", name: "Zed", about: "Small and very fast." },
            { id: "com.sublimehq.SublimeText", name: "Sublime Text", about: "Light, opens huge files." },
            { id: "jetbrains-toolbox", name: "JetBrains Toolbox", about: "Run jetbrains-toolbox once.", tool: "jetbrains-toolbox" }
        ] },
        { title: "Languages and tools", items: [
            { id: "node", name: "Node.js", about: "Runs JavaScript, with npm.", tool: "node" },
            { id: "uv", name: "Python with uv", about: "Type uv in the terminal.", tool: "uv" },
            { id: "gh", name: "GitHub CLI", about: "Type gh in the terminal.", tool: "gh" },
            { id: "io.dbeaver.DBeaverCommunity", name: "DBeaver", about: "Looks into databases." },
            { id: "org.filezillaproject.Filezilla", name: "FileZilla", about: "Files on a server." },
            { id: "org.wireshark.Wireshark", name: "Wireshark", about: "Reads saved network traffic." }
        ] },
        { title: "Make games and gadgets", items: [
            { id: "org.godotengine.Godot", name: "Godot", about: "Makes 2D and 3D games." },
            { id: "com.unity.UnityHub", name: "Unity Hub", about: "Installs Unity." },
            { id: "cc.arduino.IDE2", name: "Arduino", about: "Programs small boards." }
        ] }
    ]
    readonly property var ai: [
        { title: "Helpers that write code", items: [
            { id: "t3-code", name: "T3 Code", about: "A window for Codex, Claude Code…", tool: "t3-code" },
            { id: "claude-code", name: "Claude Code", about: "Type claude in the terminal.", tool: "claude-code" },
            { id: "codex", name: "Codex", about: "Type codex in the terminal.", tool: "codex" },
            { id: "mistral-vibe", name: "Mistral Vibe", about: "Type vibe in the terminal.", tool: "mistral-vibe" },
            { id: "opencode", name: "OpenCode", about: "Type opencode in the terminal.", tool: "opencode" }
        ] },
        { title: "AI that runs on this PC", items: [
            { id: "unsloth", name: "Unsloth", about: "Runs models, and trains your own.", tool: "unsloth" },
            { id: "llama.cpp", name: "llama.cpp", about: "Type llama in the terminal.", tool: "llama.cpp" },
            { id: "comfyui", name: "ComfyUI", about: "Makes pictures and video.", tool: "comfyui" },
            { id: "com.openwebui.open-webui", name: "Open WebUI", about: "A chat window for your own models." },
            { id: "ai.lmstudio.lm-studio", name: "LM Studio", about: "Find a model and chat with it." },
            { id: "ai.jan.Jan", name: "Jan", about: "Like ChatGPT, but on your PC." }
        ] }
    ]

    readonly property var steps: [
        { page: look, name: "Look" },
        { page: browserPage, name: "Browser" },
        { page: gamesPage, name: "Games", groups: games },
        { page: appsPage, name: "Apps", groups: apps },
        { page: codePage, name: "Coding", groups: coding },
        { page: aiPage, name: "AI", groups: ai }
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
    function itemsOf(step) { return [].concat(...(step.groups ?? []).map(g => g.items)); }
    function plan() {
        const all = browsers.filter(b => b.id === browser).map(b => ({ what: "browser", name: b.name, id: b.id }))
            .concat([].concat(...steps.map(itemsOf)).filter(i => ticked[i.id])
                         .map(i => ({ what: i.tool ? "tool" : "app", name: i.name, id: i.tool ?? i.id })));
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
        // "Installing 2/5… ███ 47%  25.2 MB/s", or curl's "###  47.3%"
        function onSaid(line) {
            const of = line.match(/(\d+)\/(\d+)…/);
            const percent = line.match(/(\d+)(?:\.\d+)?%/);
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
        topPadding: 13
        bottomPadding: 13
        implicitHeight: words.implicitHeight + 26
        onVisualFocusChanged: if (visualFocus) view.show(this)
        // Space ticks, Enter goes on.
        Keys.onReturnPressed: next.click()
        Keys.onEnterPressed: next.click()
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
                        Keys.onReturnPressed: next.click()
                        Keys.onEnterPressed: next.click()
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
            Pair {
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
    }

    Component {
        id: gamesPage
        Picks {
            heading: "Where are your games?"
            about: "Steam and Lutris came with LyfeOS. Tick what else you play with."
            groups: root.games
        }
    }
    Component {
        id: appsPage
        Picks {
            heading: "Which apps do you want?"
            about: "Tick as many as you like. They install together at the end."
            groups: root.apps
        }
    }
    Component {
        id: codePage
        Picks {
            heading: "Do you write code?"
            about: "Tick what you use. Git is already here. If you don't code, skip this."
            groups: root.coding
        }
    }
    Component {
        id: aiPage
        Picks {
            heading: "Do you want AI tools?"
            about: "The helpers need an account. What runs on this PC works offline, but each model is a download of several GB."
            groups: root.ai
        }
    }

    component Pair: GridLayout {
        columns: 2
        uniformCellWidths: true
        rowSpacing: 10
        columnSpacing: 12
    }
    component Picks: Page {
        property var groups
        Repeater {
            model: parent.groups
            ColumnLayout {
                required property var modelData
                Layout.bottomMargin: 16
                spacing: 12
                Words {
                    text: parent.modelData.title
                    font.weight: Font.DemiBold
                    Accessible.role: Accessible.Heading
                }
                Pair { Repeater { model: modelData.items; Ticked {} } }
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
                            onNowChanged: if (now) view.show(this)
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
                Layout.rightMargin: -24
                leftMargin: 8
                rightMargin: 24
                topMargin: 8
                bottomMargin: 8
                clip: true
                contentWidth: width - 32
                contentHeight: page.height
                boundsBehavior: Flickable.StopAtBounds
                T.ScrollBar.vertical: T.ScrollBar {
                    policy: T.ScrollBar.AlwaysOn
                    visible: view.contentHeight + 16 > view.height
                    implicitWidth: 6
                    contentItem: Rectangle {
                        radius: 3
                        color: parent.pressed || parent.hovered ? root.muted : root.line
                    }
                }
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
                        const at = root.steps[root.step];
                        if (at.page === browserPage)
                            root.browser = "";
                        const kept = Object.assign({}, root.ticked);
                        for (const item of root.itemsOf(at))
                            delete kept[item.id];
                        root.ticked = kept;
                        root.last ? root.close() : root.go(root.step + 1);
                    }
                }
            }
        }
    }
}
