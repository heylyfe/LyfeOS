#pragma once

#include "terminal/config.h"

#include <cstddef>
#include <filesystem>
#include <string>
#include <vector>

namespace terminal {

struct WtImportOptions {
    std::string project_id = "wt-import";
    std::string project_name = "Windows Terminal import";
    std::string project_root;
    bool include_hidden = false;
};

struct WtImportReport {
    std::size_t imported_profiles = 0;
    std::size_t imported_sessions = 0;
    std::size_t skipped_profiles = 0;
    std::vector<std::string> warnings;
};

std::vector<std::string> parse_windows_command_line(const std::string& command_line);
Configuration import_windows_terminal_profiles(
    const std::string& jsonc,
    Configuration base,
    const WtImportOptions& options,
    WtImportReport* report = nullptr);
Configuration import_windows_terminal_file(
    const std::filesystem::path& source,
    Configuration base,
    const WtImportOptions& options,
    WtImportReport* report = nullptr);

}
