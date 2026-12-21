use jarvis_core::security::display_path;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceAppDefinition {
    pub name: &'static str,
    pub phrases: &'static [&'static str],
    pub relative_path: &'static str,
}

pub const VOICE_APP_DEFINITIONS: &[VoiceAppDefinition] = &[
    VoiceAppDefinition {
        name: "Notepad",
        phrases: &["open notepad", "launch notepad"],
        relative_path: "System32/notepad.exe",
    },
    VoiceAppDefinition {
        name: "Snipping Tool",
        phrases: &["take a screenshot", "take screenshot", "open snipping tool"],
        relative_path: "System32/SnippingTool.exe",
    },
];

#[derive(Clone, Debug)]
pub struct VoiceApp {
    definition: &'static VoiceAppDefinition,
    path: PathBuf,
}

impl VoiceApp {
    pub fn name(&self) -> &'static str {
        self.definition.name
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn core_command(&self) -> String {
        format!("open {}", display_path(&self.path))
    }
}

#[derive(Clone, Debug, Default)]
pub struct VoiceAppTable {
    apps: Vec<VoiceApp>,
}

impl VoiceAppTable {
    pub fn load(system_root: &Path) -> Result<Self, String> {
        let apps = VOICE_APP_DEFINITIONS
            .iter()
            .map(|definition| {
                let path = system_root.join(definition.relative_path);
                let metadata = fs::metadata(&path).map_err(|error| {
                    format!(
                        "voice app {} is unavailable at {}: {error}",
                        definition.name,
                        path.display()
                    )
                })?;
                if !metadata.is_file() {
                    return Err(format!(
                        "voice app {} is not a file: {}",
                        definition.name,
                        path.display()
                    ));
                }
                let path = fs::canonicalize(&path).map_err(|error| {
                    format!("cannot resolve voice app {}: {error}", path.display())
                })?;
                Ok(VoiceApp { definition, path })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self { apps })
    }

    #[cfg(windows)]
    pub fn load_system() -> Result<Self, String> {
        let root = std::env::var_os("SystemRoot")
            .ok_or_else(|| "SystemRoot is not set; cannot locate voice apps".to_string())?;
        Self::load(Path::new(&root))
    }

    #[cfg(not(windows))]
    pub fn load_system() -> Result<Self, String> {
        Err("live voice app commands require Windows; tests use VoiceAppTable::load".to_string())
    }

    pub fn resolve(&self, text: &str) -> Option<&VoiceApp> {
        let normalized = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        self.apps.iter().find(|app| {
            app.definition
                .phrases
                .iter()
                .any(|phrase| normalized == *phrase)
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = &VoiceApp> {
        self.apps.iter()
    }
}
