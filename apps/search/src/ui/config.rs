//! Small, dependency-free configuration file.
//!
//! Format: `key=value`, `#` comments, one pair per line. Unknown keys produce
//! a warning instead of failing; a broken launcher config must never stop the
//! launcher from starting.

use std::path::PathBuf;

use search_core::model::SourceMask;

use super::win32::{MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_SPACE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemePref {
    Auto,
    Light,
    Dark,
}

impl ThemePref {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" | "system" => Some(ThemePref::Auto),
            "light" => Some(ThemePref::Light),
            "dark" => Some(ThemePref::Dark),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub vk: u32,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            modifiers: MOD_ALT | MOD_NOREPEAT,
            vk: VK_SPACE as u32,
        }
    }
}

impl Hotkey {
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = MOD_NOREPEAT;
        let mut key = None;
        for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "alt" => modifiers |= MOD_ALT,
                "ctrl" | "control" => modifiers |= MOD_CONTROL,
                "shift" => modifiers |= MOD_SHIFT,
                "win" | "super" | "meta" => modifiers |= MOD_WIN,
                other => {
                    if key.is_some() {
                        return None;
                    }
                    key = Some(parse_key(other)?);
                }
            }
        }
        Some(Self {
            modifiers,
            vk: key?,
        })
    }

    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.modifiers & MOD_CONTROL != 0 {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers & MOD_ALT != 0 {
            parts.push("Alt".to_string());
        }
        if self.modifiers & MOD_SHIFT != 0 {
            parts.push("Shift".to_string());
        }
        if self.modifiers & MOD_WIN != 0 {
            parts.push("Win".to_string());
        }
        parts.push(key_label(self.vk));
        parts.join("+")
    }
}

fn parse_key(name: &str) -> Option<u32> {
    let lower = name.trim().to_ascii_lowercase();
    let named = match lower.as_str() {
        "space" => Some(VK_SPACE as u32),
        "enter" | "return" => Some(0x0D),
        "escape" | "esc" => Some(0x1B),
        "tab" => Some(0x09),
        "backspace" => Some(0x08),
        "delete" | "del" => Some(0x2E),
        "insert" | "ins" => Some(0x2D),
        "up" => Some(0x26),
        "down" => Some(0x28),
        "left" => Some(0x25),
        "right" => Some(0x27),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    if let Some(rest) = lower.strip_prefix('f') {
        if let Ok(number) = rest.parse::<u32>() {
            return if (1..=24).contains(&number) {
                Some(0x70 + number - 1)
            } else {
                None
            };
        }
    }
    let mut chars = lower.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    if ch.is_ascii_alphanumeric() {
        return Some(ch.to_ascii_uppercase() as u32);
    }
    match ch {
        '`' => Some(0xC0),
        ';' => Some(0xBA),
        '\'' => Some(0xDE),
        _ => None,
    }
}

fn key_label(vk: u32) -> String {
    match vk as usize {
        0x20 => "Space".into(),
        0x0D => "Enter".into(),
        0x1B => "Esc".into(),
        0x09 => "Tab".into(),
        0x08 => "Backspace".into(),
        0x26 => "Up".into(),
        0x28 => "Down".into(),
        0x25 => "Left".into(),
        0x27 => "Right".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        v => char::from_u32(v as u32).map(|c| c.to_string()).unwrap_or_else(|| format!("0x{v:02X}")),
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub hotkey: Hotkey,
    pub theme: ThemePref,
    pub sources: SourceMask,
    pub file_roots: Vec<PathBuf>,
    pub storage_feed: Option<PathBuf>,
    pub storage_max_age_hours: u64,
    pub scan_budget_ms: u64,
    pub scan_max_results: usize,
    pub result_limit: usize,
    pub hide_on_blur: bool,
    pub show_on_start: bool,
    pub tray: bool,
    pub enable_everything: bool,
    pub enable_file_scan: bool,
    pub include_recent: bool,
    pub include_history: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::default(),
            theme: ThemePref::Auto,
            sources: SourceMask::ALL,
            file_roots: Vec::new(),
            storage_feed: None,
            storage_max_age_hours: 24,
            scan_budget_ms: 300,
            scan_max_results: 40,
            result_limit: 60,
            hide_on_blur: true,
            show_on_start: true,
            tray: true,
            enable_everything: true,
            enable_file_scan: true,
            include_recent: true,
            include_history: true,
        }
    }
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        search_core::catalog::config_dir().map(|dir| dir.join("config.txt"))
    }

    /// Load with defaults; returns warnings for lines that could not be used.
    pub fn load(path: Option<&std::path::Path>) -> (Self, Vec<String>) {
        match path.map(std::fs::read_to_string) {
            Some(Ok(text)) => Self::parse(&text),
            Some(Err(error)) if error.kind() != std::io::ErrorKind::NotFound => (
                Self::default(),
                vec![format!("could not read config: {error}")],
            ),
            _ => (Self::default(), Vec::new()),
        }
    }

    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut config = Self::default();
        let mut warnings = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                warnings.push(format!("line {}: expected key=value", number + 1));
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "hotkey" => match Hotkey::parse(value) {
                    Some(hotkey) => config.hotkey = hotkey,
                    None => warnings.push(format!("line {}: bad hotkey {value:?}", number + 1)),
                },
                "theme" => match ThemePref::parse(value) {
                    Some(theme) => config.theme = theme,
                    None => warnings.push(format!("line {}: bad theme {value:?}", number + 1)),
                },
                "sources" => match parse_sources(value) {
                    Some(mask) if !mask.is_empty() => config.sources = mask,
                    _ => warnings.push(format!("line {}: bad sources {value:?}", number + 1)),
                },
                "file_roots" => {
                    config.file_roots = value
                        .split(';')
                        .map(str::trim)
                        .filter(|p| !p.is_empty())
                        .map(PathBuf::from)
                        .collect();
                }
                "storage_feed" => {
                    config.storage_feed = if value.is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(value))
                    }
                }
                "storage_max_age_hours" => match parse_number(value, 0, 8760) {
                    Some(number) => config.storage_max_age_hours = number,
                    None => warnings.push(format!(
                        "line {}: bad storage_max_age_hours {value:?}",
                        number + 1
                    )),
                },
                "scan_budget_ms" => match parse_number(value, 20, 5000) {
                    Some(number) => config.scan_budget_ms = number,
                    None => warnings.push(format!("line {}: bad scan_budget_ms {value:?}", number + 1)),
                },
                "scan_max_results" => match parse_number(value, 1, 500) {
                    Some(number) => config.scan_max_results = number,
                    None => warnings.push(format!("line {}: bad scan_max_results {value:?}", number + 1)),
                },
                "result_limit" => match parse_number(value, 5, 500) {
                    Some(number) => config.result_limit = number,
                    None => warnings.push(format!("line {}: bad result_limit {value:?}", number + 1)),
                },
                "hide_on_blur" => config.hide_on_blur = parse_bool(value).unwrap_or(config.hide_on_blur),
                "show_on_start" => config.show_on_start = parse_bool(value).unwrap_or(config.show_on_start),
                "tray" => config.tray = parse_bool(value).unwrap_or(config.tray),
                "everything" => config.enable_everything = parse_bool(value).unwrap_or(config.enable_everything),
                "file_scan" => config.enable_file_scan = parse_bool(value).unwrap_or(config.enable_file_scan),
                "recent" => config.include_recent = parse_bool(value).unwrap_or(config.include_recent),
                "history" => config.include_history = parse_bool(value).unwrap_or(config.include_history),
                other => warnings.push(format!("line {}: unknown key {other:?}", number + 1)),
            }
        }
        (config, warnings)
    }

    /// Serialize the current values (used by tests and by a future settings UI).
    pub fn to_text(&self) -> String {
        let mut names = Vec::new();
        if self.sources.contains(search_core::model::Source::App) {
            names.push("apps");
        }
        if self.sources.contains(search_core::model::Source::Setting) {
            names.push("settings");
        }
        if self.sources.contains(search_core::model::Source::File) {
            names.push("files");
        }
        let sources = names.join(",");
        format!(
            "# LyfeOS Search configuration\n\
             hotkey={}\n\
             theme={}\n\
             sources={}\n\
             file_roots={}\n\
             storage_feed={}\n\
             storage_max_age_hours={}\n\
             scan_budget_ms={}\n\
             scan_max_results={}\n\
             result_limit={}\n\
             hide_on_blur={}\n\
             show_on_start={}\n\
             tray={}\n\
             everything={}\n\
             file_scan={}\n\
             recent={}\n\
             history={}\n",
            self.hotkey.label(),
            match self.theme {
                ThemePref::Auto => "auto",
                ThemePref::Light => "light",
                ThemePref::Dark => "dark",
            },
            sources,
            self.file_roots
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(";"),
            self.storage_feed
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            self.storage_max_age_hours,
            self.scan_budget_ms,
            self.scan_max_results,
            self.result_limit,
            if self.hide_on_blur { 1 } else { 0 },
            if self.show_on_start { 1 } else { 0 },
            if self.tray { 1 } else { 0 },
            if self.enable_everything { 1 } else { 0 },
            if self.enable_file_scan { 1 } else { 0 },
            if self.include_recent { 1 } else { 0 },
            if self.include_history { 1 } else { 0 },
        )
    }
}

fn parse_sources(value: &str) -> Option<SourceMask> {
    let mut mask = SourceMask::NONE;
    for part in value.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "apps" | "app" => mask = mask.with(search_core::model::Source::App),
            "settings" | "setting" => mask = mask.with(search_core::model::Source::Setting),
            "files" | "file" => mask = mask.with(search_core::model::Source::File),
            _ => return None,
        }
    }
    Some(mask)
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_number<T: std::str::FromStr + PartialOrd>(value: &str, min: T, max: T) -> Option<T> {
    let parsed: T = value.trim().parse().ok()?;
    if parsed < min || parsed > max {
        return None;
    }
    Some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let config = Config::default();
        assert_eq!(config.hotkey.label(), "Alt+Space");
        assert_eq!(config.theme, ThemePref::Auto);
        assert!(config.enable_everything);
        assert!(config.sources.contains(search_core::model::Source::App));
    }

    #[test]
    fn parses_a_full_file() {
        let (config, warnings) = Config::parse(
            r#"
# comment
hotkey=Ctrl+Shift+K
theme=dark
sources=apps,files
file_roots=C:\one; D:\two
scan_budget_ms=120
scan_max_results=9
result_limit=12
hide_on_blur=0
tray=false
everything=off
"#,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            config.hotkey,
            Hotkey {
                modifiers: MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
                vk: b'K' as u32
            }
        );
        assert_eq!(config.theme, ThemePref::Dark);
        assert!(!config.sources.contains(search_core::model::Source::Setting));
        assert_eq!(config.file_roots.len(), 2);
        assert_eq!(config.scan_budget_ms, 120);
        assert_eq!(config.scan_max_results, 9);
        assert_eq!(config.result_limit, 12);
        assert!(!config.hide_on_blur);
        assert!(!config.tray);
        assert!(!config.enable_everything);
    }

    #[test]
    fn bad_values_warn_and_keep_defaults() {
        let (config, warnings) = Config::parse(
            "hotkey=Alt+\ntheme=neon\nscan_budget_ms=1\nunknown=1\nnot a pair\n",
        );
        assert_eq!(config.hotkey, Hotkey::default());
        assert_eq!(config.theme, ThemePref::Auto);
        assert_eq!(config.scan_budget_ms, 300);
        assert_eq!(warnings.len(), 5, "{warnings:?}");
    }

    #[test]
    fn round_trips_through_text() {
        let mut config = Config::default();
        config.hotkey = Hotkey::parse("Ctrl+Alt+F").unwrap();
        config.theme = ThemePref::Light;
        config.sources = SourceMask::FILES;
        config.file_roots = vec![PathBuf::from(r"C:\one"), PathBuf::from(r"D:\two")];
        config.scan_budget_ms = 250;
        let (parsed, warnings) = Config::parse(&config.to_text());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(parsed.hotkey, config.hotkey);
        assert_eq!(parsed.theme, config.theme);
        assert_eq!(parsed.sources, config.sources);
        assert_eq!(parsed.file_roots, config.file_roots);
        assert_eq!(parsed.scan_budget_ms, config.scan_budget_ms);
    }

    #[test]
    fn hotkey_parser_accepts_common_forms() {
        assert!(Hotkey::parse("Alt+Space").is_some());
        assert!(Hotkey::parse("ctrl+alt+delete").is_some());
        assert!(Hotkey::parse("win+f12").is_some());
        assert!(Hotkey::parse("Alt").is_none());
        assert!(Hotkey::parse("Alt+Space+Tab").is_none());
        assert!(Hotkey::parse("Alt+NoSuchKey").is_none());
    }
}
