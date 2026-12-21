#include "terminal/color_scheme.h"
#include "terminal/command_history.h"
#include "terminal/config.h"
#include "terminal/history.h"
#include "terminal/palette.h"
#include "terminal/scrollback.h"
#include "terminal/wt_import.h"

#include <algorithm>
#include <cstddef>
#include <filesystem>
#include <fstream>
#include <map>
#include <iostream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace {

class UsageError : public std::runtime_error {
public:
    explicit UsageError(const std::string& message) : std::runtime_error(message) {}
};

struct Arguments {
    std::string command;
    std::string config;
    std::string source;
    std::string project_root;
    std::string query;
    bool include_hidden = false;
};

void print_usage()
{
    std::cerr
        << "Usage:\n"
        << "  terminal_config validate --config <path>\n"
        << "  terminal_config recent --config <path>\n"
        << "  terminal_config clear-recent --config <path>\n"
        << "  terminal_config palette --config <path> [--query <text>]\n"
        << "  terminal_config import-wt --source <settings.json> --config <destination> --project-root <path> [--include-hidden]\n"
        << "  terminal_config history-add --history <path> --command <text> [--cwd <dir>] [--project <id>] [--exit <code>] [--time <unix-seconds>]\n"
        << "  terminal_config history-search --history <path> [--query <text>]\n"
        << "  terminal_config copy-last-output --history <path>\n"
        << "  terminal_config search-scrollback --history <path> --query <text>\n"
        << "  terminal_config predict --history <path> [--prefix <text>] [--previous <command>] [--project <id>]\n"
        << "  terminal_config check-command --command <text>\n"
        << "  terminal_config scheme --format wt|wezterm|alacritty [--theme dark|light] [--output <new file>]\n";
}

Arguments parse_arguments(int argc, const std::vector<std::string>& arguments)
{
    if (argc < 2) {
        throw UsageError("missing command");
    }
    Arguments parsed;
    parsed.command = arguments[1];
    for (int index = 2; index < argc; ++index) {
        const auto& argument = arguments[index];
        if (argument == "--include-hidden") {
            parsed.include_hidden = true;
            continue;
        }
        if (argument != "--config" && argument != "--source" && argument != "--project-root" && argument != "--query") {
            throw UsageError("unknown argument: " + argument);
        }
        if (index + 1 >= argc) {
            throw UsageError("missing value for " + argument);
        }
        const auto& value = arguments[++index];
        if (argument == "--config") {
            parsed.config = value;
        } else if (argument == "--query") {
            parsed.query = value;
        } else if (argument == "--source") {
            parsed.source = value;
        } else {
            parsed.project_root = value;
        }
    }
    if (parsed.config.empty()) {
        throw UsageError("--config is required");
    }
    if (parsed.command == "import-wt") {
        if (parsed.source.empty() || parsed.project_root.empty()) {
            throw UsageError("import-wt requires --source and --project-root");
        }
    } else if (!parsed.source.empty() || !parsed.project_root.empty() || parsed.include_hidden) {
        throw UsageError("source options are only valid for import-wt");
    }
    if (!parsed.query.empty() && parsed.command != "palette") {
        throw UsageError("--query is only valid for palette");
    }
    return parsed;
}

bool same_file(const std::filesystem::path& source, const std::filesystem::path& destination)
{
    std::error_code error;
    const auto source_exists = std::filesystem::exists(source, error);
    if (error) {
        terminal::fail("wt_import_source", "cannot inspect import source: " + error.message());
    }
    const auto destination_exists = std::filesystem::exists(destination, error);
    if (error) {
        terminal::fail("wt_import_destination", "cannot inspect import destination: " + error.message());
    }
    if (source_exists && destination_exists) {
        const auto equivalent = std::filesystem::equivalent(source, destination, error);
        if (error) {
            terminal::fail("wt_import_same_file", "cannot compare import source and destination: " + error.message());
        }
        if (equivalent) {
            return true;
        }
    }
    const auto source_path = std::filesystem::absolute(source).lexically_normal().u8string();
    const auto destination_path = std::filesystem::absolute(destination).lexically_normal().u8string();
#ifdef _WIN32
    return terminal::case_insensitive_equal(source_path, destination_path);
#else
    return source_path == destination_path;
#endif
}

int run(const Arguments& arguments)
{
    const auto config_path = std::filesystem::u8path(arguments.config);
    terminal::FileConfigStore store(config_path);
    if (arguments.command == "validate") {
        const auto configuration = store.load();
        std::size_t sessions = 0;
        for (const auto& project : configuration.projects) {
            sessions += project.sessions.size();
        }
        std::cout << "OK: saved_profiles=" << configuration.profiles.size()
                  << " projects=" << configuration.projects.size()
                  << " sessions=" << sessions << '\n';
        return 0;
    }
    if (arguments.command == "recent") {
        const auto configuration = store.load();
        for (const auto& entry : configuration.recent_sessions) {
            std::cout << entry.project_id << '/' << entry.session_id << '\n';
        }
        std::cout << "OK: recent_sessions=" << configuration.recent_sessions.size() << '\n';
        return 0;
    }
    if (arguments.command == "clear-recent") {
        auto configuration = store.load();
        terminal::clear_recent_sessions(configuration);
        store.save(configuration);
        std::cout << "OK: recent_sessions=0\n";
        return 0;
    }
    if (arguments.command == "palette") {
        const auto matches = terminal::filter_palette(terminal::palette_entries(store.load()), arguments.query);
        for (const auto& entry : matches) {
            std::cout << terminal::to_string(entry.action) << '\t' << entry.project_id
                      << (entry.session_id.empty() ? "" : "/" + entry.session_id) << '\t' << entry.label << '\n';
        }
        std::cout << "OK: matches=" << matches.size() << '\n';
        return 0;
    }
    if (arguments.command == "import-wt") {
        const auto source = std::filesystem::u8path(arguments.source);
        if (same_file(source, config_path)) {
            terminal::fail("wt_import_same_file", "import source and destination must be different files");
        }
        std::error_code error;
        const auto destination_exists = std::filesystem::exists(config_path, error);
        if (error) {
            terminal::fail("wt_import_destination", "cannot inspect import destination: " + error.message());
        }
        auto base = destination_exists ? store.load() : terminal::default_configuration();
        terminal::WtImportOptions options;
        options.project_root = arguments.project_root;
        options.include_hidden = arguments.include_hidden;
        terminal::WtImportReport report;
        auto imported = terminal::import_windows_terminal_file(source, std::move(base), options, &report);
        store.save(imported);
        for (const auto& warning : report.warnings) {
            std::cerr << "warning: " << warning << '\n';
        }
        std::cout << "OK: imported_profiles=" << report.imported_profiles
                  << " imported_sessions=" << report.imported_sessions
                  << " skipped_profiles=" << report.skipped_profiles
                  << " warnings=" << report.warnings.size() << '\n';
        return 0;
    }
    throw UsageError("unknown command: " + arguments.command);
}

std::map<std::string, std::string> parse_options(
    const std::vector<std::string>& arguments,
    const std::vector<std::string>& allowed,
    const std::vector<std::string>& required)
{
    std::map<std::string, std::string> options;
    for (std::size_t index = 2; index < arguments.size(); ++index) {
        const auto& name = arguments[index];
        if (std::find(allowed.begin(), allowed.end(), name) == allowed.end()) {
            throw UsageError("unknown argument: " + name);
        }
        if (index + 1 >= arguments.size()) {
            throw UsageError("missing value for " + name);
        }
        if (!options.emplace(name, arguments[++index]).second) {
            throw UsageError("duplicate argument: " + name);
        }
    }
    for (const auto& name : required) {
        if (options.find(name) == options.end()) {
            throw UsageError(name + " is required");
        }
    }
    return options;
}

std::string option(const std::map<std::string, std::string>& options, const std::string& name)
{
    const auto found = options.find(name);
    return found == options.end() ? std::string() : found->second;
}

long long number_option(const std::map<std::string, std::string>& options, const std::string& name)
{
    const auto text = option(options, name);
    if (text.empty()) {
        return 0;
    }
    std::size_t used = 0;
    long long value = 0;
    try {
        value = std::stoll(text, &used);
    } catch (const std::exception&) {
        throw UsageError(name + " must be a whole number");
    }
    if (used != text.size()) {
        throw UsageError(name + " must be a whole number");
    }
    return value;
}

void print_warnings(const std::vector<terminal::CommandWarning>& warnings)
{
    for (const auto& warning : warnings) {
        std::cout << "  " << terminal::to_string(warning.level) << ' ' << warning.rule << ": " << warning.message << '\n';
    }
}

// History, prediction and safety commands: local files only, nothing is run.
int run_history_command(const std::vector<std::string>& arguments)
{
    const auto& command = arguments[1];
    if (command == "copy-last-output") {
        const auto options = parse_options(arguments, { "--history" }, { "--history" });
        std::cout << terminal::copy_last_output(
            terminal::load_history(std::filesystem::u8path(option(options, "--history"))));
        return 0;
    }
    if (command == "search-scrollback") {
        const auto options = parse_options(arguments, { "--history", "--query" }, { "--history", "--query" });
        const auto matches = terminal::search_scrollback(
            terminal::load_history(std::filesystem::u8path(option(options, "--history"))),
            option(options, "--query"));
        for (const auto& match : matches) {
            std::cout << match.entry_index << ':' << match.line_index << '\t' << match.text << '\n';
        }
        std::cout << "OK: matches=" << matches.size() << '\n';
        return 0;
    }
    if (command == "check-command") {
        const auto options = parse_options(arguments, { "--command" }, { "--command" });
        const auto warnings = terminal::check_command(option(options, "--command"));
        print_warnings(warnings);
        std::cout << "OK: warnings=" << warnings.size() << '\n';
        return 0;
    }
    if (command == "history-add") {
        const auto options = parse_options(
            arguments, { "--history", "--command", "--cwd", "--project", "--exit", "--time" }, { "--history", "--command" });
        const auto path = std::filesystem::u8path(option(options, "--history"));
        auto history = terminal::load_history(path);
        terminal::HistoryEntry entry;
        entry.command = option(options, "--command");
        entry.working_directory = option(options, "--cwd");
        entry.project_id = option(options, "--project");
        entry.exit_code = static_cast<int>(number_option(options, "--exit"));
        entry.time = number_option(options, "--time");
        const auto stored = history.add(std::move(entry));
        if (stored) {
            terminal::save_history(path, history);
        }
        std::cout << "OK: stored=" << (stored ? 1 : 0) << " entries=" << history.entries().size() << '\n';
        return 0;
    }
    if (command == "history-search") {
        const auto options = parse_options(arguments, { "--history", "--query" }, { "--history" });
        const auto matches = terminal::load_history(std::filesystem::u8path(option(options, "--history")))
                                 .search(option(options, "--query"));
        for (const auto& entry : matches) {
            std::cout << entry.exit_code << '\t' << entry.project_id << '\t' << entry.command << '\n';
        }
        std::cout << "OK: matches=" << matches.size() << '\n';
        return 0;
    }
    const auto options = parse_options(
        arguments, { "--history", "--prefix", "--previous", "--project" }, { "--history" });
    const auto predictions = terminal::predict_commands(
        terminal::load_history(std::filesystem::u8path(option(options, "--history"))),
        option(options, "--prefix"),
        option(options, "--previous"),
        option(options, "--project"));
    for (const auto& prediction : predictions) {
        std::cout << prediction.command << '\n';
        print_warnings(prediction.warnings);
    }
    std::cout << "OK: predictions=" << predictions.size() << '\n';
    return 0;
}

// Prints (or writes to a new file) the LyfeOS colour schemes for a terminal host.
int run_scheme_command(const std::vector<std::string>& arguments)
{
    const auto options = parse_options(arguments, { "--format", "--theme", "--output" }, { "--format" });
    const auto format = option(options, "--format");
    const auto theme = options.count("--theme") ? option(options, "--theme") : std::string("dark");
    std::string text;
    if (format == "wt") {
        if (options.count("--theme")) {
            throw UsageError("--theme is not used with --format wt (the fragment holds both schemes)");
        }
        text = terminal::windows_terminal_fragment();
    } else if (format == "wezterm") {
        text = terminal::wezterm_scheme(theme);
    } else if (format == "alacritty") {
        text = terminal::alacritty_scheme(theme);
    } else {
        throw UsageError("--format must be wt, wezterm or alacritty");
    }
    const auto output = option(options, "--output");
    if (output.empty()) {
        std::cout << text;
        return 0;
    }
    // Written as UTF-8 bytes (PowerShell redirection would write UTF-16, which
    // Windows Terminal cannot read). Never overwrites, so nothing is lost.
    const auto path = std::filesystem::u8path(output);
    std::error_code error;
    if (std::filesystem::exists(path, error) || error) {
        terminal::fail("scheme_output_exists", "refusing to overwrite " + output + "; delete it first");
    }
    std::ofstream file(path, std::ios::binary);
    file << text;
    file.close();
    if (!file) {
        terminal::fail("scheme_output_write", "cannot write " + output);
    }
    std::cout << "OK: wrote " << output << '\n';
    return 0;
}

template <typename Char>
int main_impl(int argc, Char* argv[])
{
    try {
        std::vector<std::string> arguments;
        for (int index = 0; index < argc; ++index) {
            arguments.emplace_back(std::filesystem::path(argv[index]).u8string());
        }
        if (argc >= 2
            && (arguments[1] == "history-add" || arguments[1] == "history-search" || arguments[1] == "predict"
                || arguments[1] == "check-command" || arguments[1] == "copy-last-output"
                || arguments[1] == "search-scrollback")) {
            return run_history_command(arguments);
        }
        if (argc >= 2 && arguments[1] == "scheme") {
            return run_scheme_command(arguments);
        }
        return run(parse_arguments(argc, arguments));
    } catch (const UsageError& error) {
        std::cerr << "terminal_config: " << error.what() << '\n';
        print_usage();
        return 2;
    } catch (const std::exception& error) {
        std::cerr << "terminal_config: " << error.what() << '\n';
        return 1;
    }
}

}

#ifdef _WIN32
int wmain(int argc, wchar_t* argv[])
{
    return main_impl(argc, argv);
}
#else
int main(int argc, char* argv[])
{
    return main_impl(argc, argv);
}
#endif
