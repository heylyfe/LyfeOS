//! Minimal file logger shared by the app and the scripted GUI test driver.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct Log {
    file: Option<Arc<Mutex<File>>>,
}

impl Log {
    pub fn create(path: Option<&Path>) -> Self {
        let file = path.and_then(|path| {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            File::create(path).ok()
        });
        Self {
            file: file.map(|file| Arc::new(Mutex::new(file))),
        }
    }

    pub fn write(&self, line: impl AsRef<str>) {
        if let Some(file) = &self.file {
            if let Ok(mut file) = file.lock() {
                let _ = writeln!(file, "{}", line.as_ref());
                let _ = file.flush();
            }
        }
    }
}
