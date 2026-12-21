use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::PathBuf;

pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const VK_SPACE: u32 = 0x20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}

impl Hotkey {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut modifiers = 0;
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            if part.is_empty() {
                return Err("hotkey contains an empty component".to_string());
            }
            let modifier = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => Some(MOD_CONTROL),
                "alt" => Some(MOD_ALT),
                "shift" => Some(MOD_SHIFT),
                _ => None,
            };
            if let Some(modifier) = modifier {
                if modifiers & modifier != 0 {
                    return Err(format!("duplicate {} modifier", part.to_ascii_lowercase()));
                }
                modifiers |= modifier;
                continue;
            }
            if key.is_some() {
                return Err("hotkey must contain exactly one non-modifier key".to_string());
            }
            key = Some(parse_key(part)?);
        }
        if modifiers & (MOD_CONTROL | MOD_ALT) == 0 {
            return Err("hotkey requires Ctrl or Alt".to_string());
        }
        let key = key.ok_or_else(|| "hotkey is missing a key".to_string())?;
        let hotkey = Self { modifiers, key };
        if matches!(hotkey.label().as_str(), "Alt+Space" | "Ctrl+Alt+Space") {
            return Err(format!("{} is reserved by Search", hotkey.label()));
        }
        Ok(hotkey)
    }

    pub fn label(self) -> String {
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
        parts.push(key_label(self.key));
        parts.join("+")
    }
}

fn parse_key(text: &str) -> Result<u32, String> {
    let lower = text.to_ascii_lowercase();
    let named = match lower.as_str() {
        "space" => Some(VK_SPACE),
        "enter" | "return" => Some(0x0d),
        "tab" => Some(0x09),
        "backspace" => Some(0x08),
        "delete" | "del" => Some(0x2e),
        "insert" | "ins" => Some(0x2d),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        "up" | "arrowup" => Some(0x26),
        "down" | "arrowdown" => Some(0x28),
        "left" | "arrowleft" => Some(0x25),
        "right" | "arrowright" => Some(0x27),
        _ => None,
    };
    if let Some(key) = named {
        return Ok(key);
    }
    if let Some(number) = lower.strip_prefix('f').and_then(|v| v.parse::<u32>().ok()) {
        if (1..=24).contains(&number) {
            return Ok(0x70 + number - 1);
        }
    }
    let mut chars = lower.chars();
    let first = chars
        .next()
        .ok_or_else(|| "hotkey key is empty".to_string())?;
    if chars.next().is_none() && first.is_ascii_alphanumeric() {
        return Ok(first.to_ascii_uppercase() as u32);
    }
    Err(format!("unsupported hotkey key: {text}"))
}

fn key_label(key: u32) -> String {
    match key {
        VK_SPACE => "Space".to_string(),
        0x0d => "Enter".to_string(),
        0x09 => "Tab".to_string(),
        0x08 => "Backspace".to_string(),
        0x2e => "Delete".to_string(),
        0x2d => "Insert".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0x26 => "Up".to_string(),
        0x28 => "Down".to_string(),
        0x25 => "Left".to_string(),
        0x27 => "Right".to_string(),
        0x70..=0x87 => format!("F{}", key - 0x6f),
        value => char::from_u32(value)
            .map(|c| c.to_string())
            .unwrap_or_else(|| format!("0x{value:02X}")),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub hotkey: String,
    pub recent_limit: usize,
    pub result_limit: usize,
    pub grid_limit: usize,
    pub file_search: bool,
    pub scan_budget_ms: u64,
    pub jarvis_allow_roots: Vec<PathBuf>,
    pub jarvis_enable_write: bool,
    pub jarvis_enable_launch: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+Space".to_string(),
            recent_limit: 8,
            result_limit: 20,
            grid_limit: 96,
            file_search: true,
            scan_budget_ms: 150,
            jarvis_allow_roots: Vec::new(),
            jarvis_enable_write: false,
            jarvis_enable_launch: false,
        }
    }
}

impl Config {
    pub fn normalized(mut self) -> Result<Self, String> {
        self.hotkey = Hotkey::parse(&self.hotkey)?.label();
        self.recent_limit = self.recent_limit.min(32);
        self.result_limit = self.result_limit.clamp(1, 50);
        self.grid_limit = self.grid_limit.clamp(1, 200);
        self.scan_budget_ms = self.scan_budget_ms.clamp(50, 1_000);
        if self.jarvis_allow_roots.len() > 16 {
            return Err("jarvis_allow_roots supports at most 16 roots".to_string());
        }
        if self
            .jarvis_allow_roots
            .iter()
            .any(|root| !root.is_absolute())
        {
            return Err("jarvis_allow_roots entries must be absolute paths".to_string());
        }
        self.jarvis_allow_roots.sort();
        self.jarvis_allow_roots.dedup();
        Ok(self)
    }

    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let file = match fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Self::default().normalized()
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let mut bytes = Vec::new();
        file.take(16_385)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if bytes.len() > 16_384 {
            return Err(format!("{} is larger than 16 KiB", path.display()));
        }
        serde_json::from_slice::<Self>(&bytes)
            .map_err(|error| format!("{}: {error}", path.display()))?
            .normalized()
    }
}

pub fn data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .map(|base| base.join("LyfeOS").join("Launcher"))
}

pub fn default_config_path() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("config.json"))
}

pub fn default_recents_path() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("recents.json"))
}
