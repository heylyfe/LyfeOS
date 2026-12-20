#pragma once

#include <string>

namespace terminal {

struct StartupContext {
    std::string project_name;
    std::string session_name;
    int month = 1;        // 1-12
    int hour = 12;        // 0-23
    int day_of_year = 1;  // 1-366
    bool ascii_only = false;
};

// One original, text-only line shown when a session starts, e.g.
// "◇ 冬の夜 · LyfeOS ▸ Core · frost on the pine". Season and time of day come
// from the context; a tiny cat appears on roughly one day in 29.
std::string startup_line(const StartupContext& context);

}
