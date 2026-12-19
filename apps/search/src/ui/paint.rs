//! Painting the launcher: the offscreen back buffer, the footer/action strip,
//! owner-drawn result rows and deterministic BMP screenshots.

use std::path::Path;

use search_core::engine::FileSourceKind;
use search_core::model::{ProviderStatus, Source, SourceMask};

use super::app::{App, LIST_ID};
use super::render::{draw_empty, draw_row, draw_seal, Paint, Theme};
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
        draw_seal(paint, self.layout.seal);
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
            self.palette.border,
            1,
        );

        if self.actions.is_some() {
            self.paint_actions(paint);
        }

        if self.rows.is_empty() {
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
        let row_h = self.row_h();
        if row_h <= 0 {
            return;
        }
        let visible = (list.h() / row_h).max(1) as usize;
        let top = self.top_index();
        for slot in 0..visible {
            let index = top + slot;
            let Some(hit) = self.rows.get(index) else {
                break;
            };
            let rect = RECT::new(
                list.left,
                list.top + slot as i32 * row_h,
                list.w(),
                row_h,
            );
            draw_row(
                paint,
                &self.fonts,
                rect,
                hit,
                index == self.selected,
                self.focus() == super::app::Focus::List,
            );
        }
    }

    fn paint_scroll(&self, paint: &Paint) {
        let total = self.rows.len();
        let list = self.layout.list;
        let row_h = self.row_h().max(1);
        let visible = (list.h() / row_h).max(1) as usize;
        if total <= visible {
            return;
        }
        let strip = self.layout.scroll;
        let track = list.h();
        let thumb = (track * visible as i32 / total as i32).max(self.s(26));
        let max_top = (total - visible) as i32;
        let top = self.top_index().min(max_top as usize) as i32;
        let y = list.top + (track - thumb) * top / max_top.max(1);
        paint.fill_round(RECT::new(strip.left, y, strip.w(), thumb), self.s(2), self.palette.scroll);
    }

    fn paint_footer(&self, paint: &Paint) {
        let footer = self.layout.footer;
        paint.fill(footer, self.palette.footer_bg);
        paint.line(footer.left, footer.top, footer.right, footer.top, self.palette.border, 1);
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
                    self.palette.surface_alt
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

        let hints = "↑↓ move · Enter open · Tab actions · Esc hide";
        let hints_w = paint.text_width(self.fonts.footer, hints);
        let hints_left = footer.right - pad - hints_w;
        if hints_left > x + self.s(40) {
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
        let label = "Actions";
        paint.text(
            self.fonts.section,
            label,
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
                    self.palette.surface_alt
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
        let mut parts = vec![format!(
            "{} result{}",
            self.rows.len(),
            if self.rows.len() == 1 { "" } else { "s" }
        )];
        if !self.query.is_empty() && self.filter.contains(Source::File) {
            parts.push(format!("files: {}", self.file_source.label()));
            if self.file_source != FileSourceKind::Disabled {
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
        let Some(hit) = self.rows.get(dis.itemID as usize) else {
            return;
        };
        let paint = Paint {
            hdc: dis.hDC,
            dpi: self.dpi,
            palette: self.palette,
            theme: self.theme,
        };
        draw_row(
            &paint,
            &self.fonts,
            dis.rcItem,
            hit,
            dis.itemID as usize == self.selected,
            self.focus() == super::app::Focus::List,
        );
    }

    /// Render the whole launcher (including rows) into a DIB and save a 24-bit
    /// BMP. Deterministic: does not read the screen, so it works while covered.
    pub(crate) fn save_screenshot(&self, path: &Path) -> std::io::Result<()> {
        let width = self.layout.client.w().max(1);
        let height = self.layout.client.h().max(1);
        unsafe {
            let screen = GetDC(self.hwnd);
            if screen == 0 {
                return Err(std::io::Error::other("no screen DC"));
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
                return Err(std::io::Error::other("could not create screenshot surface"));
            }
            let old = SelectObject(hdc, bitmap);
            let paint = self.paint_context(hdc);
            self.paint_scene(&paint, true);
            let pixels = std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize);
            let result = write_bmp(path, width, height, pixels);
            SelectObject(hdc, old);
            DeleteObject(bitmap);
            DeleteDC(hdc);
            ReleaseDC(0, screen);
            result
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
