#pragma once

#include "terminal/model.h"

#include <cstddef>
#include <string>
#include <vector>

namespace terminal {

// Command palette model: a searchable list of launch actions. It only lists
// and filters; launching stays with Launcher, so nothing here starts a process.
enum class PaletteAction {
    open_project,
    launch_session,
};

struct PaletteEntry {
    PaletteAction action = PaletteAction::launch_session;
    std::string project_id;
    std::string session_id;
    std::string label;
};

// Recent sessions first (most recent first), then "Open <project>" for projects
// with a startup session, then every other session. No duplicates.
std::vector<PaletteEntry> palette_entries(const Configuration& configuration);

// Case-insensitive. Every whitespace-separated query word must match the label
// or the project/session IDs, in order of letters (fuzzy). Word-start and exact
// substring matches rank higher; ties keep palette_entries order. limit 0 = no cap.
std::vector<PaletteEntry> filter_palette(
    const std::vector<PaletteEntry>& entries,
    const std::string& query,
    std::size_t limit = 0);

const char* to_string(PaletteAction action) noexcept;

}
