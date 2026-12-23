use super::dialogs;
use super::input;
use super::{client_to_screen, Action, App};
use crate::{
    fits_in_png, load_auto, parse_canvas_size, save_ora, save_png, BlendMode, Color, Document,
    DocumentError, Palette, Point, RecoveryStore, Resampling, Symmetry, Transform,
};
use std::str::FromStr;

impl App {
    pub(super) fn execute_action(&mut self, action: Action, point: Point) {
        match action {
            Action::New => self.new_document(),
            Action::Open => self.open_document(),
            Action::Save => self.save_document(),
            Action::Export => self.export_png(),
            Action::Undo => {
                self.cancel_active();
                if let Some(label) = self.document.undo() {
                    self.status = format!("Undo {label}");
                    self.mark_changed();
                }
            }
            Action::Redo => {
                self.cancel_active();
                if let Some(label) = self.document.redo() {
                    self.status = format!("Redo {label}");
                    self.mark_changed();
                }
            }
            Action::Fit => {
                let (_, _, width, height) = self.viewport();
                self.view
                    .fit(self.document.width(), self.document.height(), width, height);
                self.queue_full();
                self.queue_ui();
            }
            Action::Symmetry => self.cycle_symmetry(),
            Action::SelectMenu => self.select_menu(point),
            Action::Tool(tool) => {
                self.tool = tool;
                self.status = tool.name().to_owned();
                self.queue_ui();
            }
            Action::Brush(index) => {
                if index < self.brushes.len() {
                    self.brush_index = index;
                    self.status = self.brush().name;
                    self.queue_ui();
                }
            }
            Action::BrushSize(delta) => {
                if let Some(brush) = self.brushes.get_mut(self.brush_index) {
                    brush.size = (brush.size + f64::from(delta)).clamp(0.5, 512.0);
                }
                self.queue_ui();
            }
            Action::Smoothing => {
                const VALUES: [f64; 6] = [0.0, 20.0, 40.0, 60.0, 80.0, 100.0];
                if let Some(brush) = self.brushes.get_mut(self.brush_index) {
                    let index = VALUES
                        .iter()
                        .position(|value| *value >= brush.stabiliser)
                        .unwrap_or(VALUES.len() - 1);
                    brush.stabiliser = VALUES[(index + 1) % VALUES.len()];
                }
                self.queue_ui();
            }
            Action::Lazy => {
                const VALUES: [f64; 5] = [0.0, 10.0, 25.0, 50.0, 100.0];
                if let Some(brush) = self.brushes.get_mut(self.brush_index) {
                    let index = VALUES
                        .iter()
                        .position(|value| *value >= brush.lazy_mouse)
                        .unwrap_or(VALUES.len() - 1);
                    brush.lazy_mouse = VALUES[(index + 1) % VALUES.len()];
                }
                self.queue_ui();
            }
            Action::Gap => {
                self.fill_gap = (self.fill_gap + 1) % 6;
                self.queue_ui();
            }
            Action::Tolerance => {
                if let Some(value) = dialogs::text_input(
                    self.hwnd,
                    "Fill and wand tolerance",
                    "Colour distance (0 to 441.68)",
                    &self.tolerance.to_string(),
                )
                .and_then(|value| value.replace(',', ".").parse::<f64>().ok())
                {
                    if (0.0..=441.68).contains(&value) {
                        self.tolerance = value;
                    }
                }
                self.queue_ui();
            }
            Action::FillSample => {
                self.fill_sample = match self.fill_sample {
                    crate::FillSample::CurrentLayer => crate::FillSample::AllLayers,
                    crate::FillSample::AllLayers => crate::FillSample::CurrentLayer,
                };
                self.queue_ui();
            }
            Action::ShapeFill => {
                self.shape_fill = !self.shape_fill;
                self.queue_ui();
            }
            Action::Colour(hsv) => {
                let colour = hsv.to_color(self.colours.foreground.a);
                self.colours.use_foreground(colour);
                self.queue_ui();
            }
            Action::Hex => {
                if let Some(value) = dialogs::text_input(
                    self.hwnd,
                    "Foreground colour",
                    "HEX RRGGBB or RRGGBBAA",
                    &self.colours.foreground.to_hex_alpha(),
                ) {
                    match Color::from_str(&value) {
                        Ok(colour) => self.colours.use_foreground(colour),
                        Err(error) => self.status = error,
                    }
                }
                self.queue_ui();
            }
            Action::Swap => {
                self.colours.swap();
                self.queue_ui();
            }
            Action::PaletteImport => self.import_palette(),
            Action::PaletteExport => self.export_palette(),
            Action::Recent(index) => {
                if let Some(colour) = self.colours.recent.get(index).copied() {
                    self.colours.use_foreground(colour);
                    self.queue_ui();
                }
            }
            Action::LayerSelect(id) => {
                if let Err(error) = self.document.set_active_layer(id) {
                    self.status = error.to_string();
                }
                self.queue_ui();
            }
            Action::LayerAdd => {
                let name = format!("Layer {}", self.document.layer_count() + 1);
                let group = self
                    .current_layer()
                    .filter(|layer| layer.is_group())
                    .map(|layer| layer.id);
                self.edit("Add layer", |document| {
                    if let Some(group) = group {
                        document.add_layer_to(group, &name).map(|_| ())
                    } else {
                        document.add_layer(&name);
                        Ok(())
                    }
                });
            }
            Action::LayerGroup => {
                let name = format!("Group {}", self.document.layers().len() + 1);
                self.edit("Add group", |document| {
                    document.add_group(&name);
                    Ok(())
                });
            }
            Action::LayerDuplicate => self.with_layer("Duplicate layer", |document, id| {
                document.duplicate_layer(id).map(|_| ())
            }),
            Action::LayerDelete => {
                self.with_layer("Delete layer", |document, id| document.delete_layer(id))
            }
            Action::LayerUp => self.with_layer("Move layer up", |document, id| {
                document.reorder_layer_relative(id, 1)
            }),
            Action::LayerDown => self.with_layer("Move layer down", |document, id| {
                document.reorder_layer_relative(id, -1)
            }),
            Action::LayerMerge => self.with_layer("Merge down", |document, id| {
                document.merge_down(id).map(|_| ())
            }),
            Action::LayerFlatten => self.edit("Flatten", |document| {
                document.flatten();
                Ok(())
            }),
            Action::LayerVisible => self.with_layer("Toggle visibility", |document, id| {
                let visible = document.find_layer(id).is_some_and(|layer| !layer.visible);
                document.set_layer_visible(id, visible)
            }),
            Action::LayerLock => self.with_layer("Toggle lock", |document, id| {
                let locked = document.find_layer(id).is_some_and(|layer| !layer.locked);
                document.set_layer_locked(id, locked)
            }),
            Action::LayerAlpha => self.with_layer("Toggle alpha lock", |document, id| {
                let locked = document
                    .find_layer(id)
                    .is_some_and(|layer| !layer.alpha_lock);
                document.set_layer_alpha_lock(id, locked)
            }),
            Action::LayerClip => self.with_layer("Toggle clipping", |document, id| {
                let clipping = document.find_layer(id).is_some_and(|layer| !layer.clipping);
                document.set_layer_clipping(id, clipping)
            }),
            Action::LayerRename => self.rename_layer(),
            Action::LayerBlend => self.blend_menu(point),
            Action::LayerOpacity(delta) => self.with_layer("Layer opacity", |document, id| {
                let opacity = document.find_layer(id).map_or(1.0, |layer| layer.opacity);
                document.set_layer_opacity(id, opacity + delta as f32 * 0.1)
            }),
            Action::SelectAll => {
                if let Err(error) = self.document.select_all() {
                    self.status = error.to_string();
                }
                self.queue_full();
                self.queue_ui();
            }
            Action::SelectNone => {
                self.document.select_none();
                self.queue_full();
                self.queue_ui();
            }
            Action::SelectInvert => {
                if let Err(error) = self.document.invert_selection() {
                    self.status = error.to_string();
                }
                self.queue_full();
                self.queue_ui();
            }
            Action::Feather => self.feather_selection(),
            Action::RotateSelection => self.selection_number_input(true),
            Action::ScaleSelection => self.selection_number_input(false),
            Action::FlipSelectionH => self.transform_selection(Transform {
                flip_horizontal: true,
                ..Transform::default()
            }),
            Action::FlipSelectionV => self.transform_selection(Transform {
                flip_vertical: true,
                ..Transform::default()
            }),
            Action::Resampling => {
                self.resampling = match self.resampling {
                    Resampling::Nearest => Resampling::Bilinear,
                    Resampling::Bilinear => Resampling::Nearest,
                };
                self.status = format!("Selection resampling: {:?}", self.resampling);
                self.queue_ui();
            }
        }
    }

    fn edit(
        &mut self,
        label: &str,
        operation: impl FnOnce(&mut Document) -> Result<(), DocumentError>,
    ) {
        match self.document.perform(label, operation) {
            Ok(()) => self.mark_changed(),
            Err(error) => self.status = error.to_string(),
        }
        self.queue_ui();
    }

    fn with_layer(
        &mut self,
        label: &str,
        operation: impl FnOnce(&mut Document, u64) -> Result<(), DocumentError>,
    ) {
        let id = self.document.active_layer_id();
        self.edit(label, |document| operation(document, id));
    }

    /// Asks about unsaved work. `false` when the user wants to stay with it.
    pub(super) fn may_leave(&mut self) -> bool {
        if !self.unsaved {
            return true;
        }
        let question = format!("Save your changes to {}?", self.name());
        match dialogs::ask(self.hwnd, &question) {
            Some(true) => {
                self.save_document();
                !self.unsaved
            }
            Some(false) => {
                if let Err(error) = RecoveryStore::new(&self.recovery_dir).dismiss() {
                    self.status = format!("Recovery cleanup failed: {error}");
                }
                true
            }
            None => false,
        }
    }

    fn new_document(&mut self) {
        if !self.may_leave() {
            return;
        }
        let now = format!("{} x {}", self.document.width(), self.document.height());
        let prompt = format!(
            "Width x height in pixels, up to {}",
            crate::MAX_CANVAS_DIMENSION
        );
        let Some(size) = dialogs::text_input(self.hwnd, "New drawing", &prompt, &now) else {
            return;
        };
        let Some((width, height)) = parse_canvas_size(&size) else {
            self.status = format!("{size} is not a size such as 1920 x 1080");
            self.queue_ui();
            return;
        };
        match Document::with_memory_cap(width, height, self.settings.sketch.memory_cap_bytes) {
            Ok(document) => {
                self.set_document(document, None);
                self.status = format!("New drawing, {width} x {height}");
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    fn open_document(&mut self) {
        if !self.may_leave() {
            return;
        }
        let path = dialogs::file_dialog(
            self.hwnd,
            false,
            "Open image",
            &[
                ("OpenRaster and PNG", "*.ora;*.png"),
                ("OpenRaster", "*.ora"),
                ("PNG", "*.png"),
            ],
            "ora",
            self.source_path.as_deref(),
        );
        if let Some(path) = path {
            match load_auto(&path, self.settings.sketch.memory_cap_bytes) {
                Ok(document) => self.set_document(document, Some(path)),
                Err(error) => dialogs::message(self.hwnd, &error.to_string(), true),
            }
        }
    }

    fn save_document(&mut self) {
        let is_png = |path: &std::path::Path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        };
        // A PNG has no layers. Once there are more, they go in an .ora beside it.
        let path = match &self.source_path {
            Some(path) if !is_png(path) || fits_in_png(&self.document) => Some(path.clone()),
            source => dialogs::file_dialog(
                self.hwnd,
                true,
                "Save OpenRaster",
                &[("OpenRaster", "*.ora")],
                "ora",
                Some(
                    &source
                        .as_ref()
                        .map_or("sketch.ora".into(), |path| path.with_extension("ora")),
                ),
            ),
        };
        let Some(path) = path else {
            return;
        };
        if is_png(&path) && !fits_in_png(&self.document) {
            self.status = "Not saved: a PNG has no layers. Pick .ora, or use Export".to_owned();
            self.queue_ui();
            return;
        }
        let saved = if is_png(&path) {
            save_png(&self.document, &path)
        } else {
            save_ora(&self.document, &path)
        };
        match saved {
            Ok(()) => {
                self.unsaved = false;
                self.document.mark_saved();
                self.source_path = Some(path);
                self.disarm_autosave();
                if let Err(error) = RecoveryStore::new(&self.recovery_dir).dismiss() {
                    self.status = format!("Saved; recovery cleanup failed: {error}");
                } else {
                    self.status = "Saved".to_owned();
                }
                self.update_title();
                self.queue_ui();
            }
            Err(error) => dialogs::message(self.hwnd, &error.to_string(), true),
        }
    }

    fn export_png(&mut self) {
        let Some(path) = dialogs::file_dialog(
            self.hwnd,
            true,
            "Export flattened PNG",
            &[("PNG", "*.png")],
            "png",
            Some(std::path::Path::new("sketch.png")),
        ) else {
            return;
        };
        match save_png(&self.document, &path) {
            Ok(()) => {
                self.status = format!("Exported {}", path.display());
                self.queue_ui();
            }
            Err(error) => dialogs::message(self.hwnd, &error.to_string(), true),
        }
    }

    fn cycle_symmetry(&mut self) {
        if let Symmetry::Radial { centre, .. } = self.symmetry {
            if input::shift_down() {
                if let Some(spokes) =
                    dialogs::text_input(self.hwnd, "Radial symmetry", "Spokes (2 to 16)", "8")
                        .and_then(|value| value.parse::<u8>().ok())
                {
                    self.symmetry = Symmetry::radial(spokes, centre);
                    self.queue_full();
                }
                return;
            }
        }
        let centre = self.symmetry.centre().unwrap_or_else(|| {
            Point::new(
                f64::from(self.document.width().saturating_sub(1)) / 2.0,
                f64::from(self.document.height().saturating_sub(1)) / 2.0,
            )
        });
        self.symmetry = match self.symmetry {
            Symmetry::None => Symmetry::Vertical { centre },
            Symmetry::Vertical { .. } => Symmetry::Horizontal { centre },
            Symmetry::Horizontal { .. } => Symmetry::Both { centre },
            Symmetry::Both { .. } => Symmetry::radial(8, centre),
            Symmetry::Radial { .. } => Symmetry::None,
        };
        self.status = format!("Symmetry: {:?}", self.symmetry);
        self.queue_full();
        self.queue_ui();
    }

    fn select_menu(&mut self, point: Point) {
        let items = [
            ("Select all", 1u32),
            ("Select none", 2),
            ("Invert", 3),
            ("Feather...", 4),
            ("Rotate contents...", 5),
            ("Scale contents...", 6),
            ("Flip contents horizontal", 7),
            ("Flip contents vertical", 8),
            ("Toggle nearest/bilinear", 9),
        ];
        let screen = client_to_screen(self.hwnd, point);
        match dialogs::popup(self.hwnd, screen, &items) {
            Some(1) => self.execute_action(Action::SelectAll, point),
            Some(2) => self.execute_action(Action::SelectNone, point),
            Some(3) => self.execute_action(Action::SelectInvert, point),
            Some(4) => self.execute_action(Action::Feather, point),
            Some(5) => self.execute_action(Action::RotateSelection, point),
            Some(6) => self.execute_action(Action::ScaleSelection, point),
            Some(7) => self.execute_action(Action::FlipSelectionH, point),
            Some(8) => self.execute_action(Action::FlipSelectionV, point),
            Some(9) => self.execute_action(Action::Resampling, point),
            _ => {}
        }
    }

    fn blend_menu(&mut self, point: Point) {
        let items = BlendMode::ALL
            .iter()
            .enumerate()
            .map(|(index, mode)| (mode.name(), 100 + index as u32))
            .collect::<Vec<_>>();
        let screen = client_to_screen(self.hwnd, point);
        if let Some(command) = dialogs::popup(self.hwnd, screen, &items) {
            let index = (command - 100) as usize;
            if let Some(mode) = BlendMode::ALL.get(index).copied() {
                self.with_layer("Blend mode", |document, id| {
                    document.set_layer_blend_mode(id, mode)
                });
            }
        }
    }

    fn rename_layer(&mut self) {
        let Some(layer) = self.current_layer() else {
            return;
        };
        if let Some(name) =
            dialogs::text_input(self.hwnd, "Rename layer", "Layer name", &layer.name)
        {
            self.with_layer("Rename layer", |document, id| {
                document.rename_layer(id, &name)
            });
        }
    }

    fn feather_selection(&mut self) {
        if let Some(radius) =
            dialogs::text_input(self.hwnd, "Feather selection", "Radius (0 to 256)", "2")
                .and_then(|value| value.parse::<u32>().ok())
        {
            match self.document.feather_selection(radius) {
                Ok(()) => self.queue_full(),
                Err(error) => self.status = error.to_string(),
            }
        }
        self.queue_ui();
    }

    fn selection_number_input(&mut self, rotate: bool) {
        let (title, prompt, default) = if rotate {
            ("Rotate selection", "Degrees", "15")
        } else {
            ("Scale selection", "Scale factor (0.01 to 100)", "1.0")
        };
        let Some(value) = dialogs::text_input(self.hwnd, title, prompt, default)
            .and_then(|value| value.replace(',', ".").parse::<f64>().ok())
        else {
            return;
        };
        let transform = if rotate {
            Transform {
                rotation_degrees: value,
                ..Transform::default()
            }
        } else {
            Transform {
                scale: value,
                ..Transform::default()
            }
        };
        self.transform_selection(transform);
    }

    fn transform_selection(&mut self, transform: Transform) {
        let context = match self.document.begin_paint() {
            Ok(context) => context,
            Err(error) => {
                self.status = error.to_string();
                return;
            }
        };
        let resampling = self.resampling;
        self.edit("Transform selection", |document| {
            document.transform_selection(&context, transform, resampling)
        });
        self.queue_full();
    }

    fn import_palette(&mut self) {
        let Some(path) = dialogs::file_dialog(
            self.hwnd,
            false,
            "Import GIMP palette",
            &[("GIMP palette", "*.gpl")],
            "gpl",
            None,
        ) else {
            return;
        };
        match Palette::load(&path) {
            Ok(palette) => {
                self.colours.palettes.insert(0, palette);
                self.status = format!("Imported {}", path.display());
            }
            Err(error) => self.status = error.to_string(),
        }
        self.queue_ui();
    }

    fn export_palette(&mut self) {
        let Some(path) = dialogs::file_dialog(
            self.hwnd,
            true,
            "Export GIMP palette",
            &[("GIMP palette", "*.gpl")],
            "gpl",
            Some(std::path::Path::new("sketch.gpl")),
        ) else {
            return;
        };
        let palette = self.colours.palettes.first().cloned().unwrap_or_default();
        match palette.save(&path) {
            Ok(()) => self.status = format!("Exported {}", path.display()),
            Err(error) => self.status = error.to_string(),
        }
        self.queue_ui();
    }
}
