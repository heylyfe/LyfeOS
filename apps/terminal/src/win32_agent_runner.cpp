#include "terminal/win32_agent_runner.h"

#include "json.h"
#include "terminal/launch.h"

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <algorithm>
#include <array>
#include <limits>
#include <string>
#include <utility>
#include <vector>

namespace terminal {
namespace {

std::wstring utf8_to_wide(const std::string& input)
{
    if (input.empty()) {
        return {};
    }
    if (input.size() > static_cast<std::size_t>((std::numeric_limits<int>::max)())) {
        fail("agent_path_too_long", "agent argument is too large");
    }
    const auto input_size = static_cast<int>(input.size());
    const auto size = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, input.data(), input_size, nullptr, 0);
    if (size <= 0) {
        fail("agent_invalid_utf8", "agent argument is not valid UTF-8");
    }
    std::wstring output(static_cast<std::size_t>(size), L'\0');
    if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, input.data(), input_size, output.data(), size) != size) {
        fail("agent_invalid_utf8", "agent argument conversion failed");
    }
    return output;
}

std::string win32_error(const std::string& message, DWORD code)
{
    return message + ": Win32 error " + std::to_string(code);
}

class Handle {
public:
    Handle() = default;
    explicit Handle(HANDLE value) : value_(value) {}
    ~Handle() { close(); }

    Handle(const Handle&) = delete;
    Handle& operator=(const Handle&) = delete;

    Handle(Handle&& other) noexcept : value_(other.value_)
    {
        other.value_ = nullptr;
    }

    Handle& operator=(Handle&& other) noexcept
    {
        if (this != &other) {
            close();
            value_ = other.value_;
            other.value_ = nullptr;
        }
        return *this;
    }

    HANDLE get() const noexcept { return value_; }
    explicit operator bool() const noexcept
    {
        return value_ != nullptr && value_ != INVALID_HANDLE_VALUE;
    }

    HANDLE* receive() noexcept
    {
        close();
        return &value_;
    }

    void close() noexcept
    {
        if (*this) {
            CloseHandle(value_);
        }
        value_ = nullptr;
    }

private:
    HANDLE value_ = nullptr;
};

void create_pipe(Handle& read_handle, Handle& write_handle)
{
    SECURITY_ATTRIBUTES security{};
    security.nLength = static_cast<DWORD>(sizeof(security));
    security.bInheritHandle = TRUE;
    if (!CreatePipe(read_handle.receive(), write_handle.receive(), &security, 0)) {
        const auto error = GetLastError();
        fail("agent_pipe", win32_error("CreatePipe failed", error));
    }
    if (!SetHandleInformation(read_handle.get(), HANDLE_FLAG_INHERIT, 0)) {
        const auto error = GetLastError();
        fail("agent_pipe", win32_error("SetHandleInformation failed", error));
    }
}

bool read_available(
    Handle& pipe,
    std::string& output,
    std::size_t maximum_bytes,
    bool& overflow)
{
    bool read_any = false;
    while (pipe) {
        DWORD available = 0;
        if (!PeekNamedPipe(pipe.get(), nullptr, 0, nullptr, &available, nullptr)) {
            const auto error = GetLastError();
            if (error == ERROR_BROKEN_PIPE) {
                pipe.close();
                break;
            }
            fail("agent_pipe_read", win32_error("PeekNamedPipe failed", error));
        }
        if (available == 0) {
            break;
        }
        std::array<char, 4096> buffer{};
        const auto requested = static_cast<DWORD>((std::min)(
            static_cast<std::size_t>(available), buffer.size()));
        DWORD count = 0;
        if (!ReadFile(pipe.get(), buffer.data(), requested, &count, nullptr)) {
            const auto error = GetLastError();
            if (error == ERROR_BROKEN_PIPE) {
                pipe.close();
                break;
            }
            fail("agent_pipe_read", win32_error("ReadFile failed", error));
        }
        if (count == 0) {
            break;
        }
        read_any = true;
        const auto remaining = output.size() < maximum_bytes ? maximum_bytes - output.size() : 0;
        const auto keep = (std::min)(remaining, static_cast<std::size_t>(count));
        output.append(buffer.data(), keep);
        if (keep < static_cast<std::size_t>(count)) {
            overflow = true;
        }
    }
    return read_any;
}

void terminate(Handle& job, Handle& process) noexcept
{
    if (job) {
        TerminateJobObject(job.get(), 1);
    } else if (process) {
        TerminateProcess(process.get(), 1);
    }
    if (process) {
        WaitForSingleObject(process.get(), INFINITE);
    }
}

}

Win32AgentRunner::Win32AgentRunner(AgentCallLog& log, bool enabled, AgentRunLimits limits)
    : AgentRunner(enabled), log_(log), limits_(limits)
{
    validate_agent_run_limits(limits_);
}

void Win32AgentRunner::request_stop() noexcept
{
    stop_requested_.store(true);
}

void Win32AgentRunner::log_outcome(
    const PreparedAgentCall& call,
    const std::string& event,
    bool process_started,
    int exit_code,
    std::size_t reply_bytes,
    bool timed_out)
{
    auto entry = call.log_entry;
    entry.event = event;
    entry.user_confirmed = true;
    entry.process_started = process_started;
    entry.timed_out = timed_out;
    entry.exit_code = exit_code;
    entry.reply_bytes = reply_bytes;
    log_.append(entry);
}

std::string Win32AgentRunner::run_confirmed(const PreparedAgentCall& call)
{
    bool expected = false;
    if (!running_.compare_exchange_strong(expected, true)) {
        fail("agent_run_active", "this agent runner is already running a call");
    }
    struct RunningReset {
        std::atomic<bool>& running;
        ~RunningReset() { running.store(false); }
    } reset{ running_ };
    stop_requested_.store(false);

    if (call.argv.empty() || call.argv.front().empty()) {
        fail("invalid_agent_argv", "agent argv must include an executable");
    }
    if (!is_windows_absolute_path(call.argv.front())) {
        fail("invalid_agent_executable", "agent executable must be an absolute Windows path");
    }
    for (const auto& argument : call.argv) {
        if (argument.find('\0') != std::string::npos) {
            fail("invalid_agent_argv", "agent argument contains NUL");
        }
    }

    const auto command_line = utf8_to_wide(quote_windows_command(call.argv));
    std::vector<wchar_t> mutable_command(command_line.begin(), command_line.end());
    mutable_command.push_back(L'\0');
    const auto executable = utf8_to_wide(call.argv.front());

    Handle job;
    job = Handle(CreateJobObjectW(nullptr, nullptr));
    if (!job) {
        const auto error = GetLastError();
        fail("agent_job", win32_error("CreateJobObjectW failed", error));
    }
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION job_limits{};
    job_limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if (!SetInformationJobObject(
            job.get(), JobObjectExtendedLimitInformation, &job_limits, static_cast<DWORD>(sizeof(job_limits)))) {
        const auto error = GetLastError();
        fail("agent_job", win32_error("SetInformationJobObject failed", error));
    }

    Handle stdout_read;
    Handle stdout_write;
    Handle stderr_read;
    Handle stderr_write;
    create_pipe(stdout_read, stdout_write);
    create_pipe(stderr_read, stderr_write);

    SECURITY_ATTRIBUTES security{};
    security.nLength = static_cast<DWORD>(sizeof(security));
    security.bInheritHandle = TRUE;
    Handle nul;
    nul = Handle(CreateFileW(
        L"NUL", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, &security, OPEN_EXISTING,
        FILE_ATTRIBUTE_NORMAL, nullptr));
    if (!nul) {
        const auto error = GetLastError();
        fail("agent_stdin", win32_error("CreateFileW(NUL) failed", error));
    }

    STARTUPINFOW startup{};
    startup.cb = static_cast<DWORD>(sizeof(startup));
    startup.dwFlags = STARTF_USESTDHANDLES;
    startup.hStdInput = nul.get();
    startup.hStdOutput = stdout_write.get();
    startup.hStdError = stderr_write.get();
    PROCESS_INFORMATION information{};
    if (!CreateProcessW(
            executable.c_str(),
            mutable_command.data(),
            nullptr,
            nullptr,
            TRUE,
            CREATE_NO_WINDOW | CREATE_SUSPENDED,
            nullptr,
            nullptr,
            &startup,
            &information)) {
        const auto error = GetLastError();
        log_outcome(call, "create_failed", false, -1, 0, false);
        fail("agent_process_create", win32_error("CreateProcessW failed for agent provider", error));
    }
    Handle process(information.hProcess);
    Handle thread(information.hThread);

    std::string event = "failed";
    std::string output;
    std::string error_output;
    int exit_code = -1;
    bool timed_out = false;
    try {
        if (!AssignProcessToJobObject(job.get(), process.get())) {
            const auto error = GetLastError();
            fail("agent_job", win32_error("AssignProcessToJobObject failed", error));
        }
        if (ResumeThread(thread.get()) == static_cast<DWORD>(-1)) {
            const auto error = GetLastError();
            fail("agent_process_resume", win32_error("ResumeThread failed", error));
        }
        thread.close();
        stdout_write.close();
        stderr_write.close();
        nul.close();

        bool overflow = false;
        const auto started = GetTickCount64();
        while (true) {
            const auto read_stdout = read_available(
                stdout_read, output, limits_.maximum_stdout_bytes, overflow);
            const auto read_stderr = read_available(
                stderr_read, error_output, limits_.maximum_stderr_bytes, overflow);
            if (stop_requested_.load()) {
                event = "cancelled";
                fail("agent_cancelled", "agent execution was cancelled");
            }
            if (overflow) {
                event = "output_too_large";
                fail("agent_output_too_large", "agent output exceeded its configured cap");
            }
            if (GetTickCount64() - started >= limits_.timeout_ms) {
                event = "timeout";
                timed_out = true;
                fail("agent_timeout", "agent execution exceeded its configured timeout");
            }

            const auto wait = WaitForSingleObject(process.get(), 0);
            if (wait == WAIT_OBJECT_0) {
                if (!read_stdout && !read_stderr) {
                    break;
                }
                continue;
            }
            if (wait != WAIT_TIMEOUT) {
                const auto error = GetLastError();
                fail("agent_process_wait", win32_error("WaitForSingleObject failed", error));
            }
            const auto delayed = WaitForSingleObject(process.get(), 10);
            if (delayed != WAIT_OBJECT_0 && delayed != WAIT_TIMEOUT) {
                const auto error = GetLastError();
                fail("agent_process_wait", win32_error("WaitForSingleObject failed", error));
            }
        }

        DWORD raw_exit_code = 1;
        if (!GetExitCodeProcess(process.get(), &raw_exit_code)) {
            const auto error = GetLastError();
            fail("agent_process_exit", win32_error("GetExitCodeProcess failed", error));
        }
        exit_code = static_cast<int>(raw_exit_code);
        if (exit_code == 0 && !detail::is_valid_utf8(output)) {
            event = "invalid_output";
            fail("agent_invalid_output", "agent stdout is not valid UTF-8");
        }
        event = exit_code == 0 ? "completed" : "provider_exit";
    } catch (...) {
        terminate(job, process);
        DWORD raw_exit_code = 0;
        if (process && GetExitCodeProcess(process.get(), &raw_exit_code)) {
            exit_code = static_cast<int>(raw_exit_code);
        }
        log_outcome(call, event, true, exit_code, output.size(), timed_out);
        throw;
    }

    log_outcome(call, event, true, exit_code, output.size(), false);
    if (exit_code != 0) {
        fail(
            "agent_provider_exit",
            "agent provider exited with code " + std::to_string(exit_code) + "; stderr bytes="
                + std::to_string(error_output.size()));
    }
    return output;
}

}
