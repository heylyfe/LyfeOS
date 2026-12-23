//! Projects on GitHub and the files they offer, from GitHub's open API. It
//! needs no account, and answers 10 searches a minute and 60 questions an hour.

use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repo {
    /// `owner/name`.
    pub full: String,
    pub about: String,
    pub stars: u64,
    /// The address of its owner's picture.
    pub picture: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub name: String,
    pub address: String,
    pub size: u64,
    /// SHA-256, when GitHub knows it.
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub version: String,
    /// The ones for Windows, the best one first.
    pub files: Vec<File>,
}

impl Repo {
    pub fn name(&self) -> &str {
        self.full
            .split_once('/')
            .map_or(&self.full, |(_, name)| name)
    }

    pub fn owner(&self) -> &str {
        self.full.split_once('/').map_or("", |(owner, _)| owner)
    }

    /// What it is for, in our words if it is one of our picks.
    pub fn words(&self) -> Option<&'static str> {
        let found = PICKS.iter().find(|(pick, _)| *pick == self.full);
        found.map(|(_, words)| *words)
    }

    pub fn page(&self) -> String {
        format!("https://github.com/{}", self.full)
    }

    pub fn answer(&self) -> String {
        format!("https://api.github.com/repos/{}", self.full)
    }

    /// More than the newest one: that may be a test version.
    pub fn releases(&self) -> String {
        format!("{}/releases?per_page=10", self.answer())
    }

    fn read(json: &Value) -> Option<Self> {
        let picture = json["owner"]["avatar_url"].as_str().unwrap_or_default();
        let ours = picture.starts_with("https://avatars.githubusercontent.com/");
        Some(Self {
            full: named(json["full_name"].as_str()?)?,
            about: words(json["description"].as_str().unwrap_or_default()),
            stars: json["stargazers_count"].as_u64().unwrap_or_default(),
            picture: if ours {
                format!("{picture}&s=160")
            } else {
                String::new()
            },
        })
    }

    pub fn parse(json: &[u8]) -> Option<Self> {
        Self::read(&serde_json::from_slice(json).ok()?)
    }

    pub fn parse_list(json: &[u8]) -> Option<Vec<Self>> {
        let json: Value = serde_json::from_slice(json).ok()?;
        let items = json["items"].as_array()?;
        Some(items.iter().filter_map(Self::read).collect())
    }
}

/// Without the little pictures, which Windows' plain text cannot draw.
fn words(text: &str) -> String {
    let picture =
        |c: char| matches!(c, '\u{200d}' | '\u{2600}'..='\u{27bf}' | '\u{fe0f}' | '\u{1f000}'..);
    let text: Vec<&str> = text
        .split(picture)
        .flat_map(str::split_whitespace)
        .collect();
    text.join(" ")
}

/// `owner/name`, when it is one.
fn named(text: &str) -> Option<String> {
    let (owner, name) = text.split_once('/')?;
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (plain(owner) && plain(name)).then(|| text.to_string())
}

/// The project a pasted link is about.
pub fn linked(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text.strip_prefix("https://").unwrap_or(text);
    let text = text.strip_prefix("www.").unwrap_or(text);
    let path = text.strip_prefix("github.com/")?;
    let mut parts = path.split(['/', '?', '#']);
    let (owner, name) = (parts.next()?, parts.next()?);
    named(&format!(
        "{owner}/{}",
        name.strip_suffix(".git").unwrap_or(name)
    ))
}

/// What stands there before anyone searches. Picked by hand: the most starred
/// projects for Windows include tools that break its licence or its safety.
const PICKS: &[(&str, &str)] = &[
    ("microsoft/PowerToys", "Extras for Windows"),
    ("localsend/localsend", "Send files to your phone"),
    ("mifi/lossless-cut", "Cut videos without loss"),
    ("upscayl/upscayl", "Make small pictures sharp"),
    ("files-community/Files", "A nicer file explorer"),
    ("ShareX/ShareX", "Screenshots and clips"),
    ("marktext/marktext", "Write in Markdown"),
    ("PrismLauncher/PrismLauncher", "Minecraft with mods"),
    ("jgraph/drawio-desktop", "Draw diagrams"),
    ("HandBrake/HandBrake", "Make videos smaller"),
    ("keepassxreboot/keepassxc", "Passwords, kept offline"),
    ("laurent22/joplin", "Notes on every device"),
    ("hluk/CopyQ", "Remembers what you copy"),
    ("obsproject/obs-studio", "Record and stream"),
];

/// The question for `words`, or for our picks.
pub fn search(words: &str) -> String {
    let (query, sort) = if words.is_empty() {
        let picks = PICKS.iter().map(|(pick, _)| format!("repo:{pick}"));
        (picks.collect::<Vec<_>>().join(" "), "&sort=stars")
    } else {
        (words.to_string(), "")
    };
    let mut escaped = String::new();
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() {
            escaped.push(byte.into());
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("https://api.github.com/search/repositories?per_page=30&q={escaped}{sort}")
}

impl Release {
    /// The newest finished version, or the newest test version if there is
    /// nothing else.
    pub fn parse(json: &[u8]) -> Option<Self> {
        let json: Value = serde_json::from_slice(json).ok()?;
        let all: Vec<&Value> = json
            .as_array()?
            .iter()
            .filter(|one| one["draft"] != true)
            .collect();
        let read = |release: &Value| {
            let assets = release["assets"].as_array().into_iter().flatten();
            let mut files: Vec<(i32, File)> = assets
                .filter_map(|asset| {
                    let name = asset["name"].as_str()?.to_string();
                    let address = asset["browser_download_url"].as_str()?.to_string();
                    let digest = asset["digest"].as_str();
                    let file = File {
                        size: asset["size"].as_u64().unwrap_or_default(),
                        sha256: digest
                            .and_then(|digest| digest.strip_prefix("sha256:"))
                            .map(str::to_lowercase),
                        name,
                        address,
                    };
                    let ours = file.address.starts_with("https://github.com/");
                    Some((fit(&file.name).filter(|_| ours)?, file))
                })
                .collect();
            files.sort_by_key(|(fit, _)| -fit);
            Self {
                version: release["tag_name"].as_str().unwrap_or_default().into(),
                files: files.into_iter().map(|(_, file)| file).collect(),
            }
        };
        let finished = all.iter().filter(|one| one["prerelease"] != true);
        let order = finished.chain(&all).map(|release| read(release));
        let mut order = order.peekable();
        let first = order.peek().cloned().unwrap_or_default();
        Some(order.find(|one| !one.files.is_empty()).unwrap_or(first))
    }
}

/// How well a file fits a normal Windows PC. `None` when it does not.
fn fit(name: &str) -> Option<i32> {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    let other = [
        "linux", "mac", "darwin", "osx", "android", "ubuntu", "debian", "freebsd", "source",
        "symbols", "pdb", "debug",
    ];
    if has(&other) {
        return None;
    }
    let end = name.rsplit_once('.')?.1;
    let mut fit = match end {
        "exe" => 40,
        "msi" => 38,
        "msix" | "msixbundle" | "appinstaller" => 30,
        "zip" | "7z" if has(&["win", "x64", "portable"]) => 20,
        _ => return None,
    };
    if has(&["setup", "install"]) {
        fit += 6;
    }
    if has(&["x64", "x86_64", "amd64", "win64"]) {
        fit += 4;
    }
    if has(&["arm64", "aarch64", "arm"]) {
        fit -= 30;
    } else if has(&["ia32", "win32", "x86.", "32bit", "32-bit", "i686", "i386"]) {
        fit -= 8;
    }
    Some(fit)
}

/// `name` as a file of its own, whatever a project calls it.
pub fn safe_name(name: &str) -> String {
    let bad = |c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c);
    let name = name.replace(bad, "_");
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let base = name.split('.').next().unwrap_or_default().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str())
        || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")));
    if name.is_empty() || device {
        return format!("download-{name}");
    }
    name.to_string()
}

/// `12.4k`, as GitHub writes it.
pub fn stars(count: u64) -> String {
    match count {
        0..1000 => count.to_string(),
        1000..100_000 => format!("{:.1}k", count as f64 / 1000.0),
        _ => format!("{}k", count / 1000),
    }
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} KB", bytes.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{:.0} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_link_is_a_project() {
        let find = |text| linked(text).unwrap_or_default();
        assert_eq!(
            find("https://github.com/mifi/lossless-cut/releases/latest"),
            "mifi/lossless-cut"
        );
        assert_eq!(find(" github.com/a/b.git "), "a/b");
        for other in [
            "lossless cut",
            "https://github.com/a",
            "https://github.com/../b",
            "https://evil.com/github.com/a/b",
        ] {
            assert_eq!(linked(other), None, "{other}");
        }
        assert_eq!(words("\u{1f680} Fast \u{2728} app"), "Fast app");
        assert!(search("a&b c").ends_with("q=a%26b%20c"));
    }

    #[test]
    fn the_best_file_for_windows_is_first() {
        let asset = |name: &str| {
            serde_json::json!({"name": name, "size": 5, "digest": "sha256:AB",
                "browser_download_url": format!("https://github.com/a/b/{name}")})
        };
        let names = [
            "app-arm64.exe",
            "app-darwin.zip",
            "app-win-x64.zip",
            "app.exe.sha256",
            "app-ia32.exe",
            "app-setup-x64.exe",
            "app.msi",
            "app-x64.AppImage",
        ];
        let assets: Vec<_> = names.map(asset).into();
        let json = serde_json::json!([
            {"tag_name": "v3-beta", "prerelease": true, "assets": assets},
            {"tag_name": "v2", "assets": []},
            {"tag_name": "v1", "assets": assets},
        ]);
        let release = Release::parse(json.to_string().as_bytes()).unwrap();
        assert_eq!(release.version, "v1");
        let files: Vec<_> = release.files.iter().map(|file| &*file.name).collect();
        assert_eq!(
            files,
            [
                "app-setup-x64.exe",
                "app.msi",
                "app-ia32.exe",
                "app-win-x64.zip",
                "app-arm64.exe"
            ]
        );
        assert_eq!(release.files[0].sha256.as_deref(), Some("ab"));
        let none = Release::parse(br#"[{"tag_name": "v2", "assets": []}]"#).unwrap();
        assert_eq!((none.version.as_str(), none.files.len()), ("v2", 0));
    }

    #[test]
    fn a_file_name_stays_one_file_name() {
        assert_eq!(safe_name(r"..\..\a:b.exe"), "_.._a_b.exe");
        assert_eq!(safe_name("nul.exe"), "download-nul.exe");
        assert_eq!(safe_name("..."), "download-");
    }
}
