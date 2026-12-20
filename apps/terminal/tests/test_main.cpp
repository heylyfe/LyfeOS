#include "fake_platform.h"

#include "terminal/config.h"
#include "terminal/launch.h"

#include <algorithm>
#include <chrono>
#include <filesystem>
#include <functional>
#include <iostream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace {

using terminal::Configuration;
using terminal::Error;
using terminal::Profile;
using terminal::ProfileKind;

void check(bool condition, const char* expression, const char* file, int line)
{
    if (!condition) {
        throw std::runtime_error(
            std::string(file) + ":" + std::to_string(line) + ": check failed: " + expression);
    }
}

#define CHECK(expression) check(static_cast<bool>(expression), #expression, __FILE__, __LINE__)

template <typename Callback>
void check_error(const std::string& code, Callback&& callback)
{
    try {
        callback();
    } catch (const Error& error) {
        CHECK(error.code() == code);
        return;
    }
    throw std::runtime_error("expected terminal::Error with code " + code);
}

Configuration sample_configuration()
{
    auto configuration = terminal::default_configuration();
    configuration.settings.environment = {
        { "SHARED", "global" },
        { "GLOBAL_ONLY", "global value" },
        { "Case", "global" },
    };
    Profile custom;
    custom.id = "custom.tool";
    custom.name = R"(Custom "Tool";)";
    custom.kind = ProfileKind::custom;
    custom.command = {
        R"(C:\Tools With Spaces\tool.exe)",
        "",
        "plain",
        "two words",
        R"(say "hello")",
        R"(C:\trailing\)",
        R"(; new-tab calc.exe & whoami | ^ %PATH% ! ` $)",
        R"(backslash\;)",
        "Unicode \u2460\u00e9\u754c",
    };
    custom.windows_terminal_profile = R"(Custom "Profile";)";
    custom.environment = {
        { "SHARED", "profile" },
        { "PROFILE_ONLY", "profile value" },
        { "Case", "profile" },
    };
    configuration.profiles.push_back(custom);
    configuration.projects.push_back({
        "project-one",
        R"(Project ; "One")",
        R"(D:\Source Code\LyfeOS)",
        {
            {
                "dev",
                R"(Dev ; "quoted")",
                "custom.tool",
                R"(D:\Source Code\LyfeOS\apps\terminal)",
                {
                    { "SHARED", "session" },
                    { "SESSION_ONLY", "session value" },
                    { "Case", "session" },
                },
            },
        },
        "dev",
        {},
    });
    configuration.projects.push_back({
        "project-two",
        "Second project",
        R"(C:\Work Space)",
        {
            {
                "dev",
                "Command session",
                "builtin.cmd",
                R"(C:\Work Space)",
                {},
            },
        },
        "dev",
        {},
    });
    return configuration;
}

FakePlatform sample_platform()
{
    FakePlatform platform;
    platform.executables.emplace(
        R"(C:\Tools With Spaces\tool.exe)", R"(C:\Tools With Spaces\tool.exe)");
    return platform;
}

class TemporaryDirectory {
public:
    TemporaryDirectory()
    {
        const auto suffix = std::chrono::steady_clock::now().time_since_epoch().count();
        path_ = std::filesystem::temp_directory_path()
            / ("terminal-core-tests-" + std::to_string(suffix));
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

std::string windows_terminal_unescape(const std::string& argument)
{
    std::string output;
    for (std::size_t index = 0; index < argument.size(); ++index) {
        if (argument[index] == '\\' && index + 1 < argument.size() && argument[index + 1] == ';') {
            output.push_back(';');
            ++index;
        } else {
            output.push_back(argument[index]);
        }
    }
    return output;
}

bool has_windows_terminal_delimiter(const std::string& argument)
{
    if (!argument.empty() && argument.front() == ';') {
        return true;
    }
    for (std::size_t index = 1; index < argument.size(); ++index) {
        if (argument[index] == ';' && argument[index - 1] != '\\') {
            return true;
        }
    }
    return false;
}

std::vector<std::string> parse_windows_command(const std::string& command)
{
    std::vector<std::string> result;
    std::size_t position = 0;
    while (position < command.size()) {
        while (position < command.size() && (command[position] == ' ' || command[position] == '\t')) {
            ++position;
        }
        if (position == command.size()) {
            break;
        }
        std::string argument;
        bool quoted = false;
        while (position < command.size()) {
            if (!quoted && (command[position] == ' ' || command[position] == '\t')) {
                break;
            }
            if (command[position] == '\\') {
                const auto start = position;
                while (position < command.size() && command[position] == '\\') {
                    ++position;
                }
                const auto count = position - start;
                if (position < command.size() && command[position] == '"') {
                    argument.append(count / 2, '\\');
                    if (count % 2 == 0) {
                        quoted = !quoted;
                    } else {
                        argument.push_back('"');
                    }
                    ++position;
                } else {
                    argument.append(count, '\\');
                }
                continue;
            }
            if (command[position] == '"') {
                quoted = !quoted;
                ++position;
                continue;
            }
            argument.push_back(command[position++]);
        }
        result.push_back(argument);
    }
    return result;
}

void test_default_and_wsl_profiles()
{
    const auto configuration = terminal::default_configuration();
    CHECK(configuration.profiles.size() == 2);
    CHECK(configuration.profiles[0].kind == ProfileKind::power_shell);
    CHECK(configuration.profiles[0].windows_terminal_profile == "Windows PowerShell");
    CHECK(configuration.profiles[1].command.at(0) == "cmd.exe");
    const auto profiles = terminal::available_profiles(configuration, { "Ubuntu 22.04", "Dev;Distro" });
    CHECK(profiles.size() == 4);
    CHECK(profiles[2].id == "wsl:Ubuntu 22.04");
    CHECK(profiles[2].command == std::vector<std::string>({ "wsl.exe", "--distribution", "Ubuntu 22.04" }));
    CHECK(profiles[3].windows_terminal_profile == "Dev;Distro");
}

void test_configuration_round_trip_and_file_store()
{
    const auto configuration = sample_configuration();
    const auto serialized = terminal::serialize_configuration(configuration);
    const auto parsed = terminal::parse_configuration(serialized);
    CHECK(terminal::serialize_configuration(parsed) == serialized);
    const std::string bom = "\xef\xbb\xbf";
    CHECK(terminal::serialize_configuration(terminal::parse_configuration(bom + serialized)) == serialized);
    CHECK(parsed.profiles.at(2).command == configuration.profiles.at(2).command);
    CHECK(parsed.projects.at(0).sessions.at(0).environment.at("shared") == "session");

    TemporaryDirectory directory;
    const auto path = directory.path() / "nested" / "config.json";
    terminal::FileConfigStore store(path);
    store.save(configuration);
    CHECK(std::filesystem::exists(path));
    CHECK(!std::filesystem::exists(path.string() + ".tmp"));
    CHECK(terminal::serialize_configuration(store.load()) == serialized);
    auto updated = configuration;
    updated.settings.prefer_windows_terminal = false;
    store.save(updated);
    CHECK(!store.load().settings.prefer_windows_terminal);
    CHECK(!std::filesystem::exists(path.string() + ".tmp"));
}

void test_configuration_rejects_invalid_data()
{
    check_error("unsupported_version", [] {
        terminal::parse_configuration(R"({"version":2,"profiles":[],"projects":[]})");
    });
    check_error("invalid_json", [] {
        terminal::parse_configuration(R"({"version":1,"version":1,"profiles":[],"projects":[]})");
    });
    check_error("unknown_field", [] {
        terminal::parse_configuration(R"({"version":1,"profiles":[],"projects":[],"surprise":true})");
    });
    check_error("duplicate_environment_name", [] {
        terminal::parse_configuration(R"({
            "version":1,
            "settings":{"environment":{"Path":"one","PATH":"two"}},
            "profiles":[],"projects":[]
        })");
    });
    check_error("invalid_json", [] {
        auto json = std::string(R"({"version":1,"profiles":[{"id":")");
        json.push_back(static_cast<char>(0xc0));
        json += R"(","name":"bad","kind":"custom","command":["cmd.exe"]},"projects":[]})";
        terminal::parse_configuration(json);
    });

    auto configuration = sample_configuration();
    configuration.projects[0].sessions[0].working_directory = "relative/path";
    check_error("invalid_working_directory", [&] {
        terminal::validate_configuration(configuration);
    });
    configuration = sample_configuration();
    configuration.settings.environment.emplace(terminal::bootstrap_environment_variable, "bad");
    check_error("reserved_environment_name", [&] {
        terminal::validate_configuration(configuration);
    });
    configuration = sample_configuration();
    configuration.profiles[2].id = "WSL:custom";
    check_error("reserved_profile_id", [&] {
        terminal::validate_configuration(configuration);
    });
    configuration = sample_configuration();
    configuration.settings.environment.emplace(std::string("\xC3\x89"), "bad");
    check_error("invalid_environment_name", [&] {
        terminal::validate_configuration(configuration);
    });
}

void test_windows_terminal_plan_and_bootstrap()
{
    auto configuration = sample_configuration();
    auto platform = sample_platform();
    platform.bootstrap = R"(C:\Tools; Home\terminal launcher.exe)";
    terminal::Launcher launcher(platform);
    const auto plan = launcher.plan(configuration, "project-one", "dev");

    CHECK(plan.host == terminal::LaunchHost::windows_terminal);
    CHECK(plan.process.executable == platform.windows_terminal.value());
    CHECK(!plan.process.create_new_console);
    CHECK(plan.process.working_directory == configuration.projects[0].sessions[0].working_directory);
    const auto& arguments = plan.process.arguments;
    CHECK(arguments.size() == 12);
    CHECK(arguments[0] == "--window");
    CHECK(arguments[1] == "-1");
    CHECK(arguments[2] == "new-tab");
    CHECK(arguments[3] == "--profile");
    CHECK(arguments[4] == R"(Custom "Profile"\;)");
    CHECK(arguments[5] == "--startingDirectory");
    CHECK(arguments[6] == configuration.projects[0].sessions[0].working_directory);
    CHECK(arguments[7] == "--title");
    CHECK(arguments[8] == R"(Dev \; "quoted")");
    CHECK(arguments[9] == "--inheritEnvironment");
    CHECK(arguments[10] == R"(C:\Tools\; Home\terminal launcher.exe)");
    CHECK(arguments[11] == "--bootstrap");
    CHECK(windows_terminal_unescape(arguments[4]) == configuration.profiles[2].windows_terminal_profile);
    CHECK(windows_terminal_unescape(arguments[8]) == configuration.projects[0].sessions[0].name);
    CHECK(windows_terminal_unescape(arguments[10]) == platform.bootstrap);
    for (const auto& argument : arguments) {
        CHECK(!has_windows_terminal_delimiter(argument));
    }
    CHECK(std::find(arguments.begin(), arguments.end(), configuration.profiles[2].command[6]) == arguments.end());

    const auto& payload = plan.process.environment.at(terminal::bootstrap_environment_variable);
    CHECK(payload.find_first_of(";=\"") == std::string::npos);
    const auto bootstrap = terminal::decode_bootstrap_request(payload);
    CHECK(bootstrap.command == plan.resolved.command);
    CHECK(bootstrap.command == configuration.profiles[2].command);
    CHECK(bootstrap.working_directory == plan.resolved.working_directory);
    CHECK(bootstrap.environment == plan.resolved.environment);
    CHECK(bootstrap.environment.at("SHARED") == "session");
    CHECK(bootstrap.environment.at("GLOBAL_ONLY") == "global value");
    CHECK(bootstrap.environment.at("PROFILE_ONLY") == "profile value");
    CHECK(bootstrap.environment.at("SESSION_ONLY") == "session value");
    CHECK(bootstrap.environment.at("case") == "session");
    CHECK(bootstrap.command[6] == R"(; new-tab calc.exe & whoami | ^ %PATH% ! ` $)");

    configuration.projects[0].sessions[0].working_directory = R"(D:\Work;Space\project)";
    platform.directories.insert(configuration.projects[0].sessions[0].working_directory);
    const auto semicolon_plan = launcher.plan(configuration, "project-one", "dev");
    CHECK(semicolon_plan.process.arguments[6] == R"(D:\Work\;Space\project)");
    CHECK(terminal::decode_bootstrap_request(
        semicolon_plan.process.environment.at(terminal::bootstrap_environment_variable)
    ).working_directory == R"(D:\Work;Space\project)");
}

void test_windows_terminal_override()
{
    auto configuration = sample_configuration();
    configuration.settings.windows_terminal_executable = "wt-custom.exe";
    auto platform = sample_platform();
    platform.executables.emplace("wt-custom.exe", R"(D:\Terminal Tools\wt.exe)");
    terminal::Launcher launcher(platform);
    const auto plan = launcher.plan(configuration, "project-one", "dev");
    CHECK(plan.host == terminal::LaunchHost::windows_terminal);
    CHECK(plan.process.executable == R"(D:\Terminal Tools\wt.exe)");

    platform.executables.erase("wt-custom.exe");
    const auto fallback = launcher.plan(configuration, "project-one", "dev");
    CHECK(fallback.host == terminal::LaunchHost::conhost);
}

void test_conhost_fallback_and_preference()
{
    auto configuration = sample_configuration();
    auto platform = sample_platform();
    platform.windows_terminal.reset();
    platform.parent_environment.emplace("WSLENV", "PARENT/u");
    terminal::Launcher launcher(platform);
    const auto fallback = launcher.plan(configuration, "project-one", "dev");
    CHECK(fallback.host == terminal::LaunchHost::conhost);
    CHECK(fallback.process.executable == configuration.profiles[2].command.front());
    CHECK(fallback.process.arguments == std::vector<std::string>(
        configuration.profiles[2].command.begin() + 1, configuration.profiles[2].command.end()));
    CHECK(fallback.process.environment.find(terminal::bootstrap_environment_variable)
        == fallback.process.environment.end());
    CHECK(fallback.resolved.environment.find("WSLENV") == fallback.resolved.environment.end());
    CHECK(fallback.process.create_new_console);
    CHECK(fallback.process.arguments[5] == R"(; new-tab calc.exe & whoami | ^ %PATH% ! ` $)");

    platform.windows_terminal = R"(C:\Program Files\Windows Terminal\wt.exe)";
    configuration.settings.prefer_windows_terminal = false;
    const auto disabled = launcher.plan(configuration, "project-one", "dev");
    CHECK(disabled.host == terminal::LaunchHost::conhost);
    CHECK(disabled.process.executable == configuration.profiles[2].command.front());
}

void test_wsl_launch()
{
    auto configuration = sample_configuration();
    configuration.projects[0].sessions[0].profile_id = "wsl:Ubuntu 22.04";
    configuration.projects[0].sessions[0].working_directory = R"(\\wsl$\Ubuntu 22.04\home\user)";
    auto platform = sample_platform();
    platform.distros = { "Ubuntu 22.04" };
    platform.windows_terminal.reset();
    platform.parent_environment.emplace("WSLENV", "EXISTING/p:PATH/l:SHARED/u");
    terminal::Launcher launcher(platform);
    const auto plan = launcher.plan(configuration, "project-one", "dev");
    const auto expected_arguments = std::vector<std::string>{
        "--distribution",
        "Ubuntu 22.04",
        "--cd",
        R"(\\wsl$\Ubuntu 22.04\home\user)",
    };
    CHECK(plan.resolved.command == std::vector<std::string>({
        R"(C:\Windows\System32\wsl.exe)", "--distribution", "Ubuntu 22.04", "--cd", R"(\\wsl$\Ubuntu 22.04\home\user)"
    }));
    CHECK(plan.process.executable == R"(C:\Windows\System32\wsl.exe)");
    CHECK(plan.process.arguments == expected_arguments);
    CHECK(plan.resolved.environment.at("WSLENV")
        == "EXISTING/p:PATH/l:SHARED/u:Case:GLOBAL_ONLY:SESSION_ONLY");
    CHECK(plan.resolved.environment.at("WSLENV").find("session value") == std::string::npos);

    auto overridden = configuration;
    overridden.settings.environment.emplace("WSLENV", "CUSTOM/u");
    const auto override_plan = launcher.plan(overridden, "project-one", "dev");
    CHECK(override_plan.resolved.environment.at("WSLENV")
        == "CUSTOM/u:Case:GLOBAL_ONLY:SESSION_ONLY:SHARED");

    configuration.projects[0].sessions[0].environment.emplace("BAD:NAME", "bad");
    check_error("invalid_wsl_environment_name", [&] {
        launcher.plan(configuration, "project-one", "dev");
    });
}

void test_project_selection()
{
    const auto configuration = sample_configuration();
    auto parsed = terminal::parse_configuration(terminal::serialize_configuration(configuration));
    parsed.projects[1].sessions[0].profile_id = "BUILTIN.CMD";
    CHECK(parsed.projects.size() == 2);
    CHECK(parsed.projects[0].sessions[0].id == parsed.projects[1].sessions[0].id);

    auto platform = sample_platform();
    platform.windows_terminal.reset();
    terminal::Launcher launcher(platform);
    const auto first = launcher.plan(parsed, "project-one", "dev");
    const auto second = launcher.plan(parsed, "PROJECT-TWO", "DEV");
    CHECK(first.resolved.profile.id == "custom.tool");
    CHECK(second.resolved.profile.id == "builtin.cmd");
    CHECK(second.process.executable == R"(C:\Windows\System32\cmd.exe)");
    CHECK(second.process.working_directory == R"(C:\Work Space)");
}

void test_launch_errors()
{
    auto configuration = sample_configuration();
    auto platform = sample_platform();
    terminal::Launcher launcher(platform);
    check_error("project_not_found", [&] { launcher.plan(configuration, "missing", "dev"); });
    check_error("session_not_found", [&] { launcher.plan(configuration, "project-one", "missing"); });
    configuration.projects[0].sessions[0].profile_id = "missing";
    check_error("profile_not_found", [&] { launcher.plan(configuration, "project-one", "dev"); });

    configuration = sample_configuration();
    platform.directories.erase(configuration.projects[0].sessions[0].working_directory);
    check_error("working_directory_not_found", [&] { launcher.plan(configuration, "project-one", "dev"); });

    platform = sample_platform();
    platform.executables.erase(configuration.profiles[2].command.front());
    check_error("executable_not_found", [&] { launcher.plan(configuration, "project-one", "dev"); });
}

void test_windows_path_validation()
{
    CHECK(terminal::is_windows_absolute_path(R"(C:\)"));
    CHECK(terminal::is_windows_absolute_path(R"(C:\Work Space\project)"));
    CHECK(terminal::is_windows_absolute_path(R"(\\server\share\directory)"));
    CHECK(terminal::is_windows_absolute_path(R"(\\wsl.localhost\Ubuntu\home\user)"));
    CHECK(!terminal::is_windows_absolute_path("C:work"));
    CHECK(!terminal::is_windows_absolute_path(R"(\rooted)"));
    CHECK(!terminal::is_windows_absolute_path(R"(\\server)"));
    CHECK(!terminal::is_windows_absolute_path(R"(\\?\C:\work)"));
    CHECK(!terminal::is_windows_absolute_path(R"(C:\bad"path)"));
    CHECK(!terminal::is_windows_absolute_path("relative"));
}

void test_windows_terminal_semicolon_escaping()
{
    const std::string original = R"(start\;middle;end;)";
    const auto escaped = terminal::escape_windows_terminal_argument(original);
    CHECK(escaped == R"(start\\;middle\;end\;)");
    CHECK(!has_windows_terminal_delimiter(escaped));
    CHECK(windows_terminal_unescape(escaped) == original);
    CHECK(terminal::escape_windows_terminal_argument("plain") == "plain");
}

void test_windows_argument_quoting()
{
    CHECK(terminal::quote_windows_argument("") == R"("")");
    CHECK(terminal::quote_windows_argument("simple") == R"("simple")");
    CHECK(terminal::quote_windows_argument("a b") == R"("a b")");
    CHECK(terminal::quote_windows_argument(R"(a"b)") == R"("a\"b")");
    const std::string trailing_path = R"(C:\path\)";
    const std::string quoted_trailing_path = R"("C:\path\\")";
    CHECK(terminal::quote_windows_argument(trailing_path) == quoted_trailing_path);

    const std::vector<std::string> command{
        R"(C:\Program Files\Tool\tool.exe)",
        "",
        "plain",
        "two words",
        "tab\tvalue",
        R"(say "hello")",
        R"(C:\trailing\)",
        R"(slash\"quote)",
        R"(slash\\")",
        R"(; & | ^ %PATH% ! ` $)",
        "Unicode \u00e9\u754c",
    };
    CHECK(parse_windows_command(terminal::quote_windows_command(command)) == command);

    const std::string alphabet = "a \"\\;\t";
    std::size_t combinations = 1;
    for (std::size_t length = 0; length <= 4; ++length) {
        for (std::size_t code = 0; code < combinations; ++code) {
            auto value = code;
            std::string argument;
            for (std::size_t position = 0; position < length; ++position) {
                argument.push_back(alphabet[value % alphabet.size()]);
                value /= alphabet.size();
            }
            CHECK(parse_windows_command(terminal::quote_windows_command({ argument }))
                == std::vector<std::string>{ argument });
        }
        combinations *= alphabet.size();
    }
}

void test_bootstrap_validation()
{
    terminal::BootstrapRequest request{
        { R"(C:\Tools\tool.exe)", R"(say "hello")", "two words" },
        R"(C:\Work Space)",
        { { "KEY", "value \u00e9\u754c" } },
        {},
    };
    const auto encoded = terminal::encode_bootstrap_request(request);
    const auto decoded = terminal::decode_bootstrap_request(encoded);
    CHECK(decoded.command == request.command);
    CHECK(decoded.working_directory == request.working_directory);
    CHECK(decoded.environment == request.environment);
    check_error("invalid_bootstrap", [] { terminal::decode_bootstrap_request("A"); });
    check_error("invalid_bootstrap", [] { terminal::decode_bootstrap_request("AB"); });

    request.environment.emplace("LARGE", std::string(17000, 'x'));
    check_error("bootstrap_too_large", [&] { terminal::encode_bootstrap_request(request); });
}

using Test = std::pair<const char*, void (*)()>;

}

int main()
{
    const std::vector<Test> tests{
        { "default_and_wsl_profiles", test_default_and_wsl_profiles },
        { "configuration_round_trip_and_file_store", test_configuration_round_trip_and_file_store },
        { "configuration_rejects_invalid_data", test_configuration_rejects_invalid_data },
        { "windows_terminal_plan_and_bootstrap", test_windows_terminal_plan_and_bootstrap },
        { "windows_terminal_override", test_windows_terminal_override },
        { "conhost_fallback_and_preference", test_conhost_fallback_and_preference },
        { "wsl_launch", test_wsl_launch },
        { "project_selection", test_project_selection },
        { "launch_errors", test_launch_errors },
        { "windows_path_validation", test_windows_path_validation },
        { "windows_terminal_semicolon_escaping", test_windows_terminal_semicolon_escaping },
        { "windows_argument_quoting", test_windows_argument_quoting },
        { "bootstrap_validation", test_bootstrap_validation },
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
    std::cout << tests.size() - static_cast<std::size_t>(failures) << "/" << tests.size() << " tests passed\n";
    return failures == 0 ? 0 : 1;
}
