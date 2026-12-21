#pragma once

#include "terminal/agent_pane.h"

#include <atomic>
#include <cstddef>
#include <string>

namespace terminal {

class Win32AgentRunner final : public AgentRunner {
public:
    explicit Win32AgentRunner(
        AgentCallLog& log,
        bool enabled = false,
        AgentRunLimits limits = {});

    void request_stop() noexcept;

protected:
    std::string run_confirmed(const PreparedAgentCall& call) override;

private:
    void log_outcome(
        const PreparedAgentCall& call,
        const std::string& event,
        bool process_started,
        int exit_code,
        std::size_t reply_bytes,
        bool timed_out);

    AgentCallLog& log_;
    AgentRunLimits limits_;
    std::atomic<bool> stop_requested_{ false };
    std::atomic<bool> running_{ false };
};

}
