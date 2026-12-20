#pragma once

#include "terminal/model.h"
#include "terminal/platform.h"

#include <string>
#include <vector>

namespace terminal {

enum class LaunchHost {
    windows_terminal,
    conhost,
    wezterm,
    alacritty,
};

struct ResolvedSession {
    std::string project_id;
    Profile profile;
    Session session;
    std::vector<std::string> command;
    std::string working_directory;
    Environment environment;
};

struct BootstrapRequest {
    std::vector<std::string> command;
    std::string working_directory;
    Environment environment;
};

struct ProcessSpec {
    std::string executable;
    std::vector<std::string> arguments;
    std::string working_directory;
    Environment environment;
    bool create_new_console = false;
};

struct LaunchPlan {
    LaunchHost host = LaunchHost::conhost;
    ProcessSpec process;
    ResolvedSession resolved;
};

ResolvedSession resolve_project_session(
    const Configuration& configuration,
    const Platform& platform,
    const std::string& project_id,
    const std::string& session_id);
ResolvedSession open_project(
    const Configuration& configuration,
    const Platform& platform,
    const std::string& project_id);
LaunchPlan make_launch_plan(
    const Configuration& configuration,
    const Platform& platform,
    ResolvedSession resolved);

class Launcher {
public:
    explicit Launcher(const Platform& platform);

    LaunchPlan plan(
        const Configuration& configuration,
        const std::string& project_id,
        const std::string& session_id) const;
    LaunchPlan open_project(
        const Configuration& configuration,
        const std::string& project_id) const;

private:
    const Platform& platform_;
};

BootstrapRequest make_bootstrap_request(const ResolvedSession& resolved);
std::string encode_bootstrap_request(const BootstrapRequest& request);
BootstrapRequest decode_bootstrap_request(const std::string& encoded);

std::string escape_windows_terminal_argument(const std::string& argument);
std::string quote_windows_argument(const std::string& argument);
std::string quote_windows_command(const std::vector<std::string>& command);

}
