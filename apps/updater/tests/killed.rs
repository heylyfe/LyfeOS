//! An update that ends in the middle, as when the PC loses power, leaves an app
//! that opens, and the next update works.

use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::{exit, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use updater_core::{
    verify_release, AtomicSwap, DownloadError, HealthCheck, InstallState, Layout, NoopReporter,
    OsAtomicSwap, ReleaseFile, ReleaseManifest, ReleaseSource, SignedRelease, UpdateEvent,
    UpdateReporter, UpdateStatus, Updater, MANIFEST_FORMAT,
};

const APP: &str = "example";
const URL: &str = "https://releases.test/manifest.json";
const KILLED: i32 = 9;
/// Counts down to the step where this process ends. Zero never comes.
static LEFT: AtomicUsize = AtomicUsize::new(0);

/// Ends without cleaning up: nothing that is in use gets dropped.
fn step() {
    if LEFT.load(Ordering::SeqCst) > 0 && LEFT.fetch_sub(1, Ordering::SeqCst) == 1 {
        exit(KILLED);
    }
}

fn key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

fn files(version: &str) -> Vec<(&'static str, Vec<u8>)> {
    let program = format!("program {version}").into_bytes();
    vec![("bin/app.exe", program), ("data/big.bin", vec![1; 300_000])]
}

fn release(version: &str) -> Vec<u8> {
    let manifest = ReleaseManifest {
        format: MANIFEST_FORMAT.into(),
        application: APP.into(),
        version: version.parse().unwrap(),
        files: files(version)
            .iter()
            .map(|(path, bytes)| ReleaseFile {
                path: (*path).into(),
                url: format!("https://releases.test/{version}/{path}"),
                size: bytes.len() as u64,
                sha256: hex::encode(Sha256::digest(bytes)),
            })
            .collect(),
    };
    let signature = key().sign(&serde_json::to_vec(&manifest).unwrap());
    serde_json::to_vec(&SignedRelease {
        manifest,
        signature: hex::encode(signature.to_bytes()),
    })
    .unwrap()
}

struct Source(&'static str);

impl ReleaseSource for Source {
    fn fetch(&mut self, url: &str, output: &mut dyn Write) -> Result<(), DownloadError> {
        step();
        if url == URL {
            return output.write_all(&release(self.0)).map_err(Into::into);
        }
        let files = files(self.0);
        let Some((_, bytes)) = files.iter().find(|(path, _)| url.ends_with(path)) else {
            return Err(DownloadError::new("not here"));
        };
        // Half of a file is on the disk.
        let (first, rest) = bytes.split_at(bytes.len() / 2);
        output.write_all(first)?;
        output.flush()?;
        step();
        output.write_all(rest).map_err(Into::into)
    }
}

struct Steps;

impl UpdateReporter for Steps {
    fn publish(&mut self, _: UpdateEvent) {
        step();
    }
}

impl AtomicSwap for Steps {
    fn replace(&self, replacement: &Path, target: &Path) -> io::Result<()> {
        step();
        OsAtomicSwap.replace(replacement, target)?;
        step();
        Ok(())
    }
}

impl HealthCheck for Steps {
    fn check(&self, _: &InstallState) -> Result<(), String> {
        step();
        Ok(())
    }
}

fn updater(root: &Path) -> Updater {
    let key = key().verifying_key();
    Updater::with_atomic_swap(Layout::new(root), key, APP, Arc::new(Steps))
        .with_health_check(Arc::new(Steps))
}

/// As Setup leaves an app.
fn install(root: &Path, version: &str) {
    let bytes = release(version);
    let verified = verify_release(&bytes, &key().verifying_key(), APP).unwrap();
    let folder = root.join("releases").join(verified.release_id());
    for (path, bytes) in files(version) {
        let path = folder.join("payload").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fs::write(folder.join("release.json"), bytes).unwrap();
    let current = serde_json::json!({"format": "app-current-v1", "release": verified.release_id()});
    fs::write(root.join("current.json"), current.to_string()).unwrap();
    fs::write(root.join("launch.json"), r#"{"exe":"bin/app.exe"}"#).unwrap();
}

/// What the Start menu opens.
fn opens(root: &Path) -> String {
    fs::read_to_string(setup_launcher::resolve(root).unwrap()).unwrap()
}

/// Not a test of its own: the other test starts it, to be ended halfway.
#[test]
fn one_update() {
    let Some(root) = std::env::var_os("UPDATER_TEST_ROOT") else {
        return;
    };
    let at = std::env::var("UPDATER_TEST_STEP").unwrap();
    LEFT.store(at.parse().unwrap(), Ordering::SeqCst);
    let report = updater(Path::new(&root)).update(&mut Source("2.0.0"), URL, &mut Steps);
    assert_eq!(report.status, UpdateStatus::Updated, "{}", report.message);
}

#[test]
fn an_update_that_ends_at_any_step_leaves_an_app_that_opens() {
    let mut old = 0;
    let mut new = 0;
    for at in 1.. {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        install(root, "1.0.0");
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["one_update", "--exact"])
            .env("UPDATER_TEST_ROOT", root)
            .env("UPDATER_TEST_STEP", at.to_string())
            .status()
            .unwrap();
        let version = updater(root).inspect().unwrap().version.to_string();
        assert_eq!(opens(root), format!("program {version}"), "step {at}");
        match version.as_str() {
            "1.0.0" => old += 1,
            _ => new += 1,
        }
        let next = updater(root).update(&mut Source("3.0.0"), URL, &mut NoopReporter);
        assert_eq!(next.status, UpdateStatus::Updated, "{at}: {}", next.message);
        assert_eq!(opens(root), "program 3.0.0", "step {at}");
        if status.success() {
            break;
        }
        assert_eq!(status.code(), Some(KILLED), "step {at}");
    }
    // Ended both before and after the switch.
    assert!(old >= 8 && new >= 3, "{old} times old, {new} times new");
}
