#include "terminal/palette.h"

#include <algorithm>
#include <set>
#include <sstream>
#include <utility>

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

bool is_word_start(const std::string& text, std::size_t index)
{
    if (index == 0) {
        return true;
    }
    const auto previous = text[index - 1];
    return previous == ' ' || previous == '/' || previous == '-' || previous == '_' || previous == '.';
}

// 0 = no match, 1 = letters in order, 2 = substring, 3 = substring at a word start.
int score_word(const std::string& text, const std::string& word)
{
    int best = 0;
    for (auto position = text.find(word); position != std::string::npos; position = text.find(word, position + 1)) {
        best = std::max(best, is_word_start(text, position) ? 3 : 2);
    }
    if (best > 0) {
        return best;
    }
    std::size_t next = 0;
    for (const auto character : word) {
        next = text.find(character, next);
        if (next == std::string::npos) {
            return 0;
        }
        ++next;
    }
    return 1;
}

const Project* find_project(const Configuration& configuration, const std::string& id)
{
    for (const auto& project : configuration.projects) {
        if (case_insensitive_equal(project.id, id)) {
            return &project;
        }
    }
    return nullptr;
}

const Session* find_session(const Project& project, const std::string& id)
{
    for (const auto& session : project.sessions) {
        if (case_insensitive_equal(session.id, id)) {
            return &session;
        }
    }
    return nullptr;
}

PaletteEntry session_entry(const Project& project, const Session& session)
{
    return PaletteEntry{
        PaletteAction::launch_session,
        project.id,
        session.id,
        project.name + " / " + session.name,
    };
}

}

const char* to_string(PaletteAction action) noexcept
{
    switch (action) {
    case PaletteAction::open_project:
        return "open";
    case PaletteAction::launch_session:
        return "launch";
    case PaletteAction::copy_last_output:
        return "copy-last-output";
    case PaletteAction::search_scrollback:
        return "search-scrollback";
    }
    return "launch";
}

std::vector<PaletteEntry> palette_entries(const Configuration& configuration)
{
    std::vector<PaletteEntry> entries;
    std::set<std::pair<std::string, std::string>> listed;
    const auto add_session = [&](const Project& project, const Session& session) {
        if (listed.emplace(lower(project.id), lower(session.id)).second) {
            entries.push_back(session_entry(project, session));
        }
    };
    for (const auto& recent : configuration.recent_sessions) {
        const auto* project = find_project(configuration, recent.project_id);
        const auto* session = project == nullptr ? nullptr : find_session(*project, recent.session_id);
        if (session != nullptr) {
            add_session(*project, *session);
        }
    }
    for (const auto& project : configuration.projects) {
        if (!project.startup_session_id.empty()) {
            entries.push_back(PaletteEntry{ PaletteAction::open_project, project.id, {}, "Open " + project.name });
        }
    }
    for (const auto& project : configuration.projects) {
        for (const auto& session : project.sessions) {
            add_session(project, session);
        }
    }
    entries.push_back(PaletteEntry{ PaletteAction::copy_last_output, {}, {}, "Copy last output" });
    entries.push_back(PaletteEntry{ PaletteAction::search_scrollback, {}, {}, "Search scrollback" });
    return entries;
}

std::vector<PaletteEntry> filter_palette(
    const std::vector<PaletteEntry>& entries,
    const std::string& query,
    std::size_t limit)
{
    std::vector<std::string> words;
    std::istringstream stream(lower(query));
    for (std::string word; stream >> word;) {
        words.push_back(word);
    }

    std::vector<std::pair<int, const PaletteEntry*>> scored;
    for (const auto& entry : entries) {
        const auto text = lower(entry.label + " " + entry.project_id + "/" + entry.session_id);
        int total = 0;
        for (const auto& word : words) {
            const auto score = score_word(text, word);
            if (score == 0) {
                total = -1;
                break;
            }
            total += score;
        }
        if (total >= 0) {
            scored.emplace_back(total, &entry);
        }
    }
    std::stable_sort(scored.begin(), scored.end(), [](const auto& left, const auto& right) {
        return left.first > right.first;
    });
    if (limit != 0 && scored.size() > limit) {
        scored.resize(limit);
    }
    std::vector<PaletteEntry> result;
    result.reserve(scored.size());
    for (const auto& item : scored) {
        result.push_back(*item.second);
    }
    return result;
}

}
