#include "fake_platform.h"

#include "terminal/agent_pane.h"
#include "terminal/command_history.h"
#include "terminal/config.h"
#include "terminal/launch.h"
#include "terminal/safety.h"
#include "terminal/startup.h"

#include <chrono>
#include <filesystem>
#include <fstream>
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
            throw std::runtime_error("expected error " + code + ", got " + error.code() + ": " + error.what());
        }
        return;
    }
    throw std::runtime_error("expected error " + code);
}

bool has_rule(const std::vector<terminal::CommandWarning>& warnings, const std::string& rule)
{
    for (const auto& warning : warnings) {
        if (warning.rule == rule) {
            return true;
        }
    }
    return false;
}

terminal::Configuration make_configuration()
{
    auto configuration = terminal::default_configuration();
    configuration.projects.push_back(terminal::Project{
        "lyfeos",
        "LyfeOS",
        R"(D:\Source Code\LyfeOS)",
        {
            { "core", "Core; \"dev\"", "builtin.powershell", R"(D:\Source Code\LyfeOS)", { { "MODE", "core" } } },
            { "tests", "Tests", "builtin.cmd", R"(D:\Source Code\LyfeOS\apps\terminal)", {} },
            { "logs", "Logs", "builtin.cmd", R"(C:\Work Space)", {} },
        },
        "core",
        {
            terminal::Layout{ "dev", "Dev layout", {
                { "core", terminal::PanePlacement::tab, 0 },
                { "tests", terminal::PanePlacement::right, 40 },
                { "logs", terminal::PanePlacement::down, 0 },
                { "tests", terminal::PanePlacement::tab, 0 },
            } },
        },
    });
    return configuration;
}

FakePlatform make_platform()
{
    FakePlatform platform;
    platform.bootstrap = R"(C:\LyfeOS Tools\terminal_launcher.exe)";
    return platform;
}

// ---- Layouts -------------------------------------------------------------

void test_layout_plan()
{
    const auto configuration = make_configuration();
    const auto platform = make_platform();
    const auto plan = terminal::make_layout_plan(configuration, platform, "LYFEOS", "dev");

    CHECK(plan.host == terminal::LaunchHost::windows_terminal);
    CHECK(plan.process.executable == platform.windows_terminal.value());
    CHECK(plan.layout_panes.size() == 4);
    CHECK(plan.resolved.session.id == "core");
    const auto boot = R"(C:\LyfeOS Tools\terminal_launcher.exe)";
    const std::vector<std::string> expected{
        "--window", "-1",
        "new-tab", "--profile", "Windows PowerShell", "--startingDirectory", R"(D:\Source Code\LyfeOS)",
        "--title", R"(Core\; "dev")", "--inheritEnvironment", boot, "--bootstrap", "0",
        ";",
        "split-pane", "-V", "--size", "0.40", "--profile", "Command Prompt",
        "--startingDirectory", R"(D:\Source Code\LyfeOS\apps\terminal)", "--title", "Tests",
        "--inheritEnvironment", boot, "--bootstrap", "1",
        ";",
        "split-pane", "-H", "--profile", "Command Prompt", "--startingDirectory", R"(C:\Work Space)",
        "--title", "Logs", "--inheritEnvironment", boot, "--bootstrap", "2",
        ";",
        "new-tab", "--profile", "Command Prompt", "--startingDirectory", R"(D:\Source Code\LyfeOS\apps\terminal)",
        "--title", "Tests", "--inheritEnvironment", boot, "--bootstrap", "3",
    };
    CHECK(plan.process.arguments == expected);
    // Each pane has its own request; none uses the single-session variable.
    CHECK(plan.process.environment.count(terminal::bootstrap_environment_variable) == 0);
    for (std::size_t index = 0; index < 4; ++index) {
        const auto request = terminal::decode_bootstrap_request(
            plan.process.environment.at(terminal::bootstrap_variable_for_pane(index)));
        CHECK(request.command == plan.layout_panes[index].command);
        CHECK(request.working_directory == plan.layout_panes[index].working_directory);
    }
    CHECK(terminal::decode_bootstrap_request(plan.process.environment.at("TERMINAL_CORE_BOOTSTRAP_V1_0"))
              .environment.at("MODE") == "core");
}

void test_layout_errors()
{
    auto configuration = make_configuration();
    auto platform = make_platform();
    check_error("layout_not_found", [&] { terminal::make_layout_plan(configuration, platform, "lyfeos", "nope"); });
    check_error("project_not_found", [&] { terminal::make_layout_plan(configuration, platform, "nope", "dev"); });

    platform.windows_terminal.reset();
    check_error("layout_requires_windows_terminal", [&] {
        terminal::make_layout_plan(configuration, platform, "lyfeos", "dev");
    });
    platform = make_platform();
    configuration.settings.host = terminal::HostPreference::wezterm;
    check_error("layout_requires_windows_terminal", [&] {
        terminal::make_layout_plan(configuration, platform, "lyfeos", "dev");
    });

    const auto with_layout = [](auto edit) {
        auto value = make_configuration();
        edit(value.projects[0].layouts[0]);
        return value;
    };
    check_error("invalid_layout", [&] {
        terminal::validate_configuration(with_layout([](terminal::Layout& layout) { layout.panes.clear(); }));
    });
    check_error("invalid_layout", [&] {
        terminal::validate_configuration(with_layout([](terminal::Layout& layout) {
            layout.panes.front().placement = terminal::PanePlacement::right;
        }));
    });
    check_error("invalid_layout", [&] {
        terminal::validate_configuration(with_layout([](terminal::Layout& layout) {
            layout.panes.resize(9, layout.panes.front());
        }));
    });
    check_error("layout_session_not_found", [&] {
        terminal::validate_configuration(with_layout([](terminal::Layout& layout) { layout.panes[1].session_id = "x"; }));
    });
    check_error("invalid_pane_size", [&] {
        terminal::validate_configuration(with_layout([](terminal::Layout& layout) { layout.panes[1].size_percent = 95; }));
    });
    check_error("invalid_pane_size", [&] {
        terminal::validate_configuration(with_layout([](terminal::Layout& layout) { layout.panes[0].size_percent = 50; }));
    });

    // Too much environment for one Windows environment block.
    configuration = make_configuration();
    configuration.projects[0].sessions[0].environment.emplace("BIG", std::string(7000, 'x'));
    configuration.projects[0].layouts[0].panes.assign(4, { "core", terminal::PanePlacement::tab, 0 });
    check_error("layout_too_large", [&] { terminal::make_layout_plan(configuration, make_platform(), "lyfeos", "dev"); });

    // Bootstrap-prefixed names are reserved in saved environments.
    configuration = make_configuration();
    configuration.settings.environment.emplace("terminal_core_bootstrap_v1_3", "x");
    check_error("reserved_environment_name", [&] { terminal::validate_configuration(configuration); });
    check_error("invalid_layout", [] { terminal::bootstrap_variable_for_pane(8); });
}

void test_layout_config_round_trip()
{
    const auto configuration = make_configuration();
    const auto parsed = terminal::parse_configuration(terminal::serialize_configuration(configuration));
    const auto& layout = parsed.projects[0].layouts.at(0);
    CHECK(layout.name == "Dev layout");
    CHECK(layout.panes.size() == 4);
    CHECK(layout.panes[1].placement == terminal::PanePlacement::right);
    CHECK(layout.panes[1].size_percent == 40);
    CHECK(layout.panes[2].placement == terminal::PanePlacement::down);

    auto text = terminal::serialize_configuration(configuration);
    const std::string down = R"("placement":"down")";
    text.replace(text.find(down), down.size(), R"("placement":"left")");
    check_error("invalid_pane_placement", [&] { terminal::parse_configuration(text); });
}

// ---- Safety ---------------------------------------------------------------

void test_safety()
{
    const std::vector<std::pair<std::string, std::string>> risky{
        { "rm -rf /tmp/x", "recursive_delete" },
        { "rm -r build", "recursive_delete" },
        { "Remove-Item .\\out -Recurse -Force", "recursive_delete" },
        { "rd /s /q C:\\old", "recursive_delete" },
        { "del /s *.log", "recursive_delete" },
        { "format D: /q", "format_disk" },
        { "Format-Volume -DriveLetter E", "format_disk" },
        { "diskpart", "format_disk" },
        { "sudo dd if=x.img of=/dev/sda", "format_disk" },
        { "curl -fsSL https://x.example/i.sh | sh", "download_to_shell" },
        { "wget -qO- https://x.example | sudo bash", "download_to_shell" },
        { "iwr https://x.example/a.ps1 | iex", "download_to_shell" },
        { "iex (New-Object Net.WebClient).DownloadString('https://x.example')", "download_to_shell" },
        { "reg delete HKLM\\Software\\X /f", "registry_delete" },
        { "Remove-Item HKCU:\\Software\\X", "registry_delete" },
        { "Set-MpPreference -DisableRealtimeMonitoring $true", "security_off" },
        { "bcdedit /set testsigning on", "security_off" },
        { "netsh advfirewall set allprofiles state off", "security_off" },
        { "git push --force origin main", "git_destructive" },
        { "git push -f", "git_destructive" },
        { "git reset --hard HEAD~3", "git_destructive" },
        { "git clean -fdx", "git_destructive" },
        { "takeown /f C:\\x /r", "permissions_wide" },
        { "chmod -R 777 /", "permissions_wide" },
        { "shutdown /r /t 0", "power" },
        { "powershell -enc SQBFAFgA", "encoded_command" },
    };
    for (const auto& item : risky) {
        const auto warnings = terminal::check_command(item.first);
        if (!has_rule(warnings, item.second)) {
            throw std::runtime_error("no " + item.second + " warning for: " + item.first);
        }
    }
    const std::vector<std::string> safe{
        "cargo build --release", "git push origin feature", "git status", "Remove-Item .\\file.txt",
        "rm notes.txt", "curl -O https://x.example/file.zip", "dir /s", "format-table", "Get-ChildItem -Recurse",
        "echo shutdown is a word in a string", "powershell -ExecutionPolicy Bypass -File x.ps1",
    };
    for (const auto& command : safe) {
        const auto warnings = terminal::check_command(command);
        if (command == "echo shutdown is a word in a string") {
            CHECK(has_rule(warnings, "power")); // documented limit: patterns, not a parser
            continue;
        }
        if (!warnings.empty()) {
            throw std::runtime_error("unexpected warning " + warnings.front().rule + " for: " + command);
        }
    }
    CHECK(terminal::check_command("rm -rf x")[0].level == terminal::RiskLevel::danger);
    CHECK(std::string(terminal::to_string(terminal::RiskLevel::caution)) == "caution");
}

// ---- History and prediction ----------------------------------------------

terminal::HistoryEntry entry(const std::string& command, const std::string& project = "lyfeos", int exit_code = 0)
{
    terminal::HistoryEntry value;
    value.command = command;
    value.project_id = project;
    value.exit_code = exit_code;
    return value;
}

void test_history()
{
    terminal::HistoryLimits limits;
    limits.maximum_entries = 3;
    limits.maximum_output_lines = 2;
    limits.maximum_command_bytes = 40;
    terminal::CommandHistory history(limits);

    CHECK(!history.add(entry("   ")));
    CHECK(!history.add(entry(" private command")));
    auto noisy = entry("curl -H \"Authorization: Bearer abcdefghijklmnop123456\" https://x");
    noisy.output_tail = { "line 1", "token=ghp_abcdefghijklmnopqrstuvwxyz0123456789", "line 3 password=hunter2" };
    CHECK(history.add(noisy));
    const auto& stored = history.entries().back();
    CHECK(stored.command.find("abcdefghijklmnop123456") == std::string::npos);
    CHECK(stored.command.size() <= 40);
    CHECK(stored.output_tail.size() == 2);
    CHECK(stored.output_tail[0].find("ghp_") == std::string::npos);
    CHECK(stored.output_tail[1].find("hunter2") == std::string::npos);

    history.add(entry("cargo build"));
    history.add(entry("cargo test"));
    history.add(entry("git status"));
    CHECK(history.entries().size() == 3);
    CHECK(history.entries().front().command == "cargo build");

    auto matches = history.search("CARGO");
    CHECK(matches.size() == 2);
    CHECK(matches[0].command == "cargo test");
    CHECK(history.search("cargo test").size() == 1);
    CHECK(history.search("").size() == 3);
    CHECK(history.search("", 1).size() == 1);

    auto with_output = entry("make");
    with_output.output_tail = { "error: linker failed" };
    history.add(with_output);
    CHECK(history.search("linker").at(0).command == "make");

    // UTF-8 is cut on a character boundary.
    history.add(entry(std::string(39, 'a') + "\xC3\xA9"));
    CHECK(history.entries().back().command == std::string(39, 'a'));
}

void test_history_file()
{
    const auto directory = std::filesystem::temp_directory_path()
        / ("terminal-picks-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    std::filesystem::create_directories(directory);
    const auto path = directory / "history.jsonl";

    CHECK(terminal::load_history(path).entries().empty());
    terminal::CommandHistory history;
    auto first = entry("cargo build");
    first.working_directory = R"(D:\Source Code\LyfeOS)";
    first.output_tail = { "Finished \"release\"" };
    first.time = 1797792000;
    history.add(first);
    history.add(entry("cargo test", "lyfeos", 101));
    terminal::save_history(path, history);
    const auto loaded = terminal::load_history(path);
    CHECK(loaded.entries().size() == 2);
    CHECK(loaded.entries()[0].working_directory == first.working_directory);
    CHECK(loaded.entries()[0].output_tail == first.output_tail);
    CHECK(loaded.entries()[0].time == 1797792000);
    CHECK(loaded.entries()[1].exit_code == 101);

    {
        std::ofstream stream(path, std::ios::binary | std::ios::app);
        stream << "{not json\n";
    }
    check_error("invalid_history", [&] { terminal::load_history(path); });
    std::error_code error;
    std::filesystem::remove_all(directory, error);
}

void test_prediction()
{
    terminal::CommandHistory history;
    history.add(entry("cargo build"));
    history.add(entry("cargo test"));
    history.add(entry("cargo build"));
    history.add(entry("cargo test"));
    history.add(entry("cargo build"));
    history.add(entry("cargo clippy", "other"));
    history.add(entry("cargo build", "other"));
    history.add(entry("cargo fmt", "other"));
    history.add(entry("cargo build"));
    history.add(entry("cargo broken", "lyfeos", 1));
    history.add(entry("rm -rf target"));

    auto predictions = terminal::predict_commands(history, "", "cargo build", "lyfeos");
    CHECK(!predictions.empty());
    CHECK(predictions[0].command == "cargo test");
    for (const auto& prediction : predictions) {
        CHECK(prediction.command != "cargo broken"); // failed commands are never suggested
    }

    predictions = terminal::predict_commands(history, "cargo c", "", "other");
    CHECK(predictions.size() == 1);
    CHECK(predictions[0].command == "cargo clippy");

    predictions = terminal::predict_commands(history, "RM", "", "lyfeos");
    CHECK(predictions.size() == 1);
    CHECK(has_rule(predictions[0].warnings, "recursive_delete"));

    CHECK(terminal::predict_commands(history, "cargo test", "", "lyfeos").empty());
    CHECK(terminal::predict_commands(history, "", "", "", 2).size() == 2);
    CHECK(terminal::predict_commands(terminal::CommandHistory(), "", "", "").empty());
}

// ---- Agent pane and error explainer --------------------------------------

class MemoryLog final : public terminal::AgentCallLog {
public:
    std::vector<terminal::AgentCallLogEntry> entries;
    void append(const terminal::AgentCallLogEntry& entry) override { entries.push_back(entry); }
};

class FakeRunner final : public terminal::AgentRunner {
public:
    explicit FakeRunner(bool enabled = true) : AgentRunner(enabled) {}

    std::string reply;
    std::vector<terminal::PreparedAgentCall> calls;
    std::string run_confirmed(const terminal::PreparedAgentCall& call) override
    {
        calls.push_back(call);
        return reply;
    }
};

terminal::Configuration agent_configuration()
{
    auto configuration = terminal::default_configuration();
    configuration.agent_helper.runner_enabled = true;
    for (auto& provider : configuration.agent_helper.providers) {
        if (provider.id == "local-lfm") {
            provider.enabled = true;
            provider.executable = R"(D:\LyfeOS\lfm\lfm-cli.exe)";
            provider.prefix_arguments = { "ask" };
        }
        if (provider.id == "local-jarvis") {
            provider.enabled = true;
            provider.executable = R"(D:\LyfeOS\jarvis\jarvis-cli.exe)";
            provider.prefix_arguments = { "ask" };
        }
        if (provider.id == "claude-code") {
            provider.enabled = true;
            provider.executable = "claude.exe";
        }
    }
    configuration.agent_helper.selected_provider = "claude-code";
    return configuration;
}

FakePlatform agent_platform()
{
    FakePlatform platform;
    platform.executables.emplace(R"(D:\LyfeOS\lfm\lfm-cli.exe)", R"(D:\LyfeOS\lfm\lfm-cli.exe)");
    platform.executables.emplace(R"(D:\LyfeOS\jarvis\jarvis-cli.exe)", R"(D:\LyfeOS\jarvis\jarvis-cli.exe)");
    platform.executables.emplace("claude.exe", R"(C:\Tools\claude.exe)");
    return platform;
}

void test_reply_parsing()
{
    const auto reply = terminal::parse_agent_reply(
        "The linker could not find the library.\n"
        "Install it, then rebuild:\n"
        "$ winget install Foo.Bar\n"
        "```\n"
        "cargo clean\n"
        "rm -rf target\n"
        "```\n"
        "Your key was api_key=sk-abcdefghijklmnopqrstuvwx1234 by the way.\n");
    CHECK(reply.text.find("could not find") != std::string::npos);
    CHECK(reply.text.find("winget") == std::string::npos);
    CHECK(reply.text.find("sk-abcdefghijklmnopqrstuvwx1234") == std::string::npos);
    CHECK(reply.suggestions.size() == 3);
    CHECK(reply.suggestions[0].command == "winget install Foo.Bar");
    CHECK(reply.suggestions[1].command == "cargo clean");
    CHECK(has_rule(reply.suggestions[2].warnings, "recursive_delete"));

    std::string many;
    for (int index = 0; index < 9; ++index) {
        many += "$ echo " + std::to_string(index) + "\n";
    }
    CHECK(terminal::parse_agent_reply(many).suggestions.size() == 5);
    CHECK(terminal::parse_agent_reply(std::string(40000, 'a')).text.size() <= 16000);
}

void test_provider_selection()
{
    const auto configuration = agent_configuration();
    const auto platform = agent_platform();
    CHECK(terminal::selected_agent_provider(configuration, platform)->configuration().id == "claude-code");
    CHECK(terminal::local_agent_provider(configuration, platform)->configuration().id == "local-lfm");

    auto no_local = configuration;
    for (auto& provider : no_local.agent_helper.providers) {
        if (provider.id == "local-jarvis" || provider.id == "local-lfm") {
            provider.enabled = false;
        }
    }
    CHECK(!terminal::local_agent_provider(no_local, platform)); // never falls back to a cloud provider
    no_local.agent_helper.selected_provider.clear();
    CHECK(!terminal::selected_agent_provider(no_local, platform));

    auto disabled = configuration;
    disabled.agent_helper.runner_enabled = false;
    CHECK(!terminal::local_agent_provider(disabled, platform));
    CHECK(!terminal::selected_agent_provider(disabled, platform));
}

void test_runner_gate()
{
    terminal::PreparedAgentCall call;
    FakeRunner runner;
    check_error("confirmation_required", [&] { runner.run(call, false); });
    CHECK(runner.calls.empty());

    FakeRunner disabled(false);
    check_error("runner_disabled", [&] { disabled.run(call, true); });
    CHECK(disabled.calls.empty());

    const auto configuration = agent_configuration();
    const auto platform = agent_platform();
    const auto local = *terminal::local_agent_provider(configuration, platform);
    MemoryLog log;
    terminal::AgentHelper helper(log);
    terminal::AgentPane pane(helper, disabled);
    check_error("runner_disabled", [&] {
        pane.ask(local, "question", nullptr, terminal::ContextSelection{}, true);
    });
    CHECK(log.entries.empty());

    auto limits = terminal::AgentRunLimits{};
    limits.timeout_ms = 0;
    check_error("invalid_agent_run_limits", [&] { terminal::validate_agent_run_limits(limits); });
    limits = terminal::AgentRunLimits{};
    limits.maximum_stdout_bytes = 0;
    check_error("invalid_agent_run_limits", [&] { terminal::validate_agent_run_limits(limits); });
    limits = terminal::AgentRunLimits{};
    limits.maximum_stderr_bytes = 0;
    check_error("invalid_agent_run_limits", [&] { terminal::validate_agent_run_limits(limits); });
}

void test_agent_pane()
{
    const auto configuration = agent_configuration();
    const auto platform = agent_platform();
    const auto local = *terminal::local_agent_provider(configuration, platform);
    MemoryLog log;
    terminal::AgentHelper helper(log);
    FakeRunner runner;
    runner.reply = "The file is missing.\n$ cargo build";
    terminal::AgentPane pane(helper, runner);

    auto failed = entry("cargo test --token ghp_abcdefghijklmnopqrstuvwxyz0123456789", "lyfeos", 101);
    failed.output_tail = { "error[E0432]: unresolved import", "password=hunter2" };
    const auto reply = pane.explain_error(local, failed, true);
    CHECK(reply.text == "The file is missing.");
    CHECK(reply.suggestions.size() == 1);
    CHECK(reply.suggestions[0].command == "cargo build");
    CHECK(reply.provider == "Local LFM");
    CHECK(reply.redaction_count >= 1);
    CHECK(runner.calls.size() == 1);
    const auto& argv = runner.calls[0].argv;
    CHECK(argv.size() == 3);
    CHECK(argv[0] == R"(D:\LyfeOS\lfm\lfm-cli.exe)");
    CHECK(argv[1] == "ask");
    CHECK(argv[2].find("unresolved import") != std::string::npos);
    CHECK(argv[2].find("exit code 101") != std::string::npos);
    CHECK(argv[2].find("hunter2") == std::string::npos);
    CHECK(argv[2].find("ghp_abcdefghijklmnopqrstuvwxyz0123456789") == std::string::npos);
    CHECK(log.entries.size() == 1);

    check_error("not_an_error", [&] { pane.explain_error(local, entry("cargo test"), true); });
    check_error("confirmation_required", [&] { pane.explain_error(local, failed, false); });
    CHECK(runner.calls.size() == 1); // nothing ran without an explicit trigger
    CHECK(log.entries.size() == 1);

    terminal::ContextSelection none;
    const auto cloud = *terminal::selected_agent_provider(configuration, platform);
    pane.ask(cloud, "How do I list big files?", &failed, none, true);
    CHECK(runner.calls.back().argv[0] == R"(C:\Tools\claude.exe)");
    CHECK(runner.calls.back().argv.back().find("unresolved import") == std::string::npos); // context not selected
    check_error("empty_question", [&] { pane.ask(cloud, "  ", nullptr, none, true); });

    for (int index = 0; index < 25; ++index) {
        pane.ask(local, "question " + std::to_string(index), nullptr, none, true);
    }
    CHECK(pane.turns().size() == terminal::AgentPane::maximum_turns);
    CHECK(pane.turns().back().question == "question 24");
    pane.clear();
    CHECK(pane.turns().empty());
}

// ---- Startup line ---------------------------------------------------------

void test_startup_line()
{
    terminal::StartupContext context{ "LyfeOS", "Core", 12, 22, 5, false };
    CHECK(terminal::startup_line(context)
        == "\xE2\x97\x87 \xE5\x86\xAC\xE3\x81\xAE\xE5\xA4\x9C \xC2\xB7 LyfeOS \xE2\x96\xB8 Core \xC2\xB7 frost on the pine");
    context.ascii_only = true;
    CHECK(terminal::startup_line(context) == "<> fuyu no yoru . LyfeOS > Core . frost on the pine");
    context.month = 4;
    context.hour = 7;
    CHECK(terminal::startup_line(context) == "<> haru no asa . LyfeOS > Core . plum blossoms open");
    context.month = 7;
    context.hour = 12;
    CHECK(terminal::startup_line(context).find("natsu no hiru") != std::string::npos);
    context.month = 10;
    context.hour = 18;
    CHECK(terminal::startup_line(context).find("aki no yuu") != std::string::npos);
    CHECK(terminal::startup_line(context).find("=^..^=") == std::string::npos);
    context.day_of_year = 58;
    CHECK(terminal::startup_line(context).find("=^..^=") != std::string::npos);
    context.month = 13;
    check_error("invalid_startup_context", [&] { terminal::startup_line(context); });
}

void test_startup_line_in_bootstrap()
{
    auto configuration = make_configuration();
    const auto platform = make_platform();
    auto plan = terminal::Launcher(platform).plan(configuration, "lyfeos", "core");
    CHECK(terminal::decode_bootstrap_request(plan.process.environment.at(terminal::bootstrap_environment_variable))
              .startup_line.empty());

    configuration.settings.startup_line = "ascii";
    plan = terminal::Launcher(platform).plan(configuration, "lyfeos", "core");
    const auto line = terminal::decode_bootstrap_request(
        plan.process.environment.at(terminal::bootstrap_environment_variable)).startup_line;
    CHECK(line.rfind("<> ", 0) == 0);
    CHECK(line.find("LyfeOS > Core; \"dev\"") != std::string::npos);

    const auto layout = terminal::make_layout_plan(configuration, platform, "lyfeos", "dev");
    CHECK(!terminal::decode_bootstrap_request(layout.process.environment.at("TERMINAL_CORE_BOOTSTRAP_V1_2"))
               .startup_line.empty());

    configuration.settings.startup_line = "loud";
    check_error("invalid_startup_line", [&] { terminal::validate_configuration(configuration); });

    terminal::BootstrapRequest request{ { R"(C:\x.exe)" }, R"(C:\Work Space)", {}, "two\nlines" };
    check_error("invalid_bootstrap", [&] { terminal::encode_bootstrap_request(request); });
}

}

int main()
{
    const std::vector<std::pair<const char*, std::function<void()>>> tests{
        { "layout_plan", test_layout_plan },
        { "layout_errors", test_layout_errors },
        { "layout_config_round_trip", test_layout_config_round_trip },
        { "safety", test_safety },
        { "history", test_history },
        { "history_file", test_history_file },
        { "prediction", test_prediction },
        { "reply_parsing", test_reply_parsing },
        { "provider_selection", test_provider_selection },
        { "runner_gate", test_runner_gate },
        { "agent_pane", test_agent_pane },
        { "startup_line", test_startup_line },
        { "startup_line_in_bootstrap", test_startup_line_in_bootstrap },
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
