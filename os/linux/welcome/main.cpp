// The welcome screen's window. What it shows is in Main.qml, and what it does to
// the PC is in lyfeos-welcome-do. This only connects the two. With --performance it
// is the Performance window: Performance.qml and lyfeos-mode.
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QIcon>
#include <QLockFile>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QRegularExpression>
#include <QStandardPaths>

#include <csignal>
#include <unistd.h>

const QString MOVE_IN = QStringLiteral("/usr/share/applications/org.lyfeos.move-in.desktop");

class Pc : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool canMoveIn READ canMoveIn CONSTANT)

public:
    explicit Pc(const QString &program) : DO(program) {
        work.setProcessChannelMode(QProcess::MergedChannels);
        // A group of its own, so that stop() reaches the installers too.
        work.setChildProcessModifier([] { setsid(); });
        connect(&work, &QProcess::readyRead, this, [this] {
            text += QString::fromUtf8(work.readAll());
            static const QRegularExpression end(QStringLiteral("[\r\n]"));
            QStringList lines = text.split(end);
            text = lines.takeLast();
            for (const QString &line : lines) {
                fprintf(stderr, "%s\n", qPrintable(line));
                Q_EMIT said(line);
            }
        });
        connect(&work, &QProcess::finished, this, [this](int code, QProcess::ExitStatus how) {
            Q_EMIT done(how == QProcess::NormalExit && code == 0);
        });
        connect(&paint, &QProcess::finished, this, [this] {
            if (paint.arguments().last() != wanted)
                paint.start(DO, {QStringLiteral("look"), wanted});
        });
    }

    bool canMoveIn() const { return QFile::exists(MOVE_IN); }

    // For answers that are there at once.
    Q_INVOKABLE QString ask(const QStringList &what) {
        QProcess one;
        one.start(DO, what);
        one.waitForFinished(5000);
        return QString::fromUtf8(one.readAllStandardOutput()).trimmed();
    }
    Q_INVOKABLE void start(const QStringList &what) { work.start(DO, what); }
    // Someone who clicks fast gets the last one they picked.
    Q_INVOKABLE void look(const QString &which) {
        wanted = which;
        if (paint.state() == QProcess::NotRunning)
            paint.start(DO, {QStringLiteral("look"), wanted});
    }
    Q_INVOKABLE void stop() {
        if (work.processId() > 0)
            kill(-work.processId(), SIGTERM);
    }
    Q_INVOKABLE void moveIn() {
        QProcess::startDetached(QStringLiteral("gio"), {QStringLiteral("launch"), MOVE_IN});
    }
    Q_INVOKABLE void openApp(const QString &id) {
        QProcess::startDetached(QStringLiteral("flatpak"), {QStringLiteral("run"), id});
    }

Q_SIGNALS:
    void said(const QString &line);
    void done(bool ok);

private:
    const QString DO;
    QProcess work, paint;
    QString text, wanted;
};

int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    const bool performance = app.arguments().contains(QStringLiteral("--performance"));
    const QString name = performance ? QStringLiteral("performance") : QStringLiteral("welcome");
    app.setDesktopFileName(QStringLiteral("org.lyfeos.") + name);
    app.setWindowIcon(QIcon::fromTheme(app.desktopFileName(), QIcon(QStringLiteral("/usr/share/pixmaps/lyfeos.svg"))));

    // Once for every account by itself, and from the menu whenever they want.
    const QDir settings(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/lyfeos"));
    const QString seen = settings.filePath(QStringLiteral("welcome-seen"));
    if (app.arguments().contains(QStringLiteral("--first")) && QFile::exists(seen))
        return 0;
    QLockFile only(QDir(QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation)).filePath(QStringLiteral("lyfeos-%1.lock").arg(name)));
    only.setStaleLockTime(0);
    if (!only.tryLock(100))
        return 0;

    Pc pc(performance ? QStringLiteral("/usr/bin/lyfeos-mode") : QStringLiteral("/usr/libexec/lyfeos-welcome-do"));
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("pc"), &pc);
    engine.load(QUrl::fromLocalFile(performance ? QStringLiteral("/usr/share/lyfeos/welcome/Performance.qml") : QStringLiteral("/usr/share/lyfeos/welcome/Main.qml")));
    if (engine.rootObjects().isEmpty())
        return 1;
    const int code = app.exec();
    if (performance)
        return code;
    settings.mkpath(QStringLiteral("."));
    QFile mark(seen);
    if (!mark.open(QIODevice::WriteOnly))
        qWarning("Could not write %s: this screen comes back at the next sign-in", qPrintable(seen));
    return code;
}

#include "main.moc"
