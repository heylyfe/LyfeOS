#pragma once

#include "terminal/model.h"

#include <string>

namespace terminal {

void record_recent_session(
    Configuration& configuration,
    const std::string& project_id,
    const std::string& session_id);
void clear_recent_sessions(Configuration& configuration) noexcept;

}
