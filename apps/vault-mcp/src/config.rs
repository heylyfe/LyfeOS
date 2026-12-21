//! Owner settings, stored in the shared LyfeOS per-user settings file
//! (`%LOCALAPPDATA%\LyfeOS\settings\...`, see `apps/settings`). Fails
//! closed: if the settings file can't be read, the server does not start,
//! so an exclude list is never silently ignored.

use crate::Policy;
use notepad::settings::NotepadSettingsProvider;
use settings::{
    PerUserConfigBackend, SettingValue, SettingsBackend, VAULT_MCP_EXCLUDE, VAULT_MCP_ROOT,
    VAULT_MCP_WRITES_ENABLED,
};
use std::path::{Path, PathBuf};

pub struct Settings {
    backend: PerUserConfigBackend,
}

#[derive(Debug, Clone)]
pub struct Values {
    pub writes_enabled: bool,
    /// Empty means Notepad's default vault.
    pub root: String,
    pub exclude: Vec<String>,
}

impl Settings {
    pub fn open(path: Option<PathBuf>) -> Result<Self, String> {
        let path = match path {
            Some(p) => p,
            None => PerUserConfigBackend::default_path().map_err(|e| e.to_string())?,
        };
        let mut backend = PerUserConfigBackend::new(path);
        // Notepad keeps its own keys in the same file; register them so the
        // shared file loads even when Notepad has saved settings.
        backend
            .register_provider(&NotepadSettingsProvider)
            .map_err(|e| e.to_string())?;
        Ok(Self { backend })
    }

    pub fn path(&self) -> &Path {
        self.backend.path()
    }

    pub fn values(&mut self) -> Result<Values, String> {
        let writes_enabled = self
            .read(VAULT_MCP_WRITES_ENABLED)?
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let root = self
            .read(VAULT_MCP_ROOT)?
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        let exclude = self
            .read(VAULT_MCP_EXCLUDE)?
            .and_then(|v| v.as_string_list().map(<[String]>::to_vec))
            .unwrap_or_default();
        Ok(Values {
            writes_enabled,
            root,
            exclude,
        })
    }

    fn read(&mut self, key: &str) -> Result<Option<SettingValue>, String> {
        self.backend
            .read(key)
            .map_err(|e| format!("could not read setting {key}: {e}"))
    }

    pub fn set_writes(&mut self, on: bool) -> Result<(), String> {
        self.write(VAULT_MCP_WRITES_ENABLED, SettingValue::Bool(on))
    }

    pub fn set_root(&mut self, root: &str) -> Result<(), String> {
        self.write(VAULT_MCP_ROOT, SettingValue::String(root.trim().to_owned()))
    }

    pub fn set_exclude(&mut self, list: Vec<String>) -> Result<(), String> {
        self.write(VAULT_MCP_EXCLUDE, SettingValue::StringList(list))
    }

    fn write(&mut self, key: &str, value: SettingValue) -> Result<(), String> {
        self.backend
            .write(key, &value, false)
            .map_err(|e| format!("could not save setting {key}: {e}"))
    }
}

impl Values {
    pub fn policy(&self) -> Policy {
        Policy::new(self.writes_enabled, &self.exclude)
    }

    /// The vault folder: the setting, else Notepad's default vault.
    pub fn vault_root(&self, notepad_default: &Path) -> PathBuf {
        if self.root.trim().is_empty() {
            notepad_default.to_path_buf()
        } else {
            PathBuf::from(self.root.trim())
        }
    }
}
