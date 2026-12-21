#pragma once

#include <cstddef>
#include <map>
#include <stdexcept>
#include <string>
#include <vector>

namespace terminal {

inline constexpr const char* bootstrap_environment_variable = "TERMINAL_CORE_BOOTSTRAP_V1";
// Layout panes read TERMINAL_CORE_BOOTSTRAP_V1_<index>; every name with this prefix is reserved.
inline constexpr std::size_t maximum_layout_panes = 8;

class Error : public std::runtime_error {
public:
    Error(std::string code, const std::string& message);

    const std::string& code() const noexcept;

private:
    std::string code_;
};

[[noreturn]] void fail(const std::string& code, const std::string& message);

struct CaseInsensitiveLess {
    bool operator()(const std::string& left, const std::string& right) const noexcept;
};

bool case_insensitive_equal(const std::string& left, const std::string& right) noexcept;
using Environment = std::map<std::string, std::string, CaseInsensitiveLess>;

enum class ProfileKind {
    power_shell,
    cmd,
    wsl,
    custom,
};

struct Profile {
    std::string id;
    std::string name;
    ProfileKind kind = ProfileKind::custom;
    std::vector<std::string> command;
    std::string windows_terminal_profile;
    Environment environment;
};

struct Session {
    std::string id;
    std::string name;
    std::string profile_id;
    std::string working_directory;
    Environment environment;
};

enum class PanePlacement {
    tab,
    right,
    down,
};

struct LayoutPane {
    std::string session_id;
    PanePlacement placement = PanePlacement::tab;
    int size_percent = 0; // 0 = host default; otherwise 10-90, only for right/down.
};

// A saved set of sessions opened together as tabs and split panes.
struct Layout {
    std::string id;
    std::string name;
    std::vector<LayoutPane> panes;
};

struct Project {
    std::string id;
    std::string name;
    std::string root;
    std::vector<Session> sessions;
    std::string startup_session_id;
    std::vector<Layout> layouts;
};

// Which terminal hosts a launched session. `automatic` keeps the original
// Windows Terminal (if preferred and found) or conhost behaviour.
enum class HostPreference {
    automatic,
    wezterm,
    alacritty,
};

struct Settings {
    bool prefer_windows_terminal = true;
    std::string windows_terminal_executable;
    HostPreference host = HostPreference::automatic;
    std::string host_executable;
    std::string startup_line = "off"; // "off", "unicode" or "ascii"
    Environment environment;
    std::size_t recent_session_limit = 20;
};

struct RecentSessionEntry {
    std::string project_id;
    std::string session_id;
};

struct AgentProviderConfig {
    std::string id;
    std::string name;
    std::string executable;
    std::vector<std::string> prefix_arguments;
    std::string prompt_option;
    bool enabled = false;
};

struct AgentHelperSettings {
    std::string selected_provider;
    std::vector<AgentProviderConfig> providers;
    bool runner_enabled = false;
};

struct Configuration {
    static constexpr int current_version = 1;

    int version = current_version;
    Settings settings;
    std::vector<Profile> profiles;
    std::vector<Project> projects;
    std::vector<RecentSessionEntry> recent_sessions;
    AgentHelperSettings agent_helper;
};

Configuration default_configuration();
std::vector<Profile> available_profiles(
    const Configuration& configuration,
    const std::vector<std::string>& wsl_distros);

const char* to_string(ProfileKind kind) noexcept;
ProfileKind profile_kind_from_string(const std::string& value);
const char* to_string(HostPreference host) noexcept;
const char* to_string(PanePlacement placement) noexcept;
PanePlacement pane_placement_from_string(const std::string& value);
bool is_reserved_environment_name(const std::string& name) noexcept;
HostPreference host_preference_from_string(const std::string& value);

void validate_configuration(const Configuration& configuration);
void validate_environment(const Environment& environment);
bool is_windows_absolute_path(const std::string& path) noexcept;
void validate_windows_directory(const std::string& path, const std::string& field);

}
