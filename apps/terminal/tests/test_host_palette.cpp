#include "fake_platform.h"

#include "terminal/config.h"
#include "terminal/history.h"
#include "terminal/launch.h"
#include "terminal/palette.h"

#include <functional>
#include <iostream>
#include <stdexcept>
#include <string>
#include <utility>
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
        if (error.code() != code) {
            throw std::runtime_error("expected error " + code + ", got " + error.code());
        }
        return;
    }
    throw std::runtime_error("expected error " + code);
}

terminal::Configuration make_configuration()
{
    auto configuration = terminal::default_configuration();
    configuration.settings.environment = { { "GLOBAL", "yes" } };
    terminal::Profile custom;
    custom.id = "custom.tool";
    custom.name = "Tool";
    custom.kind = terminal::ProfileKind::custom;
    custom.command = { R"(C:\Tools With Spaces\tool.exe)", "a b", R"(quote " & | ; %PATH%)", "" };
    configuration.profiles.push_back(custom);
    configuration.projects.push_back(terminal::Project{
        "lyfeos",
        "LyfeOS",
        R"(D:\Source Code\LyfeOS)",
        {
            { "core", "Core development", "builtin.powershell", R"(D:\Source Code\LyfeOS)", {} },
            { "tool", "Tool; \"quoted\"", "custom.tool", R"(D:\Source Code\LyfeOS\apps\terminal)", { { "MODE", "x" } } },
        },
        "core",
        {},
    });
    configuration.projects.push_back(terminal::Project{
        "notes",
        "Notes",
        R"(C:\Work Space)",
        { { "shell", "Notes shell", "builtin.cmd", R"(C:\Work Space)", {} } },
        "",
        {},
    });
    return configuration;
}

FakePlatform make_platform()
{
    FakePlatform platform;
    platform.bootstrap = R"(D:\LyfeOS\bin\terminal_launcher.exe)";
    platform.executables.emplace("wezterm.exe", R"(C:\Program Files\WezTerm\wezterm.exe)");
    platform.executables.emplace("alacritty.exe", R"(C:\Program Files\Alacritty\alacritty.exe)");
    platform.executables.emplace(R"(C:\Tools With Spaces\tool.exe)", R"(C:\Tools With Spaces\tool.exe)");
    return platform;
}

void check_bootstrap_round_trip(const terminal::LaunchPlan& plan)
{
    const auto payload = plan.process.environment.find(terminal::bootstrap_environment_variable);
    CHECK(payload != plan.process.environment.end());
    const auto request = terminal::decode_bootstrap_request(payload->second);
    CHECK(request.command == plan.resolved.command);
    CHECK(request.working_directory == plan.resolved.working_directory);
    CHECK(request.environment.at("MODE") == "x");
    CHECK(request.environment.at("GLOBAL") == "yes");
}

void test_wezterm_plan()
{
    auto configuration = make_configuration();
    configuration.settings.host = terminal::HostPreference::wezterm;
    const auto platform = make_platform();
    const auto plan = terminal::Launcher(platform).plan(configuration, "lyfeos", "tool");

    CHECK(plan.host == terminal::LaunchHost::wezterm);
    CHECK(plan.process.executable == R"(C:\Program Files\WezTerm\wezterm.exe)");
    CHECK(!plan.process.create_new_console);
    const std::vector<std::string> expected{
        "start", "--always-new-process", "--cwd", R"(D:\Source Code\LyfeOS\apps\terminal)",
        "--", platform.bootstrap, "--bootstrap",
    };
    CHECK(plan.process.arguments == expected);
    // Session argv with spaces, quotes and metacharacters only travels inside the bootstrap request.
    for (const auto& argument : plan.process.arguments) {
        CHECK(argument.find("a b") == std::string::npos);
        CHECK(argument.find('%') == std::string::npos);
    }
    check_bootstrap_round_trip(plan);
}

void test_alacritty_plan()
{
    auto configuration = make_configuration();
    configuration.settings.host = terminal::HostPreference::alacritty;
    const auto platform = make_platform();
    const auto plan = terminal::Launcher(platform).plan(configuration, "lyfeos", "tool");

    CHECK(plan.host == terminal::LaunchHost::alacritty);
    CHECK(plan.process.executable == R"(C:\Program Files\Alacritty\alacritty.exe)");
    const std::vector<std::string> expected{
        "--working-directory", R"(D:\Source Code\LyfeOS\apps\terminal)",
        "--title", "Tool; \"quoted\"",
        "-e", platform.bootstrap, "--bootstrap",
    };
    CHECK(plan.process.arguments == expected);
    check_bootstrap_round_trip(plan);

    // open_project uses the same host.
    const auto opened = terminal::Launcher(platform).open_project(configuration, "lyfeos");
    CHECK(opened.host == terminal::LaunchHost::alacritty);
    CHECK(opened.resolved.session.id == "core");
}

void test_host_errors()
{
    auto configuration = make_configuration();
    configuration.settings.host = terminal::HostPreference::wezterm;
    auto platform = make_platform();

    platform.executables.erase("wezterm.exe");
    check_error("host_not_found", [&] { terminal::Launcher(platform).plan(configuration, "lyfeos", "core"); });

    platform = make_platform();
    platform.executables["wezterm.exe"] = "wezterm.exe";
    check_error("invalid_host_executable", [&] { terminal::Launcher(platform).plan(configuration, "lyfeos", "core"); });

    // Alacritty appends the program unquoted on Windows, so paths that need quoting are refused.
    platform = make_platform();
    platform.bootstrap = R"(C:\LyfeOS Tools\terminal_launcher.exe)";
    check_error("bootstrap_path_needs_quoting", [&] { terminal::Launcher(platform).plan(configuration, "lyfeos", "core"); });

    // Explicit executable name is resolved through the platform, never run as text.
    platform = make_platform();
    platform.executables.emplace(R"(E:\Portable\wezterm-gui.exe)", R"(E:\Portable\wezterm-gui.exe)");
    configuration.settings.host_executable = R"(E:\Portable\wezterm-gui.exe)";
    CHECK(terminal::Launcher(platform).plan(configuration, "lyfeos", "core").process.executable
        == R"(E:\Portable\wezterm-gui.exe)");

    // Automatic host keeps the original Windows Terminal behaviour.
    configuration = make_configuration();
    CHECK(terminal::Launcher(make_platform()).plan(configuration, "lyfeos", "core").host
        == terminal::LaunchHost::windows_terminal);
}

void test_host_configuration()
{
    auto configuration = make_configuration();
    const auto default_text = terminal::serialize_configuration(configuration);
    CHECK(default_text.find(R"("host":"auto")") != std::string::npos);
    CHECK(terminal::parse_configuration(default_text).settings.host == terminal::HostPreference::automatic);

    configuration.settings.host = terminal::HostPreference::alacritty;
    configuration.settings.host_executable = R"(D:\Apps\alacritty.exe)";
    const auto parsed = terminal::parse_configuration(terminal::serialize_configuration(configuration));
    CHECK(parsed.settings.host == terminal::HostPreference::alacritty);
    CHECK(parsed.settings.host_executable == R"(D:\Apps\alacritty.exe)");

    // Older files without the fields still load.
    auto legacy = default_text;
    const std::string host_fields = R"("host":"auto","host_executable":"",)";
    legacy.replace(legacy.find(host_fields), host_fields.size(), "");
    CHECK(legacy.find("host") == std::string::npos);
    CHECK(terminal::parse_configuration(legacy).settings.host == terminal::HostPreference::automatic);

    auto bad = default_text;
    bad.replace(bad.find(R"("host":"auto")"), std::string(R"("host":"auto")").size(), R"("host":"kitty")");
    check_error("invalid_host", [&] { terminal::parse_configuration(bad); });

    configuration = make_configuration();
    configuration.settings.host_executable = "wezterm.exe";
    check_error("invalid_host_executable", [&] { terminal::validate_configuration(configuration); });
    configuration.settings.host = terminal::HostPreference::wezterm;
    configuration.settings.host_executable = "\"wezterm.exe\"";
    check_error("invalid_host_executable", [&] { terminal::validate_configuration(configuration); });
}

void test_palette_entries()
{
    auto configuration = make_configuration();
    terminal::record_recent_session(configuration, "lyfeos", "tool");
    configuration.recent_sessions.push_back({ "gone", "missing" });
    const auto entries = terminal::palette_entries(configuration);

    CHECK(entries.size() == 6);
    CHECK(entries[0].action == terminal::PaletteAction::launch_session);
    CHECK(entries[0].session_id == "tool");
    CHECK(entries[1].action == terminal::PaletteAction::open_project);
    CHECK(entries[1].project_id == "lyfeos");
    CHECK(entries[1].label == "Open LyfeOS");
    CHECK(entries[2].session_id == "core");
    CHECK(entries[3].project_id == "notes");
    CHECK(entries[3].label == "Notes / Notes shell");
    CHECK(entries[4].action == terminal::PaletteAction::copy_last_output);
    CHECK(entries[4].label == "Copy last output");
    CHECK(entries[5].action == terminal::PaletteAction::search_scrollback);
    CHECK(entries[5].label == "Search scrollback");
}

void test_palette_filter()
{
    const auto entries = terminal::palette_entries(make_configuration());

    CHECK(terminal::filter_palette(entries, "").size() == entries.size());
    CHECK(terminal::filter_palette(entries, "   ").size() == entries.size());
    CHECK(terminal::filter_palette(entries, "", 2).size() == 2);
    CHECK(terminal::filter_palette(entries, "zzz").empty());

    auto matches = terminal::filter_palette(entries, "NOTES");
    CHECK(matches.size() == 1);
    CHECK(matches[0].project_id == "notes");

    // Word-start match outranks a fuzzy letters-in-order match.
    matches = terminal::filter_palette(entries, "core");
    CHECK(!matches.empty());
    CHECK(matches[0].session_id == "core");

    // Every word must match; IDs are searchable too.
    matches = terminal::filter_palette(entries, "lyf tool");
    CHECK(matches.size() == 1);
    CHECK(matches[0].session_id == "tool");
    matches = terminal::filter_palette(entries, "notes/shell");
    CHECK(matches.size() == 1);

    // Fuzzy: letters in order across words.
    matches = terminal::filter_palette(entries, "lydev");
    CHECK(matches.size() == 1);
    CHECK(matches[0].session_id == "core");

    matches = terminal::filter_palette(entries, "copy output");
    CHECK(matches.size() == 1);
    CHECK(matches[0].action == terminal::PaletteAction::copy_last_output);
    matches = terminal::filter_palette(entries, "scrollback");
    CHECK(matches.size() == 1);
    CHECK(matches[0].action == terminal::PaletteAction::search_scrollback);
}

}

int main()
{
    const std::vector<std::pair<const char*, std::function<void()>>> tests{
        { "wezterm_plan", test_wezterm_plan },
        { "alacritty_plan", test_alacritty_plan },
        { "host_errors", test_host_errors },
        { "host_configuration", test_host_configuration },
        { "palette_entries", test_palette_entries },
        { "palette_filter", test_palette_filter },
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
