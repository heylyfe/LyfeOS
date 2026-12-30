// Keeps JARVIS running in the background and shows its pill. Two programs of
// JARVIS do the work: jarvis-settings (the engine, and what its window shows)
// and jarvis-host (the microphone, the answers and the voice). This one starts
// them, passes the talk key on, and draws what jarvis-host prints.
#include <QDBusConnection>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickWindow>
#include <QRegularExpression>
#include <QSocketNotifier>
#include <QTimer>

#include <csignal>
#include <functional>
#include <sys/prctl.h>
#include <unistd.h>

const QString HERE = QStringLiteral("/usr/lib/lyfeos-jarvis/");
const QString SERVER = QStringLiteral("http://127.0.0.1:5199/api/");
const QString BUS = QStringLiteral("org.lyfeos.Jarvis");

class Jarvis : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.lyfeos.Jarvis")
    Q_PROPERTY(QString state MEMBER state NOTIFY changed)
    Q_PROPERTY(QString message MEMBER message NOTIFY changed)
    Q_PROPERTY(QString heard MEMBER heard NOTIFY changed)
    Q_PROPERTY(QString answer MEMBER answer NOTIFY changed)
    Q_PROPERTY(QString guest MEMBER guest NOTIFY changed)
    Q_PROPERTY(bool dimmed MEMBER dimmed NOTIFY changed)

public:
    Jarvis() {
        for (QProcess *one : {&server, &host})
            one->setChildProcessModifier([] { prctl(PR_SET_PDEATHSIG, SIGTERM); });
        server.setProcessChannelMode(QProcess::ForwardedChannels);
        connect(&host, &QProcess::readyReadStandardOutput, this, [this] {
            while (host.canReadLine())
                said(QString::fromUtf8(host.readLine()).chopped(1));
        });
        connect(&host, &QProcess::readyReadStandardError, this, [this] {
            const QByteArray text = host.readAllStandardError();
            fwrite(text.constData(), 1, text.size(), stderr);
            trouble = (trouble + text).right(4000);
            noModel = noModel || text.contains("No language model is set");
        });
        connect(&host, &QProcess::finished, this, [this](int code) {
            open = false;
            if (stopping)
                return;
            // Its last line says why, such as that there is no microphone.
            const QString why = QString::fromUtf8(trouble.trimmed().split('\n').last());
            show(QStringLiteral("Error"), code ? why.section(QStringLiteral("jarvis-host: "), -1) : QStringLiteral("JARVIS stopped"));
            QTimer::singleShot(8000, this, [this] { if (host.state() == QProcess::NotRunning) show(QStringLiteral("Hidden")); });
        });
        connect(&server, &QProcess::finished, this, [this](int code) {
            // Without code: another JARVIS of this person has the port, so use that one.
            if (code && !stopping)
                QCoreApplication::exit(1);
        });
        server.start(HERE + QStringLiteral("jarvis-settings"), {QStringLiteral("--background")});
        begin(100);
    }

    ~Jarvis() override {
        stopping = true;
        for (QProcess *one : {&host, &server})
            one->terminate();
        host.waitForFinished(3000);
        server.waitForFinished(8000);   // It ends the engine first.
    }

public Q_SLOTS:
    // The talk key: press it, speak, and the microphone closes at the pause.
    // Pressed again before that, it closes at once.
    Q_SCRIPTABLE void Talk() {
        ask(QStringLiteral("state"), false, [this](const QJsonObject &now) {
            if (now[QStringLiteral("setup")][QStringLiteral("needed")].toBool(true)) {
                show(QStringLiteral("Error"), QStringLiteral("Set JARVIS up first, in the window that opens"));
                QTimer::singleShot(6000, this, [this] { show(QStringLiteral("Hidden")); });
                QProcess::startDetached(QStringLiteral("/usr/bin/lyfeos-jarvis"));
                return;
            }
            const QString engine = now[QStringLiteral("engine")][QStringLiteral("state")].toString();
            const bool runs = engine == QStringLiteral("running");
            if (!runs)
                ask(QStringLiteral("engine/start"), true);
            // It looks for a model only when it starts.
            if (noModel && runs && host.state() != QProcess::NotRunning) {
                stopping = true;
                host.kill();
                host.waitForFinished(3000);
                stopping = false;
            }
            startHost();
            press();
        }, [] { QCoreApplication::exit(1); });      // systemd starts all of it again.
    }

Q_SIGNALS:
    void changed();
    void answered();

private:
    void begin(int tries) {
        ask(QStringLiteral("state"), false, [this](const QJsonObject &now) {
            // From here `busctl` and the menu find JARVIS: nobody comes too early.
            if (!QDBusConnection::sessionBus().registerObject(QStringLiteral("/"), this, QDBusConnection::ExportScriptableSlots)
                || !QDBusConnection::sessionBus().registerService(BUS))
                return QCoreApplication::exit(1);
            if (now[QStringLiteral("setup")][QStringLiteral("needed")].toBool(true))
                return;
            ask(QStringLiteral("engine/start"), true);
            startHost();
        }, [this, tries] {
            if (tries > 0)
                QTimer::singleShot(100, this, [this, tries] { begin(tries - 1); });
            else
                QCoreApplication::exit(1);
        });
    }

    void ask(const QString &what, bool post, std::function<void(QJsonObject)> then = {}, std::function<void()> otherwise = {}) {
        QNetworkRequest request{QUrl(SERVER + what)};
        request.setHeader(QNetworkRequest::ContentTypeHeader, QStringLiteral("application/json"));
        QNetworkReply *reply = post ? web.post(request, "{}") : web.get(request);
        connect(reply, &QNetworkReply::finished, this, [=] {
            reply->deleteLater();
            const QByteArray body = reply->readAll();
            if (reply->error() == QNetworkReply::NoError) {
                if (then)
                    then(QJsonDocument::fromJson(body).object());
            } else if (otherwise) {
                otherwise();
            } else {
                qWarning("%s: %s", qPrintable(what), body.isEmpty() ? qPrintable(reply->errorString()) : body.constData());
            }
        });
    }

    void startHost() {
        if (host.state() != QProcess::NotRunning)
            return;
        noModel = false;
        last.clear();
        trouble.clear();
        host.start(HERE + QStringLiteral("jarvis-host"), {QStringLiteral("run"), QStringLiteral("--enabled")});
    }

    // An empty line opens or closes the microphone.
    void press() {
        open = !open;
        host.write("\n");
        // jarvis-host goes on saying Listening for some seconds after it closed,
        // and says nothing new when it opens again before that.
        if (last == QStringLiteral("Listening"))
            show(open ? last : QStringLiteral("Hidden"));
        else if (open && !message.isEmpty())
            show(QStringLiteral("Hidden"));
    }

    void show(const QString &what, const QString &why = {}) {
        state = what;
        message = why;
        Q_EMIT changed();
    }

    void said(const QString &line) {
        static const QRegularExpression pill(QStringLiteral(
            R"re(^pill: (\w+)(?: with=(.+?) error=(?:None|Some\("(.*?)"\)) notice=(?:None|Some\("(.*)"\)) dimmed=(\w+))?$)re"));
        if (const auto is = pill.match(line); is.hasMatch()) {
            const QString now = last = is.captured(1);
            if (now == QStringLiteral("Listening") && state != now)
                heard = answer = QString();
            fresh = fresh || now == QStringLiteral("Hidden") || now == QStringLiteral("Done");
            guest = is.captured(2) == QStringLiteral("JARVIS") ? QString() : is.captured(2);
            dimmed = is.captured(5) == QStringLiteral("true");
            speaking = false;
            // The microphone closes once there is something to answer, nobody
            // spoke, or there is none. Left open, JARVIS would hear its own voice.
            const bool listened = open && now != state
                && (state == QStringLiteral("Listening") || now == QStringLiteral("Error"));
            show(now, (is.captured(3) + is.captured(4)).replace(QStringLiteral("\\"), QString()));
            if (listened) {
                open = false;
                host.write("\n");
            }
        } else if (line.startsWith(QStringLiteral("You: "))) {
            heard = line.mid(5);
            answer.clear();
            speaking = fresh = false;
            Q_EMIT changed();
        } else if (line.startsWith(QStringLiteral("Jarvis: "))) {
            if (fresh)
                heard = answer = QString();
            answer += (answer.isEmpty() ? QString() : QStringLiteral(" ")) + line.mid(8);
            speaking = true;
            fresh = false;
            Q_EMIT changed();
            Q_EMIT answered();
        } else if (speaking) {      // An answer of more than one line.
            answer += QLatin1Char('\n') + line;
            Q_EMIT changed();
        }
    }

    QProcess server, host;
    QNetworkAccessManager web;
    QString state = QStringLiteral("Hidden"), message, heard, answer, guest, last;
    QByteArray trouble;
    bool dimmed = false, open = false, noModel = false, stopping = false, speaking = false, fresh = true;
};

int ends[2];

int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    app.setDesktopFileName(QStringLiteral("org.lyfeos.jarvis"));
    app.setQuitOnLastWindowClosed(false);
    // systemd stops it with a signal, and a handler may do no more than write.
    if (pipe(ends))
        return 1;
    QSocketNotifier told(ends[0], QSocketNotifier::Read);
    QObject::connect(&told, &QSocketNotifier::activated, &app, &QCoreApplication::quit);
    for (int one : {SIGTERM, SIGINT})
        signal(one, [](int) { [[maybe_unused]] auto done = write(ends[1], "", 1); });

    // Text on a black shape: the graphics card stays free for games.
    QQuickWindow::setGraphicsApi(QSGRendererInterface::Software);

    Jarvis jarvis;
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("jarvis"), &jarvis);
    engine.load(QUrl::fromLocalFile(QStringLiteral("/usr/share/lyfeos/jarvis/Pill.qml")));
    if (engine.rootObjects().isEmpty())
        return 1;
    return app.exec();
}

#include "main.moc"
