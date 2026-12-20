#pragma once

#include <string>
#include <vector>

namespace terminal {

enum class RiskLevel {
    caution,
    danger,
};

struct CommandWarning {
    std::string rule;
    RiskLevel level = RiskLevel::caution;
    std::string message;
};

// Pattern check for commands that can destroy data or weaken the system.
// It only warns: the caller shows the warnings and asks before running.
// Nothing is blocked, and a clean result is not a guarantee of safety.
std::vector<CommandWarning> check_command(const std::string& command);

const char* to_string(RiskLevel level) noexcept;

}
