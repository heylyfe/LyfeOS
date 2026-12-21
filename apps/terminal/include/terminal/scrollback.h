#pragma once

#include "terminal/command_history.h"
#include "terminal/model.h"

#include <cstddef>
#include <string>
#include <vector>

namespace terminal {

struct ScrollbackMatch {
    std::size_t entry_index = 0;
    std::size_t line_index = 0;
    std::string text;
};

std::string copy_last_output(
    const CommandHistory& history,
    std::size_t maximum_bytes = 65536);

std::vector<ScrollbackMatch> search_scrollback(
    const CommandHistory& history,
    const std::string& query,
    std::size_t limit = 100);

}
