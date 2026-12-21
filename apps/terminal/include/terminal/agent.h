#pragma once

#include "terminal/model.h"
#include "terminal/platform.h"

#include <cstddef>
#include <filesystem>
#include <string>
#include <vector>

namespace terminal {

struct TerminalContext {
    std::string last_command;
    std::vector<std::string> output_lines;
    std::string working_directory;
};

struct ContextSelection {
    bool include_last_command = false;
    bool include_output = false;
    bool include_working_directory = false;
    std::size_t output_lines = 20;
};

struct BuiltContext {
    std::string prompt;
    std::size_t redaction_count = 0;
};

struct RedactionResult {
    std::string text;
    std::size_t count = 0;
};

RedactionResult redact_secrets(const std::string& text);

class ContextBuilder {
public:
    static constexpr std::size_t maximum_prompt_bytes = 12000;
    static constexpr std::size_t maximum_output_lines = 200;

    BuiltContext build(
        const TerminalContext& context,
        const ContextSelection& selection,
        const std::string& question) const;
};

class AgentProvider {
public:
    virtual ~AgentProvider() = default;
    virtual std::string name() const = 0;
    virtual bool detect_installed() const = 0;
    virtual std::vector<std::string> build_argv(const std::string& prompt) const = 0;
};

class ConfiguredAgentProvider final : public AgentProvider {
public:
    ConfiguredAgentProvider(AgentProviderConfig configuration, const Platform& platform);

    std::string name() const override;
    bool detect_installed() const override;
    std::vector<std::string> build_argv(const std::string& prompt) const override;
    const AgentProviderConfig& configuration() const noexcept;

private:
    AgentProviderConfig configuration_;
    const Platform& platform_;
};

struct AgentCallLogEntry {
    std::string provider;
    bool include_last_command = false;
    bool include_output = false;
    bool include_working_directory = false;
    std::size_t output_lines = 0;
    std::size_t prompt_bytes = 0;
    std::size_t redaction_count = 0;
    std::string event = "prepared";
    bool user_confirmed = false;
    bool process_started = false;
    bool timed_out = false;
    int exit_code = -1;
    std::size_t reply_bytes = 0;
};

class AgentCallLog {
public:
    virtual ~AgentCallLog() = default;
    virtual void append(const AgentCallLogEntry& entry) = 0;
};

class FileAgentCallLog final : public AgentCallLog {
public:
    explicit FileAgentCallLog(
        std::filesystem::path path,
        std::size_t maximum_bytes = 1024 * 1024);
    void append(const AgentCallLogEntry& entry) override;

private:
    std::filesystem::path path_;
    std::size_t maximum_bytes_;
};

struct PreparedAgentCall {
    std::vector<std::string> argv;
    BuiltContext context;
    AgentCallLogEntry log_entry;
};

class AgentHelper {
public:
    explicit AgentHelper(AgentCallLog& log);

    PreparedAgentCall prepare_call(
        const AgentProvider& provider,
        const TerminalContext& context,
        const ContextSelection& selection,
        const std::string& question,
        bool user_triggered) const;

private:
    AgentCallLog& log_;
    ContextBuilder context_builder_;
};

}
