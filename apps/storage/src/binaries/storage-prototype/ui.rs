//! Theme, fonts and the small anti-aliased canvas everything is painted with.
//! Plain GDI for text, straight pixel writes for rounded shapes and icons.

use crate::palette;
use crate::win32::*;

/// Colours of one theme (COLORREF).
#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub contrast: bool,
    pub window: u32,
    pub card: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub hover: u32,
    pub pressed: u32,
    pub selection: u32,
    pub selection_text: u32,
    pub tiles: [u32; 6],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeKind {
    Light,
    Dark,
    Contrast,
}

impl Theme {
    pub fn new(kind: ThemeKind) -> Theme {
        // Explorer's approved, contrast-tested palette.
        let p = match kind {
            ThemeKind::Light => palette::light(),
            ThemeKind::Dark => palette::dark(),
            ThemeKind::Contrast => palette::high_contrast(),
        };
        let contrast = kind == ThemeKind::Contrast;
        let dark = kind != ThemeKind::Light;
        let card = if contrast { p.surface } else { p.surface_alt };
        Theme {
            dark,
            contrast,
            window: p.surface,
            card,
            border: if contrast {
                p.border_strong
            } else {
                mix(p.surface, p.text, 0.13)
            },
            text: p.text,
            muted: p.text_muted,
            accent: p.accent,
            on_accent: p.text_on_accent,
            hover: mix(card, p.text, if contrast { 0.2 } else { 0.06 }),
            pressed: mix(card, p.text, if contrast { 0.35 } else { 0.12 }),
            selection: if contrast { p.selection } else { p.accent_soft },
            selection_text: if contrast { p.selection_text } else { p.text },
            tiles: if contrast {
                [p.surface; 6]
            } else {
                p.categories
            },
        }
    }

    /// The colours the person chose in Windows' contrast theme.
    pub fn system_contrast() -> Theme {
        let c = |i| unsafe { GetSysColor(i) };
        const WINDOW: i32 = 5;
        const WINDOWTEXT: i32 = 8;
        const HIGHLIGHT: i32 = 13;
        const HIGHLIGHTTEXT: i32 = 14;
        let (window, text) = (c(WINDOW), c(WINDOWTEXT));
        Theme {
            dark: (window & 0xFF) + ((window >> 8) & 0xFF) + ((window >> 16) & 0xFF) < 384,
            contrast: true,
            window,
            card: window,
            border: text,
            text,
            muted: text,
            accent: c(HIGHLIGHT),
            on_accent: c(HIGHLIGHTTEXT),
            hover: window,
            pressed: window,
            selection: c(HIGHLIGHT),
            selection_text: c(HIGHLIGHTTEXT),
            tiles: [window; 6],
        }
    }

    /// What Windows asks for right now: contrast theme, else light or dark apps.
    pub fn current() -> Theme {
        let mut hc = HIGHCONTRASTW {
            cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
            dwFlags: 0,
            lpszDefaultScheme: std::ptr::null_mut(),
        };
        const SPI_GETHIGHCONTRAST: u32 = 0x0042;
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, (&raw mut hc).cast(), 0)
        };
        if ok != 0 && hc.dwFlags & 1 != 0 {
            return Theme::system_contrast();
        }
        let mut light = 1u32;
        let mut len = 4u32;
        const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
        const RRF_RT_REG_DWORD: u32 = 0x10;
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
                wide("AppsUseLightTheme").as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&raw mut light).cast(),
                &mut len,
            );
        }
        Theme::new(if light == 0 {
            ThemeKind::Dark
        } else {
            ThemeKind::Light
        })
    }
}

/// Scales a 96-DPI length.
pub fn scale(v: i32, dpi: u32) -> i32 {
    (v * dpi as i32 + 48) / 96
}

#[derive(Clone, Copy)]
pub struct Fonts {
    pub body: HFONT,
    pub small: HFONT,
    pub strong: HFONT,
    pub title: HFONT,
}

impl Fonts {
    pub fn new(dpi: u32) -> Fonts {
        let face = wide("Segoe UI");
        let make = |px: i32, weight: i32| unsafe {
            CreateFontW(
                -scale(px, dpi),
                0,
                0,
                0,
                weight,
                0,
                0,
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
            body: make(14, FW_NORMAL),
            small: make(12, FW_NORMAL),
            strong: make(14, FW_SEMIBOLD),
            title: make(24, FW_SEMIBOLD),
        }
    }

    pub fn delete(&self) {
        for f in [self.body, self.small, self.strong, self.title] {
            unsafe {
                DeleteObject(f);
            }
        }
    }
}

/// Width of one line of text in pixels.
pub fn text_width(font: HFONT, s: &str) -> i32 {
    let w: Vec<u16> = s.encode_utf16().collect();
    let mut size = POINT::default();
    unsafe {
        let dc = CreateCompatibleDC(0);
        let old = SelectObject(dc, font);
        GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut size);
        SelectObject(dc, old);
        DeleteDC(dc);
    }
    size.x
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Scan,
    Stop,
    Up,
    Folder,
    Size,
    Search,
    Drive,
    Treemap,
}

/// Off-screen 32-bit surface. Coordinates are in pixels of the surface.
pub struct Canvas {
    pub dc: HDC,
    bitmap: isize,
    old: isize,
    pixels: *mut u32,
    w: i32,
    h: i32,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Option<Canvas> {
        let (w, h) = (w.max(1), h.max(1));
        unsafe {
            let dc = CreateCompatibleDC(0);
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h; // top-down rows
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &bmi, 0, &mut bits, 0, 0);
            if bitmap == 0 || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Canvas {
                dc,
                bitmap,
                old,
                pixels: bits.cast(),
                w,
                h,
            })
        }
    }

    /// The pixels as 0x00RRGGBB, after any pending GDI drawing.
    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, (self.w * self.h) as usize)
        }
    }

    pub fn blit(&self, to: HDC, x: i32, y: i32) {
        unsafe {
            BitBlt(to, x, y, self.w, self.h, self.dc, 0, 0, SRCCOPY);
        }
    }

    /// Paints every pixel of `area` by `coverage(x, y)` (0 to 1) of `color`.
    fn blend(&mut self, area: RECT, color: u32, coverage: impl Fn(f32, f32) -> f32) {
        let (w, h) = (self.w, self.h);
        // COLORREF is 0x00BBGGRR; the DIB wants 0x00RRGGBB.
        let source = swap(color);
        let pixels = self.pixels();
        for y in area.top.max(0)..area.bottom.min(h) {
            for x in area.left.max(0)..area.right.min(w) {
                let a = coverage(x as f32 + 0.5, y as f32 + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    let p = &mut pixels[(y * w + x) as usize];
                    *p = if a >= 1.0 { source } else { mix(*p, source, a) };
                }
            }
        }
    }

    pub fn fill(&mut self, r: RECT, color: u32) {
        self.blend(r, color, |_, _| 1.0);
    }

    pub fn round(&mut self, r: RECT, radius: i32, color: u32) {
        self.blend(r, color, |x, y| 0.5 - distance(r, radius as f32, x, y));
    }

    /// An outline `width` thick, just inside `r`.
    pub fn ring(&mut self, r: RECT, radius: i32, width: i32, color: u32) {
        let half = width as f32 / 2.0;
        self.blend(r, color, |x, y| {
            0.5 + half - (distance(r, radius as f32, x, y) + half).abs()
        });
    }

    /// A round-capped line.
    fn line(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: u32) {
        let pad = width.ceil() as i32 + 1;
        let area = RECT {
            left: from.0.min(to.0) as i32 - pad,
            top: from.1.min(to.1) as i32 - pad,
            right: from.0.max(to.0) as i32 + pad,
            bottom: from.1.max(to.1) as i32 + pad,
        };
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = (dx * dx + dy * dy).max(0.0001);
        self.blend(area, color, |x, y| {
            let t = (((x - from.0) * dx + (y - from.1) * dy) / length).clamp(0.0, 1.0);
            let (ex, ey) = (x - from.0 - t * dx, y - from.1 - t * dy);
            0.5 + width / 2.0 - (ex * ex + ey * ey).sqrt()
        });
    }

    /// Original line icons drawn on a 16 by 16 grid into a `size` square.
    pub fn icon(&mut self, icon: Icon, x: i32, y: i32, size: i32, color: u32) {
        let u = size as f32 / 16.0;
        let stroke = (1.4 * u).max(1.0);
        let at = |a: f32, b: f32| (x as f32 + a * u, y as f32 + b * u);
        let square = |a: f32, b: f32, c: f32, d: f32| RECT {
            left: x + (a * u).round() as i32,
            top: y + (b * u).round() as i32,
            right: x + (c * u).round() as i32,
            bottom: y + (d * u).round() as i32,
        };
        let path = |g: &mut Canvas, points: &[(f32, f32)]| {
            for pair in points.windows(2) {
                g.line(
                    at(pair[0].0, pair[0].1),
                    at(pair[1].0, pair[1].1),
                    stroke,
                    color,
                );
            }
        };
        let width = stroke.round() as i32;
        match icon {
            Icon::Scan => {
                self.ring(square(1.5, 1.5, 14.5, 14.5), size, width, color);
                path(self, &[(8.0, 8.0), (11.0, 5.0)]);
                self.round(square(6.5, 6.5, 9.5, 9.5), size, color);
            }
            Icon::Stop => {
                path(self, &[(4.0, 4.0), (12.0, 12.0)]);
                path(self, &[(12.0, 4.0), (4.0, 12.0)]);
            }
            Icon::Up => {
                path(self, &[(8.0, 13.5), (8.0, 3.0)]);
                path(self, &[(3.5, 7.5), (8.0, 3.0), (12.5, 7.5)]);
            }
            Icon::Folder => path(
                self,
                &[
                    (1.5, 3.0),
                    (6.0, 3.0),
                    (7.8, 5.0),
                    (14.5, 5.0),
                    (14.5, 13.0),
                    (1.5, 13.0),
                    (1.5, 3.0),
                ],
            ),
            Icon::Size => {
                path(self, &[(3.0, 13.0), (3.0, 9.0)]);
                path(self, &[(8.0, 13.0), (8.0, 3.0)]);
                path(self, &[(13.0, 13.0), (13.0, 6.5)]);
            }
            Icon::Search => {
                self.ring(square(1.5, 1.5, 11.5, 11.5), size, width, color);
                path(self, &[(10.2, 10.2), (14.0, 14.0)]);
            }
            Icon::Drive => {
                self.ring(square(1.0, 4.0, 15.0, 12.5), (2.0 * u) as i32, width, color);
                self.round(square(11.0, 7.2, 13.2, 9.4), size, color);
                path(self, &[(3.5, 8.3), (7.5, 8.3)]);
            }
            Icon::Treemap => {
                let r = (1.6 * u) as i32;
                self.round(square(1.0, 1.0, 9.0, 15.0), r, color);
                self.round(square(10.0, 1.0, 15.0, 8.0), r, color);
                self.round(square(10.0, 9.0, 15.0, 15.0), r, color);
            }
        }
    }

    pub fn text(&mut self, r: RECT, s: &str, font: HFONT, color: u32, format: u32) {
        let w = wide(s);
        let mut rect = r;
        unsafe {
            SelectObject(self.dc, font);
            SetTextColor(self.dc, color);
            SetBkMode(self.dc, TRANSPARENT);
            DrawTextW(self.dc, w.as_ptr(), -1, &mut rect, format | DT_NOPREFIX);
        }
    }

    /// One line, vertically centred, with an ellipsis when it does not fit.
    pub fn label(&mut self, r: RECT, s: &str, font: HFONT, color: u32, align: u32) {
        self.text(
            r,
            s,
            font,
            color,
            align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

fn swap(colorref: u32) -> u32 {
    ((colorref & 0xFF) << 16) | (colorref & 0xFF00) | ((colorref >> 16) & 0xFF)
}

/// Signed distance from a point to the edge of a rounded rectangle.
fn distance(r: RECT, radius: f32, x: f32, y: f32) -> f32 {
    let (hw, hh) = (r.w() as f32 / 2.0, r.h() as f32 / 2.0);
    let radius = radius.min(hw).min(hh);
    let dx = (x - (r.left as f32 + hw)).abs() - (hw - radius);
    let dy = (y - (r.top as f32 + hh)).abs() - (hh - radius);
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    outside + dx.max(dy).min(0.0) - radius
}

/// The window icon: the treemap mark in the accent colour on transparency.
pub fn app_icon(size: i32, color: u32) -> isize {
    let Some(mut canvas) = Canvas::new(size, size) else {
        return 0;
    };
    // Painted in white on black first: the grey level is the coverage.
    canvas.icon(Icon::Treemap, 0, 0, size, 0x00FF_FFFF);
    let source = swap(color);
    for p in canvas.pixels() {
        let alpha = *p & 0xFF;
        let premultiplied = |shift: u32| (((source >> shift) & 0xFF) * alpha / 255) << shift;
        *p = (alpha << 24) | premultiplied(0) | premultiplied(8) | premultiplied(16);
    }
    unsafe {
        let mask = CreateBitmap(size, size, 1, 1, std::ptr::null());
        SelectObject(canvas.dc, canvas.old);
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: canvas.bitmap,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        icon
    }
}
