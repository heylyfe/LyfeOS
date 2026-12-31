// lyfeos-hold [quiet] [awake] [power-saver|performance]
// Asks the desktop for these and stays. The desktop itself takes them back when
// this ends, however it ends, so nothing is left behind.
#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDBusServiceWatcher>
#include <QProcess>

struct Hold {
    bool system;
    QString service, path, interface, method;
    QVariantList args;
};

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    const QString id = QStringLiteral("org.lyfeos.performance"), why = QStringLiteral("LyfeOS performance mode");

    QList<Hold> holds;
    for (const QString &name : app.arguments().mid(1)) {
        if (name == u"quiet") {
            const QString it = QStringLiteral("org.freedesktop.Notifications");
            holds << Hold{false, it, QStringLiteral("/org/freedesktop/Notifications"), it, QStringLiteral("Inhibit"), {id, why, QVariantMap()}};
        } else if (name == u"awake") {
            const QString it = QStringLiteral("org.freedesktop.PowerManagement");
            holds << Hold{false, it, QStringLiteral("/org/freedesktop/PowerManagement/Inhibit"), it + QStringLiteral(".Inhibit"), QStringLiteral("Inhibit"), {id, why}};
        } else if (name == u"power-saver" || name == u"performance") {
            const QString it = QStringLiteral("org.freedesktop.UPower.PowerProfiles");
            holds << Hold{true, it, QStringLiteral("/org/freedesktop/UPower/PowerProfiles"), it, QStringLiteral("HoldProfile"), {name, why, id}};
        } else {
            qCritical("What is %s?", qPrintable(name));
            return 2;
        }
    }

    qsizetype held = 0;
    const auto ready = [&] {
        if (held == holds.size())
            QProcess::execute(QStringLiteral("systemd-notify"), {QStringLiteral("--ready")});
    };
    const auto take = [&](const Hold &hold) {
        QDBusConnection bus = hold.system ? QDBusConnection::systemBus() : QDBusConnection::sessionBus();
        QDBusMessage ask = QDBusMessage::createMethodCall(hold.service, hold.path, hold.interface, hold.method);
        ask.setArguments(hold.args);
        const QDBusMessage answer = bus.call(ask);
        if (answer.type() == QDBusMessage::ErrorMessage) {
            qCritical("%s: %s", qPrintable(hold.service), qPrintable(answer.errorMessage()));
            exit(1);
        }
        held++;
        ready();
    };
    ready();
    for (const Hold &hold : std::as_const(holds)) {
        QDBusConnection bus = hold.system ? QDBusConnection::systemBus() : QDBusConnection::sessionBus();
        // At the sign-in the desktop may still be starting, and later it may restart.
        auto *watcher = new QDBusServiceWatcher(hold.service, bus, QDBusServiceWatcher::WatchForRegistration, &app);
        QObject::connect(watcher, &QDBusServiceWatcher::serviceRegistered, &app, [&take, &hold] { take(hold); });
        if (bus.interface()->isServiceRegistered(hold.service))
            take(hold);
    }
    return app.exec();
}
