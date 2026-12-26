//! Layout and drawing of the main window. All sizes are 96-DPI units passed
//! through `dscale`; all colors come from the theme.
use super::*;
use crate::icons::Glyph;

/// One line of the details list.
pub(crate) enum Row {
    Group(DateGroup, usize),
    Entry(usize),
}

/// Name, date, type and size columns of a row. Narrow panes drop the type,
/// then the date; a dropped column has no width.
pub(crate) fn columns(r: RECT) -> [RECT; 4] {
    let pad = dscale(12);
    let avail = (r.w() - 2 * pad).max(0);
    let size_w = (avail / 4).min(dscale(92));
    let date_w = if avail >= dscale(360) { dscale(144) } else { 0 };
    let type_w = if avail >= dscale(560) {
        (avail / 4).min(dscale(180))
    } else {
        0
    };
    let name_w = (avail - size_w - date_w - type_w).max(0);
    let mut x = r.left + pad;
    [name_w, date_w, type_w, size_w].map(|w| {
        let c = RECT::new(x, r.top, w, r.h());
        x += w;
        c
    })
}

fn one_line() -> u32 {
    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX
}
fn right_line() -> u32 {
    DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX
}
fn centered() -> u32 {
    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX
}

fn glyph_in(g: &mut Gdi, glyph: Glyph, area: RECT, size: i32, color: u32) {
    icons::draw(g.hdc, glyph, area, dscale(size), color);
}

/// The icon of a favourite or breadcrumb folder, by its name.
fn folder_glyph(p: &Path) -> (Glyph, usize) {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match name.as_str() {
        "desktop" => (Glyph::Desktop, 0),
        "downloads" => (Glyph::Download, 1),
        "documents" => (Glyph::Document, 0),
        "pictures" | "screenshots" => (Glyph::Picture, 3),
        "music" => (Glyph::Music, 2),
        "videos" => (Glyph::Video, 4),
        _ => (Glyph::Folder, 5),
    }
}

fn folder_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

impl App {
    pub(crate) fn theme(&self) -> Theme {
        match self.contrast {
            Some(t) => t,
            None => Theme::new(self.dark, self.accent),
        }
    }

    // -- layout -----------------------------------------------------------

    pub(crate) fn relayout(&mut self, w: i32, h: i32) {
        let w = w.max(dscale(760));
        let h = h.max(dscale(480));
        self.client = RECT::new(0, 0, w, h);
        let dual = self.tab().dual;
        let view = self.active_pane().prefs.view;
        let mut buttons: Vec<Button> = Vec::new();
        let button = |x: i32, y: i32, w: i32, h: i32, action, glyph, label: &str, show| Button {
            rect: RECT::new(x, y, w, h),
            action,
            label: label.to_string(),
            icon: glyph,
            show_label: show,
        };

        let left = sidebar_w() + dscale(10);
        let right = w - dscale(18);

        // Navigation row: back, forward, up, refresh, breadcrumbs, search.
        let nav_y = tab_h() + dscale(8);
        let nav = dscale(34);
        let mut x = left;
        for (action, glyph, label) in [
            (Action::Back, Glyph::Back, "Back (Alt+Left)"),
            (Action::Forward, Glyph::Forward, "Forward (Alt+Right)"),
            (Action::Up, Glyph::Up, "Up (Backspace)"),
            (Action::Refresh, Glyph::Refresh, "Refresh"),
        ] {
            buttons.push(button(
                x,
                nav_y,
                nav,
                nav,
                action,
                Some(glyph),
                label,
                false,
            ));
            x += nav + dscale(2);
        }
        let search_w = (w / 4).clamp(dscale(190), dscale(300));
        let go_w = if self.edit_visible { nav } else { 0 };
        let crumb_x = x + dscale(8);
        let crumb_w = (right - crumb_x - search_w - go_w - dscale(12)).max(dscale(120));
        self.crumb_rect = RECT::new(crumb_x, nav_y, crumb_w, nav);
        // The EDIT control is one line tall, centred in the field.
        self.edit_rect = RECT::new(
            crumb_x + dscale(12),
            nav_y + dscale(7),
            crumb_w - dscale(20),
            dscale(20),
        );
        if self.edit_visible {
            buttons.push(button(
                crumb_x + crumb_w + dscale(4),
                nav_y,
                go_w,
                nav,
                Action::Go,
                Some(Glyph::Go),
                "Go",
                false,
            ));
        }
        self.filter_rect = RECT::new(right - search_w, nav_y, search_w, nav);

        // Command row. Labels go when the window is too narrow for them.
        let cy = tab_h() + nav_h() + dscale(4);
        let ch = dscale(34);
        let labels = right - left >= dscale(900);
        let mut cx = left;
        for (action, glyph, label, width) in [
            (Action::NewFolder, Glyph::NewFolder, "New folder", 116),
            (Action::Cut, Glyph::Cut, "Cut", 68),
            (Action::Copy, Glyph::Copy, "Copy", 76),
            (Action::Paste, Glyph::Paste, "Paste", 76),
            (Action::Rename, Glyph::Rename, "Rename", 94),
            (Action::Delete, Glyph::Trash, "Delete", 86),
        ] {
            let first = action == Action::NewFolder;
            let bw = if labels { dscale(width) } else { ch };
            buttons.push(button(cx, cy, bw, ch, action, Some(glyph), label, labels));
            // A wider gap after "New folder" holds a divider.
            cx += bw + dscale(if first { 13 } else { 2 });
        }
        let mut rx = right;
        for (action, glyph, label) in [
            (Action::More, Glyph::MoreHorizontal, "Help and shortcuts"),
            (Action::CycleAccent, Glyph::Accent, "Accent color"),
            (
                Action::ToggleTheme,
                if self.dark { Glyph::Sun } else { Glyph::Moon },
                if self.dark {
                    "Light theme"
                } else {
                    "Dark theme"
                },
            ),
            (Action::TogglePreview, Glyph::Eye, "Preview (F3)"),
            (
                Action::ToggleDual,
                if dual { Glyph::Single } else { Glyph::Dual },
                if dual { "Single pane" } else { "Dual pane" },
            ),
            (Action::Storage, Glyph::Treemap, "Storage treemap"),
            (
                Action::ToggleView,
                match view {
                    ViewMode::Details => Glyph::Grid,
                    ViewMode::Icons => Glyph::Treemap,
                    ViewMode::Treemap => Glyph::List,
                },
                "Change view",
            ),
            (Action::SortCycle, Glyph::Sort, "Change sort order"),
        ] {
            rx -= ch;
            buttons.push(button(rx, cy, ch, ch, action, Some(glyph), label, false));
            rx -= dscale(2);
        }
        self.buttons = buttons;
        // Geometry is applied by flush_edits after the lock is released.
        self.pending_geometry = true;

        // Tabs. The close button comes first so it wins the hit test.
        let mut tabs = Vec::new();
        let new_w = dscale(32);
        let room = w - sidebar_w() - new_w - dscale(24);
        let step = (room / self.tabs.len().max(1) as i32).min(dscale(210));
        let mut tx = sidebar_w();
        for i in 0..self.tabs.len() {
            let pane = &self.tabs[i].panes[self.tabs[i].active];
            let title = if pane.home {
                "Home".to_string()
            } else {
                folder_name(&pane.path)
            };
            let tw = (step - dscale(4)).max(dscale(30));
            tabs.push(button(
                tx + tw - dscale(28),
                dscale(10),
                dscale(22),
                dscale(22),
                Action::CloseTab(i),
                Some(Glyph::Close),
                "Close tab",
                false,
            ));
            tabs.push(button(
                tx,
                dscale(6),
                tw,
                tab_h() - dscale(6),
                Action::Tab(i),
                None,
                &title,
                true,
            ));
            tx += step;
        }
        tabs.push(button(
            tx + dscale(2),
            dscale(8),
            new_w,
            dscale(28),
            Action::NewTab,
            Some(Glyph::Plus),
            "New tab (Ctrl+T)",
            false,
        ));
        self.tab_hits = tabs;
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    // -- painting ---------------------------------------------------------

    pub(crate) fn paint(&mut self, hdc: HDC) {
        let w = self.client.w().max(1);
        let h = self.client.h().max(1);
        let mem = unsafe { CreateCompatibleDC(hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, w, h) };
        let old = unsafe { SelectObject(mem, bmp) };
        let mut hits: Vec<Hit> = Vec::new();
        {
            let mut g = Gdi::new(mem);
            self.draw(&mut g, &mut hits);
        }
        unsafe {
            BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
        self.hits = hits;
    }

    fn hovered(&self, a: &Action) -> bool {
        self.hover_action.as_ref() == Some(a)
    }

    /// Commands that have nothing to act on are drawn muted.
    fn available(&self, a: &Action) -> bool {
        match a {
            Action::Cut | Action::Copy | Action::Rename | Action::Delete => {
                self.active_pane().sel.focused().is_some()
            }
            Action::Paste => self.clipboard.is_some() && !self.active_pane().home,
            Action::NewFolder => !self.active_pane().home,
            _ => true,
        }
    }

    pub(crate) fn draw(&mut self, g: &mut Gdi, hits: &mut Vec<Hit>) {
        let t = self.theme();
        set_edit_colors(t.text, t.panel);
        let client = self.client;
        g.fill(client, t.chrome);
        let card = RECT::new(
            sidebar_w(),
            tab_h(),
            client.w() - sidebar_w() - dscale(8),
            client.h() - tab_h() - dscale(8),
        );
        g.fill_round(card, dscale(10), t.panel);
        g.frame_round(card, dscale(10), t.line);
        self.draw_tabs(g, &t, hits);
        self.draw_bars(g, &t, hits);
        self.draw_sidebar(g, &t, hits);

        let dual = self.tab().dual;
        for p in 0..if dual { 2 } else { 1 } {
            let r = self.pane_rect(p);
            self.draw_pane(g, &t, p, r, hits);
        }
        if self.preview {
            let top = tab_h() + bar_h();
            let r = RECT::new(
                client.w() - preview_w() - dscale(16),
                top,
                preview_w(),
                (client.h() - top - status_h() - dscale(8)).max(0),
            );
            self.draw_preview(g, &t, r);
        }
        self.draw_status(g, &t);
        self.draw_tooltip(g, &t);
    }

    fn draw_tabs(&self, g: &mut Gdi, t: &Theme, hits: &mut Vec<Hit>) {
        let small = self.fonts.small;
        // Tabs under their close buttons.
        for b in &self.tab_hits {
            let Action::Tab(i) = b.action else { continue };
            let active = i == self.active_tab;
            let hover = self.hovered(&b.action) || self.hovered(&Action::CloseTab(i));
            let (mut ink, mut soft) = (t.muted, t.muted);
            if active {
                // Flat bottom edge joins the card.
                g.fill_round(b.rect, dscale(9), t.panel);
                g.frame_round(b.rect, dscale(9), t.line);
                g.fill(
                    RECT::new(
                        b.rect.left + 1,
                        b.rect.bottom - dscale(9),
                        b.rect.w() - 2,
                        dscale(10),
                    ),
                    t.panel,
                );
                (ink, soft) = (t.text, t.muted);
            } else if hover {
                g.fill_round(
                    RECT::new(b.rect.left, b.rect.top + dscale(2), b.rect.w(), dscale(30)),
                    dscale(8),
                    t.hover,
                );
                (ink, soft) = (t.on_hover, t.muted_hover);
            }
            let pane = &self.tabs[i].panes[self.tabs[i].active];
            let (glyph, hue) = if pane.home {
                (Glyph::Home, 0)
            } else {
                folder_glyph(&pane.path)
            };
            let row = RECT::new(b.rect.left, dscale(6), b.rect.w(), dscale(30));
            glyph_in(
                g,
                glyph,
                RECT::new(row.left + dscale(10), row.top, dscale(18), row.h()),
                16,
                if hover && !active { ink } else { t.hue(hue) },
            );
            g.text(
                RECT::new(
                    row.left + dscale(36),
                    row.top,
                    row.w() - dscale(68),
                    row.h(),
                ),
                &b.label,
                small,
                ink,
                one_line(),
            );
            let close = self
                .tab_hits
                .iter()
                .find(|c| c.action == Action::CloseTab(i));
            if let Some(c) = close {
                if self.hovered(&c.action) {
                    g.fill_round(c.rect, dscale(5), t.selected);
                    glyph_in(g, Glyph::Close, c.rect, 12, t.on_selected);
                } else {
                    glyph_in(g, Glyph::Close, c.rect, 12, soft);
                }
            }
        }
        for b in &self.tab_hits {
            if b.action == Action::NewTab {
                let mut ink = t.text;
                if self.hovered(&b.action) {
                    g.fill_round(b.rect, dscale(7), t.hover);
                    ink = t.on_hover;
                }
                glyph_in(g, Glyph::Plus, b.rect, 16, ink);
            }
            hits.push(Hit {
                rect: b.rect,
                action: b.action.clone(),
            });
        }
    }

    fn draw_bars(&self, g: &mut Gdi, t: &Theme, hits: &mut Vec<Hit>) {
        let small = self.fonts.small;
        for b in &self.buttons {
            let enabled = self.available(&b.action);
            let on = matches!(
                (&b.action, self.preview, self.tab().dual),
                (Action::TogglePreview, true, _) | (Action::ToggleDual, _, true)
            );
            let mut ink = if enabled { t.text } else { t.muted };
            if self.hovered(&b.action) && enabled {
                g.fill_round(b.rect, dscale(7), t.hover);
                ink = t.on_hover;
            } else if on {
                g.fill_round(b.rect, dscale(7), t.selected);
                ink = t.on_selected;
            }
            let disabled = if t.high_contrast {
                t.line
            } else {
                mix(t.muted, t.panel, 0.45)
            };
            if !enabled {
                ink = disabled;
            }
            if let Some(glyph) = b.icon {
                if b.show_label {
                    glyph_in(
                        g,
                        glyph,
                        RECT::new(b.rect.left + dscale(9), b.rect.top, dscale(18), b.rect.h()),
                        17,
                        ink,
                    );
                    g.text(
                        RECT::new(
                            b.rect.left + dscale(33),
                            b.rect.top,
                            b.rect.w() - dscale(35),
                            b.rect.h(),
                        ),
                        &b.label,
                        small,
                        ink,
                        one_line(),
                    );
                } else {
                    glyph_in(g, glyph, b.rect, 17, ink);
                }
            }
            if b.action == Action::NewFolder {
                g.fill(
                    RECT::new(
                        b.rect.right + dscale(6),
                        b.rect.top + dscale(7),
                        1,
                        b.rect.h() - dscale(14),
                    ),
                    t.line,
                );
            }
            hits.push(Hit {
                rect: b.rect,
                action: b.action.clone(),
            });
        }
        // Breadcrumb field, or the address field while editing.
        g.fill_round(self.crumb_rect, dscale(8), t.field);
        if self.edit_visible {
            g.fill_round(self.crumb_rect, dscale(8), t.panel);
            g.frame_round(self.crumb_rect, dscale(8), t.accent);
            if self.edit == 0 {
                // Headless render: stand in for the child EDIT control.
                let path = short_path(&self.active_pane().path);
                g.text(self.edit_rect, &path, small, t.text, one_line());
            }
        } else {
            g.frame_round(self.crumb_rect, dscale(8), t.line);
            self.draw_crumbs(g, t, self.crumb_rect, self.tab().active, hits);
        }
        // Search field with placeholder.
        let f = self.filter_rect;
        g.fill_round(f, dscale(8), t.panel);
        g.frame_round(f, dscale(8), t.border);
        glyph_in(
            g,
            Glyph::Search,
            RECT::new(f.left + dscale(10), f.top, dscale(16), f.h()),
            15,
            t.muted,
        );
        if self.filter_edit == 0 {
            let filter = &self.active_pane().filter;
            let (text, color) = if filter.is_empty() {
                (self.search_placeholder(), t.muted)
            } else {
                (filter.clone(), t.text)
            };
            g.text(
                RECT::new(f.left + dscale(34), f.top, f.w() - dscale(40), f.h()),
                &text,
                small,
                color,
                one_line(),
            );
        }
    }

    pub(crate) fn search_placeholder(&self) -> String {
        let p = self.active_pane();
        if p.home {
            "Search (Ctrl+F)".to_string()
        } else {
            format!("Search {} (Ctrl+F)", folder_name(&p.path))
        }
    }

    fn draw_tooltip(&self, g: &mut Gdi, t: &Theme) {
        let Some(h) = &self.hover_action else { return };
        let Some(b) = self
            .buttons
            .iter()
            .find(|b| &b.action == h && !b.show_label && !b.label.is_empty())
        else {
            return;
        };
        let font = self.fonts.tiny;
        let tw = g.text_width(&b.label, font) + dscale(16);
        let x = (b.rect.left + (b.rect.w() - tw) / 2)
            .min(self.client.w() - tw - dscale(10))
            .max(dscale(4));
        let r = RECT::new(x, b.rect.bottom + dscale(4), tw, dscale(24));
        g.fill_round(r, dscale(5), t.panel);
        g.frame_round(r, dscale(5), t.border);
        g.text(r, &b.label, font, t.text, centered());
    }

    /// Interactive breadcrumb trail. Clicking a segment navigates; clicking
    /// the empty rest of the field edits the path.
    fn draw_crumbs(
        &self,
        g: &mut Gdi,
        t: &Theme,
        rect: RECT,
        pane_idx: usize,
        hits: &mut Vec<Hit>,
    ) {
        let small = self.fonts.small;
        let pane = &self.tab().panes[pane_idx];
        if pane.home {
            g.text(
                RECT::new(rect.left + dscale(12), rect.top, dscale(80), rect.h()),
                "Home",
                small,
                t.text,
                one_line(),
            );
            hits.push(Hit {
                rect,
                action: Action::EditPath,
            });
            return;
        }
        let segs = crumbs(&pane.path);
        let sep = dscale(18);
        let pad = dscale(8);
        let avail = rect.w() - dscale(16);
        let widths: Vec<i32> = segs
            .iter()
            .map(|(s, _)| g.text_width(s, small).min(dscale(190)) + 2 * pad)
            .collect();
        let mut total: i32 = widths.iter().sum::<i32>() + sep * (segs.len() as i32 - 1).max(0);
        let mut start = 0usize;
        while total > avail && start + 1 < segs.len() {
            total -= widths[start] + sep;
            start += 1;
        }
        let mut x = rect.left + dscale(6);
        if start > 0 {
            g.text(
                RECT::new(x, rect.top, sep, rect.h()),
                "…",
                small,
                t.muted,
                centered(),
            );
            x += sep;
        }
        for i in start..segs.len() {
            let (label, path) = &segs[i];
            let w = widths[i].min(rect.right - x - dscale(4));
            if w <= 0 {
                break;
            }
            let last = i + 1 == segs.len();
            let r = RECT::new(x, rect.top + dscale(3), w, rect.h() - dscale(6));
            let action = Action::Crumb(pane_idx, path.clone());
            let mut ink = if last { t.text } else { t.muted };
            if self.hovered(&action) {
                g.fill_round(r, dscale(6), t.hover);
                ink = t.on_hover;
            }
            g.text(r, label, small, ink, centered());
            hits.push(Hit { rect: r, action });
            x += w;
            if !last {
                glyph_in(
                    g,
                    Glyph::ChevronRight,
                    RECT::new(x, rect.top, sep, rect.h()),
                    11,
                    t.muted,
                );
                x += sep;
            }
        }
        let used = x - rect.left;
        if used < rect.w() - dscale(8) {
            hits.push(Hit {
                rect: RECT::new(x, rect.top, rect.w() - used, rect.h()),
                action: Action::EditPath,
            });
        }
    }

    fn draw_status(&self, g: &mut Gdi, t: &Theme) {
        let small = self.fonts.small;
        let r = RECT::new(
            sidebar_w() + dscale(20),
            self.client.h() - status_h() - dscale(9),
            self.client.w() - sidebar_w() - dscale(48),
            status_h(),
        );
        g.fill(
            RECT::new(r.left - dscale(12), r.top, r.w() + dscale(24), 1),
            t.line,
        );
        let p = self.active_pane();
        let mut left = if p.home {
            let n = self.home_drives.len();
            format!("{n} drive{}", if n == 1 { "" } else { "s" })
        } else {
            let n = p.entries.len();
            format!("{n} item{}", if n == 1 { "" } else { "s" })
        };
        if !p.home && p.sel.count() > 0 {
            left.push_str(&format!("  ·  {} selected", p.sel.count()));
            let files = p
                .sel
                .indices()
                .into_iter()
                .filter_map(|i| p.entries.get(i))
                .filter(|e| !e.is_dir);
            let (count, bytes) = files.fold((0, 0u64), |(n, b), e| (n + 1, b + e.size));
            if count > 0 && count == p.sel.count() {
                left.push_str(&format!("  ·  {}", fmt_size(bytes)));
            }
        }
        if !p.home && !p.filter.is_empty() {
            left.push_str(&format!("  ·  filtered from {}", p.raw.len()));
        }
        let width = g.text_width(&left, small) + dscale(24);
        g.text(r, &left, small, t.muted, one_line());
        let mut right = self.status.clone();
        if self.tab().dual {
            if !right.is_empty() {
                right.push_str("  ·  ");
            }
            right.push_str(&format!("pane {}", self.tab().active + 1));
        }
        g.text(
            RECT::new(r.left + width, r.top, (r.w() - width).max(0), r.h()),
            &right,
            small,
            t.muted,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }

    // -- sidebar ------------------------------------------------------------

    fn draw_sidebar(&self, g: &mut Gdi, t: &Theme, hits: &mut Vec<Hit>) {
        let small = self.fonts.small;
        let tiny = self.fonts.tiny;
        let left = dscale(8);
        let width = sidebar_w() - dscale(16);
        let bottom = self.client.h() - dscale(8);
        let active_path = self.active_pane().path.clone();
        let user_profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let favorites: Vec<(usize, &PathBuf)> = self
            .bookmarks
            .iter()
            .enumerate()
            .filter(|(_, p)| p.file_name().is_some())
            .filter(|(_, p)| Some(*p) != user_profile.as_ref())
            .collect();
        let active = favorites
            .iter()
            .filter(|(_, p)| active_path.starts_with(p))
            .max_by_key(|(_, p)| p.components().count())
            .map(|(i, _)| *i);

        let row = |y: i32| RECT::new(left, y, width, dscale(34));
        let entry = |g: &mut Gdi,
                     hits: &mut Vec<Hit>,
                     r: RECT,
                     glyph: Glyph,
                     label: &str,
                     action: Action,
                     on: bool| {
            let (mut ink, mut icon) = (t.text, t.hue(0));
            if on {
                g.fill_round(r, dscale(8), t.selected);
                (ink, icon) = (t.on_selected, t.on_selected);
            } else if self.hovered(&action) {
                g.fill_round(r, dscale(8), t.hover);
                (ink, icon) = (t.on_hover, t.on_hover);
            }
            glyph_in(
                g,
                glyph,
                RECT::new(r.left + dscale(10), r.top, dscale(18), r.h()),
                17,
                icon,
            );
            g.text(
                RECT::new(r.left + dscale(38), r.top, r.w() - dscale(44), r.h()),
                label,
                small,
                ink,
                one_line(),
            );
            hits.push(Hit { rect: r, action });
        };
        let heading = |g: &mut Gdi, y: i32, label: &str| {
            g.text(
                RECT::new(left + dscale(10), y, width - dscale(40), dscale(26)),
                label,
                small,
                t.muted,
                one_line(),
            );
        };

        let mut y = tab_h() + dscale(6);
        entry(
            g,
            hits,
            row(y),
            Glyph::Home,
            "Home",
            Action::Home,
            self.active_pane().home,
        );
        y += dscale(40);
        g.fill(
            RECT::new(left + dscale(6), y, width - dscale(12), 1),
            t.line,
        );
        y += dscale(6);

        heading(g, y, "Favorites");
        let add = RECT::new(
            left + width - dscale(28),
            y + dscale(2),
            dscale(24),
            dscale(22),
        );
        let mut add_ink = t.muted;
        if self.hovered(&Action::AddBookmark) {
            g.fill_round(add, dscale(5), t.hover);
            add_ink = t.on_hover;
        }
        glyph_in(g, Glyph::Plus, add, 14, add_ink);
        hits.push(Hit {
            rect: add,
            action: Action::AddBookmark,
        });
        y += dscale(30);

        // The drives keep their room; favourites take what is left.
        let drives = self.home_drives.len() as i32;
        let below = dscale(40 + 36) + drives * dscale(44);
        let tile_h = dscale(60);
        let rows = ((bottom - y - below) / tile_h).max(1) as usize;
        let cols = 3;
        let tile_w = width / cols as i32;
        for (k, (i, p)) in favorites.iter().take(rows * cols).enumerate() {
            let r = RECT::new(
                left + (k % cols) as i32 * tile_w,
                y + (k / cols) as i32 * tile_h,
                tile_w,
                tile_h,
            )
            .inset(dscale(2));
            let action = Action::Bookmark(*i);
            let (glyph, hue) = folder_glyph(p);
            let (mut ink, mut icon) = (t.muted, t.hue(hue));
            if active == Some(*i) {
                g.fill_round(r, dscale(9), t.selected);
                (ink, icon) = (t.on_selected, t.on_selected);
            } else if self.hovered(&action) {
                g.fill_round(r, dscale(9), t.hover);
                (ink, icon) = (t.on_hover, t.on_hover);
            }
            glyph_in(
                g,
                glyph,
                RECT::new(r.left, r.top + dscale(6), r.w(), dscale(24)),
                23,
                icon,
            );
            g.text(
                RECT::new(
                    r.left + dscale(3),
                    r.top + dscale(33),
                    r.w() - dscale(6),
                    dscale(18),
                ),
                &folder_name(p),
                tiny,
                ink,
                centered(),
            );
            hits.push(Hit { rect: r, action });
        }
        let shown = favorites.len().min(rows * cols);
        y += ((shown + cols - 1) / cols) as i32 * tile_h + dscale(4);

        if y + dscale(34) <= bottom {
            entry(
                g,
                hits,
                row(y),
                Glyph::Trash,
                "Recycle Bin",
                Action::RecycleBin,
                false,
            );
            y += dscale(40);
        }
        if drives == 0 || y + dscale(36 + 44) > bottom {
            return;
        }
        g.fill(
            RECT::new(left + dscale(6), y, width - dscale(12), 1),
            t.line,
        );
        y += dscale(6);
        heading(g, y, "This PC");
        y += dscale(30);
        for d in &self.home_drives {
            if y + dscale(44) > bottom {
                break;
            }
            let root = PathBuf::from(format!("{}:\\", d.letter));
            let r = RECT::new(left, y, width, dscale(42));
            let action = Action::OpenPath(root.clone());
            let (mut ink, mut soft, mut bg) = (t.text, t.muted, t.chrome);
            if active.is_none() && active_path.starts_with(&root) {
                (ink, soft, bg) = (t.on_selected, t.muted_selected, t.selected);
                g.fill_round(r, dscale(8), bg);
            } else if self.hovered(&action) {
                (ink, soft, bg) = (t.on_hover, t.muted_hover, t.hover);
                g.fill_round(r, dscale(8), bg);
            }
            glyph_in(
                g,
                Glyph::Drive,
                RECT::new(
                    r.left + dscale(10),
                    r.top + dscale(4),
                    dscale(18),
                    dscale(24),
                ),
                17,
                soft,
            );
            let free = format!("{} free", fmt_size_short(d.free_bytes));
            let fw = g.text_width(&free, tiny) + dscale(4);
            g.text(
                RECT::new(r.right - fw - dscale(8), r.top + dscale(4), fw, dscale(24)),
                &free,
                tiny,
                soft,
                right_line(),
            );
            g.text(
                RECT::new(
                    r.left + dscale(38),
                    r.top + dscale(4),
                    r.w() - fw - dscale(52),
                    dscale(24),
                ),
                &d.label,
                small,
                ink,
                one_line(),
            );
            usage_bar(
                g,
                t,
                RECT::new(
                    r.left + dscale(38),
                    r.top + dscale(32),
                    r.w() - dscale(46),
                    dscale(4),
                ),
                d,
                bg,
                ink,
            );
            hits.push(Hit { rect: r, action });
            y += dscale(44);
        }
    }

    // -- panes --------------------------------------------------------------

    fn draw_pane(&self, g: &mut Gdi, t: &Theme, pane_idx: usize, rect: RECT, hits: &mut Vec<Hit>) {
        let pane = &self.tab().panes[pane_idx];
        let active = self.tab().active == pane_idx;
        if pane.home {
            self.draw_home(g, t, rect, hits);
            return;
        }
        // Single-pane mode carries the breadcrumbs in the navigation row; dual
        // panes each keep their own trail.
        if self.tab().dual {
            let header = RECT::new(rect.left, rect.top, rect.w(), dscale(30));
            self.draw_crumbs(g, t, header, pane_idx, hits);
            g.fill(
                RECT::new(
                    header.left,
                    header.bottom - dscale(2),
                    header.w(),
                    if active { dscale(2) } else { 1 },
                ),
                if active { t.accent } else { t.line },
            );
            if self.drag.as_ref().and_then(|d| d.target.as_ref()) == Some(&pane.path) {
                g.frame(header, t.accent);
                g.frame(header.inset(1), t.accent);
            }
        }
        let content = self.content_rect(pane_idx, rect);
        match pane.prefs.view {
            ViewMode::Details => self.draw_details(g, t, pane_idx, pane, content, hits),
            ViewMode::Icons => self.draw_icons(g, t, pane_idx, pane, content, hits),
            ViewMode::Treemap => self.draw_treemap(g, t, pane_idx, pane, content, hits),
        }
    }

    fn content_rect(&self, _pane_idx: usize, rect: RECT) -> RECT {
        let header = if self.tab().dual { dscale(32) } else { 0 };
        RECT::new(rect.left, rect.top + header, rect.w(), rect.h() - header)
    }

    /// Whole rows the details list of a pane shows.
    pub(crate) fn visible_rows(&self, pane_idx: usize) -> usize {
        let c = self.content_rect(pane_idx, self.pane_rect(pane_idx));
        ((c.h() - dscale(30)) / row_h()).max(1) as usize
    }

    /// Group headers and entries, in the order the details list shows them.
    pub(crate) fn display_rows(&self, pane: &Pane) -> Vec<Row> {
        if !pane.prefs.group {
            return (0..pane.entries.len()).map(Row::Entry).collect();
        }
        let mut rows = Vec::new();
        for (group, start, len) in &pane.groups {
            rows.push(Row::Group(*group, *len));
            if !self.collapsed.contains(group) {
                rows.extend((*start..*start + *len).map(Row::Entry));
            }
        }
        rows
    }

    fn draw_details(
        &self,
        g: &mut Gdi,
        t: &Theme,
        pane_idx: usize,
        pane: &Pane,
        rect: RECT,
        hits: &mut Vec<Hit>,
    ) {
        let small = self.fonts.small;
        let rows = self.display_rows(pane);
        let list = RECT::new(
            rect.left,
            rect.top + dscale(30),
            rect.w(),
            rect.h() - dscale(30),
        );
        let max_rows = (list.h() / row_h()).max(0) as usize;
        let max_scroll = rows.len().saturating_sub(max_rows);
        let scroll = pane.scroll.min(max_scroll);
        let bar = rows.len() > max_rows;
        let row_w = list.w() - if bar { dscale(12) } else { 0 };

        let head = RECT::new(rect.left, rect.top, row_w, dscale(30));
        let cols = columns(head);
        for (c, (label, key)) in cols.iter().zip([
            ("Name", SortKey::Name),
            ("Date modified", SortKey::Date),
            ("Type", SortKey::Type),
            ("Size", SortKey::Size),
        ]) {
            if c.w() == 0 {
                continue;
            }
            let action = Action::Sort(pane_idx, key);
            let sorted = pane.prefs.sort == key;
            let mut ink = if sorted { t.text } else { t.muted };
            if self.hovered(&action) {
                g.fill_round(c.inset(dscale(2)), dscale(5), t.hover);
                ink = t.on_hover;
            }
            let size = key == SortKey::Size;
            let text_r = RECT::new(c.left + dscale(4), c.top, c.w() - dscale(8), c.h());
            g.text(
                text_r,
                label,
                small,
                ink,
                if size { right_line() } else { one_line() },
            );
            if sorted {
                let lw = g.text_width(label, small);
                let x = if size {
                    text_r.right - lw - dscale(18)
                } else {
                    text_r.left + lw + dscale(6)
                };
                glyph_in(
                    g,
                    if pane.prefs.asc {
                        Glyph::ChevronUp
                    } else {
                        Glyph::ChevronDown
                    },
                    RECT::new(x, c.top, dscale(12), c.h()),
                    11,
                    ink,
                );
            }
            hits.push(Hit { rect: *c, action });
        }
        g.fill(
            RECT::new(
                head.left + dscale(4),
                head.bottom - 1,
                list.w() - dscale(8),
                1,
            ),
            t.line,
        );

        if pane.entries.is_empty() {
            let message = if pane.loading {
                "Loading…"
            } else if pane.filter.is_empty() {
                "This folder is empty"
            } else {
                "No items match your search"
            };
            g.text(
                RECT::new(list.left, list.top + dscale(24), list.w(), dscale(28)),
                message,
                self.fonts.body,
                t.muted,
                centered(),
            );
            return;
        }

        let mut y = list.top + dscale(2);
        for row in rows.iter().skip(scroll).take(max_rows) {
            let r = RECT::new(list.left, y, row_w, row_h());
            match row {
                Row::Group(group, len) => {
                    let action = Action::Group(pane_idx, *group);
                    let glyph = if self.collapsed.contains(group) {
                        Glyph::ChevronRight
                    } else {
                        Glyph::ChevronDown
                    };
                    let mut ink = t.text;
                    let mut soft = t.muted;
                    if self.hovered(&action) {
                        g.fill_round(r.inset(1), dscale(6), t.hover);
                        (ink, soft) = (t.on_hover, t.muted_hover);
                    }
                    glyph_in(
                        g,
                        glyph,
                        RECT::new(r.left + dscale(12), r.top, dscale(12), r.h()),
                        11,
                        soft,
                    );
                    let label = group.label();
                    let tw = g.text_width(label, small);
                    g.text(
                        RECT::new(r.left + dscale(30), r.top, tw + dscale(4), r.h()),
                        label,
                        small,
                        ink,
                        one_line(),
                    );
                    g.text(
                        RECT::new(r.left + dscale(40) + tw, r.top, dscale(60), r.h()),
                        &len.to_string(),
                        small,
                        soft,
                        one_line(),
                    );
                    hits.push(Hit { rect: r, action });
                }
                Row::Entry(i) => {
                    let Some(e) = pane.entries.get(*i) else {
                        continue;
                    };
                    let face = r.inset(1);
                    let focused = pane.sel.focused() == Some(*i);
                    let selected = pane.sel.is_selected(*i);
                    let (mut ink, mut soft) = (t.text, t.muted);
                    if selected {
                        g.fill_round(face, dscale(7), t.selected);
                        (ink, soft) = (t.on_selected, t.muted_selected);
                    } else if self.hovered(&Action::Row(pane_idx, *i)) {
                        g.fill_round(face, dscale(7), t.hover);
                        (ink, soft) = (t.on_hover, t.muted_hover);
                    }
                    if focused {
                        let ring = if t.high_contrast { t.text } else { t.accent };
                        g.frame_round(face, dscale(7), ring);
                    }
                    if self.drag.as_ref().and_then(|d| d.target.as_ref()) == Some(&e.path) {
                        g.frame(r, t.accent);
                        g.frame(r.inset(1), t.accent);
                    }
                    let [name, date, kind, size] = columns(r);
                    self.file_icon(
                        g,
                        t,
                        e,
                        RECT::new(name.left + dscale(2), r.top, dscale(20), r.h()),
                        18,
                    );
                    g.text(
                        RECT::new(name.left + dscale(32), r.top, name.w() - dscale(40), r.h()),
                        &e.name,
                        self.fonts.small,
                        ink,
                        one_line(),
                    );
                    let cell =
                        |c: RECT| RECT::new(c.left + dscale(4), c.top, c.w() - dscale(8), c.h());
                    if date.w() > 0 {
                        g.text(
                            cell(date),
                            &format_date(e.modified_local),
                            small,
                            soft,
                            one_line(),
                        );
                    }
                    if kind.w() > 0 {
                        g.text(cell(kind), &e.kind, small, soft, one_line());
                    }
                    let bytes = match (e.is_dir, e.allocated) {
                        (_, Some(a)) => fmt_size(a),
                        (false, None) => fmt_size(e.size),
                        (true, None) => String::new(),
                    };
                    g.text(cell(size), &bytes, small, soft, right_line());
                    hits.push(Hit {
                        rect: r,
                        action: Action::Row(pane_idx, *i),
                    });
                }
            }
            y += row_h();
        }
        if bar {
            let track = RECT::new(list.right - dscale(8), list.top, dscale(8), list.h());
            g.fill_round(track, dscale(4), t.field);
            let thumb_h = ((max_rows as i32 * list.h()) / rows.len() as i32).max(dscale(28));
            let thumb_y = list.top
                + if max_scroll > 0 {
                    (scroll as i32 * (list.h() - thumb_h)) / max_scroll as i32
                } else {
                    0
                };
            let thumb = RECT::new(track.left, thumb_y, track.w(), thumb_h);
            g.fill_round(thumb, dscale(4), t.border);
            for (r, dir) in [
                (
                    RECT::new(track.left, track.top, track.w(), thumb_y - track.top),
                    -1,
                ),
                (
                    RECT::new(
                        track.left,
                        thumb_y + thumb_h,
                        track.w(),
                        track.bottom - thumb_y - thumb_h,
                    ),
                    1,
                ),
            ] {
                if r.h() > 0 {
                    hits.push(Hit {
                        rect: r,
                        action: Action::ScrollPage(pane_idx, dir),
                    });
                }
            }
        }
    }

    /// The native shell icon, or our own outline while it loads.
    fn file_icon(&self, g: &mut Gdi, t: &Theme, e: &Entry, area: RECT, size: i32) {
        let px = dscale(size);
        // The 16 px shell icon blurs when stretched: use the large one then.
        let large = px > 20;
        let key = icon_key(e);
        if let Some(h) = self.icons.get(&key, large) {
            g.hicon(area, h, px);
        } else {
            self.icons.request(&key, large);
            let glyph = if e.is_dir { Glyph::Folder } else { Glyph::File };
            icons::draw(g.hdc, glyph, area, px, t.accent);
        }
    }

    fn draw_icons(
        &self,
        g: &mut Gdi,
        t: &Theme,
        pane_idx: usize,
        pane: &Pane,
        rect: RECT,
        hits: &mut Vec<Hit>,
    ) {
        let tile_w = dscale(128);
        let tile_h = dscale(104);
        let cols = (rect.w() / tile_w).max(1) as usize;
        let start = pane.scroll.min(pane.entries.len());
        for (k, e) in pane.entries.iter().enumerate().skip(start) {
            let rel = k - start;
            let x = rect.left + dscale(4) + (rel % cols) as i32 * tile_w;
            let y = rect.top + dscale(6) + (rel / cols) as i32 * tile_h;
            if y + tile_h > rect.bottom {
                break;
            }
            let tile = RECT::new(x, y, tile_w - dscale(6), tile_h - dscale(6));
            let (mut ink, mut soft) = (t.text, t.muted);
            if pane.sel.is_selected(k) {
                g.fill_round(tile, dscale(9), t.selected);
                (ink, soft) = (t.on_selected, t.muted_selected);
                if pane.sel.focused() == Some(k) {
                    g.frame_round(tile, dscale(9), t.accent);
                }
            } else if self.hovered(&Action::Row(pane_idx, k)) {
                g.fill_round(tile, dscale(9), t.hover);
                (ink, soft) = (t.on_hover, t.muted_hover);
            }
            self.file_icon(
                g,
                t,
                e,
                RECT::new(tile.left, tile.top + dscale(8), tile.w(), dscale(40)),
                36,
            );
            let line = |top: i32| {
                RECT::new(
                    tile.left + dscale(6),
                    tile.top + dscale(top),
                    tile.w() - dscale(12),
                    dscale(18),
                )
            };
            g.text(line(54), &e.name, self.fonts.small, ink, centered());
            let size = match (e.is_dir, e.allocated) {
                (_, Some(a)) => fmt_size(a),
                (false, None) => fmt_size(e.size),
                (true, None) => e.kind.clone(),
            };
            g.text(line(74), &size, self.fonts.tiny, soft, centered());
            hits.push(Hit {
                rect: tile,
                action: Action::Row(pane_idx, k),
            });
        }
    }

    fn draw_treemap(
        &self,
        g: &mut Gdi,
        t: &Theme,
        pane_idx: usize,
        pane: &Pane,
        rect: RECT,
        hits: &mut Vec<Hit>,
    ) {
        if pane.entries.is_empty() {
            g.text(
                rect,
                "This folder is empty",
                self.fonts.body,
                t.muted,
                centered(),
            );
            return;
        }
        let tiny = self.fonts.tiny;
        let legend = RECT::new(
            rect.left + dscale(8),
            rect.top,
            rect.w() - dscale(16),
            dscale(24),
        );
        g.text(
            RECT::new(legend.left, legend.top, dscale(100), legend.h()),
            if pane.entries.iter().any(|e| e.allocated.is_some()) {
                "Size on disk"
            } else {
                "Logical size"
            },
            tiny,
            t.muted,
            one_line(),
        );
        let mut lx = legend.left + dscale(108);
        for (cat, label) in ["Folders", "Documents", "Media", "Code", "Other"]
            .iter()
            .enumerate()
        {
            if lx + dscale(72) > legend.right {
                break;
            }
            let swatch = RECT::new(lx, legend.top + dscale(8), dscale(9), dscale(9));
            g.fill(swatch, category_fill(t, cat).0);
            g.frame(swatch, t.border);
            g.text(
                RECT::new(lx + dscale(14), legend.top, dscale(64), legend.h()),
                label,
                tiny,
                t.muted,
                one_line(),
            );
            lx += dscale(80);
        }
        let top = dscale(28);
        let area = RECT::new(rect.left, rect.top + top, rect.w(), (rect.h() - top).max(0));
        let weights: Vec<u64> = pane
            .entries
            .iter()
            .map(|e| e.allocated.unwrap_or(e.size).max(1))
            .collect();
        let rects = squarify(
            &weights,
            Rect::new(
                area.left as f32 + 2.0,
                area.top as f32 + 2.0,
                (area.w() as f32 - 4.0).max(0.0),
                (area.h() as f32 - 4.0).max(0.0),
            ),
        );
        let flags = DT_LEFT | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
        for (i, (e, rr)) in pane.entries.iter().zip(rects).enumerate() {
            if rr.w < 2.0 || rr.h < 2.0 {
                continue;
            }
            let r = RECT::new(
                rr.x.round() as i32,
                rr.y.round() as i32,
                rr.w.round() as i32,
                rr.h.round() as i32,
            );
            let (fill, txt) = category_fill(t, category_of(e));
            g.fill(r.inset(1), fill);
            if t.high_contrast {
                g.frame(r.inset(1), t.border);
            }
            if matches!(&self.hover_action, Some(Action::TreeCell(p, j)) if *p == pane_idx && *j == i)
            {
                g.frame(r, t.text);
            }
            let line = dscale(17);
            if r.w() >= dscale(40) && r.h() >= dscale(24) {
                g.text(
                    RECT::new(
                        r.left + dscale(6),
                        r.top + dscale(4),
                        r.w() - dscale(12),
                        line,
                    ),
                    &e.name,
                    tiny,
                    txt,
                    flags,
                );
            }
            if r.w() >= dscale(56) && r.h() >= dscale(44) {
                g.text(
                    RECT::new(
                        r.left + dscale(6),
                        r.top + dscale(21),
                        r.w() - dscale(12),
                        line,
                    ),
                    &fmt_size(e.allocated.unwrap_or(e.size)),
                    tiny,
                    txt,
                    flags,
                );
            }
            if pane.sel.is_selected(i) {
                g.frame(r, t.text);
                g.frame(r.inset(1), t.panel);
                g.frame(r.inset(2), t.text);
            }
            hits.push(Hit {
                rect: r,
                action: Action::TreeCell(pane_idx, i),
            });
        }
    }

    // -- home -----------------------------------------------------------------

    /// Quick-access cards (real paths only, configurable pins), drive cards,
    /// and the opt-in local recent list.
    fn draw_home(&self, g: &mut Gdi, t: &Theme, rect: RECT, hits: &mut Vec<Hit>) {
        let small = self.fonts.small;
        let tiny = self.fonts.tiny;
        let pad = dscale(16);
        let inner_w = rect.w() - 2 * pad;
        let x0 = rect.left + pad;
        let heading = |g: &mut Gdi, y: i32, label: &str| {
            g.text(
                RECT::new(x0, y, inner_w, dscale(22)),
                label,
                small,
                t.muted,
                one_line(),
            );
        };
        g.text(
            RECT::new(x0, rect.top + dscale(6), inner_w, dscale(32)),
            "Home",
            self.fonts.title,
            t.text,
            one_line(),
        );
        let mut y = rect.top + dscale(48);
        heading(g, y, "Quick access");
        y += dscale(28);
        let card_w = dscale(226);
        let card_h = dscale(68);
        let gap = dscale(12);
        let per_row = ((inner_w + gap) / (card_w + gap)).max(1) as usize;
        for (i, c) in self.home_cards.iter().enumerate() {
            let x = x0 + (i % per_row) as i32 * (card_w + gap);
            let cy = y + (i / per_row) as i32 * (card_h + gap);
            if cy + card_h > rect.bottom - dscale(8) {
                break;
            }
            let card = RECT::new(x, cy, card_w, card_h);
            let open = Action::OpenPath(c.path.clone());
            let pin = Action::TogglePin(c.color_index);
            let (mut ink, mut soft, mut bg) = (t.text, t.muted, t.panel);
            if self.hovered(&open) || self.hovered(&pin) {
                (ink, soft, bg) = (t.on_hover, t.muted_hover, t.hover);
            }
            g.fill_round(card, dscale(10), bg);
            g.frame_round(card, dscale(10), t.line);
            let (glyph, hue) = folder_glyph(&c.path);
            glyph_in(
                g,
                glyph,
                RECT::new(card.left + dscale(10), card.top, dscale(34), card.h()),
                28,
                if bg == t.panel { t.hue(hue) } else { ink },
            );
            g.text(
                RECT::new(
                    card.left + dscale(56),
                    card.top + dscale(13),
                    card.w() - dscale(86),
                    dscale(20),
                ),
                c.label,
                small,
                ink,
                one_line(),
            );
            g.text(
                RECT::new(
                    card.left + dscale(56),
                    card.top + dscale(35),
                    card.w() - dscale(66),
                    dscale(18),
                ),
                &short_path(&c.path),
                tiny,
                soft,
                one_line(),
            );
            hits.push(Hit {
                rect: card,
                action: open,
            });
            // Pin toggle (top-right corner of the card).
            let x_rect = RECT::new(
                card.right - dscale(26),
                card.top + dscale(8),
                dscale(18),
                dscale(18),
            );
            let mut x_ink = soft;
            if self.hovered(&pin) {
                g.fill_round(x_rect, dscale(5), t.selected);
                x_ink = t.on_selected;
            }
            glyph_in(g, Glyph::Close, x_rect, 11, x_ink);
            hits.push(Hit {
                rect: x_rect,
                action: pin,
            });
        }
        let rows = (self.home_cards.len() + per_row - 1) / per_row;
        y += rows as i32 * (card_h + gap) + dscale(4);

        let link = |g: &mut Gdi, hits: &mut Vec<Hit>, y: i32, label: &str, action: Action| {
            let r = RECT::new(x0, y, dscale(280), dscale(24));
            g.text(r, label, small, t.accent, one_line());
            hits.push(Hit { rect: r, action });
        };
        if self.pins.enabled.iter().any(|e| !e) && y < rect.bottom - dscale(30) {
            link(g, hits, y, "Restore hidden categories", Action::RestorePins);
            y += dscale(30);
        }

        if !self.home_drives.is_empty() && y + dscale(90) < rect.bottom {
            y += dscale(8);
            heading(g, y, "Drives");
            y += dscale(28);
            for d in &self.home_drives {
                if y + dscale(58) > rect.bottom - dscale(8) {
                    break;
                }
                let card = RECT::new(x0, y, inner_w.min(dscale(560)), dscale(54));
                let root = PathBuf::from(format!("{}:\\", d.letter));
                let action = Action::OpenPath(root);
                let (mut ink, mut soft, mut bg) = (t.text, t.muted, t.panel);
                if self.hovered(&action) {
                    (ink, soft, bg) = (t.on_hover, t.muted_hover, t.hover);
                }
                g.fill_round(card, dscale(10), bg);
                g.frame_round(card, dscale(10), t.line);
                glyph_in(
                    g,
                    Glyph::Drive,
                    RECT::new(card.left + dscale(10), card.top, dscale(34), card.h()),
                    28,
                    soft,
                );
                let tx = card.left + dscale(56);
                let tw = card.w() - dscale(70);
                g.text(
                    RECT::new(tx, card.top + dscale(7), tw, dscale(20)),
                    &d.label,
                    small,
                    ink,
                    one_line(),
                );
                g.text(
                    RECT::new(tx, card.top + dscale(7), tw, dscale(20)),
                    &format!(
                        "{} free of {}",
                        fmt_size(d.free_bytes),
                        fmt_size(d.total_bytes)
                    ),
                    tiny,
                    soft,
                    right_line(),
                );
                usage_bar(
                    g,
                    t,
                    RECT::new(tx, card.top + dscale(36), tw, dscale(6)),
                    d,
                    bg,
                    ink,
                );
                hits.push(Hit { rect: card, action });
                y += dscale(62);
            }
        }

        // Recent files (opt-in, local only, never fabricated).
        if !self.recent_on && y + dscale(30) < rect.bottom {
            link(
                g,
                hits,
                y,
                "Enable recent files (stored locally)",
                Action::ToggleRecent,
            );
        }
        if self.recent_on && !self.recent_items.is_empty() && y + dscale(70) < rect.bottom {
            y += dscale(8);
            heading(g, y, "Recent");
            y += dscale(28);
            for p in self.recent_items.iter().take(8) {
                if y + dscale(32) > rect.bottom - dscale(8) {
                    break;
                }
                let row = RECT::new(x0, y, inner_w.min(dscale(560)), dscale(30));
                let action = Action::OpenFile(p.clone());
                let (mut ink, mut soft) = (t.text, t.muted);
                if self.hovered(&action) {
                    g.fill_round(row, dscale(6), t.hover);
                    (ink, soft) = (t.on_hover, t.muted_hover);
                }
                g.text(
                    RECT::new(row.left + dscale(10), row.top, dscale(230), row.h()),
                    &folder_name(p),
                    small,
                    ink,
                    one_line(),
                );
                g.text(
                    RECT::new(
                        row.left + dscale(250),
                        row.top,
                        row.w() - dscale(258),
                        row.h(),
                    ),
                    &short_path(p),
                    tiny,
                    soft,
                    one_line(),
                );
                hits.push(Hit { rect: row, action });
                y += dscale(32);
            }
        }
    }

    // -- preview --------------------------------------------------------------

    fn draw_preview(&self, g: &mut Gdi, t: &Theme, rect: RECT) {
        let small = self.fonts.small;
        let tiny = self.fonts.tiny;
        g.fill(
            RECT::new(rect.left, rect.top + dscale(4), 1, rect.h() - dscale(8)),
            t.line,
        );
        let inner = rect.inset(dscale(16));
        let Some(e) = self.selected_entry() else {
            let cat = "   /\\_/\\\n  ( o.o )\n   > ^ <\n  /|   |\\\n (_|   |_)";
            g.text(
                RECT::new(
                    inner.left + dscale(8),
                    inner.top + dscale(32),
                    inner.w() - dscale(16),
                    dscale(100),
                ),
                cat,
                self.fonts.mono,
                t.muted,
                DT_LEFT | DT_TOP | DT_NOPREFIX,
            );
            g.text(
                RECT::new(inner.left, inner.top + dscale(140), inner.w(), dscale(22)),
                "Select a file to preview",
                small,
                t.muted,
                centered(),
            );
            return;
        };
        self.file_icon(
            g,
            t,
            &e,
            RECT::new(inner.left, inner.top, dscale(40), dscale(40)),
            34,
        );
        let tx = inner.left + dscale(50);
        let tw = inner.w() - dscale(50);
        g.text(
            RECT::new(tx, inner.top, tw, dscale(22)),
            &e.name,
            self.fonts.body,
            t.text,
            one_line(),
        );
        g.text(
            RECT::new(tx, inner.top + dscale(22), tw, dscale(18)),
            &e.kind,
            tiny,
            t.muted,
            one_line(),
        );
        let mut y = inner.top + dscale(56);
        let size = match (e.is_dir, e.allocated) {
            (true, Some(a)) => fmt_size(a),
            (true, None) => "–".to_string(),
            (false, Some(a)) => format!("{}  ·  {} on disk", fmt_size(e.size), fmt_size(a)),
            (false, None) => fmt_size(e.size),
        };
        for (label, value) in [("Size", size), ("Modified", format_date(e.modified_local))] {
            g.text(
                RECT::new(inner.left, y, dscale(72), dscale(20)),
                label,
                tiny,
                t.muted,
                one_line(),
            );
            g.text(
                RECT::new(
                    inner.left + dscale(76),
                    y,
                    inner.w() - dscale(76),
                    dscale(20),
                ),
                &value,
                small,
                t.text,
                one_line(),
            );
            y += dscale(24);
        }
        g.fill(RECT::new(inner.left, y + dscale(6), inner.w(), 1), t.line);
        y += dscale(18);
        let body = RECT::new(inner.left, y, inner.w(), (inner.bottom - y).max(0));
        let (font, extra) = if self.preview_binary {
            (self.fonts.body, DT_WORDBREAK)
        } else {
            (self.fonts.mono, 0)
        };
        g.text(
            body,
            &self.preview_text,
            font,
            t.text,
            DT_LEFT | DT_TOP | DT_NOPREFIX | extra,
        );
    }
}

fn fmt_size_short(v: u64) -> String {
    let s = fmt_size(v);
    match s.split_once('.') {
        Some((n, rest)) if n.len() >= 2 => {
            format!("{n} {}", rest.split_once(' ').map_or("", |x| x.1))
        }
        _ => s,
    }
}

fn usage_bar(g: &mut Gdi, t: &Theme, bar: RECT, d: &home::DriveUsage, bg: u32, ink: u32) {
    if bar.w() <= 0 || d.total_bytes == 0 {
        return;
    }
    let used = d.total_bytes.saturating_sub(d.free_bytes) as f64 / d.total_bytes as f64;
    let r = bar.h() / 2;
    g.fill_round(bar, r, mix(bg, ink, 0.18));
    let fill = (bar.w() as f64 * used) as i32;
    if fill > 0 {
        // Nearly full drives turn to the warning color.
        let color = if used > 0.9 {
            t.danger
        } else if bg == t.chrome || bg == t.panel {
            t.accent
        } else {
            ink
        };
        g.fill_round(RECT::new(bar.left, bar.top, fill, bar.h()), r, color);
    }
}

/// Treemap fill and the text color on it.
fn category_fill(t: &Theme, cat: usize) -> (u32, u32) {
    if t.high_contrast {
        return (t.panel, t.text);
    }
    let pastel = [
        palette::SKY,
        palette::MINT,
        palette::LAVENDER,
        palette::PEACH,
        palette::BUTTER,
    ][cat.min(4)];
    if t.dark {
        (mix(t.panel, pastel, 0.24), t.text)
    } else {
        (pastel, t.text)
    }
}
