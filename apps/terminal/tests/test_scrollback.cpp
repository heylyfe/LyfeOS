#include "terminal/scrollback.h"

#include <functional>
#include <iostream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace {

void check(bool condition, const char* expression, int line)
{
    if (!condition) {
        throw std::runtime_error("line " + std::to_string(line) + ": " + expression);
    }
}

#define CHECK(expression) check(static_cast<bool>(expression), #expression, __LINE__)

template <typename Callback>
void check_error(const std::string& code, Callback&& callback)
{
    try {
        callback();
    } catch (const terminal::Error& error) {
        CHECK(error.code() == code);
        return;
    }
    throw std::runtime_error("expected error " + code);
}

terminal::HistoryEntry entry(
    const std::string& command,
    int exit_code,
    std::vector<std::string> output)
{
    return terminal::HistoryEntry{
        command,
        R"(D:\Work Space)",
        "project",
        exit_code,
        std::move(output),
        1,
    };
}

void test_copy_last_output()
{
    terminal::CommandHistory history;
    history.add(entry("git status", 0, { "On branch main" }));
    history.add(entry("cargo test", 101, { "error[E0432]: unresolved import", "password=hunter2" }));
    history.add(entry("echo done", 0, {}));

    const auto output = terminal::copy_last_output(history);
    CHECK(output.find("error[E0432]: unresolved import\n") != std::string::npos);
    CHECK(output.find("password=[REDACTED]\n") != std::string::npos);
    CHECK(output.find("hunter2") == std::string::npos);
    CHECK(output.find("On branch main") == std::string::npos);
    CHECK(output.back() == '\n');

    check_error("output_too_large", [&] { terminal::copy_last_output(history, 8); });
    check_error("invalid_scrollback_limit", [&] { terminal::copy_last_output(history, 0); });
    check_error("output_unavailable", [&] { terminal::copy_last_output(terminal::CommandHistory{}); });
}

void test_search_scrollback()
{
    terminal::CommandHistory history;
    history.add(entry("git status", 0, { "On branch main" }));
    history.add(entry("cargo test", 101, { "error unresolved import", "Use git status" }));
    history.add(entry("echo done", 0, {}));

    const auto matches = terminal::search_scrollback(history, "GIT");
    CHECK(matches.size() == 2);
    CHECK(matches[0].entry_index == 1);
    CHECK(matches[0].line_index == 2);
    CHECK(matches[0].text == "Use git status");
    CHECK(matches[1].entry_index == 0);
    CHECK(matches[1].line_index == 0);

    CHECK(terminal::search_scrollback(history, "cargo").size() == 1);
    CHECK(terminal::search_scrollback(history, "cargo unresolved").empty());
    CHECK(terminal::search_scrollback(history, "unresolved import")[0].line_index == 1);
    CHECK(terminal::search_scrollback(history, "git", 1).size() == 1);
    CHECK(terminal::search_scrollback(history, "git", 100).size() == 2);

    check_error("empty_scrollback_query", [&] { terminal::search_scrollback(history, "  "); });
    check_error("invalid_scrollback_limit", [&] { terminal::search_scrollback(history, "git", 0); });
    check_error("invalid_scrollback_limit", [&] { terminal::search_scrollback(history, "git", 101); });
}

}

int main()
{
    const std::vector<std::pair<const char*, std::function<void()>>> tests{
        { "copy_last_output", test_copy_last_output },
        { "search_scrollback", test_search_scrollback },
    };
    int failures = 0;
    for (const auto& test : tests) {
        try {
            test.second();
            std::cout << "[PASS] " << test.first << '\n';
        } catch (const std::exception& error) {
            ++failures;
            std::cerr << "[FAIL] " << test.first << ": " << error.what() << '\n';
        }
    }
    return failures == 0 ? 0 : 1;
}
