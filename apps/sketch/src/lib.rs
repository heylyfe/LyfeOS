mod blend;
mod brush;
mod canvas;
mod color;
mod config;
mod document;
mod files;
mod geometry;
mod history;
mod layer;
mod palette;
mod selection;
mod shapes;
mod symmetry;
mod tools;
mod view;

pub mod theme;

#[cfg(windows)]
mod windows;

pub use blend::{blend_pixel, blend_straight, BlendMode};
pub use brush::{
    builtin_brush, load_brush, save_brush, write_builtin_brushes, Brush, BrushEngine, BrushTip,
    Curve, CurvePoint, Dab, Dynamics, InputSample, LazyMouse, StrokeStabiliser, BUILTIN_BRUSHES,
};
pub use canvas::{Canvas, TileCoord, MAX_CANVAS_DIMENSION, TILE_SIZE};
pub use color::{Color, ColourState, Hsv};
pub use config::{
    default_brush_dir, default_recovery_dir, default_settings_path, load_settings,
    load_settings_from, set_setting_from_str, ConfigError, LoadedSettings, SketchConfig,
    SKETCH_AUTOSAVE_SECONDS, SKETCH_MEMORY_CAP_MB,
};
pub use document::{Document, DocumentAction, DocumentError, PaintContext, DEFAULT_MEMORY_CAP};
pub use files::{
    decode_png, encode_png, fits_in_png, load_auto, load_ora, load_png, open_recovery,
    parse_canvas_size, save_ora, save_png, Autosave, FileError, RecoveryStore,
};
pub use geometry::{Point, Rect};
pub use history::{History, HistoryEntry};
pub use layer::{Layer, LayerKind};
pub use palette::{GplError, Palette, PaletteColor};
pub use selection::{Resampling, Selection, SelectionError, Transform};
pub use shapes::{draw_shape, Shape};
pub use symmetry::Symmetry;
pub use tools::{eyedropper, fill_bucket, FillOptions, FillSample};
pub use view::View;

#[cfg(windows)]
pub use windows::run_windows;
