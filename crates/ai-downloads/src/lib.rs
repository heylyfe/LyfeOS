//! The AI engine and the models JARVIS can run and listen with: downloads one file, checks it
//! against a fixed SHA-256, and finds it again. It starts nothing by itself.
//!
//! Every file is pinned to one version. A new one is a change here, with its
//! checksum, so nobody else decides what LyfeOS runs.

use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Stays free on the disk, so that other programs go on working.
const SPARE: u64 = 512 * 1024 * 1024;
/// The engine takes this many times its download once it is unpacked.
const UNPACKED: u64 = 4;

#[derive(Debug, PartialEq, Eq)]
pub struct Item {
    /// What the setting `jarvis.host.model` or `jarvis.host.speech` says. The
    /// engine's and the voice detector's are not saved.
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub licence: &'static str,
    /// Who publishes the file.
    pub source: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

impl Item {
    /// It comes as an archive of programs. A model is one file.
    pub fn is_engine(&self) -> bool {
        self.file.ends_with(".zip")
    }
}

/// Vulkan runs on AMD, NVIDIA and Intel cards, and this one also runs on the
/// processor alone.
pub const ENGINE: Item = Item {
    id: "llama.cpp-b13708",
    name: "llama.cpp b13708",
    about: "The program that runs the model",
    licence: "MIT",
    source: "ggml-org on GitHub",
    file: "llama-b13708-bin-win-vulkan-x64.zip",
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b13708/llama-b13708-bin-win-vulkan-x64.zip",
    bytes: 31_191_924,
    sha256: "0a3da03bb171c3e587044b727765617c1822f0198318dd86b9f4476a761bb680",
};

/// The first one is what JARVIS is made for.
pub const MODELS: [Item; 4] = [
    Item {
        id: "lfm3-1.7b",
        name: "LFM 3 1.7B",
        about: "Quick, and what JARVIS is made for",
        licence: "LFM 1.0",
        source: "LiquidAI on Hugging Face",
        file: "LFM3-1.7B-Q4_K_M.gguf",
        url: "https://huggingface.co/LiquidAI/LFM3-1.7B-GGUF/resolve/cd0c74c575b5c416f3011b5b4c298077f26ca8c2/LFM3-1.7B-Q4_K_M.gguf",
        bytes: 1_099_627_808,
        sha256: "3793e1e6e2266919d6e015287221b41100175a98eddaba92e111aed3b05c93c4",
    },
    Item {
        id: "qwen3-1.7b",
        name: "Qwen3 1.7B",
        about: "About as big, from another maker",
        licence: "Apache 2.0",
        source: "unsloth on Hugging Face",
        file: "Qwen3-1.7B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/d7f544eead698dbd1f15126ef60b45a1e1933222/Qwen3-1.7B-Q4_K_M.gguf",
        bytes: 1_107_409_472,
        sha256: "b139949c5bd74937ad8ed8c8cf3d9ffb1e99c866c823204dc42c0d91fa181897",
    },
    Item {
        id: "granite-4.0-1b",
        name: "Granite 4.0 1B",
        about: "A little smaller, from IBM",
        licence: "Apache 2.0",
        source: "ibm-granite on Hugging Face",
        file: "granite-4.0-1b-Q4_K_M.gguf",
        url: "https://huggingface.co/ibm-granite/granite-4.0-1b-GGUF/resolve/638f3dd95f5183fadecdc7b57064b5f7eb6f8b87/granite-4.0-1b-Q4_K_M.gguf",
        bytes: 1_023_645_440,
        sha256: "22ec0f9cc99a90185312de3c882c84e7bd6789bdd050389844380a01a831d7f1",
    },
    Item {
        id: "qwen3-0.6b",
        name: "Qwen3 0.6B",
        about: "The smallest, and wrong more often",
        licence: "Apache 2.0",
        source: "unsloth on Hugging Face",
        file: "Qwen3-0.6B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3-0.6B-GGUF/resolve/50968a4468ef4233ed78cd7c3de230dd1d61a56b/Qwen3-0.6B-Q4_K_M.gguf",
        bytes: 396_705_472,
        sha256: "ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a",
    },
];

/// The model with this id, or the usual one.
pub fn model(id: &str) -> &'static Item {
    MODELS.iter().find(|it| it.id == id).unwrap_or(&MODELS[0])
}

/// What JARVIS can hear with, all run by `services/voice-transcribe`. The first
/// one is the usual one.
pub const SPEECH: [Item; 4] = [
Item {
    id: "cohere-nano",
    name: "Cohere Transcribe 2 Nano",
    about: "Good and quick",
    licence: "Apache 2.0",
    source: "handy-computer",
    file: "cohere-transcribe-2.0-nano-Q8_0.gguf",
    url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q8_0.gguf",
    bytes: 527_797_280,
    sha256: "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89",
},
Item {
    id: "cohere-transcribe-2",
    name: "Cohere Transcribe 2",
    about: "Most accurate. Takes 2.4 GB of memory",
    licence: "Apache 2.0",
    source: "handy-computer",
    file: "cohere-transcribe-2.0-Q8_0.gguf",
    url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q8_0.gguf",
    bytes: 2_352_361_856,
    sha256: "5541edf296d1c2eac72aa299d653ad750dc1161c8986e1a3df560c3f1507d9ca",
},
Item {
    id: "qwen3-asr-1.7b",
    name: "Qwen3-ASR 1.7B",
    about: "As accurate, slower, 2.5 GB of memory",
    licence: "Apache 2.0",
    source: "handy-computer",
    file: "Qwen3-ASR-1.7B-Q8_0.gguf",
    url: "https://huggingface.co/handy-computer/Qwen3-ASR-1.7B-gguf/resolve/0e0a596e3959c3f3f2ab7d443a5b6f0f4a4bba6f/Qwen3-ASR-1.7B-Q8_0.gguf",
    bytes: 2_185_030_624,
    sha256: "9a0d81792dfea2d5f278b8a63deb3ea6e02139ce42c2301f32ea19c4f77526b7",
},
Item {
    id: "parakeet-ultra",
    name: "Parakeet Ultra",
    about: "Quick. For English, not for French",
    licence: "CC BY 4.0",
    source: "handy-computer",
    file: "parakeet-ultra-Q8_0.gguf",
    url: "https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/a1539be1b849ea7463b88343e5277b373d0c4ea9/parakeet-ultra-Q8_0.gguf",
    bytes: 740_363_168,
    sha256: "007a59761e9258779f189df396b50d12b83bb5b79e66df4b955c230d2f2a0a59",
},
];

/// The models in [`SPEECH`] invent sentences on silence without it.
pub const VOICE_DETECTOR: Item = Item {
    id: "silero-vad-v6.2",
    name: "Silero voice detector",
    about: "Tells speech from silence",
    licence: "MIT",
    source: "handy-computer",
    file: "silero-vad-v6.2-F32.gguf",
    url: "https://huggingface.co/handy-computer/silero-vad-v6.2-gguf/resolve/a9b2d61c20ae4ddf3644edb34969e8185a485448/silero-vad-v6.2-F32.gguf",
    bytes: 1_241_056,
    sha256: "0d871a800c420fdd5d1b17a3aea4296d1c39608f0ff4a9295eb76457eb1c88e6",
};

/// None for TinyASR, which has no download.
pub fn speech(id: &str) -> Option<&'static Item> {
    SPEECH.iter().find(|it| it.id == id)
}

/// How far a download is, and the wish to stop it. Shared with its thread.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub stop: AtomicBool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// The person stopped it. What came is kept.
    Stopped,
    Because(String),
}

impl From<String> for Failed {
    fn from(why: String) -> Self {
        Self::Because(why)
    }
}

/// The folder with all of them.
pub struct Shelf(PathBuf);

impl Shelf {
    pub fn at(folder: impl Into<PathBuf>) -> Self {
        Self(folder.into())
    }

    /// This user's own, `%LOCALAPPDATA%\LyfeOS\AI`.
    pub fn open() -> Option<Self> {
        let local = std::env::var_os("LOCALAPPDATA").filter(|it| !it.is_empty())?;
        Some(Self::at(Path::new(&local).join("LyfeOS/AI")))
    }

    pub fn folder(&self) -> &Path {
        &self.0
    }

    /// Where it is once it is here: the model, or the engine's `llama-server`.
    pub fn find(&self, item: &Item) -> Option<PathBuf> {
        // The engine's folder gets its name after everything is in it, and a
        // model its name after the checksum was right.
        let path = if item.is_engine() {
            self.0.join(item.id).join("llama-server.exe")
        } else {
            self.0.join(item.file)
        };
        path.is_file().then_some(path)
    }

    fn part(&self, item: &Item) -> PathBuf {
        self.0.join(format!("{}.part", item.file))
    }

    /// Bytes of a download that stopped halfway.
    pub fn begun(&self, item: &Item) -> u64 {
        fs::metadata(self.part(item)).map_or(0, |file| file.len())
    }

    /// Gets the file, or the rest of it. Blocks, so give it a thread.
    pub fn download(&self, item: &Item, progress: &Progress) -> Result<PathBuf, Failed> {
        if let Some(here) = self.find(item) {
            return Ok(here);
        }
        let disk = |error: io::Error| match error.kind() {
            io::ErrorKind::StorageFull => "The disk is full. What came is kept.".to_owned(),
            _ => format!("Windows could not save it: {error}"),
        };
        fs::create_dir_all(&self.0).map_err(disk)?;
        let part = self.part(item);
        let mut begun = self.begun(item);
        if begun > item.bytes {
            fs::remove_file(&part).map_err(disk)?;
            begun = 0;
        }
        let unpacked = if item.is_engine() {
            UNPACKED * item.bytes
        } else {
            0
        };
        let needs = item.bytes - begun + unpacked + SPARE;
        let free = fs2::available_space(&self.0).map_err(disk)?;
        if free < needs {
            return Err(format!("It needs {} free, and {} are.", size(needs), size(free)).into());
        }
        progress.done.store(begun, Ordering::Relaxed);
        if begun < item.bytes {
            fetch(item, &part, begun, progress)?;
        }
        if checksum(&part, progress)? != item.sha256 {
            fs::remove_file(&part).map_err(disk)?;
            let words = "The file is not the one LyfeOS knows, so it was deleted. Try again.";
            return Err(words.to_owned().into());
        }
        if item.is_engine() {
            self.unpack(item, &part).map_err(disk)?;
            fs::remove_file(&part).map_err(disk)?;
        } else {
            fs::rename(&part, self.0.join(item.file)).map_err(disk)?;
        }
        let gone = || "It came, but is gone again. An antivirus may have removed it.".to_owned();
        self.find(item).ok_or_else(|| gone().into())
    }

    /// The files lie flat in the archive. Anything with a folder is not ours.
    fn unpack(&self, item: &Item, archive: &Path) -> io::Result<()> {
        let staging = self.0.join(format!("{}.new", item.id));
        remove(&staging)?;
        fs::create_dir_all(&staging)?;
        let mut archive = zip::ZipArchive::new(File::open(archive)?).map_err(io::Error::other)?;
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).map_err(io::Error::other)?;
            let name = file.name().map_err(io::Error::other)?.into_owned();
            let plain = !name.contains(['/', '\\', ':']) && !name.starts_with('.');
            if !plain || file.is_dir() {
                return Err(io::Error::other(format!("unexpected file {name:?}")));
            }
            io::copy(&mut file, &mut File::create_new(staging.join(name))?)?;
        }
        let place = self.0.join(item.id);
        remove(&place)?;
        fs::rename(staging, place)
    }

    /// Deletes it, and what a stopped download left.
    pub fn remove(&self, item: &Item) -> Result<(), String> {
        let mut paths = vec![self.part(item)];
        if item.is_engine() {
            paths.push(self.0.join(item.id));
            paths.push(self.0.join(format!("{}.new", item.id)));
        } else {
            paths.push(self.0.join(item.file));
        }
        for path in paths {
            remove(&path).map_err(|error| match error.kind() {
                io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy => {
                    "JARVIS uses it now. Close JARVIS first.".to_owned()
                }
                _ => format!("Windows could not delete it: {error}"),
            })?;
        }
        Ok(())
    }
}

/// Deletes a file or a folder. Nothing there is fine too.
fn remove(path: &Path) -> io::Result<()> {
    let gone = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match gone {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Adds what is missing to `part`.
fn fetch(item: &Item, part: &Path, begun: u64, progress: &Progress) -> Result<(), Failed> {
    let agent = ureq::AgentBuilder::new()
        .https_only(item.url.starts_with("https://"))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build();
    let mut request = agent.get(item.url).set("User-Agent", "LyfeOS");
    if begun > 0 {
        request = request.set("Range", &format!("bytes={begun}-"));
    }
    let reply = request.call().map_err(|error| match error {
        ureq::Error::Status(429, _) => {
            "Too many people download now. Try again in a few minutes.".to_owned()
        }
        ureq::Error::Status(code, _) => format!("The server answered {code}. Try again later."),
        ureq::Error::Transport(_) => "No connection. Check the internet, then go on.".to_owned(),
    })?;
    // Without 206 the server starts at the beginning, so we do too.
    let goes_on = begun > 0 && reply.status() == 206;
    let mut got = if goes_on { begun } else { 0 };
    let save = |error: io::Error| match error.kind() {
        io::ErrorKind::StorageFull => "The disk is full. What came is kept.".to_owned(),
        _ => format!("Windows could not save it: {error}"),
    };
    let mut open = OpenOptions::new();
    let mut file = if goes_on {
        open.append(true).open(part)
    } else {
        open.write(true).create(true).truncate(true).open(part)
    }
    .map_err(save)?;
    let mut from = reply.into_reader();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        if progress.stop.load(Ordering::Relaxed) {
            return Err(Failed::Stopped);
        }
        let lost = |_| "The connection broke. What came is kept.".to_owned();
        let read = from.read(&mut buffer).map_err(lost)?;
        if read == 0 {
            break;
        }
        got += read as u64;
        if got > item.bytes {
            // The checksum could never be right.
            break;
        }
        file.write_all(&buffer[..read]).map_err(save)?;
        progress.done.store(got, Ordering::Relaxed);
    }
    if got < item.bytes {
        return Err("The connection broke. What came is kept.".to_owned().into());
    }
    Ok(())
}

fn checksum(path: &Path, progress: &Progress) -> Result<String, Failed> {
    let unread = |error| format!("Windows could not read it again: {error}");
    let mut file = File::open(path).map_err(unread)?;
    let mut sum = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        if progress.stop.load(Ordering::Relaxed) {
            return Err(Failed::Stopped);
        }
        match file.read(&mut buffer).map_err(unread)? {
            0 => return Ok(format!("{:x}", sum.finalize())),
            read => sum.update(&buffer[..read]),
        }
    }
}

/// As download pages write it.
pub fn size(bytes: u64) -> String {
    match bytes as f64 {
        many if many >= 1e9 => format!("{:.1} GB", many / 1e9),
        some => format!("{:.0} MB", some / 1e6),
    }
}
