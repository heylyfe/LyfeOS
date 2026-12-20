#pragma once

#include <optional>
#include <string>
#include <vector>

namespace terminal {

class Platform {
public:
    virtual ~Platform() = default;

    virtual std::optional<std::string> find_windows_terminal() const = 0;
    virtual std::string bootstrap_executable() const = 0;
    virtual std::vector<std::string> wsl_distros() const = 0;
    virtual std::optional<std::string> find_executable(const std::string& command) const = 0;
    virtual std::optional<std::string> environment_variable(const std::string& name) const = 0;
    virtual bool is_directory(const std::string& path) const = 0;
};

}
