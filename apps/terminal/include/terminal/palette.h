#pragma once

#include "terminal/model.h"

#include <cstddef>
#include <string>
#include <vector>

namespace terminal {

enum class PaletteAction {
    open_project,
    launch_session,
    copy_last_output,
    search_scrollback,
};

struct PaletteEntry {
    PaletteAction action = PaletteAction::launch_session;
    std::string project_id;
    std::string session_id;
    std::string label;
};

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
