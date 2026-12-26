//! Painting the launcher: the offscreen back buffer, sectioned result rows,
//! footer/action strip and deterministic BMP screenshots.

use std::path::Path;
use std::time::Instant;

use search_core::model::{ProviderStatus, Source, SourceMask};

use super::app::{App, LIST_ID};
use super::render::{
    draw_empty, draw_raster, draw_raster_clipped_round, draw_row, Paint, Theme,
};
use super::sections::{Row, Section};
use super::win32::*;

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
            Some(Row::Header { .. }) => self.s(24),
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
                self.s(12),
                self.palette.border,
                1,
            );
        }

        // The seal: rounded cobalt tile with the cached antialiased magnifier.
        paint.fill_round(self.layout.seal, self.s(5), self.palette.accent);
        match &self.seal_glyph {
            Some(entry) => {
                draw_raster_clipped_round(paint, &entry.raster, self.layout.seal, self.s(5))
            }
            None => super::render::draw_seal(paint, self.layout.seal),
        }

        if draw_rows {
            // Child EDIT/STATIC windows are not part of the offscreen
            // screenshot, so render the input text here for captures.
            let (text, color) = if self.query.is_empty() {
                ("Search apps, files and settings…".to_string(), self.palette.muted)
            } else {
                (self.query.clone(), self.palette.text)
            };
            paint.text(
                self.fonts.input,
                &text,
                self.layout.edit,
                color,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        paint.line(
            self.s(14),
            self.layout.header_rule_y,
            client.right - self.s(14),
            self.layout.header_rule_y,
            self.palette.rule,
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
            );
        } else {
            if draw_rows {
                self.paint_rows(paint);
            }
            self.paint_scroll(paint);
        }

        self.paint_footer(paint);
    }

    fn paint_rows(&self, paint: &Paint) {
        let list = self.layout.list;
        let top = self.top_index();
        let mut y = list.top;
        for row_index in top..self.grouped.rows.len() {
            let height = self.row_height(row_index);
            if y + height > list.bottom {
                break;
            }
            let rect = RECT::new(list.left, y, list.w(), height);
            self.paint_row(paint, row_index, rect);
            y += height;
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
                let icon = self.icons.get_for_hit(hit);
                draw_row(
                    paint,
                    &self.fonts,
                    rect,
                    hit,
                    self.selected_row() == Some(row_index),
                    self.focus() == super::app::Focus::List,
                    icon,
                );
            }
            None => {}
        }
    }

    fn paint_header(&self, paint: &Paint, section: Section, count: usize, rect: RECT) {
        let mid = rect.top + rect.h() / 2;
        let mut x = rect.left + self.s(18);
        let label = section.label().to_uppercase();
        let accent = section == Section::BestMatch;
        if accent {
            if let Some(entry) = &self.spark_glyph {
                let size = self.s(12);
                draw_raster(
                    paint,
                    &entry.raster,
                    RECT::new(x, mid - size / 2, size, size),
                );
                x += size + self.s(6);
            }
        }
        let color = if accent {
            self.palette.accent
        } else {
            self.palette.muted
        };
        paint.text(
            self.fonts.section,
            &label,
            RECT::new(x, rect.top, self.s(220), rect.h()),
            color,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        x += paint.text_width(self.fonts.section, &label) + self.s(6);
        let count_text = count.to_string();
        paint.text(
            self.fonts.section,
            &count_text,
            RECT::new(x, rect.top, self.s(40), rect.h()),
            self.palette.muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        x += paint.text_width(self.fonts.section, &count_text) + self.s(10);
        let right = rect.right - self.s(18);
        if right > x {
            paint.line(x, mid, right, mid, self.palette.rule, 1);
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
        paint.line(footer.left, footer.top, footer.right, footer.top, self.palette.rule, 1);
        let pad = self.s(14);
        let chip_h = self.s(18);
        let chip_y = footer.top + (footer.h() - chip_h) / 2;
        let mut x = pad;
        let chips: [(&str, SourceMask); 4] = [
            ("All", SourceMask::ALL),
            ("Apps", SourceMask::APPS),
            ("Settings", SourceMask::SETTINGS),
            ("Files", SourceMask::FILES),
        ];
        for (label, mask) in chips {
            let width = paint.text_width(self.fonts.footer, label) + self.s(14);
            let rect = RECT::new(x, chip_y, width, chip_h);
            let active = self.filter == mask;
            paint.fill_round(
                rect,
                self.s(9),
                if active {
                    self.palette.accent
                } else {
                    self.palette.chip_bg
                },
            );
            paint.text(
                self.fonts.footer,
                label,
                rect,
                if active {
                    self.palette.accent_text
                } else {
                    self.palette.muted
                },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            x = rect.right + self.s(5);
        }

        let hints = if self.query.is_empty() && !self.grouped.hits.is_empty() {
            "↑↓ move · Enter open · Ctrl+Shift+Bksp clear"
        } else {
            "↑↓ move · Enter open · Tab actions · Esc hide"
        };
        let hints_w = paint.text_width(self.fonts.footer, hints);
        let hints_left = footer.right - pad - hints_w;
        // At high DPI (or narrow windows) the footer cannot hold chips,
        // status and hints: drop the hints rather than overlap the status.
        if hints_left > x + self.s(120) {
            paint.text(
                self.fonts.footer,
                hints,
                RECT::new(hints_left, footer.top, hints_w, footer.h()),
                self.palette.muted,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        let status = self.status_text();
        paint.text(
            self.fonts.footer,
            &status,
            RECT::new(
                x + self.s(6),
                footer.top,
                (hints_left.max(footer.right - pad) - x - self.s(12)).max(self.s(30)),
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
        let pad = self.s(14);
        let chip_h = self.s(20);
        let y = area.top + (area.h() - chip_h) / 2;
        let mut x = pad;
        paint.text(
            self.fonts.section,
            "Actions",
            RECT::new(x, area.top, self.s(52), area.h()),
            self.palette.muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        x += self.s(54);
        for (index, choice) in actions.choices.iter().enumerate() {
            let label = choice.label();
            let width = paint.text_width(self.fonts.footer, label) + self.s(16);
            if x + width > area.right - pad {
                break;
            }
            let rect = RECT::new(x, y, width, chip_h);
            let active = index == actions.index;
            paint.fill_round(
                rect,
                self.s(10),
                if active {
                    self.palette.accent
                } else {
                    self.palette.chip_bg
                },
            );
            if !active {
                paint.stroke_round(rect, self.s(10), self.palette.border, 1);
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

    pub(crate) fn status_text(&self) -> String {
        if let Some(notice) = &self.notice {
            return notice.clone();
        }
        let total = self.grouped.hits.len();
        let mut parts = vec![format!(
            "{total} result{}",
            if total == 1 { "" } else { "s" }
        )];
        if !self.query.is_empty() && self.filter.contains(Source::File) {
            parts.push(format!("files: {}", self.file_source.label()));
            if self.file_source != search_core::engine::FileSourceKind::Disabled {
                match self.file_status {
                    ProviderStatus::Scanning => parts.push("searching".into()),
                    ProviderStatus::Partial => parts.push("partial".into()),
                    ProviderStatus::Unavailable => parts.push("no index".into()),
                    ProviderStatus::Error => parts.push("error".into()),
                    _ => {}
                }
            }
            if self.file_scanned > 0 {
                parts.push(format!("{} scanned", self.file_scanned));
            }
            if self.file_elapsed_ms > 0 {
                parts.push(format!("{} ms", self.file_elapsed_ms));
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
        let paint = Paint {
            hdc: dis.hDC,
            dpi: self.dpi,
            palette: self.palette,
            theme: self.theme,
        };
        self.paint_row(&paint, dis.itemID as usize, dis.rcItem);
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
