#include "terminal/history.h"

#include <algorithm>

namespace terminal {

void record_recent_session(
    Configuration& configuration,
    const std::string& project_id,
    const std::string& session_id)
{
    const auto valid = [](const std::string& value) {
        if (value.empty()) {
            return false;
        }
        return std::none_of(value.begin(), value.end(), [](unsigned char character) {
            return character == 0 || character < 0x20 || character == 0x7f;
        });
    };
    if (!valid(project_id) || !valid(session_id)) {
        fail("invalid_recent_entry", "recent session IDs must be nonempty and contain no control characters");
    }
    auto& entries = configuration.recent_sessions;
    entries.erase(
        std::remove_if(entries.begin(), entries.end(), [&](const RecentSessionEntry& entry) {
            return case_insensitive_equal(entry.project_id, project_id)
                && case_insensitive_equal(entry.session_id, session_id);
        }),
        entries.end());
    if (configuration.settings.recent_session_limit == 0) {
        entries.clear();
        return;
    }
    entries.insert(entries.begin(), RecentSessionEntry{ project_id, session_id });
    if (entries.size() > configuration.settings.recent_session_limit) {
        entries.resize(configuration.settings.recent_session_limit);
    }
}

void clear_recent_sessions(Configuration& configuration) noexcept
{
    configuration.recent_sessions.clear();
}

}
