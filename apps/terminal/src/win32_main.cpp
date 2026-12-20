#include "terminal/benchmark.h"
#include "terminal/config.h"
#include "terminal/history.h"
#include "terminal/launch.h"

#include <windows.h>

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstring>
#include <cwchar>
#include <exception>
#include <filesystem>
#include <iostream>
#include <limits>
#include <optional>
#include <sstream>
#include <string>
#include <system_error>
#include <utility>
#include <vector>

namespace {

std::wstring utf8_to_wide(const std::string& input)
{
    if (input.empty()) {
        return {};
    }
    if (input.size() > static_cast<std::size_t>((std::numeric_limits<int>::max)())) {
        terminal::fail("win32_conversion", "UTF-8 input is too large");
    }
    const auto input_size = static_cast<int>(input.size());
    const auto size = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, input.data(), input_size, nullptr, 0);
    if (size <= 0) {
        terminal::fail("win32_conversion", "invalid UTF-8 input");
    }
    std::wstring output(static_cast<std::size_t>(size), L'\0');
    if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, input.data(), input_size, output.data(), size) != size) {
        terminal::fail("win32_conversion", "UTF-8 conversion failed");
    }
    return output;
}

std::string wide_to_utf8(const std::wstring& input)
{
    if (input.empty()) {
        return {};
    }
    if (input.size() > static_cast<std::size_t>((std::numeric_limits<int>::max)())) {
        terminal::fail("win32_conversion", "wide input is too large");
    }
    const auto input_size = static_cast<int>(input.size());
    const auto size = WideCharToMultiByte(
        CP_UTF8, WC_ERR_INVALID_CHARS, input.data(), input_size, nullptr, 0, nullptr, nullptr);
    if (size <= 0) {
        terminal::fail("win32_conversion", "invalid wide input");
    }
    std::string output(static_cast<std::size_t>(size), '\0');
    if (WideCharToMultiByte(
            CP_UTF8, WC_ERR_INVALID_CHARS, input.data(), input_size, output.data(), size, nullptr, nullptr)
        != size) {
        terminal::fail("win32_conversion", "wide conversion failed");
    }
    return output;
}

std::string win32_error(const std::string& message, DWORD code)
{
    return message + ": Win32 error " + std::to_string(code);
}

std::wstring system_directory()
{
    std::vector<wchar_t> buffer(256);
    while (buffer.size() <= 32768) {
        const auto size = static_cast<DWORD>(buffer.size());
        const auto length = GetSystemDirectoryW(buffer.data(), size);
        if (length == 0) {
            const auto error = GetLastError();
            terminal::fail("win32_system_directory", win32_error("GetSystemDirectoryW failed", error));
        }
        if (length < size) {
            return std::wstring(buffer.data(), length);
        }
        buffer.resize(static_cast<std::size_t>(length) + 1);
    }
    terminal::fail("win32_system_directory", "system directory path is too long");
}

std::wstring module_path()
{
    std::vector<wchar_t> buffer(32768);
    const auto size = static_cast<DWORD>(buffer.size());
    const auto length = GetModuleFileNameW(nullptr, buffer.data(), size);
    if (length == 0) {
        const auto error = GetLastError();
        terminal::fail("win32_module_path", win32_error("GetModuleFileNameW failed", error));
    }
    if (length >= size) {
        terminal::fail("win32_module_path", "module path is too long");
    }
    return std::wstring(buffer.data(), length);
}

bool file_exists(const std::wstring& path)
{
    const auto attributes = GetFileAttributesW(path.c_str());
    return attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY) == 0;
}

terminal::Environment current_environment();

class Win32Platform final : public terminal::Platform {
public:
    std::optional<std::string> find_windows_terminal() const override
    {
        return find_executable("wt.exe");
    }

    std::string bootstrap_executable() const override
    {
        return wide_to_utf8(module_path());
    }

    std::vector<std::string> wsl_distros() const override
    {
        if (!distros_) {
            distros_ = discover_wsl_distros();
        }
        return *distros_;
    }

    std::optional<std::string> find_executable(const std::string& command) const override
    {
        const auto wide_command = utf8_to_wide(command);
        const auto system = system_directory();
        std::wstring known_path;
        if (terminal::case_insensitive_equal(command, "cmd.exe")) {
            known_path = system + L"\\cmd.exe";
        } else if (terminal::case_insensitive_equal(command, "wsl.exe")) {
            known_path = system + L"\\wsl.exe";
        } else if (terminal::case_insensitive_equal(command, "powershell.exe")) {
            known_path = system + L"\\WindowsPowerShell\\v1.0\\powershell.exe";
        }
        if (!known_path.empty()) {
            if (!file_exists(known_path)) {
                return std::nullopt;
            }
            return wide_to_utf8(known_path);
        }
        if (terminal::is_windows_absolute_path(command)) {
            if (!file_exists(wide_command)) {
                return std::nullopt;
            }
            return command;
        }

        std::vector<wchar_t> buffer(256);
        while (buffer.size() <= 32768) {
            const auto size = static_cast<DWORD>(buffer.size());
            const auto length = SearchPathW(nullptr, wide_command.c_str(), nullptr, size, buffer.data(), nullptr);
            if (length == 0) {
                return std::nullopt;
            }
            if (length < size) {
                return wide_to_utf8(std::wstring(buffer.data(), length));
            }
            buffer.resize(static_cast<std::size_t>(length) + 1);
        }
        return std::nullopt;
    }

    std::optional<std::string> environment_variable(const std::string& name) const override
    {
        const auto environment = current_environment();
        const auto iterator = environment.find(name);
        if (iterator == environment.end()) {
            return std::nullopt;
        }
        return iterator->second;
    }

    bool is_directory(const std::string& path) const override
    {
        const auto attributes = GetFileAttributesW(utf8_to_wide(path).c_str());
        return attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
    }

private:
    mutable std::optional<std::vector<std::string>> distros_;

    std::vector<std::string> discover_wsl_distros() const
    {
        try {
            const auto executable = find_executable("wsl.exe");
            if (!executable) {
                return {};
            }
            const auto output = capture_wsl_output(*executable);
            return parse_wsl_distros(output);
        } catch (const terminal::Error&) {
            return {};
        }
    }

    std::string capture_wsl_output(const std::string& executable) const
    {
        SECURITY_ATTRIBUTES security{};
        security.nLength = static_cast<DWORD>(sizeof(security));
        security.bInheritHandle = TRUE;
        HANDLE read_handle = nullptr;
        HANDLE write_handle = nullptr;
        if (!CreatePipe(&read_handle, &write_handle, &security, 0)) {
            const auto error = GetLastError();
            terminal::fail("wsl_discovery", win32_error("CreatePipe failed", error));
        }
        if (!SetHandleInformation(read_handle, HANDLE_FLAG_INHERIT, 0)) {
            const auto error = GetLastError();
            CloseHandle(read_handle);
            CloseHandle(write_handle);
            terminal::fail("wsl_discovery", win32_error("SetHandleInformation failed", error));
        }
        HANDLE nul_handle = CreateFileW(
            L"NUL", GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, &security, OPEN_EXISTING, 0, nullptr);
        if (nul_handle == INVALID_HANDLE_VALUE) {
            const auto error = GetLastError();
            CloseHandle(read_handle);
            CloseHandle(write_handle);
            terminal::fail("wsl_discovery", win32_error("CreateFileW(NUL) failed", error));
        }

        const std::vector<std::string> command{ executable, "--list", "--quiet" };
        const auto command_line = utf8_to_wide(terminal::quote_windows_command(command));
        std::vector<wchar_t> mutable_command(command_line.begin(), command_line.end());
        mutable_command.push_back(L'\0');
        const auto wide_executable = utf8_to_wide(executable);
        STARTUPINFOW startup{};
        startup.cb = static_cast<DWORD>(sizeof(startup));
        startup.dwFlags = STARTF_USESTDHANDLES;
        startup.hStdInput = nul_handle;
        startup.hStdOutput = write_handle;
        startup.hStdError = nul_handle;
        PROCESS_INFORMATION process{};
        const auto created = CreateProcessW(
            wide_executable.c_str(),
            mutable_command.data(),
            nullptr,
            nullptr,
            TRUE,
            CREATE_NO_WINDOW,
            nullptr,
            system_directory().c_str(),
            &startup,
            &process);
        if (!created) {
            const auto error = GetLastError();
            CloseHandle(nul_handle);
            CloseHandle(read_handle);
            CloseHandle(write_handle);
            terminal::fail("wsl_discovery", win32_error("CreateProcessW(wsl.exe) failed", error));
        }
        CloseHandle(nul_handle);
        CloseHandle(write_handle);
        CloseHandle(process.hThread);

        std::string bytes;
        std::array<char, 4096> buffer{};
        while (true) {
            DWORD count = 0;
            const auto read_succeeded = ReadFile(
                read_handle, buffer.data(), static_cast<DWORD>(buffer.size()), &count, nullptr);
            if (!read_succeeded) {
                const auto error = GetLastError();
                if (error == ERROR_BROKEN_PIPE) {
                    break;
                }
                TerminateProcess(process.hProcess, 1);
                WaitForSingleObject(process.hProcess, INFINITE);
                CloseHandle(process.hProcess);
                CloseHandle(read_handle);
                terminal::fail("wsl_discovery", win32_error("ReadFile(wsl.exe) failed", error));
            }
            if (count == 0) {
                break;
            }
            bytes.append(buffer.data(), count);
        }
        CloseHandle(read_handle);
        const auto wait_result = WaitForSingleObject(process.hProcess, INFINITE);
        if (wait_result != WAIT_OBJECT_0) {
            const auto error = GetLastError();
            CloseHandle(process.hProcess);
            terminal::fail("wsl_discovery", win32_error("WaitForSingleObject(wsl.exe) failed", error));
        }
        DWORD exit_code = 1;
        const auto got_exit_code = GetExitCodeProcess(process.hProcess, &exit_code);
        CloseHandle(process.hProcess);
        if (!got_exit_code || exit_code != 0) {
            terminal::fail("wsl_discovery", "wsl.exe --list --quiet failed");
        }
        return bytes;
    }

    static std::string decode_wsl_output(const std::string& bytes)
    {
        const bool bom = bytes.size() >= 2
            && static_cast<unsigned char>(bytes[0]) == 0xff
            && static_cast<unsigned char>(bytes[1]) == 0xfe;
        const bool utf16_without_bom = bytes.size() >= 2 && bytes.size() % 2 == 0 && bytes[1] == '\0';
        if (!bom && !utf16_without_bom) {
            return wide_to_utf8(utf8_to_wide(bytes));
        }
        const std::size_t offset = bom ? 2 : 0;
        const auto byte_count = bytes.size() - offset;
        if (byte_count % 2 != 0) {
            terminal::fail("wsl_discovery", "odd-sized UTF-16 output");
        }
        std::wstring wide(byte_count / 2, L'\0');
        if (byte_count > 0) {
            std::memcpy(wide.data(), bytes.data() + offset, byte_count);
        }
        return wide_to_utf8(wide);
    }

    static std::string trim(std::string value)
    {
        const auto is_space = [](char character) {
            return character == ' ' || character == '\t' || character == '\r' || character == '\n';
        };
        const auto first = std::find_if_not(value.begin(), value.end(), is_space);
        const auto last = std::find_if_not(value.rbegin(), value.rend(), is_space).base();
        if (first >= last) {
            return {};
        }
        return std::string(first, last);
    }

    static std::vector<std::string> parse_wsl_distros(const std::string& bytes)
    {
        std::istringstream stream(decode_wsl_output(bytes));
        std::vector<std::string> distros;
        std::string line;
        while (std::getline(stream, line)) {
            line = trim(line);
            if (!line.empty() && line.front() == '*') {
                line = trim(line.substr(1));
            }
            if (!line.empty()) {
                distros.push_back(line);
            }
        }
        return distros;
    }
};

terminal::Environment current_environment()
{
    const auto raw = GetEnvironmentStringsW();
    if (raw == nullptr) {
        const auto error = GetLastError();
        terminal::fail("win32_environment", win32_error("GetEnvironmentStringsW failed", error));
    }
    terminal::Environment environment;
    try {
        for (auto current = raw; *current != L'\0'; current += std::wcslen(current) + 1) {
            const std::wstring entry(current);
            const auto separator = entry.find(L'=');
            if (separator == std::wstring::npos || separator == 0) {
                continue;
            }
            environment.insert_or_assign(
                wide_to_utf8(entry.substr(0, separator)), wide_to_utf8(entry.substr(separator + 1)));
        }
    } catch (...) {
        FreeEnvironmentStringsW(raw);
        throw;
    }
    FreeEnvironmentStringsW(raw);
    return environment;
}

std::vector<wchar_t> environment_block(const terminal::Environment& overrides)
{
    auto environment = current_environment();
    for (const auto& entry : overrides) {
        environment.insert_or_assign(entry.first, entry.second);
    }
    std::vector<wchar_t> block;
    for (const auto& entry : environment) {
        const auto line = utf8_to_wide(entry.first + "=" + entry.second);
        block.insert(block.end(), line.begin(), line.end());
        block.push_back(L'\0');
    }
    if (environment.empty()) {
        block.push_back(L'\0');
    }
    block.push_back(L'\0');
    return block;
}

DWORD create_process(
    const terminal::ProcessSpec& specification,
    bool wait,
    terminal::LaunchTimer* timer = nullptr,
    const char* created_event = nullptr)
{
    std::vector<std::string> command{ specification.executable };
    command.insert(command.end(), specification.arguments.begin(), specification.arguments.end());
    const auto command_line = utf8_to_wide(terminal::quote_windows_command(command));
    std::vector<wchar_t> mutable_command(command_line.begin(), command_line.end());
    mutable_command.push_back(L'\0');
    const auto executable = utf8_to_wide(specification.executable);
    const auto working_directory = utf8_to_wide(specification.working_directory);
    auto environment = environment_block(specification.environment);
    if (environment.size() > 32767) {
        terminal::fail("environment_too_large", "environment block exceeds 32,767 characters");
    }
    STARTUPINFOW startup{};
    startup.cb = static_cast<DWORD>(sizeof(startup));
    PROCESS_INFORMATION process{};
    DWORD flags = CREATE_UNICODE_ENVIRONMENT;
    if (specification.create_new_console) {
        flags |= CREATE_NEW_CONSOLE;
    }
    if (!CreateProcessW(
            executable.c_str(),
            mutable_command.data(),
            nullptr,
            nullptr,
            FALSE,
            flags,
            environment.data(),
            working_directory.empty() ? nullptr : working_directory.c_str(),
            &startup,
            &process)) {
        const auto error = GetLastError();
        terminal::fail("process_create_failed", win32_error("CreateProcessW failed for " + specification.executable, error));
    }
    CloseHandle(process.hThread);
    if (timer != nullptr && created_event != nullptr) {
        timer->mark(created_event);
    }
    if (!wait) {
        CloseHandle(process.hProcess);
        return 0;
    }
    const auto wait_result = WaitForSingleObject(process.hProcess, INFINITE);
    if (wait_result != WAIT_OBJECT_0) {
        const auto error = GetLastError();
        CloseHandle(process.hProcess);
        terminal::fail("process_wait_failed", win32_error("WaitForSingleObject failed", error));
    }
    DWORD exit_code = 1;
    const auto got_exit_code = GetExitCodeProcess(process.hProcess, &exit_code);
    if (!got_exit_code) {
        const auto error = GetLastError();
        CloseHandle(process.hProcess);
        terminal::fail("process_exit_failed", win32_error("GetExitCodeProcess failed", error));
    }
    CloseHandle(process.hProcess);
    return exit_code;
}

bool benchmark_enabled()
{
    std::array<wchar_t, 2> value{};
    const auto length = GetEnvironmentVariableW(L"TERMINAL_BENCHMARK", value.data(), static_cast<DWORD>(value.size()));
    return length == 1 && value[0] == L'1';
}

void emit_benchmark_marks(const terminal::LaunchTimer& timer)
{
    if (!benchmark_enabled()) {
        return;
    }
    std::cerr << "event,since_start_us,since_previous_us\n";
    for (const auto& mark : timer.marks()) {
        std::cerr << mark.event << ',' << mark.since_start.count() << ',' << mark.since_previous.count() << '\n';
    }
}

// pane < 0: single-session request; otherwise a layout pane's request.
std::wstring bootstrap_variable_name(int pane)
{
    return utf8_to_wide(pane < 0
        ? std::string(terminal::bootstrap_environment_variable)
        : terminal::bootstrap_variable_for_pane(static_cast<std::size_t>(pane)));
}

int run_bootstrap(terminal::LaunchTimer& timer, int pane)
{
    const auto variable = bootstrap_variable_name(pane);
    const auto required = GetEnvironmentVariableW(variable.c_str(), nullptr, 0);
    if (required == 0) {
        const auto error = GetLastError();
        terminal::fail("bootstrap_missing", win32_error("bootstrap environment variable is missing", error));
    }
    std::wstring encoded(static_cast<std::size_t>(required), L'\0');
    const auto written = GetEnvironmentVariableW(variable.c_str(), encoded.data(), required);
    if (written == 0 || written >= required) {
        const auto error = GetLastError();
        terminal::fail("bootstrap_missing", win32_error("cannot read bootstrap environment variable", error));
    }
    encoded.resize(written);
    if (!SetEnvironmentVariableW(variable.c_str(), nullptr)) {
        const auto error = GetLastError();
        terminal::fail("bootstrap_environment", win32_error("cannot remove bootstrap environment variable", error));
    }
    // Other panes' requests were inherited too; keep them out of the child's environment.
    for (int other = -1; other < static_cast<int>(terminal::maximum_layout_panes); ++other) {
        if (other != pane) {
            SetEnvironmentVariableW(bootstrap_variable_name(other).c_str(), nullptr);
        }
    }
    const auto request = terminal::decode_bootstrap_request(wide_to_utf8(encoded));
    timer.mark("bootstrap_decoded");
    for (const auto& entry : request.environment) {
        if (!SetEnvironmentVariableW(utf8_to_wide(entry.first).c_str(), utf8_to_wide(entry.second).c_str())) {
            const auto error = GetLastError();
            terminal::fail("bootstrap_environment", win32_error("SetEnvironmentVariableW failed", error));
        }
    }
    const auto working_directory = utf8_to_wide(request.working_directory);
    if (!SetCurrentDirectoryW(working_directory.c_str())) {
        const auto error = GetLastError();
        terminal::fail("bootstrap_directory", win32_error("SetCurrentDirectoryW failed", error));
    }

    if (!request.startup_line.empty()) {
        const auto line = utf8_to_wide(request.startup_line) + L"\r\n";
        DWORD written_chars = 0;
        // Best effort: a decorative line must never stop the session from starting.
        WriteConsoleW(GetStdHandle(STD_OUTPUT_HANDLE), line.c_str(), static_cast<DWORD>(line.size()), &written_chars, nullptr);
    }

    terminal::ProcessSpec specification;
    specification.executable = request.command.front();
    specification.arguments.assign(request.command.begin() + 1, request.command.end());
    specification.working_directory = request.working_directory;
    specification.environment = request.environment;
    specification.create_new_console = false;
    timer.mark("bootstrap_ready");
    const auto exit_code = create_process(specification, true, &timer, "child_process_created");
    timer.mark("child_process_exited");
    return static_cast<int>(exit_code);
}

struct Options {
    std::string config;
    std::string project;
    std::string session;
    std::string layout;
};

Options parse_options(int argc, wchar_t* argv[])
{
    Options options;
    for (int index = 2; index < argc; ++index) {
        const auto argument = wide_to_utf8(argv[index]);
        if (argument != "--config" && argument != "--project" && argument != "--session" && argument != "--layout") {
            terminal::fail("invalid_arguments", "unknown argument: " + argument);
        }
        if (index + 1 >= argc) {
            terminal::fail("invalid_arguments", "missing value for " + argument);
        }
        const auto value = wide_to_utf8(argv[++index]);
        if (argument == "--config") {
            options.config = value;
        } else if (argument == "--project") {
            options.project = value;
        } else if (argument == "--layout") {
            options.layout = value;
        } else {
            options.session = value;
        }
    }
    if (options.config.empty()) {
        terminal::fail("invalid_arguments", "--config is required");
    }
    return options;
}

void print_usage()
{
    std::cerr
        << "Usage:\n"
        << "  terminal_launcher.exe init --config <path>\n"
        << "  terminal_launcher.exe launch --config <path> --project <id> --session <id>\n"
        << "  terminal_launcher.exe open --config <path> --project <id>\n"
        << "  terminal_launcher.exe layout --config <path> --project <id> --layout <id>\n";
}

}

int wmain(int argc, wchar_t* argv[])
{
    terminal::LaunchTimer timer;
    try {
        if ((argc == 2 || argc == 3) && std::wstring(argv[1]) == L"--bootstrap") {
            int pane = -1;
            if (argc == 3) {
                const std::wstring index = argv[2];
                if (index.size() != 1 || index[0] < L'0'
                    || index[0] >= static_cast<wchar_t>(L'0' + terminal::maximum_layout_panes)) {
                    terminal::fail("invalid_arguments", "bootstrap pane index must be 0-7");
                }
                pane = index[0] - L'0';
            }
            const auto result = run_bootstrap(timer, pane);
            emit_benchmark_marks(timer);
            return result;
        }
        if (argc < 2) {
            print_usage();
            return 2;
        }
        const auto command = wide_to_utf8(argv[1]);
        const auto options = parse_options(argc, argv);
        const auto config_path = std::filesystem::u8path(options.config);
        terminal::FileConfigStore store(config_path);
        if (command == "init") {
            if (!options.project.empty() || !options.session.empty() || !options.layout.empty()) {
                terminal::fail("invalid_arguments", "init accepts only --config");
            }
            std::error_code error;
            if (std::filesystem::exists(config_path, error)) {
                terminal::fail("config_exists", "configuration already exists");
            }
            if (error) {
                terminal::fail("config_exists", "cannot inspect configuration path: " + error.message());
            }
            store.save(terminal::default_configuration());
            return 0;
        }
        if (command == "launch" || command == "open" || command == "layout") {
            if (command == "layout" && (options.project.empty() || options.layout.empty() || !options.session.empty())) {
                terminal::fail("invalid_arguments", "layout requires --project and --layout");
            }
            if (command != "layout" && !options.layout.empty()) {
                terminal::fail("invalid_arguments", "--layout is only valid for layout");
            }
            if (command != "layout"
                && (options.project.empty() || (command == "launch" && options.session.empty())
                    || (command == "open" && !options.session.empty()))) {
                terminal::fail(
                    "invalid_arguments",
                    command == "launch"
                        ? "launch requires --project and --session"
                        : "open requires --project and does not accept --session");
            }
            Win32Platform platform;
            terminal::Launcher launcher(platform);
            auto configuration = store.load();
            timer.mark("config_loaded");
            const auto plan = command == "layout"
                ? terminal::make_layout_plan(configuration, platform, options.project, options.layout)
                : command == "open"
                ? launcher.open_project(configuration, options.project)
                : launcher.plan(configuration, options.project, options.session);
            timer.mark("session_resolved");
            create_process(plan.process, false, &timer, "host_process_created");
            try {
                terminal::record_recent_session(
                    configuration, plan.resolved.project_id, plan.resolved.session.id);
                store.save(configuration);
                timer.mark("recent_session_saved");
            } catch (const std::exception& error) {
                std::cerr << "terminal_launcher: process started but recent session was not saved: "
                          << error.what() << '\n';
            }
            emit_benchmark_marks(timer);
            return 0;
        }
        terminal::fail("invalid_arguments", "unknown command: " + command);
    } catch (const std::exception& error) {
        std::cerr << "terminal_launcher: " << error.what() << '\n';
        return 1;
    }
}
