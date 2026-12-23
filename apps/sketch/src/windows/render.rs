use super::{
    native_rect, Action, App, Tool, PANEL_WIDTH, STATUS_HEIGHT, TOOLBAR_WIDTH, TOP_HEIGHT,
};
use crate::{Color, Hsv, Layer, LayerKind, Point, Rect};
use design_tokens::Rgb;
use std::ffi::c_void;
use std::mem::zeroed;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::*;

struct Panel {
    bounds: Rect,
    wheel: Rect,
    square: Rect,
    hex: Rect,
    swap: Rect,
    palette_import: Rect,
    palette_export: Rect,
    recent: Vec<(Rect, usize)>,
    brushes: Vec<(Rect, usize)>,
    size_down: Rect,
    size_up: Rect,
    smoothing: Rect,
    lazy: Rect,
    gap: Rect,
    tolerance: Rect,
    fill_sample: Rect,
    shape_fill: Rect,
    layers: Vec<(Rect, u64)>,
    controls: Vec<(Rect, Action)>,
}

pub(super) fn hit_test(app: &App, point: Point) -> Option<Action> {
    let x = point.x.floor() as i32;
    let y = point.y.floor() as i32;
    for (rect, action) in top_buttons() {
        if contains(rect, x, y) {
            return Some(action);
        }
    }
    if app.panels {
        for (index, tool) in tools().into_iter().enumerate() {
            let rect = Rect::new(4, TOP_HEIGHT + 4 + index as i32 * 40, 40, 36);
            if contains(rect, x, y) {
                return Some(Action::Tool(tool));
            }
        }
        let panel = panel(app);
        if contains(panel.wheel, x, y) {
            let current = app.colours.foreground.to_hsv();
            let dx = f64::from(x - panel.wheel.x) - panel.wheel.width as f64 / 2.0;
            let dy = f64::from(y - panel.wheel.y) - panel.wheel.height as f64 / 2.0;
            let hue = dy.atan2(dx).to_degrees().rem_euclid(360.0);
            let saturation = (dx.hypot(dy) / (panel.wheel.width as f64 / 2.0)).clamp(0.0, 1.0);
            return Some(Action::Colour(Hsv::new(hue, saturation, current.v)));
        }
        if contains(panel.square, x, y) {
            let current = app.colours.foreground.to_hsv();
            let saturation = f64::from(x - panel.square.x) / f64::from(panel.square.width);
            let value = 1.0 - f64::from(y - panel.square.y) / f64::from(panel.square.height);
            return Some(Action::Colour(Hsv::new(current.h, saturation, value)));
        }
        for (rect, action) in [
            (panel.hex, Action::Hex),
            (panel.swap, Action::Swap),
            (panel.palette_import, Action::PaletteImport),
            (panel.palette_export, Action::PaletteExport),
            (panel.size_down, Action::BrushSize(-1)),
            (panel.size_up, Action::BrushSize(1)),
            (panel.smoothing, Action::Smoothing),
            (panel.lazy, Action::Lazy),
            (panel.gap, Action::Gap),
            (panel.tolerance, Action::Tolerance),
            (panel.fill_sample, Action::FillSample),
            (panel.shape_fill, Action::ShapeFill),
        ] {
            if contains(rect, x, y) {
                return Some(action);
            }
        }
        for (rect, index) in panel.recent {
            if contains(rect, x, y) {
                return Some(Action::Recent(index));
            }
        }
        for (rect, index) in panel.brushes {
            if contains(rect, x, y) {
                return Some(Action::Brush(index));
            }
        }
        for (rect, id) in panel.layers {
            if contains(rect, x, y) {
                return Some(Action::LayerSelect(id));
            }
        }
        for (rect, action) in panel.controls {
            if contains(rect, x, y) {
                return Some(action);
            }
        }
    }
    None
}

pub(super) fn paint(app: &mut App, hdc: HDC) {
    if app.ui_dirty {
        draw_ui(app, hdc);
        app.ui_dirty = false;
    }
    let pending = std::mem::take(&mut app.pending_dirty);
    for rect in pending {
        present_region(app, hdc, rect);
    }
    let (left, top, width, height) = app.viewport();
    unsafe {
        let state = SaveDC(hdc);
        IntersectClipRect(hdc, left, top, left + width as i32, top + height as i32);
        draw_edge(app, hdc);
        draw_selection(app, hdc);
        RestoreDC(hdc, state);
    }
}

/// An empty drawing is see-through, so without its edge there is nothing to see.
fn draw_edge(app: &App, hdc: HDC) {
    let (left, top, width, height) = app.viewport();
    let (canvas_width, canvas_height) = (app.document.width(), app.document.height());
    let (right, bottom) = (f64::from(canvas_width), f64::from(canvas_height));
    let corners = [(0.0, 0.0), (right, 0.0), (right, bottom), (0.0, bottom)].map(|(x, y)| {
        let corner = Point::new(x, y);
        let view = app.view;
        let point = view.canvas_to_screen(corner, canvas_width, canvas_height, width, height);
        POINT {
            x: left + point.x.round() as i32,
            y: top + point.y.round() as i32,
        }
    });
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, rgb_colourref(app.colors.muted));
        let old_pen = SelectObject(hdc, pen);
        let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));
        Polygon(hdc, corners.as_ptr(), 4);
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        DeleteObject(pen);
    }
}

fn present_region(app: &App, hdc: HDC, absolute: Rect) {
    let (left, top, viewport_width, viewport_height) = app.viewport();
    let relative = Rect::new(
        absolute.x - left,
        absolute.y - top,
        absolute.width,
        absolute.height,
    )
    .intersect(Rect::canvas_bounds(viewport_width, viewport_height));
    if relative.is_empty() {
        return;
    }
    let canvas_rect = canvas_region(app, relative);
    let composite = app.document.composite_region(canvas_rect);
    let (actual, rgba) = app.view.render_region(
        &composite,
        viewport_width,
        viewport_height,
        relative,
        Color::rgb(
            app.colors.background.r,
            app.colors.background.g,
            app.colors.background.b,
        ),
    );
    if actual.is_empty() {
        return;
    }
    let mut bgra = vec![0u8; rgba.len()];
    for (source, target) in rgba.chunks_exact(4).zip(bgra.chunks_exact_mut(4)) {
        target[0] = source[2];
        target[1] = source[1];
        target[2] = source[0];
        target[3] = 255;
    }
    unsafe {
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = actual.width as i32;
        info.bmiHeader.biHeight = -(actual.height as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        info.bmiHeader.biSizeImage = bgra.len() as u32;
        SetDIBitsToDevice(
            hdc,
            actual.x + left,
            actual.y + top,
            actual.width,
            actual.height,
            0,
            0,
            0,
            actual.height,
            bgra.as_ptr().cast::<c_void>(),
            &info,
            DIB_RGB_COLORS,
        );
    }
}

fn canvas_region(app: &App, screen: Rect) -> Rect {
    let (_, _, viewport_width, viewport_height) = app.viewport();
    let corners = [
        Point::new(f64::from(screen.x), f64::from(screen.y)),
        Point::new(f64::from(screen.right()), f64::from(screen.y)),
        Point::new(f64::from(screen.x), f64::from(screen.bottom())),
        Point::new(f64::from(screen.right()), f64::from(screen.bottom())),
    ];
    let mut minimum_x = f64::INFINITY;
    let mut minimum_y = f64::INFINITY;
    let mut maximum_x = f64::NEG_INFINITY;
    let mut maximum_y = f64::NEG_INFINITY;
    for corner in corners {
        let point = app.view.screen_to_canvas(
            corner,
            app.document.width(),
            app.document.height(),
            viewport_width,
            viewport_height,
        );
        minimum_x = minimum_x.min(point.x);
        minimum_y = minimum_y.min(point.y);
        maximum_x = maximum_x.max(point.x);
        maximum_y = maximum_y.max(point.y);
    }
    let left = (minimum_x.floor() as i32) - 2;
    let top = (minimum_y.floor() as i32) - 2;
    let right = (maximum_x.ceil() as i32) + 2;
    let bottom = (maximum_y.ceil() as i32) + 2;
    Rect::new(
        left,
        top,
        right.saturating_sub(left).max(0) as u32,
        bottom.saturating_sub(top).max(0) as u32,
    )
    .intersect(Rect::canvas_bounds(
        app.document.width(),
        app.document.height(),
    ))
}

fn draw_ui(app: &App, hdc: HDC) {
    let top = Rect::new(0, 0, app.width.max(0) as u32, TOP_HEIGHT as u32);
    let status = Rect::new(
        0,
        app.height - STATUS_HEIGHT,
        app.width.max(0) as u32,
        STATUS_HEIGHT as u32,
    );
    fill(hdc, top, app.colors.surface);
    fill(hdc, status, app.colors.surface);
    for (rect, action) in top_buttons() {
        let label = match action {
            Action::New => "New",
            Action::Open => "Open",
            Action::Save => "Save",
            Action::Export => "Export",
            Action::Undo => "Undo",
            Action::Redo => "Redo",
            Action::SelectMenu => "Select",
            Action::Fit => "Fit",
            Action::Symmetry => "Symmetry",
            _ => "",
        };
        button(hdc, rect, label, app.colors, false);
    }
    let summary = format!(
        "  {:>6.1}%   History {}/{}   Memory {:.1} MiB",
        app.view.zoom * 100.0,
        app.document.history_count(),
        app.document.redo_count(),
        app.document.memory_bytes() as f64 / 1024.0 / 1024.0
    );
    text(
        hdc,
        Rect::new(500, 3, (app.width - 500).max(100) as u32, 26),
        &summary,
        app.colors.muted,
        false,
    );
    if app.panels {
        let left = Rect::new(
            0,
            TOP_HEIGHT,
            TOOLBAR_WIDTH as u32,
            (app.height - TOP_HEIGHT - STATUS_HEIGHT).max(0) as u32,
        );
        fill(hdc, left, app.colors.surface);
        for (index, tool) in tools().into_iter().enumerate() {
            let rect = Rect::new(4, TOP_HEIGHT + 4 + index as i32 * 40, 40, 36);
            button(hdc, rect, "", app.colors, app.tool == tool);
            draw_tool_icon(hdc, rect, tool, app.colors.text);
        }
        draw_panel(app, hdc, &panel(app));
    }
    let brush = app.brush();
    let status_text = format!(
        " {} | {} {:.1}px | smooth {:.0} | gap {} | {:?} | {}",
        app.tool.name(),
        brush.name,
        brush.size,
        brush.stabiliser,
        app.fill_gap,
        app.resampling,
        app.status
    );
    text(
        hdc,
        Rect::new(
            6,
            app.height - STATUS_HEIGHT,
            (app.width - 12).max(0) as u32,
            STATUS_HEIGHT as u32,
        ),
        &status_text,
        app.colors.text,
        false,
    );
}

fn draw_panel(app: &App, hdc: HDC, panel: &Panel) {
    fill(hdc, panel.bounds, app.colors.background);
    let x = panel.bounds.x + 8;
    let y = panel.bounds.y;
    text(
        hdc,
        Rect::new(x, y + 4, 264, 22),
        "COLOUR",
        app.colors.accent,
        false,
    );
    draw_wheel(hdc, panel.wheel);
    draw_square(hdc, panel.square, app.colours.foreground.to_hsv());
    fill(
        hdc,
        Rect::new(x + 216, y + 30, 40, 42),
        rgb(app.colours.foreground),
    );
    fill(
        hdc,
        Rect::new(x + 224, y + 80, 40, 42),
        rgb(app.colours.background),
    );
    button(
        hdc,
        panel.hex,
        &app.colours.foreground.to_hex(),
        app.colors,
        false,
    );
    button(hdc, panel.swap, "Swap X", app.colors, false);
    for (rect, index) in &panel.recent {
        if let Some(colour) = app.colours.recent.get(*index) {
            fill(hdc, *rect, rgb(*colour));
            frame(hdc, *rect, app.colors.border);
        }
    }
    button(hdc, panel.palette_import, "Import GPL", app.colors, false);
    button(hdc, panel.palette_export, "Export GPL", app.colors, false);
    text(
        hdc,
        Rect::new(x, y + 208, 264, 22),
        "BRUSHES",
        app.colors.accent,
        false,
    );
    for (rect, index) in &panel.brushes {
        let label = app
            .brushes
            .get(*index)
            .map_or("", |brush| brush.name.as_str());
        button(hdc, *rect, label, app.colors, app.brush_index == *index);
    }
    let brush = app.brush();
    button(hdc, panel.size_down, "[", app.colors, false);
    button(hdc, panel.size_up, "]", app.colors, false);
    text(
        hdc,
        Rect::new(
            panel.size_down.x + 48,
            panel.size_down.y,
            160,
            panel.size_down.height,
        ),
        &format!("Size {:.1}", brush.size),
        app.colors.text,
        false,
    );
    button(
        hdc,
        panel.smoothing,
        &format!("Stabiliser {:.0}", brush.stabiliser),
        app.colors,
        false,
    );
    button(
        hdc,
        panel.lazy,
        &format!("Lazy string {:.0}", brush.lazy_mouse),
        app.colors,
        false,
    );
    button(
        hdc,
        panel.gap,
        &format!("Fill gap {}", app.fill_gap),
        app.colors,
        false,
    );
    button(
        hdc,
        panel.tolerance,
        &format!("Tolerance {:.1}", app.tolerance),
        app.colors,
        false,
    );
    button(
        hdc,
        panel.fill_sample,
        match app.fill_sample {
            crate::FillSample::CurrentLayer => "Sample: layer",
            crate::FillSample::AllLayers => "Sample: all",
        },
        app.colors,
        false,
    );
    button(
        hdc,
        panel.shape_fill,
        if app.shape_fill {
            "Fill+line"
        } else {
            "Outline"
        },
        app.colors,
        app.shape_fill,
    );
    text(
        hdc,
        Rect::new(x, y + 454, 264, 22),
        "LAYERS",
        app.colors.accent,
        false,
    );
    for (rect, id) in &panel.layers {
        if let Some(layer) = app.document.find_layer(*id) {
            let depth = layer_depth(app.document.layers(), *id);
            let rect = Rect::new(
                rect.x + depth * 12,
                rect.y,
                rect.width.saturating_sub(depth as u32 * 12),
                rect.height,
            );
            button(
                hdc,
                rect,
                "",
                app.colors,
                app.document.active_layer_id() == *id,
            );
            let flags = format!(
                "{}{}{}{}",
                if layer.visible { "" } else { "H" },
                if layer.locked { "L" } else { "" },
                if layer.alpha_lock { "A" } else { "" },
                if layer.clipping { "C" } else { "" }
            );
            let label = format!(
                "{} {} {:.0}% {}",
                layer.name,
                layer.blend_mode.name(),
                layer.opacity * 100.0,
                flags
            );
            text(
                hdc,
                Rect::new(
                    rect.x + 4,
                    rect.y,
                    rect.width.saturating_sub(8),
                    rect.height,
                ),
                &label,
                if app.document.active_layer_id() == *id {
                    app.colors.accent_text
                } else {
                    app.colors.text
                },
                false,
            );
        }
    }
    for (rect, action) in &panel.controls {
        button(hdc, *rect, action_label(*action), app.colors, false);
    }
}

fn draw_selection(app: &App, hdc: HDC) {
    let Some(selection) = app.document.selection() else {
        return;
    };
    let Some(bounds) = selection.bounds() else {
        return;
    };
    let (left, top, width, height) = app.viewport();
    let screen = app.view.screen_bounds(
        bounds,
        app.document.width(),
        app.document.height(),
        width,
        height,
    );
    let screen = Rect::new(screen.x + left, screen.y + top, screen.width, screen.height);
    frame(hdc, screen, app.colors.accent);
}

fn draw_wheel(hdc: HDC, rect: Rect) {
    let centre_x = rect.width as f64 / 2.0;
    let centre_y = rect.height as f64 / 2.0;
    for y in 0..rect.height as i32 {
        for x in 0..rect.width as i32 {
            let dx = f64::from(x) - centre_x;
            let dy = f64::from(y) - centre_y;
            let distance = dx.hypot(dy);
            if distance > centre_x {
                continue;
            }
            let hue = dy.atan2(dx).to_degrees().rem_euclid(360.0);
            let colour = Hsv::new(hue, (distance / centre_x).clamp(0.0, 1.0), 1.0).to_color(255);
            unsafe {
                SetPixelV(hdc, rect.x + x, rect.y + y, colorref(colour));
            }
        }
    }
}

fn draw_square(hdc: HDC, rect: Rect, hsv: Hsv) {
    for y in 0..rect.height as i32 {
        for x in 0..rect.width as i32 {
            let saturation = f64::from(x) / f64::from(rect.width.saturating_sub(1));
            let value = 1.0 - f64::from(y) / f64::from(rect.height.saturating_sub(1));
            let colour = Hsv::new(hsv.h, saturation, value).to_color(255);
            unsafe {
                SetPixelV(hdc, rect.x + x, rect.y + y, colorref(colour));
            }
        }
    }
}

fn draw_tool_icon(hdc: HDC, rect: Rect, tool: Tool, colour: Rgb) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 2, rgb_colourref(colour));
        let old = SelectObject(hdc, pen);
        let x = rect.x + 9;
        let y = rect.y + 7;
        match tool {
            Tool::Brush | Tool::Eyedropper => {
                MoveToEx(hdc, x, y + 18, null_mut());
                LineTo(hdc, x + 17, y);
                Ellipse(hdc, x + 13, y - 2, x + 22, y + 7);
            }
            Tool::Eraser | Tool::Rectangle | Tool::RectangleSelect => {
                Rectangle(hdc, x, y + 4, x + 20, y + 17);
            }
            Tool::Ellipse | Tool::EllipseSelect => {
                Ellipse(hdc, x, y + 2, x + 21, y + 19);
            }
            Tool::Fill => {
                Rectangle(hdc, x, y + 5, x + 15, y + 18);
                Ellipse(hdc, x + 15, y, x + 22, y + 10);
            }
            Tool::Move => {
                MoveToEx(hdc, x + 10, y, null_mut());
                LineTo(hdc, x + 10, y + 20);
                MoveToEx(hdc, x, y + 10, null_mut());
                LineTo(hdc, x + 20, y + 10);
            }
            Tool::Lasso | Tool::Polyline => {
                MoveToEx(hdc, x, y + 16, null_mut());
                LineTo(hdc, x + 7, y);
                LineTo(hdc, x + 20, y + 5);
                LineTo(hdc, x + 14, y + 20);
            }
            Tool::Wand => {
                MoveToEx(hdc, x + 10, y, null_mut());
                LineTo(hdc, x + 10, y + 20);
                MoveToEx(hdc, x, y + 10, null_mut());
                LineTo(hdc, x + 20, y + 10);
                MoveToEx(hdc, x + 2, y + 2, null_mut());
                LineTo(hdc, x + 18, y + 18);
            }
            Tool::Line => {
                MoveToEx(hdc, x, y + 18, null_mut());
                LineTo(hdc, x + 20, y + 2);
            }
        }
        SelectObject(hdc, old);
        DeleteObject(pen);
    }
}

fn top_buttons() -> Vec<(Rect, Action)> {
    let definitions = [
        (46i32, Action::New),
        (46, Action::Open),
        (46, Action::Save),
        (54, Action::Export),
        (48, Action::Undo),
        (48, Action::Redo),
        (54, Action::SelectMenu),
        (42, Action::Fit),
        (74, Action::Symmetry),
    ];
    let mut x = 4;
    definitions
        .into_iter()
        .map(|(width, action)| {
            let rect = Rect::new(x, 4, width as u32, 24);
            x += width + 4;
            (rect, action)
        })
        .collect()
}

fn tools() -> [Tool; 13] {
    [
        Tool::Brush,
        Tool::Eraser,
        Tool::Fill,
        Tool::Eyedropper,
        Tool::RectangleSelect,
        Tool::EllipseSelect,
        Tool::Move,
        Tool::Lasso,
        Tool::Wand,
        Tool::Line,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Polyline,
    ]
}

fn panel(app: &App) -> Panel {
    let x = app.width - PANEL_WIDTH;
    let y = TOP_HEIGHT;
    let inner = x + 8;
    let recent = (0..16usize)
        .map(|index| (Rect::new(inner + index as i32 * 16, y + 156, 14, 20), index))
        .collect();
    let mut brushes = Vec::new();
    for (slot, index) in app
        .brushes
        .iter()
        .enumerate()
        .skip(app.brush_scroll)
        .take(8)
        .map(|(index, _)| (index - app.brush_scroll, index))
    {
        brushes.push((
            Rect::new(
                inner + (slot % 2) as i32 * 134,
                y + 232 + (slot / 2) as i32 * 24,
                128,
                22,
            ),
            index,
        ));
    }
    let mut flattened = Vec::new();
    flatten_layers(app.document.layers(), 0, &mut flattened);
    let layers = flattened
        .into_iter()
        .skip(app.layer_scroll)
        .take(5)
        .enumerate()
        .map(|(index, (id, _))| (Rect::new(inner, y + 478 + index as i32 * 22, 264, 22), id))
        .collect();
    let controls = vec![
        (Rect::new(inner, y + 592, 62, 24), Action::LayerAdd),
        (Rect::new(inner + 66, y + 592, 62, 24), Action::LayerGroup),
        (
            Rect::new(inner + 132, y + 592, 62, 24),
            Action::LayerDuplicate,
        ),
        (Rect::new(inner + 198, y + 592, 62, 24), Action::LayerDelete),
        (Rect::new(inner, y + 620, 62, 24), Action::LayerUp),
        (Rect::new(inner + 66, y + 620, 62, 24), Action::LayerDown),
        (Rect::new(inner + 132, y + 620, 62, 24), Action::LayerMerge),
        (
            Rect::new(inner + 198, y + 620, 62, 24),
            Action::LayerFlatten,
        ),
        (Rect::new(inner, y + 648, 62, 24), Action::LayerVisible),
        (Rect::new(inner + 66, y + 648, 62, 24), Action::LayerLock),
        (Rect::new(inner + 132, y + 648, 62, 24), Action::LayerAlpha),
        (Rect::new(inner + 198, y + 648, 62, 24), Action::LayerClip),
        (Rect::new(inner, y + 676, 62, 24), Action::LayerRename),
        (Rect::new(inner + 66, y + 676, 100, 24), Action::LayerBlend),
        (
            Rect::new(inner + 170, y + 676, 42, 24),
            Action::LayerOpacity(-1),
        ),
        (
            Rect::new(inner + 216, y + 676, 42, 24),
            Action::LayerOpacity(1),
        ),
    ];
    Panel {
        bounds: Rect::new(
            x,
            y,
            PANEL_WIDTH as u32,
            (app.height - y - STATUS_HEIGHT).max(0) as u32,
        ),
        wheel: Rect::new(inner, y + 30, 96, 96),
        square: Rect::new(inner + 108, y + 30, 96, 96),
        hex: Rect::new(inner, y + 130, 132, 22),
        swap: Rect::new(inner + 138, y + 130, 122, 22),
        palette_import: Rect::new(inner, y + 180, 128, 22),
        palette_export: Rect::new(inner + 134, y + 180, 130, 22),
        recent,
        brushes,
        size_down: Rect::new(inner, y + 326, 40, 22),
        size_up: Rect::new(inner + 202, y + 326, 58, 22),
        smoothing: Rect::new(inner, y + 352, 264, 22),
        lazy: Rect::new(inner, y + 378, 264, 22),
        gap: Rect::new(inner, y + 404, 128, 22),
        tolerance: Rect::new(inner + 134, y + 404, 130, 22),
        fill_sample: Rect::new(inner + 134, y + 430, 130, 22),
        shape_fill: Rect::new(inner, y + 430, 128, 22),
        layers,
        controls,
    }
}

fn flatten_layers(layers: &[Layer], depth: usize, output: &mut Vec<(u64, usize)>) {
    for layer in layers.iter().rev() {
        output.push((layer.id, depth));
        if let LayerKind::Group { layers, .. } = &layer.kind {
            flatten_layers(layers, depth + 1, output);
        }
    }
}

fn layer_depth(layers: &[Layer], id: u64) -> i32 {
    fn visit(layers: &[Layer], id: u64, depth: i32) -> Option<i32> {
        for layer in layers {
            if layer.id == id {
                return Some(depth);
            }
            if let LayerKind::Group { layers, .. } = &layer.kind {
                if let Some(found) = visit(layers, id, depth + 1) {
                    return Some(found);
                }
            }
        }
        None
    }
    visit(layers, id, 0).unwrap_or(0)
}

fn action_label(action: Action) -> &'static str {
    match action {
        Action::LayerAdd => "+Layer",
        Action::LayerGroup => "+Group",
        Action::LayerDuplicate => "Copy",
        Action::LayerDelete => "Delete",
        Action::LayerUp => "Up",
        Action::LayerDown => "Down",
        Action::LayerMerge => "Merge",
        Action::LayerFlatten => "Flat",
        Action::LayerVisible => "Show",
        Action::LayerLock => "Lock",
        Action::LayerAlpha => "Alpha",
        Action::LayerClip => "Clip",
        Action::LayerRename => "Rename",
        Action::LayerBlend => "Blend",
        Action::LayerOpacity(-1) => "-10%",
        Action::LayerOpacity(1) => "+10%",
        Action::LayerOpacity(_) => "Opacity",
        _ => "",
    }
}

fn contains(rect: Rect, x: i32, y: i32) -> bool {
    rect.contains(x, y)
}

fn fill(hdc: HDC, rect: Rect, colour: Rgb) {
    if rect.is_empty() {
        return;
    }
    unsafe {
        let brush = CreateSolidBrush(rgb_colourref(colour));
        let native = native_rect(rect);
        FillRect(hdc, &native, brush);
        DeleteObject(brush);
    }
}

fn frame(hdc: HDC, rect: Rect, colour: Rgb) {
    if rect.is_empty() {
        return;
    }
    unsafe {
        let brush = CreateSolidBrush(rgb_colourref(colour));
        let native = native_rect(rect);
        FrameRect(hdc, &native, brush);
        DeleteObject(brush);
    }
}

fn button(hdc: HDC, rect: Rect, label: &str, colours: crate::theme::SketchColors, active: bool) {
    fill(
        hdc,
        rect,
        if active {
            colours.accent
        } else {
            colours.surface
        },
    );
    frame(
        hdc,
        rect,
        if active {
            colours.focus
        } else {
            colours.border
        },
    );
    text(
        hdc,
        Rect::new(
            rect.x + 3,
            rect.y,
            rect.width.saturating_sub(6),
            rect.height,
        ),
        label,
        if active {
            colours.accent_text
        } else {
            colours.text
        },
        true,
    );
}

fn text(hdc: HDC, rect: Rect, value: &str, colour: Rgb, centre: bool) {
    if rect.is_empty() {
        return;
    }
    let wide = value.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let mut native = native_rect(rect);
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, rgb_colourref(colour));
        DrawTextW(
            hdc,
            wide.as_ptr(),
            -1,
            &mut native,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | if centre { DT_CENTER } else { DT_LEFT },
        );
    }
}

fn rgb(colour: Color) -> Rgb {
    Rgb {
        r: colour.r,
        g: colour.g,
        b: colour.b,
    }
}

fn rgb_colourref(colour: Rgb) -> u32 {
    u32::from(colour.r) | (u32::from(colour.g) << 8) | (u32::from(colour.b) << 16)
}

fn colorref(colour: Color) -> u32 {
    rgb_colourref(rgb(colour))
}
