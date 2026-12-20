use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// A registry value. Only the two types Setup writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum RegValue {
    Sz(String),
    Dword(u32),
}

/// Everything Setup does to the machine. Registry keys are always under
/// HKEY_CURRENT_USER: the trait has no way to name another hive.
pub trait Host {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    /// Creates parent folders. Fails if the file already exists. Durable on
    /// return.
    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    fn exists(&self, path: &Path) -> bool;
    fn remove_file(&mut self, path: &Path) -> io::Result<()>;
    fn create_dir_all(&mut self, path: &Path) -> io::Result<()>;
    /// Removes the folder only if it is empty; a non-empty folder is not an error.
    fn remove_dir_if_empty(&mut self, path: &Path) -> io::Result<()>;
    /// Removes a file or a folder tree. Never follows links out of it.
    fn remove_tree(&mut self, path: &Path) -> io::Result<()>;
    fn list_dir(&self, path: &Path) -> io::Result<Vec<String>>;
    /// Appends one line and flushes it to disk before returning.
    fn append_line(&mut self, path: &Path, line: &str) -> io::Result<()>;
    /// Free bytes on the volume that holds `path`, if known.
    fn free_space(&self, path: &Path) -> Option<u64>;
    fn reg_key_exists(&self, key: &str) -> io::Result<bool>;
    fn reg_get(&self, key: &str, name: &str) -> io::Result<Option<RegValue>>;
    fn reg_set(&mut self, key: &str, name: &str, value: &RegValue) -> io::Result<()>;
    /// A missing value is not an error.
    fn reg_delete_value(&mut self, key: &str, name: &str) -> io::Result<()>;
    /// Deletes the key only if it has no values and no subkeys.
    fn reg_delete_key_if_empty(&mut self, key: &str) -> io::Result<()>;
    fn create_shortcut(&mut self, path: &Path, target: &Path) -> io::Result<()>;
}

/// In-memory machine for tests and previews, with failure injection.
#[derive(Debug, Default, Clone)]
pub struct FakeHost {
    pub files: BTreeMap<PathBuf, Vec<u8>>,
    pub dirs: BTreeSet<PathBuf>,
    /// key -> (value name -> value). A key with no values still exists.
    pub registry: BTreeMap<String, BTreeMap<String, RegValue>>,
    pub free: Option<u64>,
    /// Bytes `write_new` may still write before failing with StorageFull.
    pub disk_budget: Option<u64>,
    /// Files that cannot be written or removed (an app has them open).
    pub locked: BTreeSet<PathBuf>,
    /// Keys (and their subkeys) where writes are refused.
    pub denied_keys: BTreeSet<String>,
    /// After this many more file writes or deletes the machine "loses power":
    /// every change fails until `crashed` is cleared.
    pub crash_after_writes: Option<usize>,
    pub crashed: bool,
}

fn fail(kind: ErrorKind, msg: &str) -> io::Error {
    io::Error::new(kind, msg.to_owned())
}

impl FakeHost {
    fn check_alive(&self) -> io::Result<()> {
        if self.crashed {
            return Err(fail(ErrorKind::Other, "simulated power loss"));
        }
        Ok(())
    }

    /// Counts one file write or delete towards `crash_after_writes`.
    fn tick(&mut self) -> io::Result<()> {
        self.check_alive()?;
        if let Some(n) = self.crash_after_writes.as_mut() {
            if *n == 0 {
                self.crashed = true;
                return Err(fail(ErrorKind::Other, "simulated power loss"));
            }
            *n -= 1;
        }
        Ok(())
    }

    fn check_key(&self, key: &str) -> io::Result<()> {
        self.check_alive()?;
        if self
            .denied_keys
            .iter()
            .any(|d| key == d || key.starts_with(&format!("{d}\\")))
        {
            return Err(fail(ErrorKind::PermissionDenied, "registry write refused"));
        }
        Ok(())
    }

    fn add_dirs(&mut self, path: &Path) {
        for a in path.ancestors().filter(|a| !a.as_os_str().is_empty()) {
            self.dirs.insert(a.to_path_buf());
        }
    }

    fn children<'a>(&'a self, path: &'a Path) -> impl Iterator<Item = &'a PathBuf> + 'a {
        self.files
            .keys()
            .chain(self.dirs.iter())
            .filter(move |p| p.parent() == Some(path))
    }
}

impl Host for FakeHost {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| fail(ErrorKind::NotFound, "no such file"))
    }

    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.tick()?;
        if self.locked.contains(path) {
            return Err(fail(ErrorKind::PermissionDenied, "file is in use"));
        }
        if self.exists(path) {
            return Err(fail(ErrorKind::AlreadyExists, "file exists"));
        }
        if let Some(budget) = self.disk_budget.as_mut() {
            if (bytes.len() as u64) > *budget {
                return Err(fail(ErrorKind::StorageFull, "disk full"));
            }
            *budget -= bytes.len() as u64;
        }
        if let Some(parent) = path.parent() {
            self.add_dirs(parent);
        }
        self.files.insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }

    fn exists(&self, path: &Path) -> bool {
        self.files.contains_key(path) || self.dirs.contains(path)
    }

    fn remove_file(&mut self, path: &Path) -> io::Result<()> {
        self.tick()?;
        if self.locked.contains(path) {
            return Err(fail(ErrorKind::PermissionDenied, "file is in use"));
        }
        self.files
            .remove(path)
            .map(|_| ())
            .ok_or_else(|| fail(ErrorKind::NotFound, "no such file"))
    }

    fn create_dir_all(&mut self, path: &Path) -> io::Result<()> {
        self.check_alive()?;
        self.add_dirs(path);
        Ok(())
    }

    fn remove_dir_if_empty(&mut self, path: &Path) -> io::Result<()> {
        self.check_alive()?;
        if self.children(path).next().is_none() {
            self.dirs.remove(path);
        }
        Ok(())
    }

    fn remove_tree(&mut self, path: &Path) -> io::Result<()> {
        self.check_alive()?;
        if let Some(locked) = self.locked.iter().find(|l| l.starts_with(path)) {
            return Err(fail(
                ErrorKind::PermissionDenied,
                &format!("{} is in use", locked.display()),
            ));
        }
        self.files.retain(|p, _| !p.starts_with(path));
        self.dirs.retain(|p| !p.starts_with(path));
        Ok(())
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<String>> {
        if !self.dirs.contains(path) {
            return Err(fail(ErrorKind::NotFound, "no such folder"));
        }
        let mut names: Vec<String> = self
            .children(path)
            .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
            .collect();
        names.sort();
        names.dedup();
        Ok(names)
    }

    fn append_line(&mut self, path: &Path, line: &str) -> io::Result<()> {
        self.check_alive()?;
        if let Some(parent) = path.parent() {
            self.add_dirs(parent);
        }
        let file = self.files.entry(path.to_path_buf()).or_default();
        file.extend_from_slice(line.as_bytes());
        file.push(b'\n');
        Ok(())
    }

    fn free_space(&self, _path: &Path) -> Option<u64> {
        self.free
    }

    fn reg_key_exists(&self, key: &str) -> io::Result<bool> {
        let prefix = format!("{key}\\");
        Ok(self
            .registry
            .keys()
            .any(|k| k == key || k.starts_with(&prefix)))
    }

    fn reg_get(&self, key: &str, name: &str) -> io::Result<Option<RegValue>> {
        Ok(self.registry.get(key).and_then(|v| v.get(name)).cloned())
    }

    fn reg_set(&mut self, key: &str, name: &str, value: &RegValue) -> io::Result<()> {
        self.check_key(key)?;
        self.registry
            .entry(key.to_owned())
            .or_default()
            .insert(name.to_owned(), value.clone());
        Ok(())
    }

    fn reg_delete_value(&mut self, key: &str, name: &str) -> io::Result<()> {
        if self.reg_get(key, name)?.is_none() {
            return Ok(());
        }
        self.check_key(key)?;
        if let Some(values) = self.registry.get_mut(key) {
            values.remove(name);
        }
        Ok(())
    }

    fn reg_delete_key_if_empty(&mut self, key: &str) -> io::Result<()> {
        if !self.reg_key_exists(key)? {
            return Ok(());
        }
        self.check_key(key)?;
        let prefix = format!("{key}\\");
        let has_subkeys = self.registry.keys().any(|k| k.starts_with(&prefix));
        if !has_subkeys && self.registry.get(key).is_some_and(BTreeMap::is_empty) {
            self.registry.remove(key);
        }
        Ok(())
    }

    fn create_shortcut(&mut self, path: &Path, target: &Path) -> io::Result<()> {
        self.write_new(path, target.to_string_lossy().as_bytes())
    }
}
