#include "fake_platform.h"

#include "terminal/benchmark.h"
#include "terminal/history.h"
#include "terminal/launch.h"
#include "terminal/wt_import.h"

#include <chrono>
#include <filesystem>
#include <fstream>
#include <functional>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>

namespace {

void check(bool condition, const char* expression, int line)
{
    if (!condition) {
        throw std::runtime_error("line " + std::to_string(line) + ": " + expression);
    }
}

#define CHECK(expression) check(static_cast<bool>(expression), #expression, __LINE__)

template <typename Callback>
void check_error(const std::string& code, Callback&& callback)
{
    try {
        callback();
    } catch (const terminal::Error& error) {
        CHECK(error.code() == code);
        return;
    }
    throw std::runtime_error("expected error " + code);
}

terminal::Configuration make_configuration()
{
    auto configuration = terminal::default_configuration();
    configuration.settings.environment = {
        { "GLOBAL", "yes" },
        { "SHARED", "global" },
    };
    terminal::Session session{
        "dev",
        "Development",
        "builtin.cmd",
        R"(C:\Work Space)",
        {
            { "SESSION", "value" },
            { "SHARED", "session" },
        },
    };
    configuration.projects.push_back(terminal::Project{
        "project",
        "Project",
        R"(C:\Work Space)",
        { session },
        "dev",
        {},
    });
    return configuration;
}

FakePlatform make_platform()
{
    FakePlatform platform;
    platform.windows_terminal.reset();
    platform.directories.insert(R"(C:\Work Space)");
    return platform;
}

class TemporaryDirectory {
public:
    TemporaryDirectory()
    {
        const auto suffix = std::chrono::steady_clock::now().time_since_epoch().count();
        path_ = std::filesystem::temp_directory_path()
            / ("terminal-extension-tests-" + std::to_string(suffix));
        std::filesystem::create_directories(path_);
    }

    ~TemporaryDirectory()
    {
        std::error_code error;
        std::filesystem::remove_all(path_, error);
    }

    const std::filesystem::path& path() const noexcept
    {
        return path_;
    }

private:
    std::filesystem::path path_;
};

std::string read_file(const std::filesystem::path& path)
{
    std::ifstream stream(path, std::ios::binary);
    return std::string(std::istreambuf_iterator<char>(stream), std::istreambuf_iterator<char>());
}

void test_project_startup()
{
    auto configuration = make_configuration();
    auto platform = make_platform();
    const auto resolved = terminal::open_project(configuration, platform, "PROJECT");
    CHECK(resolved.project_id == "project");
    CHECK(resolved.session.id == "dev");
    CHECK(resolved.command == std::vector<std::string>({ R"(C:\Windows\System32\cmd.exe)" }));
    CHECK(resolved.working_directory == R"(C:\Work Space)");
    CHECK(resolved.environment.at("GLOBAL") == "yes");
    CHECK(resolved.environment.at("SESSION") == "value");
    CHECK(resolved.environment.at("SHARED") == "session");

    terminal::Launcher launcher(platform);
    const auto plan = launcher.open_project(configuration, "project");
    CHECK(plan.host == terminal::LaunchHost::conhost);
    CHECK(plan.resolved.session.id == "dev");

    configuration.projects[0].startup_session_id.clear();
    check_error("startup_session_not_configured", [&] {
        terminal::open_project(configuration, platform, "project");
    });
    configuration.projects[0].startup_session_id = "missing";
    check_error("startup_session_not_found", [&] {
        terminal::validate_configuration(configuration);
    });
}

void test_wt_import()
{
    const std::string jsonc = R"json({
        // Comments and trailing commas are accepted.
        "profiles": {
            "list": [
                {
                    "guid": "{one}",
                    "name": "Tool Space",
                    "commandline": "\"C:\\Tools With Spaces\\tool.exe\" --label \"two words\" \"say \\\"hello\\\"\"",
                    "startingDirectory": "D:\\Work Space",
                    "environment": { "IMPORTED": "yes" },
                },
                {
                    "guid": "{hidden}",
                    "name": "Hidden",
                    "commandline": "cmd.exe",
                    "hidden": true,
                },
                {
                    "guid": "{dynamic}",
                    "name": "Dynamic",
                    "source": "Windows.Terminal.Wsl",
                    "commandline": "cmd.exe",
                    "startingDirectory": "D:\\\\Work Space",
                },
                {
                    "guid": "{relative}",
                    "name": "Relative",
                    "commandline": "cmd.exe",
                    "startingDirectory": "%USERPROFILE%",
                },
                {
                    "guid": "{null}",
                    "name": "Null command",
                    "commandline": null,
                },
            ],
        },
    })json";
    terminal::WtImportOptions options;
    options.project_id = "imported";
    options.project_name = "Imported";
    options.project_root = R"(D:\Work Space)";
    terminal::WtImportReport report;
    const auto imported = terminal::import_windows_terminal_profiles(
        jsonc, terminal::Configuration{}, options, &report);
    CHECK(report.imported_profiles == 1);
    CHECK(report.imported_sessions == 1);
    CHECK(report.skipped_profiles == 4);
    CHECK(imported.profiles.size() == 1);
    CHECK(imported.profiles[0].id == "wt:{one}");
    CHECK(imported.profiles[0].kind == terminal::ProfileKind::custom);
    CHECK(imported.profiles[0].command == std::vector<std::string>({
        R"(C:\Tools With Spaces\tool.exe)", "--label", "two words", R"(say "hello")"
    }));
    CHECK(imported.profiles[0].environment.at("IMPORTED") == "yes");
    CHECK(imported.projects.size() == 1);
    CHECK(imported.projects[0].startup_session_id == "wt:{one}");
    CHECK(imported.projects[0].sessions[0].working_directory == R"(D:\Work Space)");

    TemporaryDirectory directory;
    const auto source = directory.path() / "settings.json";
    {
        std::ofstream stream(source, std::ios::binary);
        stream << jsonc;
    }
    const auto before = read_file(source);
    terminal::WtImportReport file_report;
    const auto from_file = terminal::import_windows_terminal_file(
        source, terminal::Configuration{}, options, &file_report);
    CHECK(read_file(source) == before);
    CHECK(from_file.profiles.size() == 1);
    CHECK(file_report.imported_profiles == 1);

    const std::vector<std::string> command{
        R"(C:\Program Files\Tool\tool.exe)",
        "",
        "two words",
        R"(say "hello")",
        R"(C:\trailing\)",
    };
    CHECK(terminal::parse_windows_command_line(terminal::quote_windows_command(command)) == command);
}

void test_recent_sessions()
{
    terminal::Configuration configuration;
    configuration.settings.recent_session_limit = 2;
    terminal::record_recent_session(configuration, "p1", "s1");
    terminal::record_recent_session(configuration, "p2", "s2");
    terminal::record_recent_session(configuration, "p1", "s3");
    CHECK(configuration.recent_sessions.size() == 2);
    CHECK(configuration.recent_sessions[0].session_id == "s3");
    CHECK(configuration.recent_sessions[1].session_id == "s2");
    terminal::record_recent_session(configuration, "P2", "S2");
    CHECK(configuration.recent_sessions.size() == 2);
    CHECK(configuration.recent_sessions[0].project_id == "P2");
    CHECK(configuration.recent_sessions[1].session_id == "s3");
    terminal::record_recent_session(configuration, "p3", "s4");
    CHECK(configuration.recent_sessions.size() == 2);
    CHECK(configuration.recent_sessions[0].session_id == "s4");

    const auto parsed = terminal::parse_configuration(terminal::serialize_configuration(configuration));
    CHECK(parsed.recent_sessions.size() == 2);
    CHECK(parsed.settings.recent_session_limit == 2);
    check_error("invalid_recent_limit", [] {
        terminal::parse_configuration(R"({"version":1,"settings":{"recent_session_limit":101},"profiles":[],"projects":[]})");
    });
    check_error("invalid_recent_limit", [] {
        terminal::parse_configuration(R"({"version":1,"settings":{"recent_session_limit":9223372036854775807},"profiles":[],"projects":[]})");
    });
    terminal::clear_recent_sessions(configuration);
    CHECK(configuration.recent_sessions.empty());
    configuration.settings.recent_session_limit = 0;
    terminal::record_recent_session(configuration, "p", "s");
    CHECK(configuration.recent_sessions.empty());

    configuration.settings.recent_session_limit = 1;
    configuration.recent_sessions = {
        { "p1", "s1" },
        { "p2", "s2" },
    };
    check_error("recent_limit_exceeded", [&] {
        terminal::validate_configuration(configuration);
    });
}

class Sink final : public terminal::LaunchBenchmarkSink {
public:
    std::vector<terminal::LaunchTimingMark> marks;

    void on_mark(const terminal::LaunchTimingMark& mark) override
    {
        marks.push_back(mark);
    }
};

void test_benchmark()
{
    using Clock = terminal::LaunchTimer::Clock;
    const Clock::time_point start{};
    Sink sink;
    terminal::LaunchTimer timer(start, &sink);
    timer.mark("config_loaded", start + std::chrono::milliseconds(100));
    timer.mark("process_created", start + std::chrono::milliseconds(250));
    CHECK(timer.marks().size() == 2);
    CHECK(timer.marks()[0].since_start == std::chrono::milliseconds(100));
    CHECK(timer.marks()[1].since_start == std::chrono::milliseconds(250));
    CHECK(timer.marks()[1].since_previous == std::chrono::milliseconds(150));
    CHECK(sink.marks.size() == 2);
    check_error("non_monotonic_clock", [&] {
        timer.mark("backwards", start + std::chrono::milliseconds(1));
    });
    check_error("invalid_timing_event", [&] {
        timer.mark("", start + std::chrono::milliseconds(300));
    });
}

using Test = std::pair<const char*, void (*)()>;

}

int main()
{
    const std::vector<Test> tests{
        { "project_startup", test_project_startup },
        { "wt_import", test_wt_import },
        { "recent_sessions", test_recent_sessions },
        { "benchmark", test_benchmark },
    };
    int failures = 0;
    for (const auto& test : tests) {
        try {
            test.second();
            std::cout << "[PASS] " << test.first << '\n';
        } catch (const std::exception& error) {
            ++failures;
            std::cerr << "[FAIL] " << test.first << ": " << error.what() << '\n';
        }
    }
    return failures == 0 ? 0 : 1;
}
