//! Painting the launcher: the offscreen back buffer, sectioned result rows,
//! footer/action strip and deterministic BMP screenshots.

use std::path::Path;
use std::time::Instant;

use search_core::engine::FileSourceKind;
use search_core::model::{ProviderStatus, Source, SourceMask};

use super::app::{App, LIST_ID};
use super::present;
use super::render::{
    draw_empty, draw_keycap, draw_raster, draw_row, keycap_width, Paint, RowView, Theme,
};
use super::sections::{Row, Section};
use super::win32::*;

/// The source filters, in Ctrl+1..4 order.
pub(crate) const FILTERS: [(&str, SourceMask); 4] = [
    ("All", SourceMask::ALL),
    ("Apps", SourceMask::APPS),
    ("Settings", SourceMask::SETTINGS),
    ("Files", SourceMask::FILES),
];

impl App {
    pub(crate) fn on_paint(&mut self) {
        let mut ps = PAINTSTRUCT::default();
        unsafe {
            let hdc = BeginPaint(self.hwnd, &mut ps);
            if hdc != 0 {
                let mut client = RECT::default();
                GetClientRect(self.hwnd, &mut client);
                self.back.ensure(hdc, client.w(), client.h());
                if self.back.hdc != 0 {
                    let paint = self.paint_context(self.back.hdc);
                    self.paint_scene(&paint, false);
                    BitBlt(
                        hdc,
                        0,
                        0,
                        client.w(),
                        client.h(),
                        self.back.hdc,
                        0,
                        0,
                        SRCCOPY,
                    );
                }
                EndPaint(self.hwnd, &ps);
            }
        }
        self.record_latency();
    }

    pub(crate) fn paint_context(&self, hdc: HDC) -> Paint {
        Paint {
            hdc,
            dpi: self.dpi,
            palette: self.palette,
            theme: self.theme,
        }
    }

    fn top_index(&self) -> usize {
        if self.list == 0 {
            return 0;
        }
        unsafe { SendMessageW(self.list, LB_GETTOPINDEX, 0, 0) as usize }
    }

    fn selected_row(&self) -> Option<usize> {
        self.grouped.row_of_hit(self.selected_hit)
    }

    pub(crate) fn row_height(&self, row: usize) -> i32 {
        match self.grouped.rows.get(row) {
            Some(Row::Header { .. }) => self.header_h(),
            _ => self.row_h(),
        }
    }

    pub(crate) fn paint_scene(&self, paint: &Paint, draw_rows: bool) {
        let client = self.layout.client;
        paint.fill(client, self.palette.bg);
        if self.theme == Theme::HighContrast {
            paint.rect_outline(client, self.palette.border, 1);
        } else {
            paint.stroke_round(
                RECT::new(1, 1, client.w() - 1, client.h() - 1),
                self.s(16),
                self.palette.border,
                1,
            );
        }

        self.paint_field(paint, draw_rows);
        self.paint_filters(paint);
        paint.line(
            self.s(14),
            self.layout.header_rule_y,
            client.right - self.s(14),
            self.layout.header_rule_y,
            self.palette.border,
            1,
        );

        if self.actions.is_some() {
            self.paint_actions(paint);
        }

        if self.grouped.rows.is_empty() {
            draw_empty(
                paint,
                &self.fonts,
                self.layout.list,
                self.service.is_everything_available(),
                &self.query,
            );
        } else {
            if draw_rows {
                self.paint_rows(paint);
            }
            self.paint_scroll(paint);
        }

        self.paint_footer(paint);
    }

    fn paint_field(&self, paint: &Paint, draw_text: bool) {
        let field = self.layout.field;
        let radius = self.s(16);
        paint.fill_round(field, radius, self.palette.input_bg);
        paint.stroke_round(field, radius, self.palette.border, 1);
        if self.focus() == super::app::Focus::Edit && self.theme != Theme::HighContrast {
            paint.fill(
                RECT::new(
                    field.left + self.s(8),
                    field.bottom - self.s(2),
                    field.w() - self.s(16),
                    self.s(2),
                ),
                self.palette.accent,
            );
        }
        // The cached antialiased magnifier; high contrast keeps system colors.
        match &self.seal_glyph {
            Some(entry) => draw_raster(paint, &entry.raster, self.layout.seal),
            None => super::render::draw_seal(paint, self.layout.seal),
        }
        if draw_text {
            // Child EDIT/STATIC windows are not part of the offscreen
            // screenshot, so render the input text here for captures.
            let (text, color) = if self.query.is_empty() {
                ("Search apps, files and settings…", self.palette.muted)
            } else {
                (self.query.as_str(), self.palette.text)
            };
            paint.text(
                self.fonts.input,
                text,
                self.layout.edit,
                color,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }

    /// Where each source filter is drawn, for painting and for the pointer.
    fn filter_rects(&self, paint: &Paint) -> [RECT; 4] {
        let tabs = self.layout.tabs;
        let mut x = tabs.left;
        FILTERS.map(|(label, _)| {
            let width = paint.text_width(self.fonts.footer, label) + self.s(26);
            let rect = RECT::new(x, tabs.top, width, tabs.h());
            x = rect.right + self.s(6);
            rect
        })
    }

    pub(crate) fn chip_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.layout.tabs.contains(x, y) {
            return None;
        }
        unsafe {
            let hdc = GetDC(self.hwnd);
            let rects = self.filter_rects(&self.paint_context(hdc));
            ReleaseDC(self.hwnd, hdc);
            rects.iter().position(|rect| rect.contains(x, y))
        }
    }

    fn paint_filters(&self, paint: &Paint) {
        let rects = self.filter_rects(paint);
        for (index, ((label, mask), rect)) in FILTERS.into_iter().zip(rects).enumerate() {
            let active = self.filter == mask;
            let radius = rect.h();
            if active {
                paint.fill_round(rect, radius, self.palette.accent);
            } else {
                if self.hover_chip == Some(index) {
                    paint.fill_round(rect, radius, self.palette.hover);
                }
                paint.stroke_round(rect, radius, self.palette.border, 1);
            }
            paint.text(
                self.fonts.footer,
                label,
                rect,
                if active {
                    self.palette.accent_text
                } else {
                    self.palette.text
                },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }

    fn paint_rows(&self, paint: &Paint) {
        let list = self.layout.list;
        let top = self.top_index();
        let mut y = list.top;
        // Clip like the real listbox does, so a last partial row shows.
        unsafe {
            let saved = SaveDC(paint.hdc);
            let clip = CreateRoundRectRgn(list.left, list.top, list.right + 1, list.bottom + 1, 0, 0);
            SelectClipRgn(paint.hdc, clip);
            for row_index in top..self.grouped.rows.len() {
                if y >= list.bottom {
                    break;
                }
                let height = self.row_height(row_index);
                self.paint_row(paint, row_index, RECT::new(list.left, y, list.w(), height));
                y += height;
            }
            RestoreDC(paint.hdc, saved);
            DeleteObject(clip);
        }
    }

    fn paint_row(&self, paint: &Paint, row_index: usize, rect: RECT) {
        match self.grouped.rows.get(row_index) {
            Some(Row::Header { section, count }) => {
                self.paint_header(paint, *section, *count, rect);
            }
            Some(Row::Hit { index, .. }) => {
                let Some(hit) = self.grouped.hits.get(*index) else {
                    return;
                };
                let marks = present::marks(&hit.item.title, &self.query);
                let subtitle = present::subtitle(hit, self.home.as_deref());
                let view = RowView {
                    selected: self.selected_row() == Some(row_index),
                    focused: self.focus() == super::app::Focus::List,
                    hovered: self.hover_row == Some(row_index),
                    marks: &marks,
                    subtitle: &subtitle,
                    icon: self.icons.get_for_hit(hit),
                };
                draw_row(paint, &self.fonts, rect, hit, view);
            }
            None => {}
        }
    }

    fn paint_header(&self, paint: &Paint, section: Section, count: usize, rect: RECT) {
        // Text sits low in the row: the space above separates the groups.
        let area = RECT::new(rect.left, rect.top + self.s(6), rect.w(), rect.h() - self.s(6));
        let mid = area.top + area.h() / 2;
        let mut x = rect.left + self.s(14);
        let label = section.label();
        if section == Section::BestMatch {
            if let Some(entry) = &self.spark_glyph {
                let size = self.s(12);
                draw_raster(paint, &entry.raster, RECT::new(x, mid - size / 2, size, size));
                x += size + self.s(6);
            }
        }
        let width = paint.text_width(self.fonts.section, label);
        paint.text(
            self.fonts.section,
            label,
            RECT::new(x, area.top, width, area.h()),
            self.palette.text,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        if section != Section::BestMatch {
            paint.text(
                self.fonts.footer,
                &count.to_string(),
                RECT::new(x + width + self.s(8), area.top, self.s(60), area.h()),
                self.palette.muted,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }

    fn paint_scroll(&self, paint: &Paint) {
        let rows = self.grouped.row_count();
        let list = self.layout.list;
        let row_h = self.row_h().max(1);
        let visible = (list.h() / row_h).max(1) as usize;
        if rows <= visible {
            return;
        }
        let strip = self.layout.scroll;
        let track = list.h();
        let thumb = (track * visible as i32 / rows as i32).max(self.s(26));
        let max_top = rows.saturating_sub(visible) as i32;
        let top = (self.top_index() as i32).min(max_top);
        let y = list.top + (track - thumb) * top / max_top.max(1);
        paint.fill_round(
            RECT::new(strip.left, y, strip.w(), thumb),
            self.s(2),
            self.palette.scroll,
        );
    }

    fn paint_footer(&self, paint: &Paint) {
        let footer = self.layout.footer;
        paint.fill(footer, self.palette.footer_bg);
        paint.line(footer.left, footer.top, footer.right, footer.top, self.palette.border, 1);
        let pad = self.s(16);
        let mid = footer.top + footer.h() / 2;
        let status = self.status_text();
        let status_w = paint.text_width(self.fonts.footer, &status);

        // Key hints, most useful first; what does not fit beside the status
        // is left out rather than overlapped.
        let hints: &[(&str, &str)] = if self.query.is_empty() && !self.grouped.hits.is_empty() {
            &[("Enter", "Open"), ("Ctrl+Shift+Bksp", "Clear history")]
        } else if self.grouped.hits.is_empty() {
            &[("Esc", "Close")]
        } else {
            &[("Enter", "Open"), ("Tab", "Actions"), ("Esc", "Close"), ("↑↓", "Move")]
        };
        let gap = self.s(16);
        let width_of = |(key, label): &(&str, &str)| {
            keycap_width(paint, &self.fonts, key)
                + self.s(6)
                + paint.text_width(self.fonts.footer, label)
        };
        let room = footer.w() - pad * 2 - status_w.min(footer.w() / 2) - gap;
        let mut used = 0;
        let shown = hints
            .iter()
            .take_while(|hint| {
                used += width_of(hint) + gap;
                used - gap <= room
            })
            .count();
        let total: i32 = hints[..shown].iter().map(|h| width_of(h) + gap).sum();
        let mut x = footer.right - pad - (total - gap).max(0);
        let status_right = if shown > 0 { x - gap } else { footer.right - pad };
        for (key, label) in &hints[..shown] {
            let key_w = draw_keycap(paint, &self.fonts, x, mid, key);
            x += key_w + self.s(6);
            let label_w = paint.text_width(self.fonts.footer, label);
            paint.text(
                self.fonts.footer,
                label,
                RECT::new(x, footer.top, label_w, footer.h()),
                self.palette.text,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            x += label_w + gap;
        }
        paint.text(
            self.fonts.footer,
            &status,
            RECT::new(
                footer.left + pad,
                footer.top,
                (status_right - pad).max(self.s(30)),
                footer.h(),
            ),
            self.palette.muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    fn paint_actions(&self, paint: &Paint) {
        let Some(actions) = &self.actions else {
            return;
        };
        let area = self.layout.actions;
        let chip_h = self.s(28);
        let y = area.top + (area.h() - chip_h) / 2;
        let mut x = area.left;
        let label_w = paint.text_width(self.fonts.section, "Actions") + self.s(12);
        paint.text(
            self.fonts.section,
            "Actions",
            RECT::new(x, area.top, label_w, area.h()),
            self.palette.muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        x += label_w;
        for (index, choice) in actions.choices.iter().enumerate() {
            let label = choice.label();
            let width = paint.text_width(self.fonts.footer, label) + self.s(24);
            if x + width > area.right {
                break;
            }
            let rect = RECT::new(x, y, width, chip_h);
            let active = index == actions.index;
            paint.fill_round(
                rect,
                self.s(12),
                if active {
                    self.palette.accent
                } else {
                    self.palette.surface
                },
            );
            if !active {
                paint.stroke_round(rect, self.s(12), self.palette.border, 1);
            }
            paint.text(
                self.fonts.footer,
                label,
                rect,
                if active {
                    self.palette.accent_text
                } else {
                    self.palette.text
                },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            x = rect.right + self.s(6);
        }
    }

    /// The footer's left side: how many results, and only what a person needs
    /// to know about file search. `--debug` adds the raw scan figures.
    pub(crate) fn status_text(&self) -> String {
        if let Some(notice) = &self.notice {
            return notice.clone();
        }
        let total = self.grouped.hits.len();
        let mut parts = Vec::new();
        // "0 results" under an empty box would only be noise.
        if total > 0 || !self.query.is_empty() {
            parts.push(format!(
                "{total} result{}",
                if total == 1 { "" } else { "s" }
            ));
        }
        if !self.query.is_empty() && self.filter.contains(Source::File) {
            let file = match (self.file_source, self.file_status) {
                (FileSourceKind::Disabled, _) => None,
                (_, ProviderStatus::Scanning) => Some("searching files…".to_string()),
                (_, ProviderStatus::Partial) => Some("some files not searched".to_string()),
                (_, ProviderStatus::Unavailable) => Some("no file index".to_string()),
                (_, ProviderStatus::Error) => Some("file search failed".to_string()),
                (source, _) if self.debug => Some(format!("files: {}", source.label())),
                _ => None,
            };
            parts.extend(file);
            if self.debug {
                parts.push(format!(
                    "{} scanned in {} ms",
                    self.file_scanned, self.file_elapsed_ms
                ));
            }
        }
        if self.debug {
            if let Some(last) = self.latencies.last() {
                parts.push(format!("last {last} ms"));
            }
        }
        if !self.hotkey_ok {
            parts.push(format!("hotkey {} unavailable", self.hotkey_label));
        }
        parts.join(" · ")
    }

    pub(crate) fn on_draw_item(&self, l_param: LPARAM) {
        let dis = unsafe { &*(l_param as *const DRAWITEMSTRUCT) };
        if dis.CtlID != LIST_ID as u32 || dis.itemID == u32::MAX {
            return;
        }
        // Compose each row off screen: filling and then drawing straight to
        // the listbox would flicker under the pointer.
        let item = dis.rcItem;
        let rect = RECT::new(0, 0, item.w(), item.h());
        unsafe {
            let hdc = CreateCompatibleDC(dis.hDC);
            let bitmap = CreateCompatibleBitmap(dis.hDC, rect.right, rect.bottom);
            let old = SelectObject(hdc, bitmap);
            let paint = self.paint_context(hdc);
            paint.fill(rect, self.palette.bg);
            self.paint_row(&paint, dis.itemID as usize, rect);
            BitBlt(dis.hDC, item.left, item.top, rect.right, rect.bottom, hdc, 0, 0, SRCCOPY);
            SelectObject(hdc, old);
            DeleteObject(bitmap);
            DeleteDC(hdc);
        }
    }

    /// Render the whole launcher (rows included) into an offscreen DIB.
    /// Returns `(width, height, bgra)`; `bgra` is empty when `capture` is
    /// false (latency measurement does not need the pixel copy).
    fn render_offscreen(&self, capture: bool) -> Option<(i32, i32, Vec<u8>)> {
        let width = self.layout.client.w().max(1);
        let height = self.layout.client.h().max(1);
        unsafe {
            let screen = GetDC(self.hwnd);
            if screen == 0 {
                return None;
            }
            let hdc = CreateCompatibleDC(screen);
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(screen, &bmi, 0, &mut bits, 0, 0);
            if hdc == 0 || bitmap == 0 || bits.is_null() {
                if hdc != 0 {
                    DeleteDC(hdc);
                }
                if bitmap != 0 {
                    DeleteObject(bitmap);
                }
                ReleaseDC(0, screen);
                return None;
            }
            let old = SelectObject(hdc, bitmap);
            let paint = self.paint_context(hdc);
            self.paint_scene(&paint, true);
            let pixels = if capture {
                std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize).to_vec()
            } else {
                Vec::new()
            };
            SelectObject(hdc, old);
            DeleteObject(bitmap);
            DeleteDC(hdc);
            ReleaseDC(0, screen);
            Some((width, height, pixels))
        }
    }

    pub(crate) fn save_screenshot(&self, path: &Path) -> std::io::Result<()> {
        let (width, height, pixels) =
            self.render_offscreen(true)
                .ok_or_else(|| std::io::Error::other("could not render screenshot"))?;
        write_bmp(path, width, height, &pixels)
    }

    /// Headless latency: no WM_PAINT arrives for a hidden window, so render the
    /// full scene into the cached back buffer and record the query-to-render
    /// time. This mirrors the visible paint path (no per-query DIB allocation).
    pub(crate) fn measure_offscreen_latency(&mut self) {
        let Some(started) = self.query_started.take() else {
            return;
        };
        let mut client = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut client);
            let reference = GetDC(self.hwnd);
            self.back.ensure(reference, client.w(), client.h());
            let render_start = Instant::now();
            if self.back.hdc != 0 {
                let paint = self.paint_context(self.back.hdc);
                self.paint_scene(&paint, true);
            }
            if self.debug {
                self.log
                    .write(format!("PHASE render={}us", render_start.elapsed().as_micros()));
            }
            ReleaseDC(self.hwnd, reference);
        }
        self.latencies.push(started.elapsed().as_millis() as u64);
        if self.latencies.len() > 1000 {
            self.latencies.remove(0);
        }
    }
}

fn write_bmp(path: &Path, width: i32, height: i32, bgra: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let row = width as usize * 3;
    let padded = (row + 3) & !3;
    let pixel_bytes = padded * height as usize;
    let file_size = 54 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..height).rev() {
        let mut written = 0usize;
        for x in 0..width {
            let index = ((y * width + x) * 4) as usize;
            out.push(bgra[index]);
            out.push(bgra[index + 1]);
            out.push(bgra[index + 2]);
            written += 3;
        }
        while written < padded {
            out.push(0);
            written += 1;
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::File::create(path)?;
    file.write_all(&out)
}
