//! The right-click menu: a row of icon buttons on top, then icon + label rows
//! with shortcut hints and submenus.
//!
//! Each row is a real owner-drawn child button, so screen readers get names,
//! focus and Invoke without a hand-written provider tree. The keyboard is
//! handled in the menu's own message loop.
use crate::icons::{self, Glyph};
use crate::theme::Theme;
use crate::win32::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub struct Item {
    /// Command id returned by `show`; 0 for separators and submenu parents.
    pub id: usize,
    pub label: String,
    pub hint: &'static str,
    pub glyph: Option<Glyph>,
    /// Access key (upper case), unique within one menu.
    pub key: char,
    pub disabled: bool,
    pub checked: bool,
    pub danger: bool,
    pub separator: bool,
    pub submenu: Vec<Item>,
}

impl Item {
    pub fn new(id: usize, label: &str, key: char, glyph: Option<Glyph>) -> Item {
        Item {
            id,
            label: label.to_string(),
            glyph,
            key,
            ..Item::default()
        }
    }
    pub fn hint(mut self, hint: &'static str) -> Item {
        self.hint = hint;
        self
    }
    pub fn disabled(mut self, yes: bool) -> Item {
        self.disabled = yes;
        self
    }
    pub fn checked(mut self, yes: bool) -> Item {
        self.checked = yes;
        self
    }
    pub fn danger(mut self) -> Item {
        self.danger = true;
        self
    }
    pub fn sub(mut self, items: Vec<Item>) -> Item {
        self.submenu = items;
        self
    }
    pub fn separator() -> Item {
        Item {
            separator: true,
            ..Item::default()
        }
    }
    /// The accessible name: label, state and shortcut.
    pub fn accessible_name(&self) -> String {
        let mut s = self.label.clone();
        if self.checked {
            s.push_str(", checked");
        }
        if !self.submenu.is_empty() {
            s.push_str(", submenu");
        }
        if !self.hint.is_empty() {
            s.push_str(", ");
            s.push_str(self.hint);
        }
        s
    }
}

#[derive(Clone, Debug, Default)]
pub struct Model {
    /// The icon-button row. May be empty.
    pub actions: Vec<Item>,
    pub items: Vec<Item>,
}

impl Model {
    /// Actions first, then rows: the index space used everywhere.
    pub fn get(&self, i: usize) -> Option<&Item> {
        self.actions
            .get(i)
            .or_else(|| self.items.get(i - self.actions.len()))
    }
    pub fn len(&self) -> usize {
        self.actions.len() + self.items.len()
    }
    fn selectable(&self, i: usize) -> bool {
        self.get(i).is_some_and(|x| !x.separator && !x.disabled)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
}

/// Where focus goes. The action row is one stop vertically; Left and Right
/// walk along it.
pub fn navigate(m: &Model, from: Option<usize>, nav: Nav) -> Option<usize> {
    let a = m.actions.len();
    let first_action = (0..a).find(|&i| m.selectable(i));
    let first_row = (a..m.len()).find(|&i| m.selectable(i));
    let last_row = (a..m.len()).rev().find(|&i| m.selectable(i));
    let Some(cur) = from else {
        return match nav {
            Nav::Up | Nav::End => last_row.or(first_action),
            _ => first_action.or(first_row),
        };
    };
    match nav {
        Nav::Home => first_action.or(first_row),
        Nav::End => last_row.or(first_action),
        Nav::Left | Nav::Right if cur < a => (1..a)
            .map(|k| {
                if nav == Nav::Right {
                    (cur + k) % a
                } else {
                    (cur + a - k) % a
                }
            })
            .find(|&i| m.selectable(i))
            .or(Some(cur)),
        Nav::Down => {
            let start = if cur < a { a } else { cur + 1 };
            (start..m.len())
                .find(|&i| m.selectable(i))
                .or(first_action)
                .or(first_row)
        }
        Nav::Up => {
            if cur < a {
                last_row.or(Some(cur))
            } else {
                (a..cur)
                    .rev()
                    .find(|&i| m.selectable(i))
                    .or(first_action)
                    .or(last_row)
            }
        }
        _ => Some(cur),
    }
}

pub fn by_access_key(m: &Model, key: char) -> Option<usize> {
    (0..m.len()).find(|&i| m.selectable(i) && m.get(i).is_some_and(|x| x.key == key))
}

#[derive(Clone)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    /// One rectangle per index, separators included.
    pub rects: Vec<RECT>,
}

fn scale(v: i32, dpi: i32) -> i32 {
    crate::dscale_at(v, dpi)
}

/// `text` measures a label in the menu's row font.
pub fn layout(m: &Model, dpi: i32, text: &mut dyn FnMut(&str) -> i32) -> Layout {
    let s = |v| scale(v, dpi);
    let pad = s(5);
    let mut width = s(268);
    for it in &m.items {
        if !it.separator {
            let hint = if it.hint.is_empty() {
                0
            } else {
                text(it.hint) + s(24)
            };
            width = width.max(s(44) + text(&it.label) + hint + s(36));
        }
    }
    let width = width.min(s(420));
    let mut rects = Vec::with_capacity(m.len());
    let mut y = pad;
    if !m.actions.is_empty() {
        let n = m.actions.len() as i32;
        let w = (width - 2 * pad) / n;
        for i in 0..n {
            rects.push(RECT::new(pad + i * w, y, w, s(54)));
        }
        y += s(54);
        if !m.items.is_empty() {
            y += s(9);
        }
    }
    for it in &m.items {
        let h = if it.separator { s(9) } else { s(32) };
        rects.push(RECT::new(pad, y, width - 2 * pad, h));
        y += h;
    }
    Layout {
        width,
        height: y + pad,
        rects,
    }
}

/// How one row is drawn.
#[derive(Clone, Copy, Default)]
pub struct State {
    /// Under the pointer or focused.
    pub hot: bool,
    pub pressed: bool,
    /// Focus ring and access-key underlines: the user is using the keyboard.
    pub keyboard: bool,
}

pub struct Fonts {
    pub row: HFONT,
    pub small: HFONT,
    /// Same as `row` with underline, for the access key.
    pub row_key: HFONT,
    pub small_key: HFONT,
}

impl Fonts {
    pub fn new(dpi: i32) -> Fonts {
        let face = wide("Segoe UI");
        let make = |px: i32, underline: u32| unsafe {
            CreateFontW(
                -scale(px, dpi),
                0,
                0,
                0,
                FW_NORMAL,
                0,
                underline,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                CLEARTYPE_QUALITY,
                0,
                face.as_ptr(),
            )
        };
        Fonts {
            row: make(14, 0),
            small: make(12, 0),
            row_key: make(14, 1),
            small_key: make(12, 1),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for f in [self.row, self.small, self.row_key, self.small_key] {
            unsafe { DeleteObject(f) };
        }
    }
}

/// Draws `label` at `r`, underlining the access key when asked.
fn label(
    g: &mut crate::Gdi,
    r: RECT,
    it: &Item,
    fonts: (HFONT, HFONT),
    color: u32,
    center: bool,
    underline: bool,
) {
    let (font, under) = fonts;
    let flags = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
    let width = g.text_width(&it.label, font);
    let left = if center {
        r.left + ((r.w() - width) / 2).max(0)
    } else {
        r.left
    };
    g.text(
        RECT::new(left, r.top, r.right - left, r.h()),
        &it.label,
        font,
        color,
        flags,
    );
    if underline {
        if let Some((at, c)) = it
            .label
            .char_indices()
            .find(|(_, c)| c.to_ascii_uppercase() == it.key)
        {
            let x = left + g.text_width(&it.label[..at], font);
            let ch = c.to_string();
            let w = g.text_width(&ch, font);
            g.text(RECT::new(x, r.top, w, r.h()), &ch, under, color, flags);
        }
    }
}

/// Paints one index into `r`.
pub fn draw_item(
    g: &mut crate::Gdi,
    t: &Theme,
    f: &Fonts,
    m: &Model,
    i: usize,
    r: RECT,
    dpi: i32,
    st: State,
) {
    let s = |v| scale(v, dpi);
    let Some(it) = m.get(i) else { return };
    g.fill(r, t.panel);
    if it.separator {
        g.fill(
            RECT::new(r.left + s(4), r.top + r.h() / 2, r.w() - s(8), s(1).max(1)),
            t.line,
        );
        return;
    }
    let action = i < m.actions.len();
    let hot = st.hot && !it.disabled;
    let face = if action { r.inset(s(2)) } else { r };
    if hot {
        let fill = if st.pressed { t.selected } else { t.hover };
        g.fill_round(face, s(6), fill);
        if st.keyboard || t.high_contrast {
            let ring = if t.high_contrast { t.text } else { t.accent };
            g.frame_round(face, s(6), ring);
            g.frame_round(face.inset(1), s(5), ring);
        }
    }
    let (ink, soft) = if it.disabled {
        let gray = if t.high_contrast { t.line } else { t.muted };
        (gray, gray)
    } else if hot && st.pressed {
        (t.on_selected, t.muted_selected)
    } else if hot {
        (t.on_hover, t.muted_hover)
    } else {
        (t.text, t.muted)
    };
    // Only the icon is red: a red label on a plain row reads as unavailable.
    let ink_icon = if it.danger && !hot && !it.disabled {
        t.danger
    } else {
        ink
    };
    // A disabled entry is paler than muted text.
    let pale = |c: u32| {
        if it.disabled && !t.high_contrast {
            mix(c, t.panel, 0.4)
        } else {
            c
        }
    };
    let (ink_main, ink_icon, soft) = (pale(ink), pale(ink_icon), pale(soft));
    if action {
        if let Some(glyph) = it.glyph {
            icons::draw(
                g.hdc,
                glyph,
                RECT::new(r.left, r.top + s(8), r.w(), s(22)),
                s(20),
                ink_icon,
            );
        }
        label(
            g,
            RECT::new(r.left + s(2), r.top + s(30), r.w() - s(4), s(20)),
            it,
            (f.small, f.small_key),
            ink_main,
            true,
            st.keyboard,
        );
        return;
    }
    let icon = RECT::new(r.left + s(6), r.top, s(24), r.h());
    if it.checked {
        icons::draw(g.hdc, Glyph::Check, icon, s(16), ink_icon);
    } else if let Some(glyph) = it.glyph {
        icons::draw(g.hdc, glyph, icon, s(17), ink_icon);
    }
    let mut right = r.right - s(10);
    if !it.submenu.is_empty() {
        icons::draw(
            g.hdc,
            Glyph::ChevronRight,
            RECT::new(right - s(14), r.top, s(14), r.h()),
            s(14),
            soft,
        );
        right -= s(20);
    }
    if !it.hint.is_empty() {
        let w = g.text_width(it.hint, f.small) + s(2);
        g.text(
            RECT::new(right - w, r.top, w, r.h()),
            it.hint,
            f.small,
            soft,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        right -= w + s(12);
    }
    label(
        g,
        RECT::new(r.left + s(38), r.top, right - r.left - s(38), r.h()),
        it,
        (f.row, f.row_key),
        ink_main,
        false,
        st.keyboard,
    );
}

/// The whole menu at `origin`, for offscreen renders. `hot` is the focused row.
#[allow(clippy::too_many_arguments)]
pub fn paint(
    g: &mut crate::Gdi,
    t: &Theme,
    f: &Fonts,
    m: &Model,
    l: &Layout,
    origin: POINT,
    dpi: i32,
    hot: Option<usize>,
    keyboard: bool,
) {
    let frame = RECT::new(origin.x, origin.y, l.width, l.height);
    g.fill_round(frame, scale(8, dpi), t.panel);
    g.frame_round(frame, scale(8, dpi), t.border);
    for (i, r) in l.rects.iter().enumerate() {
        let r = RECT::new(origin.x + r.left, origin.y + r.top, r.w(), r.h());
        let st = State {
            hot: hot == Some(i),
            pressed: false,
            keyboard,
        };
        draw_item(g, t, f, m, i, r, dpi, st);
    }
    if !m.actions.is_empty() && !m.items.is_empty() {
        let y = origin.y + l.rects[0].bottom + scale(4, dpi);
        g.fill(
            RECT::new(origin.x + scale(9, dpi), y, l.width - scale(18, dpi), 1),
            t.line,
        );
    }
}

// ---------------------------------------------------------------------------
// The live popup
// ---------------------------------------------------------------------------

struct Level {
    hwnd: HWND,
    buttons: Vec<HWND>,
    model: Model,
    layout: Layout,
    /// Index of the parent row that opened this submenu.
    parent: usize,
}

struct Session {
    theme: Theme,
    dpi: i32,
    fonts: Fonts,
    levels: RefCell<Vec<Rc<Level>>>,
    keyboard: Cell<bool>,
    /// `Some(0)` means dismissed.
    result: Cell<Option<usize>>,
    closing: Cell<bool>,
    /// (depth, index) the pointer rests on, waiting for the submenu delay.
    pending: Cell<Option<(usize, usize)>>,
    owner: HWND,
}

thread_local! {
    static SESSION: RefCell<Option<Rc<Session>>> = const { RefCell::new(None) };
}

fn session() -> Option<Rc<Session>> {
    SESSION.with(|s| s.borrow().clone())
}

const CLASS: &str = "ExplorerMenu";
const SUBMENU_TIMER: usize = 1;

fn register() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let class = wide(CLASS);
        let wc = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(std::ptr::null()),
            hIcon: 0,
            hCursor: LoadCursorW(0, IDC_ARROW as usize as *const u16),
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);
    });
}

fn measure(owner: HWND, fonts: &Fonts, model: &Model, dpi: i32) -> Layout {
    unsafe {
        let dc = GetDC(owner);
        let mut g = crate::Gdi::new(dc);
        let row = fonts.row;
        let l = layout(model, dpi, &mut |s| g.text_width(s, row));
        drop(g);
        ReleaseDC(owner, dc);
        l
    }
}

fn work_area(at: POINT) -> RECT {
    unsafe {
        let mon = MonitorFromPoint(at, 2); // MONITOR_DEFAULTTONEAREST
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        if GetMonitorInfoW(mon, &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT::new(0, 0, 1920, 1080)
        }
    }
}

/// Top-left for a menu of `w` x `h` opened at `at`, kept on the monitor.
/// `flip_x` is the right edge to use when it does not fit to the right.
pub fn place(area: RECT, at: POINT, w: i32, h: i32, flip_x: i32) -> POINT {
    let x = if at.x + w > area.right {
        flip_x - w
    } else {
        at.x
    };
    let y = if at.y + h > area.bottom {
        area.bottom - h
    } else {
        at.y
    };
    POINT {
        x: x.max(area.left),
        y: y.max(area.top),
    }
}

/// Creates one popup window with its buttons and shows it.
fn open_level(s: &Rc<Session>, model: Model, at: POINT, flip_x: i32, parent: usize) -> Option<()> {
    let l = measure(s.owner, &s.fonts, &model, s.dpi);
    let p = place(work_area(at), at, l.width, l.height, flip_x);
    let class = wide(CLASS);
    let title = wide("Context menu");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            p.x,
            p.y,
            l.width,
            l.height,
            s.owner,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut(),
        )
    };
    if hwnd == 0 {
        return None;
    }
    let button = wide("BUTTON");
    let buttons = l
        .rects
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let Some(it) = model.get(i).filter(|it| !it.separator) else {
                return 0;
            };
            let name = wide(&it.accessible_name());
            let style =
                WS_CHILD | WS_VISIBLE | BS_OWNERDRAW | if it.disabled { WS_DISABLED } else { 0 };
            unsafe {
                let b = CreateWindowExW(
                    0,
                    button.as_ptr(),
                    name.as_ptr(),
                    style,
                    r.left,
                    r.top,
                    r.w(),
                    r.h(),
                    hwnd,
                    (i + 1) as HMENU,
                    GetModuleHandleW(std::ptr::null()),
                    std::ptr::null_mut(),
                );
                set_menu_item_role(b);
                b
            }
        })
        .collect();
    unsafe {
        // Windows 11 rounds the corners and tints the border; older Windows
        // ignores both.
        let round: u32 = 2; // DWMWCP_ROUND
        DwmSetWindowAttribute(hwnd, 33, (&round as *const u32).cast(), 4);
        let border = s.theme.border;
        DwmSetWindowAttribute(hwnd, 34, (&border as *const u32).cast(), 4);
        ShowWindow(hwnd, 8); // SW_SHOWNA
    }
    s.levels.borrow_mut().push(Rc::new(Level {
        hwnd,
        buttons,
        model,
        layout: l,
        parent,
    }));
    Some(())
}

/// Closes submenus deeper than `depth`.
fn close_below(s: &Session, depth: usize) {
    loop {
        let level = {
            let mut levels = s.levels.borrow_mut();
            if levels.len() <= depth + 1 {
                break;
            }
            levels.pop()
        };
        if let Some(level) = level {
            unsafe { DestroyWindow(level.hwnd) };
        }
    }
}

fn level(s: &Session, depth: usize) -> Option<Rc<Level>> {
    s.levels.borrow().get(depth).cloned()
}

/// (depth, index) of a button window.
fn locate(s: &Session, hwnd: HWND) -> Option<(usize, usize)> {
    s.levels.borrow().iter().enumerate().find_map(|(d, l)| {
        l.buttons
            .iter()
            .position(|&b| b == hwnd && b != 0)
            .map(|i| (d, i))
    })
}

fn focused(s: &Session) -> Option<(usize, usize)> {
    locate(s, unsafe { GetFocus() })
}

fn focus(s: &Session, depth: usize, index: usize) {
    let Some(l) = level(s, depth) else { return };
    let new = l.buttons.get(index).copied().unwrap_or(0);
    if new == 0 {
        return;
    }
    let old = unsafe { GetFocus() };
    unsafe {
        SetFocus(new);
        InvalidateRect(old, std::ptr::null(), 0);
        InvalidateRect(new, std::ptr::null(), 0);
    }
}

fn open_submenu(s: &Rc<Session>, depth: usize, index: usize) -> bool {
    let Some(l) = level(s, depth) else {
        return false;
    };
    let Some(it) = l.model.get(index).filter(|i| !i.submenu.is_empty()) else {
        return false;
    };
    if level(s, depth + 1).is_some_and(|c| c.parent == index) {
        return true;
    }
    close_below(s, depth);
    let mut origin = POINT { x: 0, y: 0 };
    unsafe { ClientToScreen(l.hwnd, &mut origin) };
    let r = l.layout.rects[index];
    let at = POINT {
        x: origin.x + l.layout.width - scale(4, s.dpi),
        y: origin.y + r.top - scale(5, s.dpi),
    };
    let model = Model {
        actions: Vec::new(),
        items: it.submenu.clone(),
    };
    open_level(s, model, at, origin.x + scale(4, s.dpi), index).is_some()
}

fn activate(s: &Rc<Session>, depth: usize, index: usize) {
    let Some(l) = level(s, depth) else { return };
    let Some(it) = l.model.get(index) else { return };
    if it.disabled || it.separator {
        return;
    }
    if !it.submenu.is_empty() {
        if open_submenu(s, depth, index) {
            if let Some(child) = level(s, depth + 1) {
                if let Some(i) = navigate(&child.model, None, Nav::Down) {
                    focus(s, depth + 1, i);
                }
            }
        }
        return;
    }
    s.result.set(Some(it.id));
}

/// Returns true when the key was consumed.
fn key(s: &Rc<Session>, vk: usize) -> bool {
    s.keyboard.set(true);
    let (depth, cur) = match focused(s) {
        Some((d, i)) => (d, Some(i)),
        None => (s.levels.borrow().len().saturating_sub(1), None),
    };
    let Some(l) = level(s, depth) else {
        return false;
    };
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let go = |nav| {
        if let Some(i) = navigate(&l.model, cur, nav) {
            close_below(s, depth);
            focus(s, depth, i);
        }
    };
    let on_action = cur.is_some_and(|i| i < l.model.actions.len());
    match vk {
        VK_DOWN => go(Nav::Down),
        VK_UP => go(Nav::Up),
        VK_HOME => go(Nav::Home),
        VK_END => go(Nav::End),
        VK_TAB => go(match (on_action, shift) {
            (true, false) => Nav::Right,
            (true, true) => Nav::Left,
            (false, false) => Nav::Down,
            (false, true) => Nav::Up,
        }),
        VK_RIGHT if on_action => go(Nav::Right),
        VK_LEFT if on_action => go(Nav::Left),
        VK_RIGHT => {
            if let Some(i) = cur {
                if l.model.get(i).is_some_and(|x| !x.submenu.is_empty()) {
                    activate(s, depth, i);
                }
            }
        }
        VK_LEFT | VK_ESCAPE => {
            if depth > 0 {
                let parent = l.parent;
                focus(s, depth - 1, parent);
                close_below(s, depth - 1);
            } else if vk == VK_ESCAPE {
                s.result.set(Some(0));
            }
        }
        VK_RETURN | VK_SPACE => {
            if let Some(i) = cur {
                activate(s, depth, i);
            }
        }
        // Alt or F10 closes a menu, as in Windows.
        0x12 | 0x79 => s.result.set(Some(0)),
        0x30..=0x5A => {
            if let Some(i) = by_access_key(&l.model, vk as u8 as char) {
                focus(s, depth, i);
                activate(s, depth, i);
            }
        }
        _ => return false,
    }
    // Underlines and rings appear once the keyboard is used.
    for l in s.levels.borrow().clone() {
        for &b in &l.buttons {
            unsafe { InvalidateRect(b, std::ptr::null(), 0) };
        }
    }
    true
}

fn hover(s: &Rc<Session>, button: HWND) {
    let Some((depth, index)) = locate(s, button) else {
        return;
    };
    if focused(s) == Some((depth, index)) {
        return;
    }
    s.keyboard.set(false);
    focus(s, depth, index);
    s.pending.set(Some((depth, index)));
    if let Some(l) = level(s, depth) {
        // Delay so a diagonal move towards an open submenu does not close it.
        unsafe { SetTimer(l.hwnd, SUBMENU_TIMER, 220, std::ptr::null()) };
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(s) = session() else {
        return DefWindowProcW(hwnd, msg, wp, lp);
    };
    let depth = s.levels.borrow().iter().position(|l| l.hwnd == hwnd);
    let level_here = depth.and_then(|d| level(&s, d));
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(l) = &level_here {
                let mut g = crate::Gdi::new(hdc);
                let frame = RECT::new(0, 0, l.layout.width, l.layout.height);
                g.fill(frame, s.theme.panel);
                g.frame(frame, s.theme.border);
                for (i, r) in l.layout.rects.iter().enumerate() {
                    if l.model.get(i).is_some_and(|x| x.separator) {
                        draw_item(
                            &mut g,
                            &s.theme,
                            &s.fonts,
                            &l.model,
                            i,
                            *r,
                            s.dpi,
                            State::default(),
                        );
                    }
                }
                if !l.model.actions.is_empty() && !l.model.items.is_empty() {
                    let y = l.layout.rects[0].bottom + scale(4, s.dpi);
                    g.fill(
                        RECT::new(scale(9, s.dpi), y, l.layout.width - scale(18, s.dpi), 1),
                        s.theme.line,
                    );
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_DRAWITEM => {
            let d = &*(lp as *const DRAWITEMSTRUCT);
            if let Some(l) = &level_here {
                let i = (d.CtlID as usize).saturating_sub(1);
                let open = depth
                    .and_then(|x| level(&s, x + 1))
                    .is_some_and(|c| c.parent == i);
                let st = State {
                    hot: open || d.itemState & ODS_FOCUS != 0,
                    pressed: d.itemState & ODS_SELECTED != 0,
                    keyboard: s.keyboard.get(),
                };
                let mut g = crate::Gdi::new(d.hDC);
                draw_item(&mut g, &s.theme, &s.fonts, &l.model, i, d.rcItem, s.dpi, st);
            }
            1
        }
        WM_COMMAND => {
            // A click, Space, or a screen reader's Invoke.
            if (wp >> 16) == 0 {
                if let Some(d) = depth {
                    activate(&s, d, (wp & 0xFFFF).saturating_sub(1));
                }
            }
            0
        }
        WM_TIMER => {
            KillTimer(hwnd, SUBMENU_TIMER);
            if let Some((d, i)) = s.pending.take() {
                if focused(&s) == Some((d, i)) && !open_submenu(&s, d, i) {
                    close_below(&s, d);
                }
            }
            0
        }
        WM_ACTIVATE => {
            // Losing activation to anything outside the menu chain dismisses.
            if wp & 0xFFFF == 0 && !s.closing.get() {
                let other = lp as HWND;
                if !s.levels.borrow().iter().any(|l| l.hwnd == other) {
                    s.result.set(Some(0));
                    PostMessageW(hwnd, 0, 0, 0);
                }
            }
            0
        }
        WM_CLOSE => {
            s.result.set(Some(0));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Shows the menu at `at` (screen coordinates) and runs it until a command is
/// chosen (its id) or it is dismissed (0). Never call it under the App lock.
pub fn show(owner: HWND, model: Model, at: POINT, theme: Theme, dpi: i32, keyboard: bool) -> usize {
    if session().is_some() || model.len() == 0 {
        return 0;
    }
    register();
    let s = Rc::new(Session {
        theme,
        dpi,
        fonts: Fonts::new(dpi),
        levels: RefCell::new(Vec::new()),
        keyboard: Cell::new(keyboard),
        result: Cell::new(None),
        closing: Cell::new(false),
        pending: Cell::new(None),
        owner,
    });
    SESSION.with(|x| *x.borrow_mut() = Some(Rc::clone(&s)));
    if open_level(&s, model, at, at.x, 0).is_some() {
        let root = level(&s, 0).expect("root menu");
        unsafe {
            SetForegroundWindow(root.hwnd);
            SetActiveWindow(root.hwnd);
            SetFocus(root.hwnd);
        }
        if keyboard {
            if let Some(i) = navigate(&root.model, None, Nav::Down) {
                focus(&s, 0, i);
            }
        }
        run(&s);
    } else {
        s.result.set(Some(0));
    }
    s.closing.set(true);
    let levels = std::mem::take(&mut *s.levels.borrow_mut());
    // Hand focus back before destroying, so another app is not activated.
    unsafe {
        SetActiveWindow(owner);
        SetFocus(owner);
    }
    for l in levels.iter().rev() {
        unsafe { DestroyWindow(l.hwnd) };
    }
    SESSION.with(|x| *x.borrow_mut() = None);
    s.result.get().unwrap_or(0)
}

fn run(s: &Rc<Session>) {
    let mut msg = MSG::default();
    while s.result.get().is_none() {
        let got = unsafe { GetMessageW(&mut msg, 0, 0, 0) };
        if got <= 0 {
            unsafe { PostQuitMessage(msg.wParam as i32) };
            s.result.set(Some(0));
            break;
        }
        let ours =
            locate(s, msg.hwnd).is_some() || s.levels.borrow().iter().any(|l| l.hwnd == msg.hwnd);
        match msg.message {
            WM_KEYDOWN | WM_SYSKEYDOWN if ours || msg.hwnd == s.owner => {
                if key(s, msg.wParam) {
                    continue;
                }
            }
            WM_MOUSEMOVE if ours => hover(s, msg.hwnd),
            // A click in the window behind only closes the menu.
            WM_LBUTTONDOWN | WM_RBUTTONDOWN if !ours => {
                s.result.set(Some(0));
                continue;
            }
            _ => {}
        }
        unsafe { DispatchMessageW(&msg) };
    }
}

/// Screen readers announce the button as a menu item. Failure leaves it a
/// button, which is still named and invokable.
fn set_menu_item_role(hwnd: HWND) {
    const CLSID: [u8; 16] = guid(
        0xB5F8350B,
        0x0548,
        0x48B1,
        [0xA6, 0xEE, 0x88, 0xBD, 0x00, 0xB4, 0xA5, 0xE7],
    );
    const IID: [u8; 16] = guid(
        0x6E26E776,
        0x04F0,
        0x495D,
        [0x80, 0xE4, 0x33, 0x30, 0x35, 0x2E, 0x31, 0x69],
    );
    const ROLE: [u8; 16] = guid(
        0xCB905FF2,
        0x7BD1,
        0x4C05,
        [0xB3, 0xC8, 0xE6, 0xC2, 0x41, 0x36, 0x4D, 0x70],
    );
    type SetHwndProp =
        unsafe extern "system" fn(*mut std::ffi::c_void, HWND, u32, u32, Guid, UiaVariant) -> i32;
    type Release = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
    unsafe {
        let mut services: *mut std::ffi::c_void = std::ptr::null_mut();
        if CoCreateInstance(&CLSID, std::ptr::null_mut(), 1, &IID, &mut services) < 0
            || services.is_null()
        {
            return;
        }
        let table = *(services as *const *const usize);
        let set: SetHwndProp = std::mem::transmute(*table.add(6));
        let mut role = UiaVariant::default();
        role.vt = 3; // VT_I4
        role.data[0] = 12; // ROLE_SYSTEM_MENUITEM
                           // OBJID_CLIENT, CHILDID_SELF
        set(services, hwnd, -4i32 as u32, 0, Guid(ROLE), role);
        let release: Release = std::mem::transmute(*table.add(2));
        release(services);
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid([u8; 16]);

const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> [u8; 16] {
    let a = a.to_le_bytes();
    let b = b.to_le_bytes();
    let c = c.to_le_bytes();
    [
        a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6],
        d[7],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        Model {
            actions: vec![
                Item::new(1, "Cut", 'T', None),
                Item::new(2, "Copy", 'C', None),
                Item::new(3, "Paste", 'P', None).disabled(true),
            ],
            items: vec![
                Item::new(4, "Open", 'O', None),
                Item::separator(),
                Item::new(5, "Refresh", 'F', None),
            ],
        }
    }

    #[test]
    fn arrows_skip_separators_and_disabled_and_wrap() {
        let m = model();
        assert_eq!(navigate(&m, None, Nav::Down), Some(0));
        assert_eq!(navigate(&m, None, Nav::Up), Some(5));
        assert_eq!(navigate(&m, Some(0), Nav::Right), Some(1));
        assert_eq!(navigate(&m, Some(1), Nav::Right), Some(0), "skips disabled");
        assert_eq!(navigate(&m, Some(1), Nav::Down), Some(3));
        assert_eq!(navigate(&m, Some(3), Nav::Down), Some(5));
        assert_eq!(navigate(&m, Some(5), Nav::Down), Some(0));
        assert_eq!(navigate(&m, Some(3), Nav::Up), Some(0));
        assert_eq!(navigate(&m, Some(0), Nav::Up), Some(5));
        assert_eq!(by_access_key(&m, 'F'), Some(5));
        assert_eq!(by_access_key(&m, 'P'), None, "disabled");
    }

    #[test]
    fn arrows_move_in_a_menu_without_an_action_row() {
        // Folder background menus and submenus.
        let m = Model {
            actions: Vec::new(),
            items: model().items,
        };
        let first = navigate(&m, None, Nav::Down).expect("first");
        let next = navigate(&m, Some(first), Nav::Down).expect("next");
        assert!(next > first);
        assert_eq!(navigate(&m, Some(next), Nav::Up), Some(first));
        assert_eq!(
            navigate(&m, navigate(&m, None, Nav::End), Nav::Down),
            Some(first)
        );
    }

    #[test]
    fn layout_stacks_without_overlap_at_both_scales() {
        let m = model();
        for dpi in [96, 144] {
            let l = layout(&m, dpi, &mut |s| s.len() as i32 * scale(7, dpi));
            assert_eq!(l.rects.len(), m.len());
            for w in l.rects[3..].windows(2) {
                assert!(w[0].bottom <= w[1].top);
            }
            assert!(l.rects[0].right <= l.rects[1].left);
            assert!(l
                .rects
                .iter()
                .all(|r| r.right <= l.width && r.bottom <= l.height));
        }
    }

    #[test]
    fn menu_stays_on_the_monitor() {
        let area = RECT::new(0, 0, 1000, 800);
        let p = place(area, POINT { x: 950, y: 790 }, 200, 300, 950);
        assert_eq!((p.x, p.y), (750, 500));
        let p = place(area, POINT { x: 10, y: 10 }, 200, 300, 10);
        assert_eq!((p.x, p.y), (10, 10));
    }

    #[test]
    fn accessible_names_carry_state_and_shortcut() {
        let i = Item::new(1, "Open", 'O', None).hint("Enter");
        assert_eq!(i.accessible_name(), "Open, Enter");
        let s = Item::new(0, "View", 'V', None).sub(vec![i]);
        assert_eq!(s.accessible_name(), "View, submenu");
    }
}
