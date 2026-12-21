use crate::FileIdentity;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenTarget {
    Notepad,
    Media,
    Sketch,
}

impl OpenTarget {
    pub(crate) const ALL: [Self; 3] = [Self::Notepad, Self::Media, Self::Sketch];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Notepad => "Notepad",
            Self::Media => "Media",
            Self::Sketch => "Sketch",
        }
    }

    fn app_id(self) -> &'static str {
        match self {
            Self::Notepad => "notepad",
            Self::Media => "media",
            Self::Sketch => "sketch",
        }
    }
}

pub(crate) trait AppLauncher {
    fn launch(&mut self, executable: &Path, file: &Path) -> Result<(), String>;
}

pub(crate) struct ProcessLauncher;

impl AppLauncher for ProcessLauncher {
    fn launch(&mut self, executable: &Path, file: &Path) -> Result<(), String> {
        let metadata = std::fs::symlink_metadata(executable)
            .map_err(|error| format!("{}: {error}", executable.display()))?;
        if !metadata.file_type().is_file() {
            return Err(format!("{} is not a regular file", executable.display()));
        }
        launch_process(executable, file)
    }
}

#[cfg(windows)]
fn launch_process(executable: &Path, file: &Path) -> Result<(), String> {
    let directory = executable
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", executable.display()))?;
    std::process::Command::new(executable)
        .arg(file)
        .current_dir(directory)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("{}: {error}", executable.display()))
}

#[cfg(not(windows))]
fn launch_process(executable: &Path, file: &Path) -> Result<(), String> {
    let _ = (executable, file);
    Err("Open in actions require Windows 11".to_string())
}

pub(crate) fn default_install_root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|root| root.join("Programs").join("LyfeOS"))
}

pub(crate) fn launcher_path(install_root: &Path, target: OpenTarget) -> PathBuf {
    install_root.join(target.app_id()).join("launch.exe")
}

pub(crate) fn open_file(
    target: OpenTarget,
    file: &FileIdentity,
    install_root: &Path,
    launcher: &mut dyn AppLauncher,
) -> Result<PathBuf, String> {
    match file.matches_current_file() {
        Ok(true) => {}
        Ok(false) => return Err("File changed before the handoff; nothing was opened".to_string()),
        Err(error) => return Err(format!("File identity check failed: {error}")),
    }
    let executable = launcher_path(install_root, target);
    launcher.launch(&executable, &file.path)?;
    Ok(executable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct FakeLauncher {
        calls: Arc<Mutex<Vec<(PathBuf, PathBuf)>>>,
    }

    impl AppLauncher for FakeLauncher {
        fn launch(&mut self, executable: &Path, file: &Path) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push((executable.to_path_buf(), file.to_path_buf()));
            Ok(())
        }
    }

    #[test]
    fn handoff_uses_fixed_per_user_launchers_and_rechecks_identity() {
        let root = std::env::temp_dir().join(format!("preview-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("note.md");
        std::fs::write(&path, b"# Title").unwrap();
        let file = FileIdentity::capture(&path).unwrap();
        let install = root.join("install");
        let launcher = FakeLauncher::default();
        let calls = launcher.calls.clone();
        let mut launcher = launcher;

        for target in OpenTarget::ALL {
            let executable = open_file(target, &file, &install, &mut launcher).unwrap();
            assert_eq!(executable, launcher_path(&install, target));
        }
        {
            let calls = calls.lock().unwrap();
            assert_eq!(calls.len(), 3);
            for (index, target) in OpenTarget::ALL.into_iter().enumerate() {
                assert_eq!(calls[index].0, launcher_path(&install, target));
                assert_eq!(calls[index].1, path);
            }
        }

        std::fs::write(&path, b"# Changed").unwrap();
        let error = open_file(OpenTarget::Notepad, &file, &install, &mut launcher).unwrap_err();
        assert!(error.contains("File changed"));
        assert_eq!(calls.lock().unwrap().len(), 3);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_per_user_launcher_fails_without_a_default_app_fallback() {
        let root =
            std::env::temp_dir().join(format!("preview-open-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("image.png");
        std::fs::write(&path, b"not decoded by this test").unwrap();
        let file = FileIdentity::capture(&path).unwrap();
        let error = open_file(
            OpenTarget::Sketch,
            &file,
            &root.join("missing"),
            &mut ProcessLauncher,
        )
        .unwrap_err();
        assert!(error.contains("launch.exe"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
