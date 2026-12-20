#include "../src/json.h"
#include "terminal/color_scheme.h"
#include "terminal/model.h"

#include <iostream>
#include <stdexcept>
#include <string>

namespace {

void check(bool condition, const char* expression, int line)
{
    if (!condition) {
        throw std::runtime_error("line " + std::to_string(line) + ": " + expression);
    }
}

#define CHECK(expression) check(static_cast<bool>(expression), #expression, __LINE__)

const char* const table_slots[] = { "black", "red", "green", "yellow", "blue", "purple", "cyan", "white",
    "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightPurple", "brightCyan",
    "brightWhite" };

bool is_hex(const std::string& value)
{
    if (value.size() != 7 || value[0] != '#') {
        return false;
    }
    for (std::size_t index = 1; index < value.size(); ++index) {
        const char c = value[index];
        if (!((c >= '0' && c <= '9') || (c >= 'A' && c <= 'F'))) {
            return false;
        }
    }
    return true;
}

void test_schemes()
{
    CHECK(terminal::color_schemes().size() == 2);
    for (const auto& scheme : terminal::color_schemes()) {
        CHECK(scheme.slots.size() == 20);
        for (const auto& entry : scheme.slots) {
            CHECK(is_hex(entry.second));
        }
    }
    CHECK(terminal::color_scheme("dark").name == "LyfeOS Dark");
    CHECK(terminal::color_scheme("light").color("blue") == "#1845F5");
    bool threw = false;
    try {
        terminal::color_scheme("neon");
    } catch (const terminal::Error& error) {
        threw = error.code() == "unknown_theme";
    }
    CHECK(threw);
}

void test_windows_terminal_fragment()
{
    const auto fragment = terminal::detail::parse_json(terminal::windows_terminal_fragment());
    const auto& schemes = fragment.as_object().at("schemes").as_array();
    CHECK(schemes.size() == 2);
    for (const auto& value : schemes) {
        const auto& scheme = value.as_object();
        CHECK(scheme.at("name").as_string().rfind("LyfeOS ", 0) == 0);
        // Windows Terminal requires every colour of the table in a fragment scheme.
        for (const char* slot : table_slots) {
            CHECK(is_hex(scheme.at(slot).as_string()));
        }
        CHECK(is_hex(scheme.at("cursorColor").as_string()));
        CHECK(scheme.find("cursor") == scheme.end());
    }
}

void test_other_hosts()
{
    const auto wezterm = terminal::wezterm_scheme("light");
    CHECK(wezterm.find("[colors]") != std::string::npos);
    CHECK(wezterm.find("ansi = [\"#17171B\", \"#C0283F\"") != std::string::npos);
    CHECK(wezterm.find("brights = [\"#565D6D\"") != std::string::npos);
    CHECK(wezterm.find("name = \"LyfeOS Light\"") != std::string::npos);
    const auto alacritty = terminal::alacritty_scheme("dark");
    CHECK(alacritty.find("[colors.normal]") != std::string::npos);
    CHECK(alacritty.find("magenta = \"#C4B5ED\"") != std::string::npos);
    CHECK(alacritty.find("magenta = \"#DCD0F2\"") != std::string::npos);
    CHECK(alacritty.find("purple") == std::string::npos);
}

}

int main()
{
    try {
        test_schemes();
        test_windows_terminal_fragment();
        test_other_hosts();
    } catch (const std::exception& error) {
        std::cerr << "FAILED: " << error.what() << '\n';
        return 1;
    }
    std::cout << "terminal colour scheme tests passed\n";
    return 0;
}
