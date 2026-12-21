#include "fake_platform.h"

#include "terminal/agent.h"
#include "terminal/config.h"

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

class Log final : public terminal::AgentCallLog {
public:
    std::vector<terminal::AgentCallLogEntry> entries;

    void append(const terminal::AgentCallLogEntry& entry) override
    {
        entries.push_back(entry);
    }
};

class TemporaryDirectory {
public:
    TemporaryDirectory()
    {
        const auto suffix = std::chrono::steady_clock::now().time_since_epoch().count();
        path_ = std::filesystem::temp_directory_path()
            / ("terminal-agent-tests-" + std::to_string(suffix));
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

terminal::AgentProviderConfig provider_configuration()
{
    return terminal::AgentProviderConfig{
        "test",
        "Test Agent",
        "agent.exe",
        { "--safe" },
        "--prompt",
        true,
    };
}

FakePlatform provider_platform()
{
    FakePlatform platform;
    platform.executables.emplace("agent.exe", R"(C:\Agents\agent.exe)");
    return platform;
}

void test_provider_argv()
{
    auto platform = provider_platform();
    terminal::ConfiguredAgentProvider provider(provider_configuration(), platform);
    CHECK(provider.name() == "Test Agent");
    CHECK(provider.detect_installed());
    const auto arguments = provider.build_argv("question with spaces ; & \"quotes\"");
    CHECK(arguments == std::vector<std::string>({
        R"(C:\Agents\agent.exe)",
        "--safe",
        "--prompt",
        "question with spaces ; & \"quotes\"",
    }));

    auto disabled_configuration = provider_configuration();
    disabled_configuration.enabled = false;
    terminal::ConfiguredAgentProvider disabled(disabled_configuration, platform);
    CHECK(disabled.detect_installed());
    check_error("provider_disabled", [&] { disabled.build_argv("question"); });
    platform.executables.erase("agent.exe");
    CHECK(!provider.detect_installed());
    check_error("provider_not_installed", [&] { provider.build_argv("question"); });
}

void test_context_selection_and_redaction()
{
    terminal::TerminalContext context{
        "tool --token abc123",
        {
            "first line",
            "password=secret",
            "third line",
            "Bearer abcdef",
        },
        R"(D:\Work Space)",
    };
    terminal::ContextSelection selection;
    selection.include_last_command = true;
    selection.include_output = true;
    selection.include_working_directory = true;
    selection.output_lines = 2;
    const auto built = terminal::ContextBuilder{}.build(context, selection, "explain");
    CHECK(built.prompt.find("explain") != std::string::npos);
    CHECK(built.prompt.find("third line") != std::string::npos);
    CHECK(built.prompt.find("Bearer abcdef") == std::string::npos);
    CHECK(built.prompt.find("first line") == std::string::npos);
    CHECK(built.prompt.find("abc123") == std::string::npos);
    CHECK(built.prompt.find("secret") == std::string::npos);
    CHECK(built.prompt.find("abcdef") == std::string::npos);
    CHECK(built.prompt.find(R"(D:\Work Space)") != std::string::npos);
    CHECK(built.redaction_count >= 2);

    const auto question_only = terminal::ContextBuilder{}.build(context, {}, "question only");
    CHECK(question_only.prompt.find("tool --token") == std::string::npos);
    CHECK(question_only.prompt.find("third line") == std::string::npos);
    CHECK(question_only.prompt.find(R"(D:\Work Space)") == std::string::npos);
}

void test_redaction_patterns()
{
    const std::string input =
        "api_key = \"supersecret\"\n"
        "ghp_abcdefgh123\n"
        "https://user:pass@example.com\n"
        "-----BEGIN PRIVATE KEY-----\nabc123\n-----END PRIVATE KEY-----\n"
        "eyJaaaa.bbbb.cccc";
    const auto result = terminal::redact_secrets(input);
    CHECK(result.text.find("supersecret") == std::string::npos);
    CHECK(result.text.find("ghp_abcdefgh123") == std::string::npos);
    CHECK(result.text.find("user:pass") == std::string::npos);
    CHECK(result.text.find("abc123") == std::string::npos);
    CHECK(result.text.find("eyJaaaa.bbbb.cccc") == std::string::npos);
    CHECK(result.count >= 5);
}

void test_size_limits()
{
    terminal::TerminalContext context;
    context.output_lines = { std::string(12001, 'x') };
    terminal::ContextSelection selection;
    selection.include_output = true;
    selection.output_lines = 1;
    check_error("context_too_large", [&] {
        terminal::ContextBuilder{}.build(context, selection, "q");
    });
    selection.output_lines = 201;
    check_error("context_lines_too_large", [&] {
        terminal::ContextBuilder{}.build(context, selection, "q");
    });
    std::string expanding_question;
    for (int index = 0; index < 1000; ++index) {
        expanding_question += "token=a ";
    }
    check_error("context_too_large", [&] {
        terminal::ContextBuilder{}.build(terminal::TerminalContext{}, {}, expanding_question);
    });
}

void test_confirmation_and_logging()
{
    auto platform = provider_platform();
    terminal::ConfiguredAgentProvider provider(provider_configuration(), platform);
    Log log;
    terminal::AgentHelper helper(log);
    terminal::TerminalContext context{
        "command",
        { "unique-output-secret" },
        R"(C:\Work Space)",
    };
    terminal::ContextSelection selection;
    selection.include_output = true;
    selection.output_lines = 20;
    check_error("confirmation_required", [&] {
        helper.prepare_call(provider, context, selection, "question", false);
    });
    CHECK(log.entries.empty());
    const auto prepared = helper.prepare_call(provider, context, selection, "unique-question-sentence", true);
    CHECK(log.entries.size() == 1);
    CHECK(prepared.argv.back() == prepared.context.prompt);
    CHECK(log.entries[0].prompt_bytes == prepared.context.prompt.size());
    CHECK(log.entries[0].event == "prepared");
    CHECK(log.entries[0].user_confirmed);
    CHECK(!log.entries[0].process_started);
    CHECK(log.entries[0].include_output);
    CHECK(log.entries[0].output_lines == 1);

    TemporaryDirectory directory;
    const auto path = directory.path() / "logs" / "agent.jsonl";
    terminal::FileAgentCallLog file_log(path, 4096);
    terminal::AgentHelper file_helper(file_log);
    file_helper.prepare_call(provider, context, selection, "another-unique-question", true);
    auto outcome = log.entries[0];
    outcome.event = "completed";
    outcome.process_started = true;
    outcome.exit_code = 0;
    outcome.reply_bytes = 123;
    file_log.append(outcome);
    const auto content = read_file(path);
    CHECK(content.find("Test Agent") != std::string::npos);
    CHECK(content.find("prompt_bytes") != std::string::npos);
    CHECK(content.find("\"event\":\"completed\"") != std::string::npos);
    CHECK(content.find("\"process_started\":true") != std::string::npos);
    CHECK(content.find("\"reply_bytes\":123") != std::string::npos);
    CHECK(content.find("unique-output-secret") == std::string::npos);
    CHECK(content.find("another-unique-question") == std::string::npos);

    terminal::FileAgentCallLog full_log(directory.path() / "full.jsonl", 10);
    check_error("agent_log_full", [&] {
        full_log.append(log.entries[0]);
    });
}

void test_provider_config_round_trip()
{
    auto configuration = terminal::default_configuration();
    CHECK(!configuration.agent_helper.runner_enabled);
    CHECK(configuration.agent_helper.providers.size() == 6);
    CHECK(configuration.agent_helper.providers[0].id == "claude-code");
    CHECK(configuration.agent_helper.providers[1].prefix_arguments == std::vector<std::string>({ "exec" }));
    CHECK(configuration.agent_helper.providers[4].id == "local-lfm");
    CHECK(configuration.agent_helper.providers[5].id == "local-jarvis");
    for (const auto& provider : configuration.agent_helper.providers) {
        CHECK(!provider.enabled);
    }
    configuration.agent_helper.selected_provider = "local-lfm";
    configuration.agent_helper.runner_enabled = true;
    configuration.agent_helper.providers.push_back(provider_configuration());
    const auto parsed = terminal::parse_configuration(terminal::serialize_configuration(configuration));
    CHECK(parsed.agent_helper.selected_provider == "local-lfm");
    CHECK(parsed.agent_helper.runner_enabled);
    CHECK(parsed.agent_helper.providers.size() == 7);
    CHECK(parsed.agent_helper.providers[6].prefix_arguments == std::vector<std::string>({ "--safe" }));
    CHECK(parsed.agent_helper.providers[6].prompt_option == "--prompt");
}

using Test = std::pair<const char*, void (*)()>;

}

int main()
{
    const std::vector<Test> tests{
        { "provider_argv", test_provider_argv },
        { "context_selection_and_redaction", test_context_selection_and_redaction },
        { "redaction_patterns", test_redaction_patterns },
        { "size_limits", test_size_limits },
        { "confirmation_and_logging", test_confirmation_and_logging },
        { "provider_config_round_trip", test_provider_config_round_trip },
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
