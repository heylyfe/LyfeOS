//! The engine and model that Settings downloaded, ready to start.

use ai_downloads::{model, Shelf, ENGINE};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::channel;
use std::time::Duration;

/// A graphics driver that hangs must not keep JARVIS from starting.
const ASK_FOR: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
pub struct Downloaded {
    pub name: &'static str,
    pub server: PathBuf,
    pub model: PathBuf,
    /// Only who can read this file can talk to the model.
    pub key: PathBuf,
}

/// None until both are there.
pub fn find_downloaded(shelf: &Shelf, id: &str) -> Result<Option<Downloaded>, String> {
    let item = model(id);
    let (Some(server), Some(model)) = (shelf.find(&ENGINE), shelf.find(item)) else {
        return Ok(None);
    };
    let key = shelf.folder().join("jarvis.key");
    write_key(&key).map_err(|error| format!("cannot write {}: {error}", key.display()))?;
    Ok(Some(Downloaded {
        name: item.name,
        server,
        model,
        key,
    }))
}

/// A new one each time, so an old copy is worth nothing.
fn write_key(path: &Path) -> std::io::Result<()> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|error| std::io::Error::other(error.to_string()))?;
    let mut file = std::fs::File::create(path)?;
    for byte in bytes {
        write!(file, "{byte:02x}")?;
    }
    Ok(())
}

/// The graphics card with the most memory, by the name the engine gives it.
/// None runs on the processor.
pub fn best_gpu(server: &Path) -> Option<String> {
    let mut ask = Command::new(server);
    ask.arg("--list-devices");
    let (told, answer) = channel();
    std::thread::spawn(move || told.send(ask.output()));
    let output = answer.recv_timeout(ASK_FOR).ok()?.ok()?;
    most_memory(&String::from_utf8_lossy(&output.stdout))
}

/// Reads lines such as `  Vulkan0: AMD Radeon (16368 MiB, 15300 MiB free)`.
fn most_memory(list: &str) -> Option<String> {
    let gpu = |line: &str| {
        let (name, about) = line.trim().split_once(": ")?;
        let (_, memory) = about.rsplit_once('(')?;
        let memory: u64 = memory.split_once(" MiB")?.0.parse().ok()?;
        // `Vulkan0`, and never the first word of another line.
        let plain = name.ends_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric());
        plain.then(|| (memory, name.to_owned()))
    };
    let mut best: Option<(u64, String)> = None;
    for (memory, name) in list.lines().filter_map(gpu) {
        if best.as_ref().is_none_or(|(most, _)| memory > *most) {
            best = Some((memory, name));
        }
    }
    best.map(|(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_with_the_most_memory_is_picked() {
        let list = "Available devices:\n  Vulkan0: AMD Radeon(TM) Graphics (8071 MiB, 7600 MiB free)\n  Vulkan1: AMD Radeon RX 9060 XT (16368 MiB, 15300 MiB free)\n  Vulkan2: Copy (16368 MiB, 1 MiB free)\n";
        assert_eq!(most_memory(list).as_deref(), Some("Vulkan1"));
        assert_eq!(most_memory("Available devices:\n  (none)\n"), None);
        assert_eq!(most_memory("error: no driver (12 MiB)"), None);
        assert_eq!(most_memory(""), None);
        assert_eq!(best_gpu(Path::new("no such program")), None);
    }

    #[test]
    fn it_needs_both_files_and_makes_a_new_key_each_time() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::at(folder.path());
        let id = "qwen3-0.6b";
        assert_eq!(find_downloaded(&shelf, id), Ok(None));
        std::fs::write(folder.path().join(model(id).file), "x").unwrap();
        assert_eq!(find_downloaded(&shelf, id), Ok(None));
        let engine = folder.path().join(ENGINE.id);
        std::fs::create_dir(&engine).unwrap();
        std::fs::write(engine.join("llama-server.exe"), "x").unwrap();
        // The other models are not here.
        assert_eq!(find_downloaded(&shelf, "lfm3-1.7b"), Ok(None));
        let key = || {
            let found = find_downloaded(&shelf, id).unwrap().unwrap();
            assert_eq!(found.name, "Qwen3 0.6B");
            std::fs::read_to_string(found.key).unwrap()
        };
        let first = key();
        assert_eq!(first.len(), 64);
        assert_ne!(first, key());
    }

    #[test]
    fn settings_offers_the_models_there_are() {
        let ids = ai_downloads::MODELS.each_ref().map(|it| it.id);
        assert_eq!(settings::JARVIS_HOST_MODELS, ids);
    }
}
