#include "terminal/model.h"

#include <algorithm>
#include <functional>
#include <set>
#include <utility>

namespace terminal {
namespace {

char ascii_lower(char value) noexcept
{
    if (value >= 'A' && value <= 'Z') {
        return static_cast<char>(value - 'A' + 'a');
    }
    return value;
}

void validate_name(const std::string& value, const std::string& field, bool allow_empty = false)
{
    if (!allow_empty && value.empty()) {
        fail("invalid_" + field, field + " must not be empty");
    }
    for (const unsigned char character : value) {
        if (character == 0 || character < 0x20 || character == 0x7f) {
            fail("invalid_" + field, field + " contains a control character");
        }
    }
}

bool has_wsl_prefix(const std::string& value)
{
    return value.size() >= 4 && case_insensitive_equal(value.substr(0, 4), "wsl:");
}

void validate_argument(const std::string& value, const std::string& field)
{
    if (value.find('\0') != std::string::npos) {
        fail("invalid_" + field, field + " contains NUL");
    }
}

void validate_executable(const std::string& value, const std::string& field)
{
    validate_name(value, field);
    if (value.find('"') != std::string::npos) {
        fail("invalid_" + field, field + " must be raw and unquoted");
    }
}

template <typename T, typename Id>
void validate_unique_ids(const std::vector<T>& values, Id id, const std::string& field)
{
    std::set<std::string, CaseInsensitiveLess> ids;
    for (const auto& value : values) {
        if (!ids.insert(std::invoke(id, value)).second) {
            fail("duplicate_" + field, "duplicate " + field + ": " + std::invoke(id, value));
        }
    }
}

}

Error::Error(std::string code, const std::string& message)
    : std::runtime_error(message), code_(std::move(code))
{
}

const std::string& Error::code() const noexcept
{
    return code_;
}

void fail(const std::string& code, const std::string& message)
{
    throw Error(code, message);
}

bool CaseInsensitiveLess::operator()(const std::string& left, const std::string& right) const noexcept
{
    return std::lexicographical_compare(
        left.begin(), left.end(), right.begin(), right.end(),
        [](char left_character, char right_character) {
            return ascii_lower(left_character) < ascii_lower(right_character);
        });
}

bool case_insensitive_equal(const std::string& left, const std::string& right) noexcept
{
    return left.size() == right.size()
        && std::equal(left.begin(), left.end(), right.begin(), [](char left_character, char right_character) {
               return ascii_lower(left_character) == ascii_lower(right_character);
           });
}

const char* to_string(ProfileKind kind) noexcept
{
    switch (kind) {
    case ProfileKind::power_shell:
        return "powershell";
    case ProfileKind::cmd:
        return "cmd";
    case ProfileKind::wsl:
        return "wsl";
    case ProfileKind::custom:
        return "custom";
    }
    return "custom";
}

ProfileKind profile_kind_from_string(const std::string& value)
{
    if (value == "powershell") {
        return ProfileKind::power_shell;
    }
    if (value == "cmd") {
        return ProfileKind::cmd;
    }
    if (value == "wsl") {
        return ProfileKind::wsl;
    }
    if (value == "custom") {
        return ProfileKind::custom;
    }
    fail("invalid_profile_kind", "unknown profile kind: " + value);
}

bool is_windows_absolute_path(const std::string& path) noexcept
{
    if (path.size() < 3) {
        return false;
    }
    for (const unsigned char character : path) {
        if (character == 0 || character < 0x20 || character == 0x7f || character == '"'
            || character == '<' || character == '>' || character == '|' || character == '?'
            || character == '*') {
            return false;
        }
    }

    const auto is_slash = [](char character) {
        return character == '\\' || character == '/';
    };
    if (path.size() >= 3
        && ((path[0] >= 'A' && path[0] <= 'Z') || (path[0] >= 'a' && path[0] <= 'z'))
        && path[1] == ':' && is_slash(path[2])) {
        return path.find(':', 2) == std::string::npos;
    }

    if (!is_slash(path[0]) || !is_slash(path[1]) || path[2] == '?' || path[2] == '.') {
        return false;
    }
    const auto server_end = path.find_first_of("\\/", 2);
    if (server_end == std::string::npos || server_end == 2 || server_end + 1 >= path.size()) {
        return false;
    }
    const auto share_end = path.find_first_of("\\/", server_end + 1);
    const auto share_length = (share_end == std::string::npos ? path.size() : share_end) - server_end - 1;
    return share_length > 0 && path.find(':', 2) == std::string::npos;
}

void validate_windows_directory(const std::string& path, const std::string& field)
{
    if (!is_windows_absolute_path(path)) {
        fail("invalid_" + field, field + " must be an absolute Windows drive or UNC path: " + path);
    }
}

void validate_environment(const Environment& environment)
{
    for (const auto& entry : environment) {
        validate_name(entry.first, "environment_name");
        if (entry.first.find('=') != std::string::npos) {
            fail("invalid_environment_name", "environment names cannot contain '='");
        }
        if (std::any_of(entry.first.begin(), entry.first.end(), [](unsigned char character) {
            return character > 0x7f;
        })) {
            fail("invalid_environment_name", "environment names must contain only ASCII characters");
        }
        if (case_insensitive_equal(entry.first, bootstrap_environment_variable)) {
            fail("reserved_environment_name", "environment uses reserved name: " + entry.first);
        }
        validate_argument(entry.second, "environment_value");
    }
}

Configuration default_configuration()
{
    Configuration configuration;
    configuration.profiles = {
        {
            "builtin.powershell",
            "PowerShell",
            ProfileKind::power_shell,
            { "powershell.exe" },
            "Windows PowerShell",
            {},
        },
        {
            "builtin.cmd",
            "Command Prompt",
            ProfileKind::cmd,
            { "cmd.exe" },
            "Command Prompt",
            {},
        },
    };
    return configuration;
}

std::vector<Profile> available_profiles(
    const Configuration& configuration,
    const std::vector<std::string>& wsl_distros)
{
    validate_configuration(configuration);
    auto profiles = configuration.profiles;
    std::set<std::string, CaseInsensitiveLess> ids;
    std::set<std::string, CaseInsensitiveLess> names;
    for (const auto& profile : profiles) {
        ids.insert(profile.id);
        names.insert(profile.name);
    }
    for (const auto& distro : wsl_distros) {
        validate_name(distro, "wsl_distro");
        Profile profile{
            "wsl:" + distro,
            "WSL: " + distro,
            ProfileKind::wsl,
            { "wsl.exe", "--distribution", distro },
            distro,
            {},
        };
        if (!ids.insert(profile.id).second || !names.insert(profile.name).second) {
            fail("duplicate_profile", "WSL distribution conflicts with a profile: " + distro);
        }
        profiles.push_back(std::move(profile));
    }
    return profiles;
}

void validate_configuration(const Configuration& configuration)
{
    if (configuration.version != Configuration::current_version) {
        fail("unsupported_version", "unsupported configuration version");
    }
    if (!configuration.settings.windows_terminal_executable.empty()) {
        validate_executable(configuration.settings.windows_terminal_executable, "windows_terminal_executable");
    }
    validate_environment(configuration.settings.environment);

    validate_unique_ids(configuration.profiles, [](const Profile& profile) -> const std::string& {
        return profile.id;
    }, "profile_id");
    std::set<std::string, CaseInsensitiveLess> profile_names;
    for (const auto& profile : configuration.profiles) {
        validate_name(profile.id, "profile_id");
        validate_name(profile.name, "profile_name");
        if (!profile_names.insert(profile.name).second) {
            fail("duplicate_profile_name", "duplicate profile name: " + profile.name);
        }
        if (profile.kind == ProfileKind::wsl) {
            fail("reserved_profile_kind", "WSL profiles are discovered, not saved");
        }
        if (has_wsl_prefix(profile.id)) {
            fail("reserved_profile_id", "profile ID uses the reserved WSL prefix");
        }
        if (profile.command.empty()) {
            fail("invalid_command", "profile command must not be empty: " + profile.id);
        }
        validate_executable(profile.command.front(), "profile_executable");
        for (const auto& argument : profile.command) {
            validate_argument(argument, "profile_argument");
        }
        validate_name(profile.windows_terminal_profile, "windows_terminal_profile", true);
        validate_environment(profile.environment);
    }

    validate_unique_ids(configuration.projects, [](const Project& project) -> const std::string& {
        return project.id;
    }, "project_id");
    for (const auto& project : configuration.projects) {
        validate_name(project.id, "project_id");
        validate_name(project.name, "project_name");
        validate_windows_directory(project.root, "project_root");
        validate_unique_ids(project.sessions, [](const Session& session) -> const std::string& {
            return session.id;
        }, "session_id");
        for (const auto& session : project.sessions) {
            validate_name(session.id, "session_id");
            validate_name(session.name, "session_name");
            validate_name(session.profile_id, "profile_id");
            const auto known_profile = std::any_of(
                configuration.profiles.begin(), configuration.profiles.end(),
                [&](const Profile& profile) {
                    return case_insensitive_equal(profile.id, session.profile_id);
                });
            if (!known_profile && (!has_wsl_prefix(session.profile_id) || session.profile_id.size() == 4)) {
                fail("profile_not_found", "profile not found: " + session.profile_id);
            }
            validate_windows_directory(session.working_directory, "working_directory");
            validate_environment(session.environment);
        }
    }
}

}
