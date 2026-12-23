//! What Backgrounds knows without Windows: which pictures there are, the
//! flower as a picture, and what to put back.

pub mod before;
pub mod paint;
pub mod rose;

use std::path::{Path, PathBuf};

/// The window has room for this many photos, and the flower.
/// shortcut: a twelfth photo is not shown; add scrolling when someone wants it.
pub const MOST: usize = 11;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub name: String,
    /// Who took it.
    pub by: Option<String>,
    /// `None` for the flower, which is drawn for the screen it goes on.
    pub file: Option<PathBuf>,
}

/// The photos in a folder, by name, then the flower. A file is called
/// `Name, Photographer.jpg` or `Name.jpg`.
pub fn pictures(folder: &Path) -> Vec<Picture> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<Picture> = files
        .map(|file| file.path())
        .filter(|path| {
            let kind = path.extension().unwrap_or_default().to_ascii_lowercase();
            ["jpg", "jpeg", "png"].iter().any(|k| kind == *k)
        })
        .filter_map(|path| {
            let stem = path.file_stem()?.to_str()?.to_owned();
            let (name, by) = match stem.split_once(", ") {
                Some((name, by)) => (name.to_owned(), Some(by.to_owned())),
                None => (stem, None),
            };
            Some(Picture {
                name,
                by,
                file: Some(path),
            })
        })
        .collect();
    all.sort_by_key(|picture| picture.name.to_lowercase());
    all.truncate(MOST);
    all.push(Picture {
        name: "Bloom".into(),
        by: None,
        file: None,
    });
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_are_listed_by_name_with_the_flower_last() {
        let folder = std::env::temp_dir().join(format!("backgrounds-list-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["Lake gate, Someone Else.jpg", "Bamboo.JPG", "notes.txt"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        let list = pictures(&folder);
        let words: Vec<_> = list.iter().map(|p| (&*p.name, p.by.as_deref())).collect();
        let lake = ("Lake gate", Some("Someone Else"));
        assert_eq!(words, [("Bamboo", None), lake, ("Bloom", None)]);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(pictures(&folder).len(), 1, "no folder leaves the flower");
    }
}
