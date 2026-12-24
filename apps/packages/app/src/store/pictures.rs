//! Icons and screenshots. WinGet has none, so they come from the list that
//! people of the free app UniGetUI (MIT) put together: addresses, no files.

use std::collections::HashMap;

pub const ADDRESS: &str =
    "https://raw.githubusercontent.com/Devolutions/UniGetUI/main/WebBasedData/screenshot-database-v2.json";

/// Icons that the list lacks, or has under an address that is gone: from the
/// makers' own pages.
const MORE: &[(&str, &str)] = &[
    (
        "Brave.Brave",
        "https://avatars.githubusercontent.com/u/12301619?v=4&s=160",
    ),
    (
        "GOG.Galaxy",
        "https://avatars.githubusercontent.com/u/6595318?v=4&s=160",
    ),
    (
        "GodotEngine.GodotEngine",
        "https://avatars.githubusercontent.com/u/6318500?v=4&s=160",
    ),
    (
        "ShareX.ShareX",
        "https://avatars.githubusercontent.com/u/5548736?v=4&s=160",
    ),
    (
        "Anthropic.Claude",
        "https://avatars.githubusercontent.com/u/76263028?v=4&s=160",
    ),
    (
        "VideoLAN.VLC",
        "https://avatars.githubusercontent.com/u/1389585?v=4&s=160",
    ),
    (
        "KDE.Krita",
        "https://raw.githubusercontent.com/KDE/krita/master/krita/pics/branding/default/256-apps-krita.png",
    ),
    (
        "Canva.Canva",
        "https://static.canva.com/static/images/android-192x192-2.png",
    ),
    (
        "Figma.Figma",
        "https://static.figma.com/app/icon/1/icon-192.png",
    ),
    (
        "Docker.DockerDesktop",
        "https://avatars.githubusercontent.com/u/5429470?v=4&s=160",
    ),
    (
        "ElectronicArts.EADesktop",
        "https://avatars.githubusercontent.com/u/1637638?v=4&s=160",
    ),
    (
        "Anki.Anki",
        "https://avatars.githubusercontent.com/u/42564322?v=4&s=160",
    ),
    (
        "Notion.Notion",
        "https://avatars.githubusercontent.com/u/4792552?v=4&s=160",
    ),
    (
        "Musescore.Musescore",
        "https://avatars.githubusercontent.com/u/380563?v=4&s=160",
    ),
    (
        "Joplin.Joplin",
        "https://raw.githubusercontent.com/laurent22/joplin/dev/Assets/LinuxIcons/256x256.png",
    ),
    (
        "ppy.osu",
        "https://raw.githubusercontent.com/ppy/osu/master/assets/lazer.png",
    ),
    (
        "Git.Git",
        "https://avatars.githubusercontent.com/u/18133?v=4&s=160",
    ),
    (
        "Anthropic.ClaudeCode",
        "https://avatars.githubusercontent.com/u/76263028?v=4&s=160",
    ),
    (
        "OpenAI.Codex",
        "https://avatars.githubusercontent.com/u/14957082?v=4&s=160",
    ),
    (
        "MistralAI.MistralVibe",
        "https://avatars.githubusercontent.com/u/132372032?v=4&s=160",
    ),
    (
        "Microsoft.DotNet.SDK.10",
        "https://avatars.githubusercontent.com/u/9141961?v=4&s=160",
    ),
    (
        "Unity.UnityHub",
        "https://avatars.githubusercontent.com/u/426196?v=4&s=160",
    ),
    (
        "Anysphere.Cursor",
        "https://avatars.githubusercontent.com/u/126759922?v=4&s=160",
    ),
    (
        "GitHub.cli",
        "https://avatars.githubusercontent.com/u/9919?v=4&s=160",
    ),
];

#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct Pictures {
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub images: Vec<String>,
}

#[derive(Default, serde::Deserialize)]
pub struct Album {
    icons_and_screenshots: HashMap<String, Pictures>,
}

impl Album {
    pub fn parse(json: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(json).map_err(|_| "The list of icons is damaged.".into())
    }

    /// The list names an app without its maker: `Mozilla.Firefox` is
    /// `firefox`. A few that need it have their whole name.
    pub fn of(&self, id: &str) -> Option<&Pictures> {
        let whole = self.icons_and_screenshots.get(&format!("Winget.{id}"));
        let short = || {
            let (_, name) = id.split_once('.')?;
            let name = name.to_lowercase().replace(['.', '_', ' ', '/'], "-");
            self.icons_and_screenshots.get(&name)
        };
        whole.or_else(short)
    }

    pub fn icon(&self, id: &str) -> Option<String> {
        if let Some((_, icon)) = MORE.iter().find(|(other, _)| *other == id) {
            return Some((*icon).into());
        }
        let icon = &self.of(id)?.icon;
        icon.starts_with("https://").then(|| served(icon))
    }

    pub fn screens(&self, id: &str) -> Vec<&str> {
        let screens = self.of(id).into_iter().flat_map(|found| &found.images);
        let screens = screens.map(String::as_str);
        screens.filter(|url| url.starts_with("https://")).collect()
    }
}

/// Wikipedia makes its pictures in a few widths only; the list has others.
fn served(address: &str) -> String {
    let small = address.starts_with("https://upload.wikimedia.org/") && address.contains("/thumb/");
    let parts = address.rsplit_once('/').filter(|_| small);
    if let Some((folder, (width, name))) =
        parts.and_then(|(folder, file)| Some((folder, file.split_once("px-")?)))
    {
        let before = width.trim_end_matches(|c: char| c.is_ascii_digit());
        return format!("{folder}/{before}250px-{name}");
    }
    address.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_an_app_by_either_name() {
        let album = Album::parse(
            br#"{"package_count": {}, "icons_and_screenshots": {
            "firefox-esr": {"icon": "https://a/1.png", "images": ["https://a/2.png", "ftp://no"]},
            "Winget.Some.App": {"icon": "", "images": []}, "app": {"icon": "https://a/3.png", "images": []}}}"#,
        )
        .unwrap();
        assert_eq!(
            album.icon("Mozilla.Firefox.ESR"),
            Some("https://a/1.png".into())
        );
        assert_eq!(album.screens("Mozilla.Firefox.ESR"), ["https://a/2.png"]);
        assert_eq!(
            served("https://upload.wikimedia.org/a/thumb/8/S.svg/langfr-800px-S.svg.png"),
            "https://upload.wikimedia.org/a/thumb/8/S.svg/langfr-250px-S.svg.png"
        );
        assert_eq!(album.icon("Some.App"), None);
        assert_eq!(album.icon("Other.App"), Some("https://a/3.png".into()));
    }
}
