#include "terminal/wt_import.h"

#include "json.h"

#include <algorithm>
#include <fstream>
#include <string_view>
#include <utility>

namespace terminal {
namespace {

using detail::Json;

const Json& required(const Json::Object& object, const char* key)
{
    const auto iterator = object.find(key);
    if (iterator == object.end()) {
        fail("invalid_wt_settings", std::string("missing Windows Terminal field: ") + key);
    }
    return iterator->second;
}

const Json* optional(const Json::Object& object, const char* key) noexcept
{
    const auto iterator = object.find(key);
    return iterator == object.end() ? nullptr : &iterator->second;
}

std::string normalize_jsonc(const std::string& input)
{
    enum class State {
        normal,
        string,
        line_comment,
        block_comment,
    };
    State state = State::normal;
    std::string output = input;
    bool escaped = false;
    for (std::size_t index = 0; index < input.size(); ++index) {
        const char character = input[index];
        const char next = index + 1 < input.size() ? input[index + 1] : '\0';
        if (state == State::line_comment) {
            if (character == '\n' || character == '\r') {
                state = State::normal;
            } else {
                output[index] = ' ';
            }
            continue;
        }
        if (state == State::block_comment) {
            if (character == '*' && next == '/') {
                output[index] = ' ';
                output[index + 1] = ' ';
                ++index;
                state = State::normal;
            } else if (character != '\n' && character != '\r') {
                output[index] = ' ';
            }
            continue;
        }
        if (state == State::string) {
            if (escaped) {
                escaped = false;
            } else if (character == '\\') {
                escaped = true;
            } else if (character == '"') {
                state = State::normal;
            }
            continue;
        }
        if (character == '"') {
            state = State::string;
        } else if (character == '/' && next == '/') {
            output[index] = ' ';
            output[index + 1] = ' ';
            ++index;
            state = State::line_comment;
        } else if (character == '/' && next == '*') {
            output[index] = ' ';
            output[index + 1] = ' ';
            ++index;
            state = State::block_comment;
        }
    }
    if (state == State::block_comment) {
        fail("invalid_wt_settings", "unterminated block comment");
    }

    state = State::normal;
    escaped = false;
    for (std::size_t index = 0; index < output.size(); ++index) {
        const char character = output[index];
        if (state == State::string) {
            if (escaped) {
                escaped = false;
            } else if (character == '\\') {
                escaped = true;
            } else if (character == '"') {
                state = State::normal;
            }
            continue;
        }
        if (character == '"') {
            state = State::string;
            continue;
        }
        if (character != ',') {
            continue;
        }
        auto lookahead = index + 1;
        while (lookahead < output.size()
            && (output[lookahead] == ' ' || output[lookahead] == '\t'
                || output[lookahead] == '\r' || output[lookahead] == '\n')) {
            ++lookahead;
        }
        if (lookahead < output.size() && (output[lookahead] == '}' || output[lookahead] == ']')) {
            output[index] = ' ';
        }
    }
    return output;
}

std::string read_source(const std::filesystem::path& source)
{
    std::ifstream stream(source, std::ios::binary);
    if (!stream) {
        fail("wt_import_open_failed", "cannot open Windows Terminal settings: " + source.string());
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
            fail("wt_import_too_large", "Windows Terminal settings exceed 1 MiB");
        }
    }
    if (!stream.eof()) {
        fail("wt_import_read_failed", "cannot read Windows Terminal settings: " + source.string());
    }
    return content;
}

bool duplicate_profile(const Configuration& configuration, const Profile& candidate)
{
    return std::any_of(
        configuration.profiles.begin(), configuration.profiles.end(),
        [&](const Profile& profile) {
            return case_insensitive_equal(profile.id, candidate.id)
                || case_insensitive_equal(profile.name, candidate.name);
        });
}

}

std::vector<std::string> parse_windows_command_line(const std::string& command_line)
{
    std::vector<std::string> result;
    std::size_t position = 0;
    while (position < command_line.size()) {
        while (position < command_line.size()
            && (command_line[position] == ' ' || command_line[position] == '\t')) {
            ++position;
        }
        if (position == command_line.size()) {
            break;
        }
        std::string argument;
        bool quoted = false;
        while (position < command_line.size()) {
            if (!quoted && (command_line[position] == ' ' || command_line[position] == '\t')) {
                break;
            }
            if (command_line[position] == '\\') {
                const auto start = position;
                while (position < command_line.size() && command_line[position] == '\\') {
                    ++position;
                }
                const auto count = position - start;
                if (position < command_line.size() && command_line[position] == '"') {
                    argument.append(count / 2, '\\');
                    if (count % 2 == 0) {
                        quoted = !quoted;
                    } else {
                        argument.push_back('"');
                    }
                    ++position;
                } else {
                    argument.append(count, '\\');
                }
                continue;
            }
            if (command_line[position] == '"') {
                quoted = !quoted;
                ++position;
                continue;
            }
            argument.push_back(command_line[position++]);
        }
        if (quoted) {
            fail("invalid_commandline", "unterminated quoted argument");
        }
        result.push_back(argument);
    }
    return result;
}

Configuration import_windows_terminal_profiles(
    const std::string& jsonc,
    Configuration base,
    const WtImportOptions& options,
    WtImportReport* report)
{
    WtImportReport local_report;
    auto& current_report = report == nullptr ? local_report : *report;
    current_report = WtImportReport{};
    validate_windows_directory(options.project_root, "project_root");
    const auto root = detail::parse_json(normalize_jsonc(jsonc));
    const auto& root_object = root.as_object();
    const auto& profiles_object = required(root_object, "profiles").as_object();
    const auto& list = required(profiles_object, "list").as_array();

    Project imported_project;
    imported_project.id = options.project_id;
    imported_project.name = options.project_name;
    imported_project.root = options.project_root;
    bool has_sessions = false;
    for (const auto& value : list) {
        std::string name;
        try {
            const auto& object = value.as_object();
            name = required(object, "name").as_string();
            if (optional(object, "source") != nullptr) {
                ++current_report.skipped_profiles;
                current_report.warnings.push_back("skipped dynamic profile: " + name);
                continue;
            }
            const auto guid = required(object, "guid").as_string();
            if (const auto* hidden = optional(object, "hidden")) {
                if (hidden->as_bool() && !options.include_hidden) {
                    ++current_report.skipped_profiles;
                    current_report.warnings.push_back("skipped hidden profile: " + name);
                    continue;
                }
            }
            Profile profile;
            profile.id = "wt:" + guid;
            profile.name = name;
            profile.kind = ProfileKind::custom;
            profile.windows_terminal_profile = name;
            if (duplicate_profile(base, profile)) {
                ++current_report.skipped_profiles;
                current_report.warnings.push_back("skipped duplicate profile: " + name);
                continue;
            }
            const auto* command_line = optional(object, "commandline");
            if (command_line == nullptr || command_line->as_string().empty()) {
                ++current_report.skipped_profiles;
                current_report.warnings.push_back("skipped profile without commandline: " + name);
                continue;
            }
            try {
                profile.command = parse_windows_command_line(command_line->as_string());
            } catch (const Error& error) {
                ++current_report.skipped_profiles;
                current_report.warnings.push_back("skipped invalid commandline for " + name + ": " + error.what());
                continue;
            }
            if (profile.command.empty() || profile.command.front().empty()) {
                ++current_report.skipped_profiles;
                current_report.warnings.push_back("skipped empty commandline: " + name);
                continue;
            }
            if (const auto* environment = optional(object, "environment")) {
                for (const auto& entry : environment->as_object()) {
                    if (!profile.environment.emplace(entry.first, entry.second.as_string()).second) {
                        fail("duplicate_environment_name", "duplicate environment name: " + entry.first);
                    }
                }
            }
            validate_environment(profile.environment);

            auto working_directory = options.project_root;
            if (const auto* starting = optional(object, "startingDirectory")) {
                working_directory = starting->as_string();
            }
            if (!is_windows_absolute_path(working_directory)) {
                ++current_report.skipped_profiles;
                current_report.warnings.push_back("skipped non-absolute startingDirectory: " + name);
                continue;
            }

            base.profiles.push_back(profile);
            imported_project.sessions.push_back(Session{
                profile.id,
                profile.name,
                profile.id,
                working_directory,
                {},
            });
            if (imported_project.startup_session_id.empty()) {
                imported_project.startup_session_id = profile.id;
            }
            has_sessions = true;
            ++current_report.imported_profiles;
            ++current_report.imported_sessions;
            if (command_line->as_string().find('%') != std::string::npos) {
                current_report.warnings.push_back("review unexpanded environment variables in profile: " + name);
            }
        } catch (const Error& error) {
            ++current_report.skipped_profiles;
            current_report.warnings.push_back(
                "skipped invalid profile" + (name.empty() ? std::string() : " " + name) + ": " + error.what());
        }
    }
    if (has_sessions) {
        base.projects.push_back(std::move(imported_project));
    }
    validate_configuration(base);
    return base;
}

Configuration import_windows_terminal_file(
    const std::filesystem::path& source,
    Configuration base,
    const WtImportOptions& options,
    WtImportReport* report)
{
    return import_windows_terminal_profiles(read_source(source), std::move(base), options, report);
}

}
