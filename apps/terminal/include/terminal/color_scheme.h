#pragma once

#include <string>
#include <utility>
#include <vector>

namespace terminal {

// LyfeOS terminal colour schemes. The values mirror `terminal.dark` and
// `terminal.light` in crates/design-tokens/design-tokens.json (a test checks
// they stay identical); the tokens file is the source of truth.
struct ColorScheme {
    std::string theme;  // "dark" or "light"
    std::string name;   // "LyfeOS Dark" / "LyfeOS Light"
    std::vector<std::pair<std::string, std::string>> slots;  // design-token slot name -> #RRGGBB

    const std::string& color(const std::string& slot) const;  // throws Error("unknown_color_slot")
};

const std::vector<ColorScheme>& color_schemes();
const ColorScheme& color_scheme(const std::string& theme);  // throws Error("unknown_theme")

// Windows Terminal JSON fragment that adds both schemes. Place it under
// %LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\LyfeOS\ ; deleting the
// file removes the schemes again. It does not change any profile.
std::string windows_terminal_fragment();
// WezTerm colour-scheme file (TOML) for the `colors` directory.
std::string wezterm_scheme(const std::string& theme);
// Alacritty colour file (TOML) for `[general] import`.
std::string alacritty_scheme(const std::string& theme);

}
