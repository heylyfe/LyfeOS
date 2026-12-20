#include "terminal/config.h"
#include "terminal/history.h"
#include "terminal/palette.h"
#include "terminal/wt_import.h"

#include <cstddef>
#include <filesystem>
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
        << "  terminal_config import-wt --source <settings.json> --config <destination> --project-root <path> [--include-hidden]\n";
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

template <typename Char>
int main_impl(int argc, Char* argv[])
{
    try {
        std::vector<std::string> arguments;
        for (int index = 0; index < argc; ++index) {
            arguments.emplace_back(std::filesystem::path(argv[index]).u8string());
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
