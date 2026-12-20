#include "terminal/config.h"

#include <cstddef>
#include <filesystem>
#include <iostream>
#include <string>
#include <vector>

namespace {

template <typename Char>
int run(int argc, Char* argv[])
{
    try {
        std::vector<std::string> arguments;
        for (int index = 0; index < argc; ++index) {
            arguments.emplace_back(std::filesystem::path(argv[index]).u8string());
        }
        if (arguments.size() != 4 || arguments[1] != "validate" || arguments[2] != "--config"
            || arguments[3].empty()) {
            std::cerr << "Usage: terminal_config validate --config <path>\n";
            return 2;
        }
        const terminal::FileConfigStore store(std::filesystem::u8path(arguments[3]));
        const auto configuration = store.load();
        std::size_t sessions = 0;
        for (const auto& project : configuration.projects) {
            sessions += project.sessions.size();
        }
        std::cout << "OK: saved_profiles=" << configuration.profiles.size()
                  << " projects=" << configuration.projects.size()
                  << " sessions=" << sessions << '\n';
        return 0;
    } catch (const std::exception& error) {
        std::cerr << "terminal_config: " << error.what() << '\n';
        return 1;
    }
}

}

#ifdef _WIN32
int wmain(int argc, wchar_t* argv[])
{
    return run(argc, argv);
}
#else
int main(int argc, char* argv[])
{
    return run(argc, argv);
}
#endif
