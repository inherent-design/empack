#include <QCoreApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QMetaType>
#include <QProcess>
#include <QProcessEnvironment>
#include <QStandardPaths>
#include <QTextStream>
#include <QSysInfo>
#include "settings/INIFile.h"
#include "Commandline.h"

// Compiled from the unchanged function in the pinned upstream LaunchTask.cpp.
QString expandVariables(const QString&, QProcessEnvironment);

int main(int argc, char **argv)
{
    QCoreApplication app(argc, argv);
    if (app.arguments().at(1) == "--resave") {
        INIFile ini;
        const auto path = app.arguments().at(2);
        if (!ini.loadFile(path) || !ini.saveFile(path)) return 2;
        QTextStream(stdout) << "saved\n";
        return 0;
    }
    if (app.arguments().at(1) == "--command" || app.arguments().at(1) == "--run"
            || app.arguments().at(1) == "--prepare") {
        const bool prepare = app.arguments().at(1) == "--prepare";
        const bool run = app.arguments().at(1) != "--command";
        QString command = app.arguments().at(2);
        if (run) {
            INIFile ini;
            if (!ini.loadFile(command)) return 2;
            command = ini.get(prepare ? "PreLaunchCommand" : "WrapperCommand", {}).toString();
        }
        QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
        const auto supplied = QJsonDocument::fromJson(app.arguments().at(3).toUtf8()).object();
        for (auto entry = supplied.begin(); entry != supplied.end(); ++entry)
            environment.insert(entry.key(), entry.value().toString());
        const auto expanded = expandVariables(command, environment);
        // These are deliberately different upstream boundaries: PreLaunchCommand
        // uses Qt's parser, while LauncherPartLaunch uses Commandline::splitArgs.
        auto arguments = prepare ? QProcess::splitCommand(expanded) : Commandline::splitArgs(expanded);
        QJsonObject result{{"expanded", expanded}, {"arguments", QJsonArray::fromStringList(arguments)}};
        if (run) {
            if (arguments.isEmpty()) return 2;
            const auto program = arguments.takeFirst();
            result.insert("resolved", QStandardPaths::findExecutable(program));
            const auto runtime = QJsonDocument::fromJson(app.arguments().at(4).toUtf8()).array();
            for (const auto value : runtime) arguments.append(value.toString());
            QProcess process;
            process.setProcessEnvironment(environment);
            process.setWorkingDirectory(app.arguments().at(5));
            process.start(program, arguments);
            const bool started = process.waitForStarted(10000);
            result.insert("started", started);
            process.closeWriteChannel();
            if (started && !process.waitForFinished(30000)) {
                process.kill();
                process.waitForFinished();
                return 3;
            }
            result.insert("exit_code", process.exitCode());
            result.insert("normal_exit", process.exitStatus() == QProcess::NormalExit);
            result.insert("stdout", QString::fromLatin1(process.readAllStandardOutput().toBase64()));
            result.insert("stderr", QString::fromLatin1(process.readAllStandardError().toBase64()));
            result.insert("error", process.errorString());
        }
        QTextStream(stdout) << QJsonDocument(result).toJson(QJsonDocument::Compact) << '\n';
        return 0;
    }
    if (app.arguments().at(1) == "--environment") {
        QJsonObject environment{
            {"qt_compiled", QT_VERSION_STR},
            {"qt_runtime", qVersion()},
            {"target_architecture", QSysInfo::buildCpuArchitecture()},
            {"runtime_architecture", QSysInfo::currentCpuArchitecture()},
#ifdef _MSC_VER
            {"compiler", QString("MSVC %1").arg(_MSC_FULL_VER)},
            {"cplusplus", static_cast<double>(_MSVC_LANG)},
#else
            {"compiler", __VERSION__},
            {"cplusplus", static_cast<double>(__cplusplus)},
#endif
        };
        QTextStream(stdout) << QJsonDocument(environment).toJson(QJsonDocument::Compact) << '\n';
        return 0;
    }
    INIFile ini;
    bool loaded = ini.loadFile(app.arguments().at(1));
    const auto displayName = ini.get("name", {});
    QJsonObject result{
        {"loaded", loaded},
        {"version", ini.get("ConfigVersion", {}).toString()},
        {"override", ini.get("OverrideCommands", false).toBool()},
        {"prepare", ini.get("PreLaunchCommand", {}).toString()},
        {"wrapper", ini.get("WrapperCommand", {}).toString()},
        {"display_name", displayName.toString()},
        {"display_name_is_string", displayName.metaType().id() == QMetaType::QString},
    };
    QTextStream(stdout) << QJsonDocument(result).toJson(QJsonDocument::Compact) << '\n';
}
