#pragma once

#include "terminal/model.h"

#include <filesystem>
#include <string>

namespace terminal {

Configuration parse_configuration(const std::string& json);
std::string serialize_configuration(const Configuration& configuration);

// Writes a sibling .tmp file, then replaces `path` (MoveFileExW on Windows).
void replace_file_atomically(const std::filesystem::path& path, const std::string& content);

class FileConfigStore {
public:
    explicit FileConfigStore(std::filesystem::path path);

    Configuration load() const;
    void save(const Configuration& configuration) const;
    const std::filesystem::path& path() const noexcept;

private:
    std::filesystem::path path_;
};

}
