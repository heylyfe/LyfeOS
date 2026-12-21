use crate::{Item, LaunchTarget};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const FORMAT: &str = "launcher-recents-v1";
const MAX_BYTES: u64 = 65_536;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecentFile {
    format: String,
    items: Vec<Item>,
}

#[derive(Debug)]
pub struct RecentStore {
    path: PathBuf,
    limit: usize,
    items: Vec<Item>,
}

impl RecentStore {
    pub fn load(path: PathBuf, limit: usize) -> Self {
        let items = read_items(&path).unwrap_or_default();
        let mut store = Self {
            path,
            limit: limit.min(32),
            items: Vec::new(),
        };
        for item in items.into_iter().filter(recordable).take(store.limit) {
            if !store.items.iter().any(|existing| existing.id == item.id) {
                store.items.push(item);
            }
        }
        store
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn record(&mut self, item: &Item) -> std::io::Result<()> {
        if self.limit == 0 || !recordable(item) {
            return Ok(());
        }
        self.items.retain(|existing| existing.id != item.id);
        self.items.insert(0, item.clone());
        self.items.truncate(self.limit);
        self.save()
    }

    pub fn clear(&mut self) -> std::io::Result<()> {
        self.items.clear();
        self.save()
    }

    fn save(&self) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec(&RecentFile {
            format: FORMAT.to_string(),
            items: self.items.clone(),
        })?;
        fs::write(&self.path, bytes)
    }
}

fn recordable(item: &Item) -> bool {
    !item.id.starts_with("action:") && matches!(&item.target, LaunchTarget::OpenPath(_))
}

fn read_items(path: &Path) -> Option<Vec<Item>> {
    let file = fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let recent: RecentFile = serde_json::from_slice(&bytes).ok()?;
    if recent.format != FORMAT {
        return None;
    }
    Some(recent.items)
}
