//! XFCE's side of the look: the window frames and the GTK theme, from the same
//! colours as KDE's. The frames follow `windows/decoration.cpp`.

use crate::{png, theme::mix, write};
use design_tokens::{ui::UiTheme, Rgb};
use std::{fmt::Write, io, path::Path};

const TITLE: usize = 40;
const ROUND: f32 = 16.0;
const SIDE: usize = 5;
const BUTTON: usize = 28;
const ROSE: Rgb = rgb(0xD9, 0x6C, 0x8A);
const SAKURA: Rgb = rgb(0xF2, 0xC4, 0xD8);
const INK: Rgb = rgb(0x17, 0x17, 0x1B);

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// A picture whose colour at each point `ink` knows, with smooth edges.
fn picture(w: usize, h: usize, ink: impl Fn(f32, f32) -> Option<Rgb>) -> Vec<u8> {
    const FINE: usize = 6;
    let mut pixels = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut hits) = ([0u32; 3], 0);
            for n in 0..FINE * FINE {
                let at = |cell: usize, n: usize| cell as f32 + (n as f32 + 0.5) / FINE as f32;
                if let Some(c) = ink(at(x, n % FINE), at(y, n / FINE)) {
                    hits += 1;
                    for (sum, one) in sum.iter_mut().zip([c.r, c.g, c.b]) {
                        *sum += u32::from(one);
                    }
                }
            }
            pixels.extend(sum.map(|sum| (sum / hits.max(1)) as u8));
            pixels.push((hits * 255 / (FINE * FINE) as u32) as u8);
        }
    }
    png((w as u32, h as u32), png::ColorType::Rgba, &pixels)
}

/// How far a point is from a line.
fn far(x: f32, y: f32, [ax, ay, bx, by]: [f32; 4]) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let part = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - ax - dx * part).hypot(y - ay - dy * part)
}

/// How far outside a box with round corners a point is. Below zero is inside.
fn outside(x: f32, y: f32, [left, top, w, h]: [f32; 4], round: f32) -> f32 {
    let dx = (x - left - w / 2.0).abs() - w / 2.0 + round;
    let dy = (y - top - h / 2.0).abs() - h / 2.0 + round;
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round
}

fn blossom(x: f32, y: f32, size: f32) -> bool {
    x.hypot(y) < size * 0.25
        || (0..5).any(|petal| {
            let turn = petal as f32 * std::f32::consts::TAU / 5.0;
            (x - turn.sin() * size * 0.3).hypot(y + turn.cos() * size * 0.3) < size * 0.24
        })
}

pub fn themes(share: &Path) -> io::Result<()> {
    for (name, theme) in [
        ("LyfeOS", UiTheme::light()),
        ("LyfeOS-dark", UiTheme::dark()),
    ] {
        let folder = share.join("themes").join(name);
        frames(&folder.join("xfwm4"), &theme)?;
        gtk(&folder, name, &theme)?;
    }
    Ok(())
}

fn frames(folder: &Path, theme: &UiTheme) -> io::Result<()> {
    let save = |name: String, bytes: Vec<u8>| write(&folder.join(name + ".png"), &bytes);
    let back = theme.background;
    for (state, active) in [("active", true), ("inactive", false)] {
        let text = if active { theme.text } else { theme.text_muted };
        let line = mix(back, text, if active { 0.22 } else { 0.14 });
        let (title, side, round) = (TITLE as f32, SIDE as f32, ROUND);

        // The title: a plain strip with a line on top. Before the words hangs
        // the bookmark.
        for part in 1..=5 {
            let mark = part == 2;
            let w = if mark { 24 } else { 8 };
            save(
                format!("title-{part}-{state}"),
                picture(w, TITLE, |x, y| {
                    let x = x - 4.0;
                    let hangs = y < 24.0 - (5.0 - (x - 5.0).abs());
                    Some(if mark && active && (0.0..10.0).contains(&x) && hangs {
                        ROSE
                    } else if y < 1.0 {
                        line
                    } else {
                        back
                    })
                }),
            )?;
        }
        // shortcut: XFCE cuts corners by whole pixels, so ours are less smooth
        // than KDE's until it can blend them.
        for (part, mirror) in [("left", false), ("right", true)] {
            let turn = |x: f32, w: f32| if mirror { w - x } else { x };
            save(
                format!("top-{part}-{state}"),
                picture(ROUND as usize, TITLE, |x, y| {
                    let off = outside(turn(x, round), y, [0.0, 0.0, 99.0, title * 3.0], round);
                    (off < 0.0).then_some(if off > -1.0 { line } else { back })
                }),
            )?;
            save(
                format!("{part}-{state}"),
                picture(SIDE, 8, |x, _| {
                    Some(if turn(x, side) < 1.0 { line } else { back })
                }),
            )?;
            save(
                format!("bottom-{part}-{state}"),
                picture(ROUND as usize, SIDE, |x, y| {
                    let off = outside(turn(x, round), y, [0.0, side - 99.0, 99.0, 99.0], side);
                    (off < 0.0).then_some(if off > -1.0 { line } else { back })
                }),
            )?;
        }
        save(
            format!("bottom-{state}"),
            picture(8, SIDE, |_, y| {
                Some(if y > side - 1.0 { line } else { back })
            }),
        )?;
    }

    for state in ["active", "inactive", "prelight", "pressed"] {
        let (over, down) = (state == "prelight", state == "pressed");
        let lively = state != "inactive";
        let text = if lively { theme.text } else { theme.text_muted };
        for button in ["close", "maximize", "maximize-toggled", "hide", "menu"] {
            let sign = if button == "close" && lively {
                INK
            } else {
                text
            };
            let drawn = picture(BUTTON, BUTTON, |x, y| {
                let half = BUTTON as f32 / 2.0;
                let (x, y) = (x - half, y - half);
                let near = |line: [f32; 4]| far(x, y, line) < 0.9;
                let ring = |area: [f32; 4], round: f32| outside(x, y, area, round).abs() < 0.9;
                let signed = match button {
                    "close" => near([-3.0, -3.0, 3.0, 3.0]) || near([3.0, -3.0, -3.0, 3.0]),
                    "maximize" => ring([-4.75, -4.75, 9.5, 9.5], 3.0),
                    "maximize-toggled" => {
                        ring([-5.0, -2.5, 7.5, 7.5], 2.0)
                            || near([-2.0, -5.0, 5.0, -5.0])
                            || near([5.0, -5.0, 5.0, 2.0])
                    }
                    "hide" => near([-5.0, 0.0, 5.0, 0.0]),
                    _ => false, // XFCE puts the app's icon here.
                };
                Some(if signed {
                    sign
                } else if button == "close" && blossom(x, y, if over || down { 30.0 } else { 27.0 })
                {
                    match state {
                        "pressed" => mix(ROSE, INK, 0.25),
                        "prelight" => ROSE,
                        "active" => SAKURA,
                        _ => mix(back, text, 0.2),
                    }
                } else if button != "close" && (over || down) && x.hypot(y) < 13.0 {
                    mix(back, text, if down { 0.24 } else { 0.12 })
                } else {
                    back
                })
            });
            save(format!("{button}-{state}"), drawn)?;
        }
    }

    let hex = |c: Rgb| format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b);
    write(
        &folder.join("themerc"),
        format!(
            "active_text_color={}\ninactive_text_color={}\nbutton_offset=5\nbutton_spacing=4\nfull_width_title=false\nmaximized_offset=6\nshow_app_icon=true\nshadow_delta_height=2\nshadow_delta_width=0\nshadow_delta_x=0\nshadow_delta_y=-2\nshadow_opacity=45\ntitle_horizontal_offset=4\ntitle_shadow_active=false\ntitle_shadow_inactive=false\ntitle_vertical_offset_active=0\ntitle_vertical_offset_inactive=0\n",
            hex(theme.text),
            hex(theme.text_muted),
        )
        .as_bytes(),
    )
}

/// adw-gtk3 (LGPL-2.1, a package of Fedora) with our colours, then our shapes.
fn gtk(folder: &Path, name: &str, theme: &UiTheme) -> io::Result<()> {
    let base = if name == "LyfeOS" {
        "adw-gtk3"
    } else {
        "adw-gtk3-dark"
    };
    let raised = mix(theme.background, theme.text, 0.07);
    let mut css = format!("@import url(\"/usr/share/themes/{base}/gtk-3.0/gtk.css\");\n\n");
    for (role, colour) in [
        ("accent_bg_color", theme.accent_fill),
        ("accent_fg_color", theme.accent_text),
        ("accent_color", theme.accent),
        ("destructive_color", theme.danger),
        ("error_color", theme.danger),
        ("window_bg_color", theme.background),
        ("window_fg_color", theme.text),
        ("view_bg_color", theme.surface),
        ("view_fg_color", theme.text),
        ("headerbar_bg_color", theme.background),
        ("headerbar_fg_color", theme.text),
        ("sidebar_bg_color", theme.background),
        ("sidebar_fg_color", theme.text),
        ("sidebar_backdrop_color", theme.background),
        ("card_bg_color", theme.surface),
        ("card_fg_color", theme.text),
        ("dialog_bg_color", theme.background),
        ("dialog_fg_color", theme.text),
        ("popover_bg_color", theme.surface),
        ("popover_fg_color", theme.text),
        // Ours. The bar and the lock screen keep the names below in both themes.
        ("lyfeos_raised", raised),
        ("lyfeos_line", theme.border),
        ("lyfeos_muted", theme.text_muted),
        ("lyfeos_ring", theme.focus_ring),
        ("lyfeos_rose", ROSE),
    ] {
        writeln!(
            css,
            "@define-color {role} #{:02x}{:02x}{:02x};",
            colour.r, colour.g, colour.b
        )
        .expect("text takes any text");
    }
    css += "\n";
    css += include_str!("../xfce/gtk.css");
    write(&folder.join("gtk-3.0/gtk.css"), css.as_bytes())?;
    write(
        &folder.join("index.theme"),
        format!("[Desktop Entry]\nType=X-GNOME-Metatheme\nName={name}\nEncoding=UTF-8\n\n[X-GNOME-Metatheme]\nGtkTheme={name}\nMetacityTheme={name}\nIconTheme={name}\nCursorTheme=LyfeOS-pointers\n").as_bytes(),
    )
}
