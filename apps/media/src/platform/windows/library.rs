#![allow(unsafe_code)]

use super::*;
use crate::{decode_bytes, LibraryBrowse, LibraryRow, LoftyTagReader, MediaError};
use design_tokens::ui::{shiori_layout, Metrics};
use design_tokens::TokenSet;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    FrameRect, GetTextExtentPoint32W, SelectObject, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE,
    DT_VCENTER,
};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_FOCUS, ODS_SELECTED, ODT_LISTBOX,
};

impl Host {
    pub(super) fn add_library_folder(&mut self) {
        let selected = dialogs::choose_folder(self.hwnd, "Add a local music folder");
        let result = match selected {
            Ok(Some(path)) => self
                .session
                .add_music_folder(&path, &LoftyTagReader)
                .map(|_| ()),
            Ok(None) => return,
            Err(error) => Err(error),
        };
        if result.is_ok() {
            let warnings: Vec<String> = self
                .session
                .music()
                .warnings()
                .iter()
                .skip(self.library_warning_count)
                .cloned()
                .collect();
            self.library_warning_count = self.session.music().warnings().len();
            self.notices.extend(warnings);
            self.library_browse = LibraryBrowse::All;
            self.library_filter = None;
            self.library_mode = true;
            self.populate_library();
        }
        self.finish(result, false);
        self.resize();
    }

    pub(super) fn show_library(&mut self) {
        self.library_mode = true;
        self.populate_library();
        self.resize();
    }

    pub(super) fn set_library_browse(&mut self, browse: LibraryBrowse) {
        self.library_browse = browse;
        self.library_filter = None;
        self.library_mode = true;
        self.populate_library();
        self.resize();
    }

    pub(super) fn library_back(&mut self) {
        self.library_filter = None;
        self.populate_library();
        self.invalidate();
    }

    pub(super) fn populate_library(&mut self) {
        let query = window_text(self.library_search);
        self.library_rows =
            self.session
                .music_rows(self.library_browse, self.library_filter.as_deref(), &query);
        unsafe {
            SendMessageW(self.library_list, LB_RESETCONTENT, None, None);
            for row in &self.library_rows {
                let text = wide_null(&format!("{} — {}", row.label, row.detail));
                SendMessageW(
                    self.library_list,
                    LB_ADDSTRING,
                    None,
                    Some(LPARAM(text.as_ptr() as isize)),
                );
            }
            if !self.library_rows.is_empty() {
                SendMessageW(self.library_list, LB_SETCURSEL, Some(WPARAM(0)), None);
            }
        }
        self.update_library_cover();
        self.update_title();
        self.update_status();
        self.invalidate();
    }

    pub(super) fn selected_library_row(&self) -> Option<LibraryRow> {
        let index = unsafe { SendMessageW(self.library_list, LB_GETCURSEL, None, None) }.0;
        if index < 0 {
            return None;
        }
        self.library_rows.get(index as usize).cloned()
    }

    pub(super) fn library_selection_changed(&mut self) {
        self.update_library_cover();
        self.invalidate();
    }

    pub(super) fn update_library_cover(&mut self) {
        self.library_cover = None;
        let Some(row) = self.selected_library_row() else {
            return;
        };
        let Some(index) = row.track else {
            return;
        };
        let result = self
            .session
            .music()
            .cover(index, &LoftyTagReader)
            .and_then(|cover| {
                cover
                    .map(|cover| {
                        decode_bytes(&cover.data).and_then(|image| {
                            Dib::from_image(&image, self.theme).map_err(MediaError::from)
                        })
                    })
                    .transpose()
            });
        match result {
            Ok(cover) => self.library_cover = cover,
            Err(error) => self.status = Some(format!("Cover art unavailable: {error}")),
        }
    }

    pub(super) fn library_activate(&mut self) {
        let Some(row) = self.selected_library_row() else {
            return;
        };
        if let Some(group) = row.group {
            self.library_filter = Some(group);
            self.populate_library();
            return;
        }
        let Some(index) = row.track else {
            return;
        };
        match self.session.music().track_path(index) {
            Ok(path) => {
                self.open_path(&path);
                let opened = self
                    .session
                    .current_item()
                    .is_some_and(|item| item.path() == path);
                if opened && self.status.is_none() {
                    let result = self.session.start_playback();
                    self.finish(result, false);
                }
            }
            Err(error) => self.finish(Err(error), false),
        }
    }

    pub(super) fn queue_next_selected(&mut self) {
        let result = self
            .selected_library_row()
            .and_then(|row| row.track)
            .ok_or_else(|| MediaError::new("select a track before choosing queue next"))
            .and_then(|index| self.session.queue_next_music(index));
        self.finish(result, false);
    }

    pub(super) fn measure_library_item(&self, item: &mut MEASUREITEMSTRUCT) {
        if item.CtlType == ODT_LISTBOX && item.CtlID == ID_LIBRARY_LIST as u32 {
            item.itemHeight = scaled(56, dpi_scale(self.hwnd)) as u32;
        }
    }

    pub(super) fn draw_library_item(&self, item: &mut DRAWITEMSTRUCT) {
        if item.CtlType != ODT_LISTBOX
            || item.CtlID != ID_LIBRARY_LIST as u32
            || item.hwndItem != self.library_list
        {
            return;
        }
        let Some(row) = self.library_rows.get(item.itemID as usize) else {
            return;
        };
        let selected = item.itemState.0 & ODS_SELECTED.0 != 0;
        let focused = item.itemState.0 & ODS_FOCUS.0 != 0;
        let rectangle = item.rcItem;
        fill(
            item.hDC,
            &rectangle,
            if selected {
                self.theme.surface_raised
            } else {
                self.theme.background
            },
        );
        let border = RECT {
            left: rectangle.left,
            top: rectangle.bottom - 1,
            right: rectangle.right,
            bottom: rectangle.bottom,
        };
        fill(
            item.hDC,
            &border,
            if selected {
                self.theme.accent
            } else {
                self.theme.border
            },
        );
        let previous_font = unsafe { SelectObject(item.hDC, self.font.into()) };
        let dpi = unsafe { GetDpiForWindow(self.hwnd) };
        let padding = scaled(8, dpi_scale(self.hwnd));
        let bounds = design_tokens::ui::Rect {
            left: rectangle.left + padding,
            top: rectangle.top,
            right: rectangle.right - padding,
            bottom: rectangle.bottom - 1,
        };
        let label: Vec<u16> = row.label.encode_utf16().collect();
        let mut label_size = SIZE::default();
        unsafe {
            let _ = GetTextExtentPoint32W(item.hDC, &label, &mut label_size);
        }
        let layout = shiori_layout(bounds, label_size.cx, label_size.cy, dpi);
        let mut label_rect = rect_from_token(layout.text);
        if selected {
            if let Some(ribbon) = layout.ribbon {
                let rose = TokenSet::embedded()
                    .palette_color("rose")
                    .unwrap_or(self.theme.accent_fill);
                fill(item.hDC, &rect_from_token(ribbon), rose);
            }
        } else {
            label_rect = rect_from_token(bounds);
        }
        draw_text(
            item.hDC,
            &mut label_rect,
            &row.label,
            if selected {
                self.theme.accent
            } else {
                self.theme.text
            },
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        let mut detail_rect = RECT {
            left: label_rect.left,
            top: (label_rect.bottom + 1).min(rectangle.bottom - 1),
            right: rectangle.right - padding,
            bottom: rectangle.bottom - 1,
        };
        draw_text(
            item.hDC,
            &mut detail_rect,
            &row.detail,
            self.theme.text_muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        if focused {
            let width = Metrics::scale(Metrics::standard().focus_width, dpi);
            let brush =
                Brush(unsafe { CreateSolidBrush(COLORREF(colorref(self.theme.focus_ring))) });
            for inset in 0..width {
                let focus = RECT {
                    left: rectangle.left + inset,
                    top: rectangle.top + inset,
                    right: rectangle.right - inset,
                    bottom: rectangle.bottom - inset,
                };
                unsafe { FrameRect(item.hDC, &focus, brush.0) };
            }
        }
        unsafe { SelectObject(item.hDC, previous_font) };
    }

    pub(super) fn paint_library(&self, hdc: HDC, width: i32, surface_height: i32) {
        let scale = dpi_scale(self.hwnd);
        let maximum = scaled(180, scale);
        let x = scaled(16, scale);
        let y = scaled(56, scale);
        if let Some(cover) = &self.library_cover {
            let scale = (maximum as f64 / cover.width as f64)
                .min(maximum as f64 / cover.height as f64)
                .min(1.0);
            let width = (cover.width as f64 * scale).round() as i32;
            let height = (cover.height as f64 * scale).round() as i32;
            draw_dib(hdc, cover, x, y, width.max(1), height.max(1));
        } else {
            let mut rectangle = RECT {
                left: x,
                top: y,
                right: x + maximum,
                bottom: y + scaled(32, scale),
            };
            draw_text(
                hdc,
                &mut rectangle,
                "No cover art",
                self.theme.text_muted,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }
        let mut instructions = RECT {
            left: x,
            top: y + maximum + scaled(16, scale),
            right: (x + maximum + scaled(160, scale)).min(width),
            bottom: surface_height,
        };
        draw_text(
            hdc,
            &mut instructions,
            "Choose folders with Library > Add folder. Open an artist or album to filter. Queue next puts the selected track before the current FIFO queue.",
            self.theme.text_muted,
            DT_LEFT | DT_WORDBREAK,
        );
    }

    pub(super) fn resize_library(&self, width: i32, surface_height: i32) {
        let visible = self.library_mode;
        unsafe {
            let _ = ShowWindow(self.library_search, if visible { SW_SHOW } else { SW_HIDE });
            let _ = ShowWindow(self.library_list, if visible { SW_SHOW } else { SW_HIDE });
        }
        if !visible {
            return;
        }
        let scale = dpi_scale(self.hwnd);
        let margin = scaled(16, scale);
        let search_height = scaled(32, scale);
        let cover_width = scaled(200, scale);
        unsafe {
            SendMessageW(
                self.library_list,
                LB_SETITEMHEIGHT,
                Some(WPARAM(0)),
                Some(LPARAM(scaled(56, scale) as isize)),
            );
            let _ = MoveWindow(
                self.library_search,
                margin,
                margin,
                (width - 2 * margin).max(1),
                search_height,
                true,
            );
            let _ = MoveWindow(
                self.library_list,
                cover_width,
                margin + search_height + scaled(8, scale),
                (width - cover_width - margin).max(1),
                (surface_height - margin - search_height - scaled(8, scale)).max(1),
                true,
            );
        }
    }
}

fn rect_from_token(rectangle: design_tokens::ui::Rect) -> RECT {
    RECT {
        left: rectangle.left,
        top: rectangle.top,
        right: rectangle.right,
        bottom: rectangle.bottom,
    }
}

fn window_text(hwnd: HWND) -> String {
    unsafe {
        let length = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0_u16; length + 1];
        GetWindowTextW(hwnd, &mut buffer);
        let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(length);
        String::from_utf16_lossy(&buffer[..end])
    }
}
