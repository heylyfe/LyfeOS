#include "terminal/config.h"

#include "json.h"

#include <fstream>
#include <initializer_list>
#include <string_view>
#include <system_error>
#include <utility>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace terminal {
namespace {

using detail::Json;

const Json& required(const Json::Object& object, const char* key)
{
    const auto iterator = object.find(key);
    if (iterator == object.end()) {
        fail("missing_field", std::string("missing configuration field: ") + key);
    }
    return iterator->second;
}

const Json* optional(const Json::Object& object, const std::string& key) noexcept
{
    const auto iterator = object.find(key);
    return iterator == object.end() ? nullptr : &iterator->second;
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
            fail("unknown_field", "unknown configuration field: " + entry.first);
        }
    }
}

std::string string_field(const Json::Object& object, const char* key)
{
    return required(object, key).as_string();
}

std::string optional_string(const Json::Object& object, const std::string& key, const std::string& fallback = {})
{
    const auto* value = optional(object, key);
    return value == nullptr ? fallback : value->as_string();
}

Environment parse_environment(const Json::Object& object, const std::string& key)
{
    Environment environment;
    const auto* value = optional(object, key);
    if (value == nullptr) {
        return environment;
    }
    for (const auto& entry : value->as_object()) {
        if (!environment.emplace(entry.first, entry.second.as_string()).second) {
            fail("duplicate_environment_name", "duplicate environment name: " + entry.first);
        }
    }
    return environment;
}

Json environment_json(const Environment& environment)
{
    auto result = Json::object();
    for (const auto& entry : environment) {
        result.as_object().emplace(entry.first, Json(entry.second));
    }
    return result;
}

Profile parse_profile(const Json& value)
{
    const auto& object = value.as_object();
    allow_fields(object, { "id", "name", "kind", "command", "windows_terminal_profile", "environment" });
    Profile profile;
    profile.id = string_field(object, "id");
    profile.name = string_field(object, "name");
    profile.kind = profile_kind_from_string(string_field(object, "kind"));
    const auto& command = required(object, "command");
    for (const auto& argument : command.as_array()) {
        profile.command.push_back(argument.as_string());
    }
    profile.windows_terminal_profile = optional_string(object, "windows_terminal_profile");
    profile.environment = parse_environment(object, "environment");
    return profile;
}

Json profile_json(const Profile& profile)
{
    auto result = Json::object();
    auto& object = result.as_object();
    object.emplace("id", Json(profile.id));
    object.emplace("name", Json(profile.name));
    object.emplace("kind", Json(std::string(to_string(profile.kind))));
    auto command = Json::array();
    for (const auto& argument : profile.command) {
        command.as_array().emplace_back(argument);
    }
    object.emplace("command", std::move(command));
    object.emplace("windows_terminal_profile", Json(profile.windows_terminal_profile));
    object.emplace("environment", environment_json(profile.environment));
    return result;
}

Session parse_session(const Json& value)
{
    const auto& object = value.as_object();
    allow_fields(object, { "id", "name", "profile_id", "working_directory", "environment" });
    Session session;
    session.id = string_field(object, "id");
    session.name = string_field(object, "name");
    session.profile_id = string_field(object, "profile_id");
    session.working_directory = string_field(object, "working_directory");
    session.environment = parse_environment(object, "environment");
    return session;
}

Json session_json(const Session& session)
{
    auto result = Json::object();
    auto& object = result.as_object();
    object.emplace("id", Json(session.id));
    object.emplace("name", Json(session.name));
    object.emplace("profile_id", Json(session.profile_id));
    object.emplace("working_directory", Json(session.working_directory));
    object.emplace("environment", environment_json(session.environment));
    return result;
}

Project parse_project(const Json& value)
{
    const auto& object = value.as_object();
    allow_fields(object, { "id", "name", "root", "sessions", "startup_session_id", "layouts" });
    Project project;
    project.id = string_field(object, "id");
    project.name = string_field(object, "name");
    project.root = string_field(object, "root");
    project.startup_session_id = optional_string(object, "startup_session_id");
    const auto& sessions = required(object, "sessions");
    for (const auto& session : sessions.as_array()) {
        project.sessions.push_back(parse_session(session));
    }
    if (const auto* layouts = optional(object, "layouts")) {
        for (const auto& layout_value : layouts->as_array()) {
            const auto& layout_object = layout_value.as_object();
            allow_fields(layout_object, { "id", "name", "panes" });
            Layout layout{ string_field(layout_object, "id"), string_field(layout_object, "name"), {} };
            for (const auto& pane_value : required(layout_object, "panes").as_array()) {
                const auto& pane_object = pane_value.as_object();
                allow_fields(pane_object, { "session_id", "placement", "size_percent" });
                LayoutPane pane;
                pane.session_id = string_field(pane_object, "session_id");
                pane.placement = pane_placement_from_string(optional_string(pane_object, "placement", "tab"));
                if (const auto* size = optional(pane_object, "size_percent")) {
                    const auto value = size->as_number();
                    if (value < 0 || value > 100) {
                        fail("invalid_pane_size", "pane size must be 10-90");
                    }
                    pane.size_percent = static_cast<int>(value);
                }
                layout.panes.push_back(std::move(pane));
            }
            project.layouts.push_back(std::move(layout));
        }
    }
    return project;
}

Json project_json(const Project& project)
{
    auto result = Json::object();
    auto& object = result.as_object();
    object.emplace("id", Json(project.id));
    object.emplace("name", Json(project.name));
    object.emplace("root", Json(project.root));
    object.emplace("startup_session_id", Json(project.startup_session_id));
    auto sessions = Json::array();
    for (const auto& session : project.sessions) {
        sessions.as_array().push_back(session_json(session));
    }
    object.emplace("sessions", std::move(sessions));
    auto layouts = Json::array();
    for (const auto& layout : project.layouts) {
        auto layout_json = Json::object();
        layout_json.as_object().emplace("id", Json(layout.id));
        layout_json.as_object().emplace("name", Json(layout.name));
        auto panes = Json::array();
        for (const auto& pane : layout.panes) {
            auto pane_json = Json::object();
            pane_json.as_object().emplace("session_id", Json(pane.session_id));
            pane_json.as_object().emplace("placement", Json(std::string(to_string(pane.placement))));
            pane_json.as_object().emplace("size_percent", Json(static_cast<std::int64_t>(pane.size_percent)));
            panes.as_array().push_back(std::move(pane_json));
        }
        layout_json.as_object().emplace("panes", std::move(panes));
        layouts.as_array().push_back(std::move(layout_json));
    }
    object.emplace("layouts", std::move(layouts));
    return result;
}

Settings parse_settings(const Json::Object& root)
{
    Settings settings;
    const auto* value = optional(root, "settings");
    if (value == nullptr) {
        return settings;
    }
    const auto& object = value->as_object();
    allow_fields(object, { "prefer_windows_terminal", "windows_terminal_executable", "host", "host_executable", "startup_line", "environment", "recent_session_limit" });
    if (const auto* preference = optional(object, "prefer_windows_terminal")) {
        settings.prefer_windows_terminal = preference->as_bool();
    }
    settings.windows_terminal_executable = optional_string(object, "windows_terminal_executable");
    settings.host = host_preference_from_string(optional_string(object, "host", "auto"));
    settings.host_executable = optional_string(object, "host_executable");
    settings.startup_line = optional_string(object, "startup_line", "off");
    settings.environment = parse_environment(object, "environment");
    if (const auto* limit = optional(object, "recent_session_limit")) {
        const auto limit_value = limit->as_number();
        if (limit_value < 0 || limit_value > 100) {
            fail("invalid_recent_limit", "recent session limit must be an integer between 0 and 100");
        }
        settings.recent_session_limit = static_cast<std::size_t>(limit_value);
    }
    return settings;
}

Json settings_json(const Settings& settings)
{
    auto result = Json::object();
    auto& object = result.as_object();
    object.emplace("prefer_windows_terminal", Json(settings.prefer_windows_terminal));
    object.emplace("windows_terminal_executable", Json(settings.windows_terminal_executable));
    object.emplace("host", Json(std::string(to_string(settings.host))));
    object.emplace("host_executable", Json(settings.host_executable));
    object.emplace("startup_line", Json(settings.startup_line));
    object.emplace("environment", environment_json(settings.environment));
    object.emplace("recent_session_limit", Json(static_cast<std::int64_t>(settings.recent_session_limit)));
    return result;
}

RecentSessionEntry parse_recent_session(const Json& value)
{
    const auto& object = value.as_object();
    allow_fields(object, { "project_id", "session_id" });
    return RecentSessionEntry{
        string_field(object, "project_id"),
        string_field(object, "session_id"),
    };
}

Json recent_session_json(const RecentSessionEntry& entry)
{
    auto result = Json::object();
    result.as_object().emplace("project_id", Json(entry.project_id));
    result.as_object().emplace("session_id", Json(entry.session_id));
    return result;
}

AgentProviderConfig parse_agent_provider(const Json& value)
{
    const auto& object = value.as_object();
    allow_fields(object, { "id", "name", "executable", "prefix_arguments", "prompt_option", "enabled" });
    AgentProviderConfig provider;
    provider.id = string_field(object, "id");
    provider.name = string_field(object, "name");
    provider.executable = optional_string(object, "executable");
    if (const auto* arguments = optional(object, "prefix_arguments")) {
        for (const auto& argument : arguments->as_array()) {
            provider.prefix_arguments.push_back(argument.as_string());
        }
    }
    provider.prompt_option = optional_string(object, "prompt_option");
    if (const auto* enabled = optional(object, "enabled")) {
        provider.enabled = enabled->as_bool();
    }
    return provider;
}

Json agent_provider_json(const AgentProviderConfig& provider)
{
    auto result = Json::object();
    auto& object = result.as_object();
    object.emplace("id", Json(provider.id));
    object.emplace("name", Json(provider.name));
    object.emplace("executable", Json(provider.executable));
    auto arguments = Json::array();
    for (const auto& argument : provider.prefix_arguments) {
        arguments.as_array().emplace_back(argument);
    }
    object.emplace("prefix_arguments", std::move(arguments));
    object.emplace("prompt_option", Json(provider.prompt_option));
    object.emplace("enabled", Json(provider.enabled));
    return result;
}

AgentHelperSettings parse_agent_helper(const Json::Object& root)
{
    AgentHelperSettings settings;
    const auto* value = optional(root, "agent_helper");
    if (value == nullptr) {
        return settings;
    }
    const auto& object = value->as_object();
    allow_fields(object, { "selected_provider", "providers", "runner_enabled" });
    settings.selected_provider = optional_string(object, "selected_provider");
    if (const auto* enabled = optional(object, "runner_enabled")) {
        settings.runner_enabled = enabled->as_bool();
    }
    if (const auto* providers = optional(object, "providers")) {
        for (const auto& provider : providers->as_array()) {
            settings.providers.push_back(parse_agent_provider(provider));
        }
    }
    return settings;
}

Json agent_helper_json(const AgentHelperSettings& settings)
{
    auto result = Json::object();
    auto& object = result.as_object();
    object.emplace("selected_provider", Json(settings.selected_provider));
    object.emplace("runner_enabled", Json(settings.runner_enabled));
    auto providers = Json::array();
    for (const auto& provider : settings.providers) {
        providers.as_array().push_back(agent_provider_json(provider));
    }
    object.emplace("providers", std::move(providers));
    return result;
}

}

Configuration parse_configuration(const std::string& json)
{
    const auto root = detail::parse_json(json);
    const auto& object = root.as_object();
    allow_fields(object, { "version", "settings", "profiles", "projects", "recent_sessions", "agent_helper" });
    Configuration configuration;
    const auto version = required(object, "version").as_number();
    if (version < 0 || version > 0x7fffffff) {
        fail("unsupported_version", "configuration version is out of range");
    }
    configuration.version = static_cast<int>(version);
    configuration.settings = parse_settings(object);
    const auto& profiles = required(object, "profiles");
    for (const auto& profile : profiles.as_array()) {
        configuration.profiles.push_back(parse_profile(profile));
    }
    const auto& projects = required(object, "projects");
    for (const auto& project : projects.as_array()) {
        configuration.projects.push_back(parse_project(project));
    }
    if (const auto* recent = optional(object, "recent_sessions")) {
        for (const auto& entry : recent->as_array()) {
            configuration.recent_sessions.push_back(parse_recent_session(entry));
        }
    }
    configuration.agent_helper = parse_agent_helper(object);
    validate_configuration(configuration);
    return configuration;
}

std::string serialize_configuration(const Configuration& configuration)
{
    validate_configuration(configuration);
    auto root = Json::object();
    auto& object = root.as_object();
    object.emplace("version", Json(static_cast<std::int64_t>(configuration.version)));
    object.emplace("settings", settings_json(configuration.settings));
    auto profiles = Json::array();
    for (const auto& profile : configuration.profiles) {
        profiles.as_array().push_back(profile_json(profile));
    }
    object.emplace("profiles", std::move(profiles));
    auto projects = Json::array();
    for (const auto& project : configuration.projects) {
        projects.as_array().push_back(project_json(project));
    }
    object.emplace("projects", std::move(projects));
    auto recent = Json::array();
    for (const auto& entry : configuration.recent_sessions) {
        recent.as_array().push_back(recent_session_json(entry));
    }
    object.emplace("recent_sessions", std::move(recent));
    object.emplace("agent_helper", agent_helper_json(configuration.agent_helper));
    auto result = detail::stringify_json(root);
    result.push_back('\n');
    return result;
}

FileConfigStore::FileConfigStore(std::filesystem::path path) : path_(std::move(path))
{
    if (path_.empty()) {
        fail("invalid_config_path", "configuration path must not be empty");
    }
}

Configuration FileConfigStore::load() const
{
    std::ifstream stream(path_, std::ios::binary);
    if (!stream) {
        fail("config_open_failed", "cannot open configuration: " + path_.string());
    }
    constexpr std::size_t maximum_size = 1024 * 1024;
    std::string content;
    char buffer[4096];
    while (stream) {
        stream.read(buffer, sizeof(buffer));
        const auto count = stream.gcount();
        if (count > 0) {
            content.append(buffer, static_cast<std::size_t>(count));
        }
        if (content.size() > maximum_size) {
            fail("config_too_large", "configuration exceeds 1 MiB");
        }
    }
    if (!stream.eof()) {
        fail("config_read_failed", "cannot read configuration: " + path_.string());
    }
    return parse_configuration(content);
}

void FileConfigStore::save(const Configuration& configuration) const
{
    replace_file_atomically(path_, serialize_configuration(configuration));
}

void replace_file_atomically(const std::filesystem::path& path_, const std::string& content)
{
    std::error_code error;
    const auto parent = path_.parent_path();
    if (!parent.empty()) {
        std::filesystem::create_directories(parent, error);
        if (error) {
            fail("config_directory_failed", "cannot create configuration directory: " + error.message());
        }
    }
    auto temporary = path_;
    temporary += ".tmp";
    {
        std::ofstream stream(temporary, std::ios::binary | std::ios::trunc);
        if (!stream) {
            fail("config_open_failed", "cannot open temporary configuration: " + temporary.string());
        }
        stream.write(content.data(), static_cast<std::streamsize>(content.size()));
        stream.flush();
        if (!stream) {
            stream.close();
            std::filesystem::remove(temporary, error);
            fail("config_write_failed", "cannot write temporary configuration: " + temporary.string());
        }
    }
#ifdef _WIN32
    if (!MoveFileExW(
            temporary.c_str(), path_.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
        const auto replace_error = GetLastError();
        error = std::error_code(static_cast<int>(replace_error), std::system_category());
    }
#else
    std::filesystem::rename(temporary, path_, error);
#endif
    if (error) {
        std::error_code remove_error;
        std::filesystem::remove(temporary, remove_error);
        fail("config_replace_failed", "cannot replace configuration: " + error.message());
    }
}

const std::filesystem::path& FileConfigStore::path() const noexcept
{
    return path_;
}

}
