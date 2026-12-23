use super::input::{self, PointerEvent};
use super::render;
use super::{Action, App, Drag, Tool, PANEL_WIDTH, TOP_HEIGHT};
use crate::{
    draw_shape, eyedropper, fill_bucket, BrushEngine, FillOptions, FillSample, InputSample, Point,
    Rect, Selection, Shape, Transform,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::Pointer::POINTER_CHANGE_THIRDBUTTON_DOWN;

#[derive(Clone, Copy)]
enum BrushPhase {
    Begin,
    Advance,
    Finish,
}

impl App {
    pub(super) fn key_down(&mut self, key: u16, system: bool) -> bool {
        let control = input::control_down();
        let shift = input::shift_down();
        let alt = system || input::alt_down();
        if key == VK_SPACE {
            self.space_down = true;
            return true;
        }
        if key == VK_R && !control && !shift && !alt {
            self.r_down = true;
            return true;
        }
        let action = match key {
            VK_TAB => {
                if control || shift || alt {
                    return false;
                }
                self.panels = !self.panels;
                self.queue_full();
                self.queue_ui();
                return true;
            }
            VK_B if !control && !shift && !alt => Action::Tool(Tool::Brush),
            VK_E if !control && !shift && !alt => Action::Tool(Tool::Eraser),
            VK_G if !control && !shift && !alt => Action::Tool(Tool::Fill),
            VK_I if !control && !shift && !alt => Action::Tool(Tool::Eyedropper),
            VK_M if !control && !alt && shift => Action::Tool(Tool::EllipseSelect),
            VK_M if !control && !shift && !alt => Action::Tool(Tool::RectangleSelect),
            VK_V if !control && !shift && !alt => Action::Tool(Tool::Move),
            VK_L if !control && !shift && !alt => Action::Tool(Tool::Lasso),
            VK_W if !control && !shift && !alt => Action::Tool(Tool::Wand),
            VK_OEM_4 if !control && !shift && !alt => Action::BrushSize(-1),
            VK_OEM_5 | VK_OEM_6 if !control && !shift && !alt => Action::BrushSize(1),
            VK_Z if control && shift => Action::Redo,
            VK_Z if control => Action::Undo,
            VK_Y if control => Action::Redo,
            VK_S if control && shift => Action::ScaleSelection,
            VK_S if control => Action::Save,
            VK_E if control && shift => Action::Export,
            VK_O if control => Action::Open,
            VK_N if control => Action::New,
            VK_X if !control && !shift && !alt => Action::Swap,
            VK_A if control && !shift => Action::SelectAll,
            VK_D if control && !shift => Action::SelectNone,
            VK_I if control && shift => Action::SelectInvert,
            VK_F if !control && !shift && !alt => Action::Feather,
            VK_F if control && shift && !alt => Action::FlipSelectionH,
            VK_F if shift && alt => Action::FlipSelectionV,
            VK_R if control && shift => Action::RotateSelection,
            VK_B if control && shift => Action::Resampling,
            VK_F2 => Action::LayerRename,
            VK_C if !control && !shift && !alt => {
                self.setting_symmetry_centre = true;
                self.status = "Click to move the symmetry centre".to_owned();
                self.queue_ui();
                return true;
            }
            VK_H if !control && !shift && !alt => {
                self.view.flip_horizontal = !self.view.flip_horizontal;
                self.queue_full();
                self.queue_ui();
                return true;
            }
            VK_R if control => {
                self.view.reset_rotation();
                self.queue_full();
                self.queue_ui();
                return true;
            }
            VK_0 if control => Action::Fit,
            _ => return false,
        };
        self.execute_action(action, Point::default());
        true
    }

    pub(super) fn key_up(&mut self, key: u16) {
        if key == VK_SPACE {
            self.space_down = false;
        }
        if key == VK_R {
            self.r_down = false;
        }
    }

    pub(super) fn pointer_down(&mut self, event: PointerEvent) {
        if let Some(action) = render::hit_test(self, event.client) {
            self.execute_action(action, event.client);
            return;
        }
        unsafe {
            SetCapture(self.hwnd);
        }
        self.last_input = None;
        if event.button == POINTER_CHANGE_THIRDBUTTON_DOWN || self.space_down {
            self.drag = Drag::Pan;
            self.drag_start = event.client;
            self.drag_current = event.client;
            return;
        }
        if self.r_down {
            self.drag = Drag::Rotate;
            self.drag_start = event.client;
            self.drag_current = event.client;
            self.start_rotation = self.view.rotation_degrees;
            return;
        }
        let point = self.canvas_point(event.client);
        self.drag_start = point;
        self.drag_current = point;
        self.points = vec![point];
        if self.setting_symmetry_centre {
            self.symmetry.move_centre(point);
            self.setting_symmetry_centre = false;
            self.status = "Symmetry centre moved".to_owned();
            self.queue_full();
            self.queue_ui();
            return;
        }
        if input::alt_down() || self.tool == Tool::Eyedropper {
            self.pick_colour(point);
            return;
        }
        match self.tool {
            Tool::Brush | Tool::Eraser => self.start_brush(event),
            Tool::Fill => self.fill(point),
            Tool::Wand => self.wand(point),
            Tool::RectangleSelect => self.drag = Drag::RectangleSelect,
            Tool::EllipseSelect => self.drag = Drag::EllipseSelect,
            Tool::Lasso => self.drag = Drag::Lasso,
            Tool::Move => self.start_move(),
            Tool::Line | Tool::Rectangle | Tool::Ellipse | Tool::Polyline => self.start_shape(),
            Tool::Eyedropper => {}
        }
    }

    pub(super) fn pointer_move(&mut self, event: PointerEvent) {
        match self.drag {
            Drag::None => {}
            Drag::Brush => self.process_brush(event, BrushPhase::Advance),
            Drag::Pan => {
                let delta = Point::new(
                    event.client.x - self.drag_current.x,
                    event.client.y - self.drag_current.y,
                );
                self.drag_current = event.client;
                self.view.pan_by(delta);
                self.queue_full();
            }
            Drag::Rotate => {
                let (left, top, width, height) = self.viewport();
                let centre = Point::new(
                    f64::from(left) + f64::from(width) / 2.0,
                    f64::from(top) + f64::from(height) / 2.0,
                );
                let start = Point::rotation_between(centre, self.drag_start);
                let current = Point::rotation_between(centre, event.client);
                self.view.rotation_degrees = self.start_rotation + current - start;
                self.queue_full();
                self.queue_ui();
            }
            Drag::Shape | Drag::Move | Drag::Polyline => {
                self.drag_current = self.canvas_point(event.client);
                if self.drag == Drag::Polyline {
                    self.points.push(self.drag_current);
                }
                if self.drag == Drag::Move {
                    self.preview_move();
                } else {
                    self.preview_shape();
                }
            }
            Drag::RectangleSelect | Drag::EllipseSelect | Drag::Lasso => {
                self.drag_current = self.canvas_point(event.client);
                if self.drag == Drag::Lasso {
                    self.points.push(self.drag_current);
                }
            }
        }
    }

    pub(super) fn pointer_up(&mut self, event: PointerEvent) {
        match self.drag {
            Drag::Brush => {
                self.process_brush(event, BrushPhase::Finish);
                self.commit("Brush stroke");
            }
            Drag::Shape | Drag::Polyline => {
                self.preview_shape();
                self.commit("Shape");
            }
            Drag::Move => {
                self.preview_move();
                self.commit("Transform selection");
            }
            Drag::RectangleSelect | Drag::EllipseSelect => {
                let rect = rect_from_points(self.drag_start, self.drag_current);
                let selection = if self.drag == Drag::RectangleSelect {
                    Selection::rectangle(self.document.width(), self.document.height(), rect)
                } else {
                    Selection::ellipse(self.document.width(), self.document.height(), rect)
                };
                self.set_selection(selection);
            }
            Drag::Lasso => {
                let selection =
                    Selection::lasso(self.document.width(), self.document.height(), &self.points);
                self.set_selection(selection);
            }
            Drag::Pan | Drag::Rotate | Drag::None => {}
        }
        self.drag = Drag::None;
        self.last_input = None;
        unsafe {
            ReleaseCapture();
        }
        self.queue_ui();
    }

    pub(super) fn zoom_at(&mut self, client: Point, delta: i32) {
        if delta == 0 {
            return;
        }
        if self.panels && client.x >= f64::from(self.width - PANEL_WIDTH) {
            let y = client.y as i32;
            if (TOP_HEIGHT + 232..TOP_HEIGHT + 326).contains(&y) {
                self.brush_scroll = if delta > 0 {
                    self.brush_scroll.saturating_sub(1)
                } else {
                    (self.brush_scroll + 1).min(self.brushes.len().saturating_sub(8))
                };
                self.queue_ui();
                return;
            }
            if (TOP_HEIGHT + 478..TOP_HEIGHT + 588).contains(&y) {
                self.layer_scroll = if delta > 0 {
                    self.layer_scroll.saturating_sub(1)
                } else {
                    (self.layer_scroll + 1).min(self.document.layer_count().saturating_sub(5))
                };
                self.queue_ui();
                return;
            }
        }
        let (left, top, width, height) = self.viewport();
        let focus = Point::new(client.x - f64::from(left), client.y - f64::from(top));
        let steps = (delta.abs() / 120).max(1);
        let mut zoom = self.view.zoom;
        for _ in 0..steps {
            zoom *= if delta > 0 { 1.1 } else { 1.0 / 1.1 };
        }
        self.view.set_zoom(
            zoom,
            focus,
            self.document.width(),
            self.document.height(),
            width,
            height,
        );
        self.queue_full();
        self.queue_ui();
    }

    fn start_brush(&mut self, event: PointerEvent) {
        self.action = Some(self.document.begin_action());
        match self.document.begin_paint() {
            Ok(context) => self.context = Some(context),
            Err(error) => {
                self.status = error.to_string();
                self.cancel_active();
                return;
            }
        }
        self.engine = Some(BrushEngine::new(self.brush()));
        self.drag = Drag::Brush;
        self.process_brush(event, BrushPhase::Begin);
    }

    fn process_brush(&mut self, event: PointerEvent, phase: BrushPhase) {
        let sample = self.input_sample(event);
        let Some(mut engine) = self.engine.take() else {
            return;
        };
        let dabs = match phase {
            BrushPhase::Begin => engine.begin(sample),
            BrushPhase::Advance => engine.advance(sample),
            BrushPhase::Finish => engine.finish(sample),
        };
        let erase = event.eraser || self.tool == Tool::Eraser || engine.brush.eraser;
        self.engine = Some(engine);
        let Some(context) = self.context else {
            return;
        };
        for dab in dabs {
            for position in self.symmetry.positions(dab.centre) {
                let mut positioned = dab.clone();
                positioned.centre = position;
                if let Err(error) =
                    self.document
                        .paint_dab(&context, &positioned, self.colours.foreground, erase)
                {
                    self.status = error.to_string();
                    self.cancel_active();
                    return;
                }
            }
        }
        self.queue_document_dirty();
    }

    fn input_sample(&mut self, event: PointerEvent) -> InputSample {
        let position = self.canvas_point(event.client);
        let speed = self.last_input.map_or(0.0, |(previous, time)| {
            let milliseconds = event.time.saturating_sub(time).max(1);
            (position.distance(previous) / f64::from(milliseconds) * 16.0 / 50.0) as f32
        });
        self.last_input = Some((position, event.time));
        InputSample {
            position,
            pressure: event.pressure,
            tilt: event.tilt,
            speed: speed.clamp(0.0, 1.0),
        }
    }

    fn start_shape(&mut self) {
        self.action = Some(self.document.begin_action());
        match self.document.begin_paint() {
            Ok(context) => self.context = Some(context),
            Err(error) => {
                self.status = error.to_string();
                self.cancel_active();
                return;
            }
        }
        self.drag = if self.tool == Tool::Polyline {
            Drag::Polyline
        } else {
            Drag::Shape
        };
    }

    fn preview_shape(&mut self) {
        let Some(action) = self.action.clone() else {
            return;
        };
        let Some(context) = self.context else {
            return;
        };
        self.document.cancel_action(action);
        let shape = match self.tool {
            Tool::Line => Shape::Line {
                start: self.drag_start,
                end: self.drag_current,
            },
            Tool::Rectangle => Shape::Rectangle {
                rect: rect_from_points(self.drag_start, self.drag_current),
            },
            Tool::Ellipse => Shape::Ellipse {
                rect: rect_from_points(self.drag_start, self.drag_current),
            },
            _ => Shape::Polyline {
                points: self.points.clone(),
                closed: false,
            },
        };
        if let Err(error) = draw_shape(
            &mut self.document,
            &context,
            &shape,
            self.colours.foreground,
            self.shape_fill,
            self.outline_width,
        ) {
            self.status = error.to_string();
        }
        self.queue_full();
    }

    fn start_move(&mut self) {
        if self.document.selection().is_none() {
            self.status = "Make a selection before moving its contents".to_owned();
            return;
        }
        self.action = Some(self.document.begin_action());
        match self.document.begin_paint() {
            Ok(context) => self.context = Some(context),
            Err(error) => {
                self.status = error.to_string();
                self.cancel_active();
                return;
            }
        }
        self.original_selection = self.document.selection().cloned();
        self.drag = Drag::Move;
    }

    fn preview_move(&mut self) {
        let Some(action) = self.action.clone() else {
            return;
        };
        let Some(context) = self.context else {
            return;
        };
        if let Err(error) = self.document.set_selection(self.original_selection.clone()) {
            self.status = error.to_string();
            return;
        }
        self.document.cancel_action(action);
        let transform = Transform {
            translate: Point::new(
                self.drag_current.x - self.drag_start.x,
                self.drag_current.y - self.drag_start.y,
            ),
            ..Transform::default()
        };
        if let Err(error) = self
            .document
            .transform_selection(&context, transform, self.resampling)
        {
            self.status = error.to_string();
        }
        self.queue_full();
    }

    fn fill(&mut self, point: Point) {
        let context = match self.document.begin_paint() {
            Ok(context) => context,
            Err(error) => {
                self.status = error.to_string();
                return;
            }
        };
        let result = self.document.perform("Fill", |document| {
            fill_bucket(
                document,
                &context,
                point,
                self.colours.foreground,
                FillOptions {
                    tolerance: self.tolerance,
                    sample: self.fill_sample,
                    gap_closing: self.fill_gap,
                    ..FillOptions::default()
                },
            )
        });
        match result {
            Ok(_) => self.mark_changed(),
            Err(error) => self.status = error.to_string(),
        }
    }

    fn wand(&mut self, point: Point) {
        let composite = self.document.composite();
        match Selection::magic_wand(&composite, point, self.tolerance, true) {
            Ok(selection) => self.set_selection(Ok(selection)),
            Err(error) => self.status = error.to_string(),
        }
    }

    fn pick_colour(&mut self, point: Point) {
        match eyedropper(&self.document, point, FillSample::AllLayers) {
            Ok(colour) => {
                self.colours.use_foreground(colour);
                self.status = format!("Picked {colour}");
                self.queue_ui();
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    fn set_selection(&mut self, selection: Result<Selection, crate::SelectionError>) {
        match selection {
            Ok(selection) => match self.document.set_selection(Some(selection)) {
                Ok(()) => {
                    self.status = "Selection updated".to_owned();
                    self.queue_full();
                    self.queue_ui();
                }
                Err(error) => self.status = error.to_string(),
            },
            Err(error) => self.status = error.to_string(),
        }
    }
}

fn rect_from_points(a: Point, b: Point) -> Rect {
    let left = a.x.min(b.x).floor() as i32;
    let top = a.y.min(b.y).floor() as i32;
    let right = a.x.max(b.x).ceil() as i32;
    let bottom = a.y.max(b.y).ceil() as i32;
    Rect::new(
        left,
        top,
        (right - left).max(1) as u32,
        (bottom - top).max(1) as u32,
    )
}
