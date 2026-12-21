//! `pack`: builds the LyfeOS pack folder on the build machine.
//!
//!   pack keygen <secret-file>
//!   pack add <secret-file> <pack-dir> <app> <version> <payload-dir> [--url-base https://...]
//!
//! Layout (docs/setup/PACK.md): `<pack>/setup.exe` plus, per app,
//! `<pack>/<app>/release.json` (signed `app-release-v1`) and
//! `<pack>/<app>/payload/...`. Never commit the secret file or the pack.

use ed25519_dalek::{Signer, SigningKey};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use updater_core::{verify_release, ReleaseFile, ReleaseManifest, SignedRelease, MANIFEST_FORMAT};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("keygen") if args.len() == 2 => keygen(Path::new(&args[1])),
        Some("add") if args.len() == 6 || (args.len() == 8 && args[6] == "--url-base") => add(
            Path::new(&args[1]),
            Path::new(&args[2]),
            &args[3],
            &args[4],
            Path::new(&args[5]),
            args.get(7).map_or("https://updates.invalid", String::as_str),
        )
        .map(|n| println!("{}: {n} files signed and copied", args[3])),
        _ => Err("usage: pack keygen <secret-file> | pack add <secret-file> <pack-dir> <app> <version> <payload-dir> [--url-base https://...]".into()),
    };
    if let Err(e) = result {
        eprintln!("pack: {e}");
        std::process::exit(1);
    }
}

fn keygen(secret: &Path) -> Result<(), String> {
    if secret.exists() {
        return Err(format!(
            "{} already exists; not overwriting a key",
            secret.display()
        ));
    }
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    fs::write(secret, hex::encode(bytes)).map_err(|e| e.to_string())?;
    let public = hex::encode(SigningKey::from_bytes(&bytes).verifying_key().to_bytes());
    println!(
        "Secret key written to {} (keep it out of Git).",
        secret.display()
    );
    println!("Build setup.exe with: LYFEOS_RELEASE_KEY={public}");
    Ok(())
}

fn load_key(secret: &Path) -> Result<SigningKey, String> {
    let text = fs::read_to_string(secret).map_err(|e| format!("{}: {e}", secret.display()))?;
    let bytes: [u8; 32] = hex::decode(text.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or("the secret file must hold 64 hex digits")?;
    Ok(SigningKey::from_bytes(&bytes))
}

/// Every file under `dir` as a sorted `/`-separated relative path.
fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|n| format!("{n:?}: file names must be Unicode"))?;
        let rel = format!("{prefix}{name}");
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            walk(&entry.path(), &format!("{rel}/"), out)?;
        } else if kind.is_file() {
            out.push((rel, entry.path()));
        } else {
            return Err(format!("{rel}: links are not allowed in a payload"));
        }
    }
    Ok(())
}

/// Signs `payload` as `app` `version` and copies it into the pack.
fn add(
    secret: &Path,
    pack: &Path,
    app: &str,
    version: &str,
    payload: &Path,
    url_base: &str,
) -> Result<usize, String> {
    let key = load_key(secret)?;
    let out = pack.join(app);
    if out.exists() {
        return Err(format!(
            "{} already exists; start from an empty pack folder",
            out.display()
        ));
    }
    let mut files = Vec::new();
    walk(payload, "", &mut files)?;
    files.sort();
    let mut entries = Vec::new();
    for (rel, path) in &files {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        entries.push(ReleaseFile {
            path: rel.clone(),
            url: format!("{}/{app}/{version}/{rel}", url_base.trim_end_matches('/')),
            size: bytes.len() as u64,
            sha256: hex::encode(Sha256::digest(&bytes)),
        });
    }
    let manifest = ReleaseManifest {
        format: MANIFEST_FORMAT.to_owned(),
        application: app.to_owned(),
        version: semver::Version::parse(version).map_err(|e| format!("version: {e}"))?,
        files: entries,
    };
    let canonical = serde_json::to_vec(&manifest).map_err(|e| e.to_string())?;
    let signature = hex::encode(key.sign(&canonical).to_bytes());
    let envelope = serde_json::to_vec(&SignedRelease {
        manifest,
        signature,
    })
    .map_err(|e| e.to_string())?;
    // Check with the Updater's own rules before writing anything.
    verify_release(&envelope, &key.verifying_key(), app).map_err(|e| e.to_string())?;

    for (rel, path) in &files {
        let to = out.join("payload").join(rel);
        fs::create_dir_all(to.parent().expect("has parent")).map_err(|e| e.to_string())?;
        fs::copy(path, &to).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    fs::write(out.join("release.json"), &envelope).map_err(|e| e.to_string())?;
    if app == "setup" {
        // The pack's front door: double-click setup.exe at the top.
        let exe = payload.join("bin").join("setup.exe");
        if exe.is_file() {
            fs::copy(&exe, pack.join("setup.exe")).map_err(|e| e.to_string())?;
        }
    }
    Ok(files.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_a_payload_the_updater_accepts() {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("key.txt");
        keygen(&secret).unwrap();
        assert!(keygen(&secret).is_err(), "never overwrites a key");
        let payload = dir.path().join("in");
        fs::create_dir_all(payload.join("bin")).unwrap();
        fs::write(payload.join("bin/setup.exe"), b"exe").unwrap();
        fs::write(payload.join("catalogue.json"), b"{}").unwrap();
        let pack = dir.path().join("pack");
        assert_eq!(
            add(
                &secret,
                &pack,
                "setup",
                "1.2.0",
                &payload,
                "https://updates.invalid"
            )
            .unwrap(),
            2
        );
        let envelope = fs::read(pack.join("setup/release.json")).unwrap();
        let key = load_key(&secret).unwrap().verifying_key();
        let verified = verify_release(&envelope, &key, "setup").unwrap();
        assert_eq!(verified.manifest().files[0].path, "bin/setup.exe");
        assert_eq!(fs::read(pack.join("setup.exe")).unwrap(), b"exe");
        assert_eq!(
            fs::read(pack.join("setup/payload/catalogue.json")).unwrap(),
            b"{}"
        );
        assert!(add(
            &secret,
            &pack,
            "setup",
            "1.2.0",
            &payload,
            "https://updates.invalid"
        )
        .is_err());
    }
}
