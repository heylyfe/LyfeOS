#pragma once

#include "terminal/model.h"
#include "terminal/platform.h"

#include <map>
#include <optional>
#include <set>
#include <string>
#include <vector>

class FakePlatform final : public terminal::Platform {
public:
    std::optional<std::string> windows_terminal = R"(C:\Program Files\Windows Terminal\wt.exe)";
    std::string bootstrap = R"(C:\LyfeOS Tools\terminal_launcher.exe)";
    std::vector<std::string> distros;
    std::map<std::string, std::string, terminal::CaseInsensitiveLess> executables;
    std::map<std::string, std::string, terminal::CaseInsensitiveLess> parent_environment;
    std::set<std::string, terminal::CaseInsensitiveLess> directories;

    FakePlatform()
    {
        executables.emplace("powershell.exe", R"(C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe)");
        executables.emplace("cmd.exe", R"(C:\Windows\System32\cmd.exe)");
        executables.emplace("wsl.exe", R"(C:\Windows\System32\wsl.exe)");
        directories.insert(R"(D:\Source Code\LyfeOS)");
        directories.insert(R"(D:\Source Code\LyfeOS\apps\terminal)");
        directories.insert(R"(C:\Work Space)");
        directories.insert(R"(\\wsl$\Ubuntu 22.04\home\user)");
    }

    std::optional<std::string> find_windows_terminal() const override
    {
        return windows_terminal;
    }

    std::string bootstrap_executable() const override
    {
        return bootstrap;
    }

    std::vector<std::string> wsl_distros() const override
    {
        return distros;
    }

    std::optional<std::string> find_executable(const std::string& command) const override
    {
        const auto iterator = executables.find(command);
        if (iterator == executables.end()) {
            return std::nullopt;
        }
        return iterator->second;
    }

    std::optional<std::string> environment_variable(const std::string& name) const override
    {
        const auto iterator = parent_environment.find(name);
        if (iterator == parent_environment.end()) {
            return std::nullopt;
        }
        return iterator->second;
    }

    bool is_directory(const std::string& path) const override
    {
        return directories.find(path) != directories.end();
    }
};
