#include "terminal/agent_pane.h"

#include <sstream>
#include <utility>

namespace terminal {
namespace {

constexpr std::size_t maximum_reply_bytes = 16000;
constexpr std::size_t maximum_suggestions = 5;
constexpr std::size_t maximum_suggestion_bytes = 1000;

const char* const reply_format =
    "\n\nAnswer in plain language. Put each command you suggest on its own line starting with \"$ \". "
    "Commands are only shown to the user to copy; nothing is run automatically.";

std::string trim(const std::string& value)
{
    const auto first = value.find_first_not_of(" \t\r");
    if (first == std::string::npos) {
        return {};
    }
    return value.substr(first, value.find_last_not_of(" \t\r") - first + 1);
}

std::optional<ConfiguredAgentProvider> enabled_provider(
    const Configuration& configuration, const Platform& platform, const std::string& id)
{
    for (const auto& provider : configuration.agent_helper.providers) {
        if (provider.enabled && case_insensitive_equal(provider.id, id)) {
            return ConfiguredAgentProvider(provider, platform);
        }
    }
    return std::nullopt;
}

TerminalContext context_from(const HistoryEntry* entry)
{
    TerminalContext context;
    if (entry != nullptr) {
        context.last_command = entry->command;
        context.output_lines = entry->output_tail;
        context.working_directory = entry->working_directory;
    }
    return context;
}

}

AgentRunner::AgentRunner(bool enabled) : enabled_(enabled)
{
}

std::string AgentRunner::run(const PreparedAgentCall& call, bool user_confirmed)
{
    if (!user_confirmed) {
        fail("confirmation_required", "agent execution requires explicit confirmation");
    }
    if (!enabled_) {
        fail("runner_disabled", "agent runner is disabled");
    }
    return run_confirmed(call);
}

bool AgentRunner::enabled() const noexcept
{
    return enabled_;
}

void validate_agent_run_limits(const AgentRunLimits& limits)
{
    if (limits.maximum_stdout_bytes == 0 || limits.maximum_stderr_bytes == 0 || limits.timeout_ms == 0) {
        fail("invalid_agent_run_limits", "agent output caps and timeout must be positive");
    }
}

AgentReply parse_agent_reply(const std::string& raw)
{
    auto redacted = redact_secrets(raw.size() > maximum_reply_bytes ? raw.substr(0, maximum_reply_bytes) : raw);
    AgentReply reply;
    std::istringstream stream(redacted.text);
    bool in_fence = false;
    for (std::string line; std::getline(stream, line);) {
        const auto trimmed = trim(line);
        if (trimmed.rfind("```", 0) == 0) {
            in_fence = !in_fence;
            continue;
        }
        std::string command;
        if (trimmed.rfind("$ ", 0) == 0) {
            command = trim(trimmed.substr(2));
        } else if (in_fence) {
            command = trimmed;
        }
        if (!command.empty()) {
            if (reply.suggestions.size() < maximum_suggestions && command.size() <= maximum_suggestion_bytes) {
                reply.suggestions.push_back(Suggestion{ command, check_command(command) });
            }
            continue;
        }
        if (!in_fence) {
            reply.text += line;
            reply.text += '\n';
        }
    }
    reply.text = trim(reply.text);
    while (!reply.text.empty() && reply.text.back() == '\n') {
        reply.text.pop_back();
    }
    return reply;
}

std::optional<ConfiguredAgentProvider> selected_agent_provider(
    const Configuration& configuration, const Platform& platform)
{
    if (!configuration.agent_helper.runner_enabled || configuration.agent_helper.selected_provider.empty()) {
        return std::nullopt;
    }
    return enabled_provider(configuration, platform, configuration.agent_helper.selected_provider);
}

std::optional<ConfiguredAgentProvider> local_agent_provider(
    const Configuration& configuration, const Platform& platform)
{
    if (!configuration.agent_helper.runner_enabled) {
        return std::nullopt;
    }
    if (auto provider = enabled_provider(configuration, platform, "local-lfm")) {
        return provider;
    }
    return enabled_provider(configuration, platform, "local-jarvis");
}

AgentPane::AgentPane(const AgentHelper& helper, AgentRunner& runner) : helper_(helper), runner_(runner) {}

AgentReply AgentPane::ask(
    const AgentProvider& provider,
    const std::string& question,
    const HistoryEntry* last_entry,
    const ContextSelection& selection,
    bool user_triggered)
{
    if (!user_triggered) {
        fail("confirmation_required", "agent execution requires explicit confirmation");
    }
    if (!runner_.enabled()) {
        fail("runner_disabled", "agent runner is disabled");
    }
    if (trim(question).empty()) {
        fail("empty_question", "agent question must not be empty");
    }
    const auto call = helper_.prepare_call(
        provider, context_from(last_entry), selection, question + reply_format, user_triggered);
    auto reply = parse_agent_reply(runner_.run(call, user_triggered));
    reply.provider = provider.name();
    reply.redaction_count = call.context.redaction_count;
    turns_.push_back(AgentTurn{ question, reply });
    if (turns_.size() > maximum_turns) {
        turns_.pop_front();
    }
    return reply;
}

AgentReply AgentPane::explain_error(const AgentProvider& provider, const HistoryEntry& failed, bool user_triggered)
{
    if (failed.exit_code == 0) {
        fail("not_an_error", "the last command did not fail");
    }
    ContextSelection selection;
    selection.include_last_command = true;
    selection.include_output = true;
    selection.include_working_directory = false;
    selection.output_lines = 40;
    return ask(
        provider,
        "The command above failed with exit code " + std::to_string(failed.exit_code)
            + ". Explain the error in at most five short sentences and suggest at most three fixes.",
        &failed,
        selection,
        user_triggered);
}

const std::deque<AgentTurn>& AgentPane::turns() const noexcept
{
    return turns_;
}

void AgentPane::clear() noexcept
{
    turns_.clear();
}

}
