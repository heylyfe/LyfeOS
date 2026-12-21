#include "terminal/scrollback.h"

#include <algorithm>
#include <sstream>
#include <string>
#include <vector>

namespace terminal {
namespace {

std::string lower(std::string value)
{
    for (auto& character : value) {
        if (character >= 'A' && character <= 'Z') {
            character = static_cast<char>(character - 'A' + 'a');
        }
    }
    return value;
}

bool matches_words(const std::string& text, const std::vector<std::string>& words)
{
    const auto candidate = lower(text);
    return std::all_of(words.begin(), words.end(), [&](const std::string& word) {
        return candidate.find(word) != std::string::npos;
    });
}

}

std::string copy_last_output(const CommandHistory& history, std::size_t maximum_bytes)
{
    if (maximum_bytes == 0) {
        fail("invalid_scrollback_limit", "copy cap must be positive");
    }
    const auto& entries = history.entries();
    const auto latest = std::find_if(entries.rbegin(), entries.rend(), [](const HistoryEntry& entry) {
        return !entry.output_tail.empty();
    });
    if (latest == entries.rend()) {
        fail("output_unavailable", "no captured output is available");
    }

    std::size_t size = 0;
    for (const auto& line : latest->output_tail) {
        const auto remaining = maximum_bytes - size;
        if (remaining == 0 || line.size() >= remaining) {
            fail("output_too_large", "last output exceeds the copy cap");
        }
        size += line.size() + 1;
    }
    std::string output;
    output.reserve(size);
    for (const auto& line : latest->output_tail) {
        output += line;
        output.push_back('\n');
    }
    return output;
}

std::vector<ScrollbackMatch> search_scrollback(
    const CommandHistory& history,
    const std::string& query,
    std::size_t limit)
{
    if (limit == 0 || limit > 100) {
        fail("invalid_scrollback_limit", "scrollback search limit must be between 1 and 100");
    }
    std::istringstream stream(lower(query));
    std::vector<std::string> words;
    for (std::string word; stream >> word;) {
        words.push_back(word);
    }
    if (words.empty()) {
        fail("empty_scrollback_query", "scrollback search query must not be empty");
    }

    std::vector<ScrollbackMatch> matches;
    const auto& entries = history.entries();
    for (auto entry = entries.rbegin(); entry != entries.rend() && matches.size() < limit; ++entry) {
        const auto entry_index = static_cast<std::size_t>(entries.rend() - entry - 1);
        const auto add_line = [&](std::size_t line_index, const std::string& text) {
            if (matches.size() < limit && matches_words(text, words)) {
                matches.push_back(ScrollbackMatch{ entry_index, line_index, text });
            }
        };
        add_line(0, entry->command);
        for (std::size_t index = 0; index < entry->output_tail.size(); ++index) {
            add_line(index + 1, entry->output_tail[index]);
        }
    }
    return matches;
}

}
