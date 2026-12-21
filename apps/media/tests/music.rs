mod common;

use common::{encoded_image, FakeBackend, TestFolder};
use image::ImageFormat;
use media::{
    CoverArt, LibraryBrowse, LoftyTagReader, MediaError, MediaSession, MusicLibrary, Result,
    TagReader, TrackTags,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct FakeTags {
    tags: HashMap<PathBuf, TrackTags>,
    covers: HashMap<PathBuf, CoverArt>,
}

impl TagReader for FakeTags {
    fn read_tags(&self, path: &Path) -> Result<TrackTags> {
        if path.to_string_lossy().contains("broken") {
            return Err(MediaError::new("injected tag failure"));
        }
        Ok(self.tags.get(path).cloned().unwrap_or_default())
    }

    fn read_cover(&self, path: &Path) -> Result<Option<CoverArt>> {
        Ok(self.covers.get(path).cloned())
    }
}

fn tags(title: &str, artist: &str, album: &str) -> TrackTags {
    TrackTags {
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
    }
}

#[test]
fn chosen_folders_scan_tags_browse_search_and_read_cover_on_demand() {
    let folder = TestFolder::new();
    let first = folder.write("a.mp3", b"first");
    let second = folder.write("b.flac", b"second");
    folder.write("broken.mp3", b"broken");
    folder.write("notes.txt", b"not audio");
    std::fs::create_dir(folder.path().join("nested")).unwrap();
    folder.write("nested/hidden.mp3", b"not scanned");
    let mut reader = FakeTags::default();
    reader
        .tags
        .insert(first.clone(), tags("Beta", "Artist A", "Album X"));
    reader
        .tags
        .insert(second.clone(), tags("Alpha", "Artist B", "Album X"));
    reader.covers.insert(
        first.clone(),
        CoverArt {
            mime_type: "image/png".to_string(),
            data: vec![1, 2, 3],
        },
    );
    let mut session = MediaSession::new(FakeBackend::default());
    assert!(session.music().is_empty());
    assert_eq!(session.add_music_folder(folder.path(), &reader).unwrap(), 2);
    assert_eq!(session.add_music_folder(folder.path(), &reader).unwrap(), 0);
    assert_eq!(session.music().folders().len(), 1);
    assert_eq!(session.music().warnings().len(), 1);

    let all = session.music_rows(LibraryBrowse::All, None, "");
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].label, "Alpha");
    assert_eq!(all[1].label, "Beta");
    let artists = session.music_rows(LibraryBrowse::Artists, None, "");
    assert_eq!(artists.len(), 2);
    assert!(artists.iter().all(|row| row.track.is_none()));
    let filtered = session.music_rows(LibraryBrowse::Artists, Some("Artist A"), "");
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].label, "Beta");
    let albums = session.music_rows(LibraryBrowse::Albums, None, "");
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].detail, "2 tracks");
    assert_eq!(
        session
            .music_rows(LibraryBrowse::Albums, Some("Album X"), "")
            .len(),
        2
    );
    assert_eq!(
        session.music_rows(LibraryBrowse::All, None, "alpha").len(),
        1
    );
    assert_eq!(
        session
            .music_rows(LibraryBrowse::All, None, "ARTIST B")
            .len(),
        1
    );
    let artist_match = session.music_rows(LibraryBrowse::Artists, None, "alpha");
    assert_eq!(artist_match.len(), 1);
    assert_eq!(artist_match[0].label, "Artist B");
    let album_match = session.music_rows(LibraryBrowse::Albums, None, "b.flac");
    assert_eq!(album_match.len(), 1);
    assert_eq!(album_match[0].label, "Album X");

    let cover = session.music().cover(0, &reader).unwrap().unwrap();
    assert_eq!(cover.mime_type, "image/png");
    assert_eq!(cover.data, vec![1, 2, 3]);

    std::fs::create_dir(folder.path().join("case")).unwrap();
    let first = folder.write("case/a.mp3", b"first");
    let second = folder.write("case/b.mp3", b"second");
    let mut case_reader = FakeTags::default();
    case_reader
        .tags
        .insert(first, tags("First", "Mixed Artist", "Mixed Album"));
    case_reader
        .tags
        .insert(second, tags("Second", "mixed artist", "mixed album"));
    let mut library = MusicLibrary::default();
    library
        .add_folder(&folder.path().join("case"), &case_reader)
        .unwrap();
    for browse in [LibraryBrowse::Artists, LibraryBrowse::Albums] {
        let groups = library.rows(browse, None, "");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].detail, "2 tracks");
        assert_eq!(
            library.rows(browse, groups[0].group.as_deref(), "").len(),
            2
        );
    }
}

#[test]
fn queue_next_inserts_before_the_existing_fifo_without_changing_current() {
    let folder = TestFolder::new();
    let first = folder.write("a.mp3", b"a");
    let second = folder.write("b.mp3", b"b");
    let third = folder.write("c.mp3", b"c");
    let reader = FakeTags::default();
    let mut session = MediaSession::new(FakeBackend::default());
    session.open(&first, 100.0, 100.0).unwrap();
    session.add_music_folder(folder.path(), &reader).unwrap();
    session.add_path(&third, true).unwrap();
    let second_index = session
        .music()
        .tracks()
        .iter()
        .position(|track| track.path() == second)
        .unwrap();

    session.queue_next_music(second_index).unwrap();

    assert_eq!(session.current_item().unwrap().path(), first);
    assert_eq!(session.library().unwrap().queue_len(), 2);
    session.step(1, 100.0, 100.0).unwrap();
    assert_eq!(session.current_item().unwrap().path(), second);
    session.step(1, 100.0, 100.0).unwrap();
    assert_eq!(session.current_item().unwrap().path(), third);
}

#[test]
fn lofty_reads_generated_id3_tags_and_cover_without_audio_properties() {
    let folder = TestFolder::new();
    let cover_bytes = encoded_image(ImageFormat::Png, 2, 3);
    let path = folder.write("tagged.mp3", &id3_fixture(&cover_bytes));
    let reader = LoftyTagReader;

    let tags = reader.read_tags(&path).unwrap();
    assert_eq!(tags.title, "Generated title");
    assert_eq!(tags.artist, "Generated artist");
    assert_eq!(tags.album, "Generated album");
    let cover = reader.read_cover(&path).unwrap().unwrap();
    assert_eq!(cover.mime_type, "image/png");
    assert_eq!(cover.data, cover_bytes);
}

fn id3_fixture(cover: &[u8]) -> Vec<u8> {
    let mut frames = Vec::new();
    for (name, value) in [
        ("TIT2", "Generated title"),
        ("TPE1", "Generated artist"),
        ("TALB", "Generated album"),
    ] {
        let mut content = vec![0];
        content.extend(value.as_bytes());
        frames.extend(id3_frame(name, &content));
    }
    let mut picture = vec![0];
    picture.extend(b"image/png\0");
    picture.push(3);
    picture.push(0);
    picture.extend(cover);
    frames.extend(id3_frame("APIC", &picture));
    let size = frames.len();
    let mut bytes = b"ID3\x03\x00\x00".to_vec();
    bytes.extend([
        ((size >> 21) & 0x7f) as u8,
        ((size >> 14) & 0x7f) as u8,
        ((size >> 7) & 0x7f) as u8,
        (size & 0x7f) as u8,
    ]);
    bytes.extend(frames);
    bytes
}

fn id3_frame(name: &str, content: &[u8]) -> Vec<u8> {
    let mut frame = name.as_bytes().to_vec();
    frame.extend((content.len() as u32).to_be_bytes());
    frame.extend([0, 0]);
    frame.extend(content);
    frame
}
