#include "terminal/launch.h"

#include "json.h"
#include "terminal/startup.h"

#include <algorithm>
#include <array>
#include <cstdint>
#include <ctime>
#include <initializer_list>
#include <string_view>
#include <utility>

namespace terminal {
namespace {

using detail::Json;

constexpr std::size_t maximum_bootstrap_size = 16000;
constexpr char base64_alphabet[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

const Json& required(const Json::Object& object, const char* key)
{
    const auto iterator = object.find(key);
    if (iterator == object.end()) {
        fail("invalid_bootstrap", std::string("missing bootstrap field: ") + key);
    }
    return iterator->second;
}

void allow_fields(const Json::Object& object, std::initializer_list<std::string_view> fields)
{
    for (const auto& entry : object) {
        bool allowed = false;
        for (const auto field : fields) {
            if (entry.first == field) {
                allowed = true;
                break;
            }
        }
        if (!allowed) {
            fail("invalid_bootstrap", "unknown bootstrap field: " + entry.first);
        }
    }
}

void validate_bootstrap_request(const BootstrapRequest& request)
{
    if (request.command.empty()) {
        fail("invalid_bootstrap", "bootstrap command must not be empty");
    }
    if (!is_windows_absolute_path(request.command.front())) {
        fail("invalid_bootstrap", "bootstrap executable must be an absolute Windows path");
    }
    for (const auto& argument : request.command) {
        if (argument.find('\0') != std::string::npos) {
            fail("invalid_bootstrap", "bootstrap argument contains NUL");
        }
    }
    validate_windows_directory(request.working_directory, "working_directory");
    validate_environment(request.environment);
    if (request.startup_line.size() > 512 || request.startup_line.find_first_of(std::string("\0\r\n\x1b", 4)) != std::string::npos) {
        fail("invalid_bootstrap", "startup line must be one plain line of at most 512 bytes");
    }
}

Json bootstrap_json(const BootstrapRequest& request)
{
    auto root = Json::object();
    auto& object = root.as_object();
    object.emplace("version", Json(static_cast<std::int64_t>(1)));
    auto command = Json::array();
    for (const auto& argument : request.command) {
        command.as_array().emplace_back(argument);
    }
    object.emplace("command", std::move(command));
    object.emplace("working_directory", Json(request.working_directory));
    auto environment = Json::object();
    for (const auto& entry : request.environment) {
        environment.as_object().emplace(entry.first, Json(entry.second));
    }
    object.emplace("environment", std::move(environment));
    if (!request.startup_line.empty()) {
        object.emplace("startup_line", Json(request.startup_line));
    }
    return root;
}

std::string base64url_encode(const std::string& input)
{
    std::string output;
    output.reserve((input.size() * 4 + 2) / 3);
    std::size_t index = 0;
    while (index + 3 <= input.size()) {
        const auto first = static_cast<unsigned char>(input[index++]);
        const auto second = static_cast<unsigned char>(input[index++]);
        const auto third = static_cast<unsigned char>(input[index++]);
        output.push_back(base64_alphabet[first >> 2]);
        output.push_back(base64_alphabet[((first & 0x03) << 4) | (second >> 4)]);
        output.push_back(base64_alphabet[((second & 0x0f) << 2) | (third >> 6)]);
        output.push_back(base64_alphabet[third & 0x3f]);
    }
    const auto remaining = input.size() - index;
    if (remaining == 1) {
        const auto first = static_cast<unsigned char>(input[index]);
        output.push_back(base64_alphabet[first >> 2]);
        output.push_back(base64_alphabet[(first & 0x03) << 4]);
    } else if (remaining == 2) {
        const auto first = static_cast<unsigned char>(input[index++]);
        const auto second = static_cast<unsigned char>(input[index]);
        output.push_back(base64_alphabet[first >> 2]);
        output.push_back(base64_alphabet[((first & 0x03) << 4) | (second >> 4)]);
        output.push_back(base64_alphabet[(second & 0x0f) << 2]);
    }
    return output;
}

std::string base64url_decode(const std::string& input)
{
    if (input.empty() || input.size() % 4 == 1) {
        fail("invalid_bootstrap", "invalid base64url length");
    }
    std::array<int, 256> values{};
    values.fill(-1);
    for (std::size_t index = 0; index < 64; ++index) {
        values[static_cast<unsigned char>(base64_alphabet[index])] = static_cast<int>(index);
    }
    std::string output;
    output.reserve(input.size() * 3 / 4);
    std::uint32_t buffer = 0;
    int bits = 0;
    for (const unsigned char character : input) {
        const int value = values[character];
        if (value < 0) {
            fail("invalid_bootstrap", "invalid base64url character");
        }
        buffer = (buffer << 6) | static_cast<std::uint32_t>(value);
        bits += 6;
        if (bits >= 8) {
            bits -= 8;
            output.push_back(static_cast<char>((buffer >> bits) & 0xff));
        }
    }
    if (bits > 0 && (buffer & ((1u << bits) - 1u)) != 0) {
        fail("invalid_bootstrap", "non-zero base64url trailing bits");
    }
    return output;
}

bool portable_wsl_environment_name(const std::string& name)
{
    if (name.empty()) {
        return false;
    }
    const auto is_alpha = [](char character) {
        return (character >= 'A' && character <= 'Z') || (character >= 'a' && character <= 'z');
    };
    const auto is_digit = [](char character) {
        return character >= '0' && character <= '9';
    };
    if (!is_alpha(name.front()) && name.front() != '_') {
        return false;
    }
    return std::all_of(name.begin() + 1, name.end(), [&](char character) {
        return is_alpha(character) || is_digit(character) || character == '_';
    });
}

std::vector<std::string> split_wslenv(const std::string& value)
{
    std::vector<std::string> entries;
    std::size_t start = 0;
    while (start <= value.size()) {
        const auto separator = value.find(':', start);
        const auto length = (separator == std::string::npos ? value.size() : separator) - start;
        if (length > 0) {
            entries.push_back(value.substr(start, length));
        }
        if (separator == std::string::npos) {
            break;
        }
        start = separator + 1;
    }
    return entries;
}

bool wslenv_contains(const std::vector<std::string>& entries, const std::string& name)
{
    return std::any_of(entries.begin(), entries.end(), [&](const std::string& entry) {
        return case_insensitive_equal(entry.substr(0, entry.find('/')), name);
    });
}

void configure_wsl_environment(ResolvedSession& resolved, const Platform& platform)
{
    const auto configured = resolved.environment.find("WSLENV");
    std::string inherited;
    if (configured != resolved.environment.end()) {
        inherited = configured->second;
    } else if (const auto parent = platform.environment_variable("WSLENV")) {
        inherited = *parent;
    }
    auto entries = split_wslenv(inherited);
    for (const auto& entry : resolved.environment) {
        if (case_insensitive_equal(entry.first, "WSLENV")) {
            continue;
        }
        if (!portable_wsl_environment_name(entry.first)) {
            fail(
                "invalid_wsl_environment_name",
                "WSL environment names must match [A-Za-z_][A-Za-z0-9_]*: " + entry.first);
        }
        if (!wslenv_contains(entries, entry.first)) {
            entries.push_back(entry.first);
        }
    }
    if (configured != resolved.environment.end() || !entries.empty()) {
        std::string combined;
        for (const auto& entry : entries) {
            if (!combined.empty()) {
                combined.push_back(':');
            }
            combined += entry;
        }
        resolved.environment.insert_or_assign("WSLENV", combined);
    }
}

}

Launcher::Launcher(const Platform& platform) : platform_(platform)
{
}

ResolvedSession resolve_project_session(
    const Configuration& configuration,
    const Platform& platform_,
    const std::string& project_id,
    const std::string& session_id)
{
    validate_configuration(configuration);
    const auto project = std::find_if(
        configuration.projects.begin(), configuration.projects.end(),
        [&](const Project& candidate) { return case_insensitive_equal(candidate.id, project_id); });
    if (project == configuration.projects.end()) {
        fail("project_not_found", "project not found: " + project_id);
    }
    const auto session = std::find_if(
        project->sessions.begin(), project->sessions.end(),
        [&](const Session& candidate) { return case_insensitive_equal(candidate.id, session_id); });
    if (session == project->sessions.end()) {
        fail("session_not_found", "session not found: " + project_id + "/" + session_id);
    }
    if (!platform_.is_directory(project->root)) {
        fail("project_directory_not_found", "project directory does not exist: " + project->root);
    }
    if (!platform_.is_directory(session->working_directory)) {
        fail("working_directory_not_found", "working directory does not exist: " + session->working_directory);
    }

    const auto profiles = available_profiles(configuration, platform_.wsl_distros());
    const auto profile = std::find_if(
        profiles.begin(), profiles.end(),
        [&](const Profile& candidate) { return case_insensitive_equal(candidate.id, session->profile_id); });
    if (profile == profiles.end()) {
        fail("profile_not_found", "profile not found: " + session->profile_id);
    }
    const auto executable = platform_.find_executable(profile->command.front());
    if (!executable) {
        fail("executable_not_found", "executable not found: " + profile->command.front());
    }
    if (!is_windows_absolute_path(*executable)) {
        fail("invalid_executable", "resolved executable is not an absolute Windows path");
    }

    ResolvedSession resolved;
    resolved.project_id = project->id;
    resolved.profile = *profile;
    resolved.session = *session;
    resolved.command.push_back(*executable);
    resolved.command.insert(
        resolved.command.end(), profile->command.begin() + 1, profile->command.end());
    resolved.working_directory = session->working_directory;
    resolved.environment = configuration.settings.environment;
    for (const auto& entry : profile->environment) {
        resolved.environment.insert_or_assign(entry.first, entry.second);
    }
    for (const auto& entry : session->environment) {
        resolved.environment.insert_or_assign(entry.first, entry.second);
    }
    if (profile->kind == ProfileKind::wsl) {
        resolved.command.insert(resolved.command.end(), { "--cd", resolved.working_directory });
        configure_wsl_environment(resolved, platform_);
    }

    return resolved;
}

ResolvedSession open_project(
    const Configuration& configuration,
    const Platform& platform,
    const std::string& project_id)
{
    validate_configuration(configuration);
    const auto project = std::find_if(
        configuration.projects.begin(), configuration.projects.end(),
        [&](const Project& candidate) { return case_insensitive_equal(candidate.id, project_id); });
    if (project == configuration.projects.end()) {
        fail("project_not_found", "project not found: " + project_id);
    }
    if (project->startup_session_id.empty()) {
        fail("startup_session_not_configured", "project has no startup session: " + project_id);
    }
    return resolve_project_session(configuration, platform, project->id, project->startup_session_id);
}

namespace {

BootstrapRequest make_bootstrap_request(const ResolvedSession& resolved, const Configuration& configuration)
{
    auto request = terminal::make_bootstrap_request(resolved);
    request.startup_line = startup_line_for(configuration, resolved);
    return request;
}

// WezTerm and Alacritty receive only `<bootstrap> --bootstrap`; the bootstrap
// restores the exact argv, so no session argument passes through their own
// command-line rebuilding. Alacritty (alacritty_terminal tty/windows cmdline)
// appends the program unquoted, so the bootstrap path must need no quoting.
LaunchPlan make_external_host_plan(
    const Configuration& configuration,
    const Platform& platform,
    ResolvedSession resolved)
{
    const auto host = configuration.settings.host;
    const std::string default_executable = host == HostPreference::wezterm ? "wezterm.exe" : "alacritty.exe";
    const auto& requested = configuration.settings.host_executable.empty()
        ? default_executable
        : configuration.settings.host_executable;
    const auto executable = platform.find_executable(requested);
    if (!executable) {
        fail("host_not_found", std::string(to_string(host)) + " executable not found: " + requested);
    }
    if (!is_windows_absolute_path(*executable)) {
        fail("invalid_host_executable", "host executable path is not absolute");
    }
    const auto bootstrap = platform.bootstrap_executable();
    if (!is_windows_absolute_path(bootstrap)) {
        fail("invalid_bootstrap", "bootstrap executable must be an absolute Windows path");
    }
    if (bootstrap.find_first_of(" \t\"") != std::string::npos) {
        fail("bootstrap_path_needs_quoting",
            "WezTerm and Alacritty hosts need a bootstrap path without spaces, tabs or quotes");
    }

    LaunchPlan plan;
    plan.host = host == HostPreference::wezterm ? LaunchHost::wezterm : LaunchHost::alacritty;
    plan.process.executable = *executable;
    plan.process.working_directory = resolved.working_directory;
    plan.process.environment = resolved.environment;
    plan.process.environment.emplace(
        bootstrap_environment_variable, encode_bootstrap_request(make_bootstrap_request(resolved, configuration)));
    if (host == HostPreference::wezterm) {
        // --always-new-process: a running WezTerm GUI would otherwise spawn the
        // tab with its own environment and lose the bootstrap request.
        plan.process.arguments = {
            "start", "--always-new-process", "--cwd", resolved.working_directory, "--", bootstrap, "--bootstrap",
        };
    } else {
        plan.process.arguments = {
            "--working-directory", resolved.working_directory, "--title", resolved.session.name,
            "-e", bootstrap, "--bootstrap",
        };
    }
    plan.process.create_new_console = false;
    plan.resolved = std::move(resolved);
    return plan;
}

}

LaunchPlan make_launch_plan(
    const Configuration& configuration,
    const Platform& platform_,
    ResolvedSession resolved)
{
    const auto* profile = &resolved.profile;
    const auto* session = &resolved.session;
    if (configuration.settings.host != HostPreference::automatic) {
        return make_external_host_plan(configuration, platform_, std::move(resolved));
    }
    std::optional<std::string> windows_terminal;
    if (configuration.settings.prefer_windows_terminal) {
        windows_terminal = configuration.settings.windows_terminal_executable.empty()
            ? platform_.find_windows_terminal()
            : platform_.find_executable(configuration.settings.windows_terminal_executable);
    }

    LaunchPlan plan;
    plan.resolved = resolved;
    plan.process.working_directory = resolved.working_directory;
    if (windows_terminal) {
        if (!is_windows_absolute_path(*windows_terminal)) {
            fail("invalid_windows_terminal", "Windows Terminal path is not absolute");
        }
        const auto bootstrap = platform_.bootstrap_executable();
        if (!is_windows_absolute_path(bootstrap)) {
            fail("invalid_bootstrap", "bootstrap executable must be an absolute Windows path");
        }
        const auto payload = encode_bootstrap_request(make_bootstrap_request(resolved, configuration));
        plan.host = LaunchHost::windows_terminal;
        plan.process.executable = *windows_terminal;
        plan.process.environment = resolved.environment;
        plan.process.environment.emplace(bootstrap_environment_variable, payload);
        std::vector<std::string> arguments{
            "--window",
            "-1",
            "new-tab",
        };
        if (!profile->windows_terminal_profile.empty()) {
            arguments.push_back("--profile");
            arguments.push_back(profile->windows_terminal_profile);
        }
        arguments.insert(arguments.end(), {
            "--startingDirectory",
            resolved.working_directory,
            "--title",
            session->name,
            "--inheritEnvironment",
            bootstrap,
            "--bootstrap",
        });
        for (auto& argument : arguments) {
            argument = escape_windows_terminal_argument(argument);
        }
        plan.process.arguments = std::move(arguments);
        plan.process.create_new_console = false;
        return plan;
    }

    plan.host = LaunchHost::conhost;
    plan.process.executable = resolved.command.front();
    plan.process.arguments.assign(resolved.command.begin() + 1, resolved.command.end());
    plan.process.environment = resolved.environment;
    plan.process.create_new_console = true;
    return plan;
}

std::string bootstrap_variable_for_pane(std::size_t index)
{
    if (index >= maximum_layout_panes) {
        fail("invalid_layout", "pane index out of range");
    }
    return std::string(bootstrap_environment_variable) + "_" + std::to_string(index);
}

LaunchPlan make_layout_plan(
    const Configuration& configuration,
    const Platform& platform,
    const std::string& project_id,
    const std::string& layout_id)
{
    validate_configuration(configuration);
    const auto project = std::find_if(
        configuration.projects.begin(), configuration.projects.end(),
        [&](const Project& candidate) { return case_insensitive_equal(candidate.id, project_id); });
    if (project == configuration.projects.end()) {
        fail("project_not_found", "project not found: " + project_id);
    }
    const auto layout = std::find_if(project->layouts.begin(), project->layouts.end(), [&](const Layout& candidate) {
        return case_insensitive_equal(candidate.id, layout_id);
    });
    if (layout == project->layouts.end()) {
        fail("layout_not_found", "layout not found: " + layout_id);
    }
    // shortcut: layouts use Windows Terminal only; WezTerm/Alacritty/conhost have no split-pane argv here yet.
    std::optional<std::string> windows_terminal;
    if (configuration.settings.host == HostPreference::automatic && configuration.settings.prefer_windows_terminal) {
        windows_terminal = configuration.settings.windows_terminal_executable.empty()
            ? platform.find_windows_terminal()
            : platform.find_executable(configuration.settings.windows_terminal_executable);
    }
    if (!windows_terminal) {
        fail("layout_requires_windows_terminal", "layouts need Windows Terminal (host auto, Windows Terminal found)");
    }
    if (!is_windows_absolute_path(*windows_terminal)) {
        fail("invalid_windows_terminal", "Windows Terminal path is not absolute");
    }
    const auto bootstrap = platform.bootstrap_executable();
    if (!is_windows_absolute_path(bootstrap)) {
        fail("invalid_bootstrap", "bootstrap executable must be an absolute Windows path");
    }

    LaunchPlan plan;
    plan.host = LaunchHost::windows_terminal;
    plan.process.executable = *windows_terminal;
    plan.process.create_new_console = false;
    std::size_t payload_size = 0;
    std::vector<std::string> arguments{ "--window", "-1" };
    for (std::size_t index = 0; index < layout->panes.size(); ++index) {
        const auto& pane = layout->panes[index];
        auto resolved = resolve_project_session(configuration, platform, project->id, pane.session_id);
        const auto payload = encode_bootstrap_request(make_bootstrap_request(resolved, configuration));
        payload_size += payload.size();
        // Leaves room under the 32,767-character Windows environment block.
        if (payload_size > 24000) {
            fail("layout_too_large", "layout bootstrap requests exceed 24,000 characters");
        }
        plan.process.environment.emplace(bootstrap_variable_for_pane(index), payload);

        std::vector<std::string> pane_arguments;
        if (index > 0) {
            arguments.push_back(";"); // Windows Terminal command delimiter: deliberately not escaped.
        }
        if (pane.placement == PanePlacement::tab) {
            pane_arguments.push_back("new-tab");
        } else {
            pane_arguments.push_back("split-pane");
            pane_arguments.push_back(pane.placement == PanePlacement::right ? "-V" : "-H");
            if (pane.size_percent != 0) {
                pane_arguments.push_back("--size");
                pane_arguments.push_back("0." + std::to_string(pane.size_percent / 10) + std::to_string(pane.size_percent % 10));
            }
        }
        if (!resolved.profile.windows_terminal_profile.empty()) {
            pane_arguments.push_back("--profile");
            pane_arguments.push_back(resolved.profile.windows_terminal_profile);
        }
        pane_arguments.insert(pane_arguments.end(), {
            "--startingDirectory", resolved.working_directory,
            "--title", resolved.session.name,
            "--inheritEnvironment",
            bootstrap, "--bootstrap", std::to_string(index),
        });
        for (auto& argument : pane_arguments) {
            arguments.push_back(escape_windows_terminal_argument(argument));
        }
        plan.layout_panes.push_back(std::move(resolved));
    }
    plan.process.arguments = std::move(arguments);
    plan.resolved = plan.layout_panes.front();
    plan.process.working_directory = plan.resolved.working_directory;
    return plan;
}

LaunchPlan Launcher::plan(
    const Configuration& configuration,
    const std::string& project_id,
    const std::string& session_id) const
{
    return make_launch_plan(
        configuration,
        platform_,
        resolve_project_session(configuration, platform_, project_id, session_id));
}

LaunchPlan Launcher::open_project(
    const Configuration& configuration,
    const std::string& project_id) const
{
    return make_launch_plan(configuration, platform_, terminal::open_project(configuration, platform_, project_id));
}

BootstrapRequest make_bootstrap_request(const ResolvedSession& resolved)
{
    return BootstrapRequest{
        resolved.command,
        resolved.working_directory,
        resolved.environment,
        {},
    };
}

std::string startup_line_for(const Configuration& configuration, const ResolvedSession& resolved)
{
    if (configuration.settings.startup_line == "off") {
        return {};
    }
    const auto now = std::time(nullptr);
    std::tm local{};
#ifdef _WIN32
    localtime_s(&local, &now);
#else
    localtime_r(&now, &local);
#endif
    const auto project = std::find_if(
        configuration.projects.begin(), configuration.projects.end(),
        [&](const Project& candidate) { return case_insensitive_equal(candidate.id, resolved.project_id); });
    return startup_line(StartupContext{
        project == configuration.projects.end() ? resolved.project_id : project->name,
        resolved.session.name,
        local.tm_mon + 1,
        local.tm_hour,
        local.tm_yday + 1,
        configuration.settings.startup_line == "ascii",
    });
}

std::string encode_bootstrap_request(const BootstrapRequest& request)
{
    validate_bootstrap_request(request);
    const auto encoded = base64url_encode(detail::stringify_json(bootstrap_json(request)));
    if (encoded.size() > maximum_bootstrap_size) {
        fail("bootstrap_too_large", "bootstrap request exceeds 16,000 characters");
    }
    return encoded;
}

BootstrapRequest decode_bootstrap_request(const std::string& encoded)
{
    if (encoded.size() > maximum_bootstrap_size) {
        fail("bootstrap_too_large", "bootstrap request exceeds 16,000 characters");
    }
    const auto root = detail::parse_json(base64url_decode(encoded));
    const auto& object = root.as_object();
    allow_fields(object, { "version", "command", "working_directory", "environment", "startup_line" });
    if (required(object, "version").as_number() != 1) {
        fail("invalid_bootstrap", "unsupported bootstrap version");
    }
    BootstrapRequest request;
    const auto& command = required(object, "command");
    for (const auto& argument : command.as_array()) {
        request.command.push_back(argument.as_string());
    }
    request.working_directory = required(object, "working_directory").as_string();
    if (const auto found = object.find("startup_line"); found != object.end()) {
        request.startup_line = found->second.as_string();
    }
    const auto& environment = required(object, "environment");
    for (const auto& entry : environment.as_object()) {
        if (!request.environment.emplace(entry.first, entry.second.as_string()).second) {
            fail("invalid_bootstrap", "duplicate environment name: " + entry.first);
        }
    }
    validate_bootstrap_request(request);
    return request;
}

std::string escape_windows_terminal_argument(const std::string& argument)
{
    std::string output;
    output.reserve(argument.size());
    for (const char character : argument) {
        if (character == ';') {
            output.push_back('\\');
        }
        output.push_back(character);
    }
    return output;
}

std::string quote_windows_argument(const std::string& argument)
{
    if (argument.find('\0') != std::string::npos) {
        fail("invalid_argument", "cannot quote an argument containing NUL");
    }
    std::string output;
    output.reserve(argument.size() + 2);
    output.push_back('"');
    std::size_t backslashes = 0;
    for (const char character : argument) {
        if (character == '\\') {
            ++backslashes;
            continue;
        }
        if (character == '"') {
            output.append(backslashes * 2 + 1, '\\');
            output.push_back('"');
        } else {
            output.append(backslashes, '\\');
            output.push_back(character);
        }
        backslashes = 0;
    }
    output.append(backslashes * 2, '\\');
    output.push_back('"');
    return output;
}

std::string quote_windows_command(const std::vector<std::string>& command)
{
    if (command.empty()) {
        fail("invalid_command", "cannot quote an empty command");
    }
    std::string output;
    for (const auto& argument : command) {
        if (!output.empty()) {
            output.push_back(' ');
        }
        output += quote_windows_argument(argument);
    }
    return output;
}

}
