mod animation;
mod edit;
mod error;
mod icon;
mod image;
mod library;
mod music;
mod playback;
mod positions;
mod session;
mod settings;
mod subtitles;
mod view;

pub mod platform;

pub use design_tokens::ui::UiTheme as Theme;
pub use edit::{
    default_install_root, sketch_launcher_path, AppLauncher, CropRect, ImageOps,
    ProcessAppLauncher, PureRustImageOps,
};
pub use error::{MediaError, Result};
pub use icon::{icon_rgba, ICON_SIZE};
pub use image::{decode_bytes, decode_path, DecodedImage, ExifField, ExifMetadata, ImageKind};
pub use library::{MediaItem, MediaKind, MediaLibrary, Repeat};
pub use music::{
    CoverArt, LibraryBrowse, LibraryRow, LoftyTagReader, MusicLibrary, MusicTrack, TagReader,
    TrackTags, MAX_COVER_BYTES, MAX_LIBRARY_TRACKS,
};
pub use playback::{
    BackendError, MediaBackend, PlaybackSnapshot, PlaybackStatus, UnsupportedBackend,
};
pub use positions::PositionStore;
pub use session::{MediaSession, SLIDESHOW_INTERVAL};
pub use settings::MediaSettings;
pub use subtitles::{
    parse_subtitles, FileSubtitles, SubtitleBackend, SubtitleCue, SubtitleSettings, SubtitleTrack,
    MAX_SUBTITLE_DELAY_MS, MAX_SUBTITLE_SIZE, MIN_SUBTITLE_SIZE,
};
pub use view::{ImageLayout, ImageView, MAX_ZOOM, MIN_ZOOM};
