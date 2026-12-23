//! Shows a letter in a read-only Windows rich text box. The box gets plain
//! characters and styles, never the letter's own code.

use design_tokens::ui::{colorref, fonts, UiTheme};
use mail_core::html::{self, Rich, Span, Style};
use std::mem::{size_of, zeroed};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

// From richedit.h; windows-sys leaves these out.
const EM_EXGETSEL: u32 = ui::WM_USER + 52;
const EM_EXLIMITTEXT: u32 = ui::WM_USER + 53;
const EM_EXSETSEL: u32 = ui::WM_USER + 55;
const EM_SETBKGNDCOLOR: u32 = ui::WM_USER + 67;
const EM_SETCHARFORMAT: u32 = ui::WM_USER + 68;
const EM_SETPARAFORMAT: u32 = ui::WM_USER + 71;
const EM_POSFROMCHAR: u32 = 0xD6;
const EM_CHARFROMPOS: u32 = 0xD7;
const SCF_SELECTION: usize = 1;
const SCF_DEFAULT: usize = 0;
const CFM_ALL: u32 = 0xF800_0000 | 0x0007; // size, colour, face, charset, bold, italic, underline
const PFM_SPACEAFTER: u32 = 0x80;
const PFM_LINESPACING: u32 = 0x100;
/// More than this is cut, so that no letter can freeze the window.
const LONGEST: usize = 400_000;
const MOST_SPANS: usize = 10_000;

#[repr(C)]
#[derive(Clone, Copy)]
struct CharFormat {
    size: u32,
    mask: u32,
    effects: u32,
    height: i32,
    offset: i32,
    color: u32,
    charset: u8,
    pitch: u8,
    face: [u16; 32],
    weight: u16,
    spacing: i16,
    back: u32,
    language: u32,
    reserved: u32,
    style: i16,
    kerning: u16,
    more: [u8; 4],
}
const _: () = assert!(size_of::<CharFormat>() == 116);

#[repr(C)]
struct ParaFormat {
    size: u32,
    mask: u32,
    before: [u32; 5],
    tabs: [i32; 32],
    space_before: i32,
    space_after: i32,
    line_spacing: i32,
    style: i16,
    line_rule: u8,
    outline: u8,
    after: [u16; 8],
}
const _: () = assert!(size_of::<ParaFormat>() == 188);

#[derive(Default)]
pub struct Reader {
    /// Where each part of a link starts and ends, all the link's words and its
    /// address.
    links: Vec<(i32, i32, String, String)>,
}

fn format(theme: &UiTheme, style: Style) -> CharFormat {
    let (color, underline) = match (style.link, style.muted) {
        (Some(_), _) => (theme.accent, 4),
        (None, true) => (theme.text_muted, 0),
        (None, false) => (theme.text, 0),
    };
    let mut face = [0; 32];
    for (to, from) in face.iter_mut().zip(fonts::UI.encode_utf16()) {
        *to = from;
    }
    CharFormat {
        size: size_of::<CharFormat>() as u32,
        mask: CFM_ALL,
        effects: u32::from(style.bold) | u32::from(style.italic) << 1 | underline,
        // 20 px and 15 px, in twentieths of a point.
        height: if style.heading { 300 } else { 225 },
        color: colorref(color),
        charset: 1,
        face,
        ..unsafe { zeroed() }
    }
}

pub fn prepare(hwnd: HWND, theme: &UiTheme) {
    unsafe {
        ui::SendMessageW(hwnd, EM_EXLIMITTEXT, 0, 4 * LONGEST as isize);
        ui::SendMessageW(hwnd, EM_SETBKGNDCOLOR, 0, colorref(theme.surface) as isize);
    }
}

/// The box for a new letter: plain text only, so nothing pasted brings its own
/// looks or pictures.
pub fn prepare_writing(hwnd: HWND, theme: &UiTheme) {
    const EM_SETTEXTMODE: u32 = ui::WM_USER + 89;
    const TM_PLAINTEXT: usize = 1;
    const SCF_ALL: usize = 4;
    let format = format(theme, Style::default());
    unsafe {
        // Only an empty box takes this, so it works the first time.
        ui::SendMessageW(hwnd, EM_SETTEXTMODE, TM_PLAINTEXT, 0);
        ui::SendMessageW(hwnd, EM_EXLIMITTEXT, 0, LONGEST as isize);
        let color = colorref(theme.surface_raised) as isize;
        ui::SendMessageW(hwnd, EM_SETBKGNDCOLOR, 0, color);
        // For the text to come, and for the letter that is there already.
        for part in [SCF_DEFAULT, SCF_ALL] {
            ui::SendMessageW(hwnd, EM_SETCHARFORMAT, part, &raw const format as isize);
        }
    }
}

impl Reader {
    pub fn show(&mut self, hwnd: HWND, theme: &UiTheme, head: &[Span], body: &Rich) {
        self.links.clear();
        // The box would read a text that starts with "{\rtf" as its own code.
        // This space makes sure that no letter can.
        let mut text = vec![u16::from(b' ')];
        let mut runs: Vec<(i32, i32, Style)> = Vec::new();
        for span in head.iter().chain(&body.spans).take(MOST_SPANS) {
            let start = text.len() as i32;
            text.extend(span.text.encode_utf16().filter(|c| *c != 0 && *c != 13));
            let end = text.len() as i32;
            if span.style != Style::default() {
                runs.push((start, end, span.style));
            }
            if let Some(address) = span.style.link.and_then(|at| body.links.get(at)) {
                let words = span.style.link.map(|at| body.link_words(at));
                let words = html::one_line(&words.unwrap_or_default());
                self.links.push((start, end, words, address.clone()));
            }
            if text.len() > LONGEST {
                text.extend("\n\nThe rest of this long letter is not shown.".encode_utf16());
                break;
            }
        }
        text.push(0);
        let plain = format(theme, Style::default());
        // Too small to see.
        let guard = CharFormat {
            height: 20,
            ..plain
        };
        let mut lines: ParaFormat = unsafe { zeroed() };
        lines.size = size_of::<ParaFormat>() as u32;
        lines.mask = PFM_LINESPACING;
        (lines.line_rule, lines.line_spacing) = (5, 24); // 1.2 lines
        unsafe {
            ui::SendMessageW(hwnd, ui::WM_SETREDRAW, 0, 0);
            ui::SendMessageW(
                hwnd,
                EM_SETCHARFORMAT,
                SCF_DEFAULT,
                &raw const plain as isize,
            );
            ui::SetWindowTextW(hwnd, text.as_ptr());
            self.select(hwnd, 0, -1);
            ui::SendMessageW(
                hwnd,
                EM_SETCHARFORMAT,
                SCF_SELECTION,
                &raw const plain as isize,
            );
            ui::SendMessageW(hwnd, EM_SETPARAFORMAT, 0, &raw const lines as isize);
            self.select(hwnd, 0, 1);
            ui::SendMessageW(
                hwnd,
                EM_SETCHARFORMAT,
                SCF_SELECTION,
                &raw const guard as isize,
            );
            (lines.mask, lines.space_after) = (PFM_SPACEAFTER, 120); // 8 px
            for (start, end, style) in runs {
                self.select(hwnd, start, end);
                if style.heading {
                    ui::SendMessageW(hwnd, EM_SETPARAFORMAT, 0, &raw const lines as isize);
                }
                let format = format(theme, style);
                ui::SendMessageW(
                    hwnd,
                    EM_SETCHARFORMAT,
                    SCF_SELECTION,
                    &raw const format as isize,
                );
            }
            self.select(hwnd, 0, 0);
            ui::SendMessageW(hwnd, ui::WM_VSCROLL, ui::SB_TOP as usize, 0);
            ui::SendMessageW(hwnd, ui::WM_SETREDRAW, 1, 0);
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, std::ptr::null(), 1);
        }
    }

    fn select(&self, hwnd: HWND, start: i32, end: i32) {
        let range = [start, end];
        unsafe {
            ui::SendMessageW(hwnd, EM_EXSETSEL, 0, range.as_ptr() as isize);
        }
    }

    /// The words and address of the link at a character.
    fn link(&self, at: i32) -> Option<(&str, &str)> {
        self.links
            .iter()
            .find(|(start, end, ..)| (*start..*end).contains(&at))
            .map(|(_, _, words, address)| (words.as_str(), address.as_str()))
    }

    /// The link under the mouse.
    pub fn link_at(&self, hwnd: HWND, x: i32, y: i32) -> Option<(&str, &str)> {
        let point = POINT { x, y };
        let (mut place, mut next) = (POINT { x: 0, y: 0 }, POINT { x: 0, y: 0 });
        unsafe {
            let at = ui::SendMessageW(hwnd, EM_CHARFROMPOS, 0, &raw const point as isize) as i32;
            let link = self.link(at)?;
            // The nearest character can be far away, past the end of a line.
            ui::SendMessageW(hwnd, EM_POSFROMCHAR, &raw mut place as usize, at as isize);
            ui::SendMessageW(
                hwnd,
                EM_POSFROMCHAR,
                &raw mut next as usize,
                at as isize + 1,
            );
            let mut area = RECT::default();
            ui::GetClientRect(hwnd, &mut area);
            let wide = if next.y == place.y {
                next.x - place.x
            } else {
                24
            };
            (x >= place.x - 2 && x <= place.x + wide.max(8) && y >= place.y && y < area.bottom)
                .then_some(link)
        }
    }

    /// The link that the keyboard is on.
    pub fn link_at_caret(&self, hwnd: HWND) -> Option<(&str, &str)> {
        self.link(self.caret(hwnd).0)
    }

    pub fn caret(&self, hwnd: HWND) -> (i32, i32) {
        let mut range = [0_i32; 2];
        unsafe {
            ui::SendMessageW(hwnd, EM_EXGETSEL, 0, range.as_mut_ptr() as isize);
        }
        (range[0], range[1])
    }

    /// The next or previous link after the caret.
    pub fn next_link(&self, hwnd: HWND, back: bool) -> Option<(i32, i32)> {
        let at = self.caret(hwnd).0;
        let next = if back {
            self.links.iter().rev().find(|(start, ..)| *start < at)
        } else {
            self.links.iter().find(|(start, ..)| *start > at)
        };
        next.map(|(start, end, ..)| (*start, *end))
    }

    pub fn go_to(&self, hwnd: HWND, link: (i32, i32)) {
        const EM_SCROLLCARET: u32 = 0xB7;
        self.select(hwnd, link.0, link.1);
        unsafe {
            ui::SendMessageW(hwnd, EM_SCROLLCARET, 0, 0);
        }
    }
}
