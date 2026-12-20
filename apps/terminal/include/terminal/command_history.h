#pragma once

#include "terminal/safety.h"

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

namespace terminal {

struct HistoryEntry {
    std::string command;
    std::string working_directory;
    std::string project_id;
    int exit_code = 0;
    std::vector<std::string> output_tail; // last lines of output, if the caller captured any
    std::int64_t time = 0;                // seconds since the Unix epoch, supplied by the caller
};

struct HistoryLimits {
    std::size_t maximum_entries = 5000;
    std::size_t maximum_command_bytes = 4096;
    std::size_t maximum_output_lines = 50;
    std::size_t maximum_line_bytes = 1024;
};

// Local, size-capped command and output history. Secrets are redacted before
// anything is stored; commands typed with a leading space are never stored.
class CommandHistory {
public:
    explicit CommandHistory(HistoryLimits limits = {});

    // Returns false when the entry is not stored (blank or leading space).
    bool add(HistoryEntry entry);
    void clear() noexcept;
    const std::vector<HistoryEntry>& entries() const noexcept; // oldest first
    const HistoryLimits& limits() const noexcept;

    // Newest first. Every query word must appear (case-insensitive) in the
    // command or its output. An empty query returns the newest entries.
    std::vector<HistoryEntry> search(const std::string& query, std::size_t limit = 20) const;

private:
    HistoryLimits limits_;
    std::vector<HistoryEntry> entries_;
};

struct Prediction {
    std::string command;
    int score = 0;
    std::vector<CommandWarning> warnings;
};

// Suggests next commands from successful history only: commands that followed
// `previous_command` (more in the same project), then frequent project commands.
// `typed_prefix` filters case-insensitively. Suggestions are text: never run.
std::vector<Prediction> predict_commands(
    const CommandHistory& history,
    const std::string& typed_prefix,
    const std::string& previous_command,
    const std::string& project_id,
    std::size_t limit = 3);

// JSON lines, one entry per line, written atomically.
CommandHistory load_history(const std::filesystem::path& path, HistoryLimits limits = {});
void save_history(const std::filesystem::path& path, const CommandHistory& history);

}
