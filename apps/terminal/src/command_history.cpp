#include "terminal/command_history.h"

#include "terminal/agent.h"
#include "terminal/config.h"
#include "terminal/model.h"

#include "json.h"

#include <algorithm>
#include <fstream>
#include <map>
#include <sstream>
#include <utility>

namespace terminal {
namespace {

using detail::Json;

std::string lower(std::string value)
{
    for (auto& character : value) {
        if (character >= 'A' && character <= 'Z') {
            character = static_cast<char>(character - 'A' + 'a');
        }
    }
    return value;
}

// Cuts at a UTF-8 boundary so stored text stays valid.
std::string truncate_utf8(const std::string& value, std::size_t maximum)
{
    if (value.size() <= maximum) {
        return value;
    }
    auto end = maximum;
    while (end > 0 && (static_cast<unsigned char>(value[end]) & 0xC0) == 0x80) {
        --end;
    }
    return value.substr(0, end);
}

bool is_blank(const std::string& value)
{
    return value.find_first_not_of(" \t\r\n") == std::string::npos;
}

Json entry_json(const HistoryEntry& entry)
{
    auto result = Json::object();
    auto& object = result.as_object();
    object.emplace("command", Json(entry.command));
    object.emplace("working_directory", Json(entry.working_directory));
    object.emplace("project_id", Json(entry.project_id));
    object.emplace("exit_code", Json(static_cast<std::int64_t>(entry.exit_code)));
    auto output = Json::array();
    for (const auto& line : entry.output_tail) {
        output.as_array().push_back(Json(line));
    }
    object.emplace("output_tail", std::move(output));
    object.emplace("time", Json(entry.time));
    return result;
}

HistoryEntry parse_entry(const std::string& line)
{
    const auto root = detail::parse_json(line);
    const auto& object = root.as_object();
    const auto field = [&](const char* name) -> const Json& {
        const auto found = object.find(name);
        if (found == object.end()) {
            fail("invalid_history", std::string("history entry is missing ") + name);
        }
        return found->second;
    };
    HistoryEntry entry;
    entry.command = field("command").as_string();
    entry.working_directory = field("working_directory").as_string();
    entry.project_id = field("project_id").as_string();
    entry.exit_code = static_cast<int>(field("exit_code").as_number());
    for (const auto& output : field("output_tail").as_array()) {
        entry.output_tail.push_back(output.as_string());
    }
    entry.time = field("time").as_number();
    return entry;
}

}

CommandHistory::CommandHistory(HistoryLimits limits) : limits_(limits) {}

bool CommandHistory::add(HistoryEntry entry)
{
    // Leading space = "don't remember this", as in common shells.
    if (is_blank(entry.command) || entry.command.front() == ' ') {
        return false;
    }
    // Cap first so redaction cost stays bounded, then cap again (redaction can lengthen text).
    const auto capped_redacted = [](const std::string& value, std::size_t maximum) {
        return truncate_utf8(redact_secrets(truncate_utf8(value, maximum)).text, maximum);
    };
    entry.command = capped_redacted(entry.command, limits_.maximum_command_bytes);
    if (entry.output_tail.size() > limits_.maximum_output_lines) {
        entry.output_tail.erase(
            entry.output_tail.begin(),
            entry.output_tail.end() - static_cast<std::ptrdiff_t>(limits_.maximum_output_lines));
    }
    for (auto& line : entry.output_tail) {
        line = capped_redacted(line, limits_.maximum_line_bytes);
    }
    entries_.push_back(std::move(entry));
    if (entries_.size() > limits_.maximum_entries) {
        entries_.erase(
            entries_.begin(),
            entries_.end() - static_cast<std::ptrdiff_t>(limits_.maximum_entries));
    }
    return true;
}

void CommandHistory::clear() noexcept
{
    entries_.clear();
}

const std::vector<HistoryEntry>& CommandHistory::entries() const noexcept
{
    return entries_;
}

const HistoryLimits& CommandHistory::limits() const noexcept
{
    return limits_;
}

std::vector<HistoryEntry> CommandHistory::search(const std::string& query, std::size_t limit) const
{
    std::vector<std::string> words;
    std::istringstream stream(lower(query));
    for (std::string word; stream >> word;) {
        words.push_back(word);
    }
    std::vector<HistoryEntry> result;
    for (auto entry = entries_.rbegin(); entry != entries_.rend() && (limit == 0 || result.size() < limit); ++entry) {
        auto text = lower(entry->command);
        for (const auto& line : entry->output_tail) {
            text += '\n' + lower(line);
        }
        if (std::all_of(words.begin(), words.end(), [&](const std::string& word) {
            return text.find(word) != std::string::npos;
        })) {
            result.push_back(*entry);
        }
    }
    return result;
}

std::vector<Prediction> predict_commands(
    const CommandHistory& history,
    const std::string& typed_prefix,
    const std::string& previous_command,
    const std::string& project_id,
    std::size_t limit)
{
    const auto prefix = lower(typed_prefix);
    std::map<std::string, std::pair<int, std::size_t>> scores; // command -> (score, last index)
    const auto& entries = history.entries();
    for (std::size_t index = 0; index < entries.size(); ++index) {
        const auto& entry = entries[index];
        if (entry.exit_code != 0 || lower(entry.command).compare(0, prefix.size(), prefix) != 0) {
            continue;
        }
        const auto same_project = !project_id.empty() && case_insensitive_equal(entry.project_id, project_id);
        auto score = same_project ? 1 : 0;
        if (!previous_command.empty() && index > 0 && entries[index - 1].command == previous_command) {
            score += same_project ? 4 : 2;
        }
        auto& slot = scores[entry.command];
        slot.first += score;
        slot.second = index;
    }
    std::vector<std::pair<std::string, std::pair<int, std::size_t>>> ranked(scores.begin(), scores.end());
    std::sort(ranked.begin(), ranked.end(), [](const auto& left, const auto& right) {
        if (left.second.first != right.second.first) {
            return left.second.first > right.second.first;
        }
        return left.second.second > right.second.second; // newer first
    });
    std::vector<Prediction> result;
    for (const auto& item : ranked) {
        if (limit != 0 && result.size() >= limit) {
            break;
        }
        if (item.first == typed_prefix) {
            continue; // already fully typed
        }
        result.push_back(Prediction{ item.first, item.second.first, check_command(item.first) });
    }
    return result;
}

CommandHistory load_history(const std::filesystem::path& path, HistoryLimits limits)
{
    CommandHistory history(limits);
    std::ifstream stream(path, std::ios::binary);
    if (!stream) {
        std::error_code error;
        if (std::filesystem::exists(path, error)) {
            fail("history_open_failed", "cannot open history: " + path.u8string());
        }
        return history; // no history yet
    }
    std::string line;
    std::size_t number = 0;
    while (std::getline(stream, line)) {
        ++number;
        if (is_blank(line)) {
            continue;
        }
        try {
            history.add(parse_entry(line));
        } catch (const std::exception& error) {
            fail("invalid_history", "history line " + std::to_string(number) + ": " + error.what());
        }
    }
    return history;
}

void save_history(const std::filesystem::path& path, const CommandHistory& history)
{
    std::string content;
    for (const auto& entry : history.entries()) {
        content += detail::stringify_json(entry_json(entry));
        content += '\n';
    }
    replace_file_atomically(path, content);
}

}
