#pragma once

#include "terminal/agent.h"
#include "terminal/command_history.h"
#include "terminal/model.h"
#include "terminal/platform.h"
#include "terminal/safety.h"

#include <cstddef>
#include <deque>
#include <optional>
#include <string>
#include <vector>

namespace terminal {

// Runs a prepared agent call and returns its text reply. This is the only
// place a provider process (Claude Code, Codex, local JARVIS/LFM) would run;
// tests use a fake. Implementations must not use a shell.
class AgentRunner {
public:
    virtual ~AgentRunner() = default;
    virtual std::string run(const PreparedAgentCall& call) = 0;
};

struct Suggestion {
    std::string command;
    std::vector<CommandWarning> warnings;
};

struct AgentReply {
    std::string provider;
    std::string text;                    // plain-language answer, redacted and capped
    std::vector<Suggestion> suggestions; // copy-only commands; never run automatically
    std::size_t redaction_count = 0;     // secrets removed from what was sent
};

struct AgentTurn {
    std::string question;
    AgentReply reply;
};

// Reads "$ command" lines and lines inside ``` fences as suggestions; the rest
// is the answer text. Caps the reply size and the number of suggestions.
AgentReply parse_agent_reply(const std::string& raw);

// The enabled provider named by agent_helper.selected_provider.
std::optional<ConfiguredAgentProvider> selected_agent_provider(
    const Configuration& configuration, const Platform& platform);
// The first enabled local provider: local-jarvis, then local-lfm. Never a cloud one.
std::optional<ConfiguredAgentProvider> local_agent_provider(
    const Configuration& configuration, const Platform& platform);

// Quick agent pane: explicit-trigger questions with optional context from the
// last history entry, plus a one-click error explainer. Keeps a capped transcript.
class AgentPane {
public:
    static constexpr std::size_t maximum_turns = 20;

    AgentPane(const AgentHelper& helper, AgentRunner& runner);

    AgentReply ask(
        const AgentProvider& provider,
        const std::string& question,
        const HistoryEntry* last_entry,
        const ContextSelection& selection,
        bool user_triggered);

    // Sends the failed command, its exit code and output tail. Fails if the
    // entry did not fail. Use local_agent_provider() to keep it on the PC.
    AgentReply explain_error(const AgentProvider& provider, const HistoryEntry& failed, bool user_triggered);

    const std::deque<AgentTurn>& turns() const noexcept;
    void clear() noexcept;

private:
    const AgentHelper& helper_;
    AgentRunner& runner_;
    std::deque<AgentTurn> turns_;
};

}
