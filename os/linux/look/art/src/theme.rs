//! The colour schemes and the frames of the bar and its menus, from the same
//! colours as the apps (`crates/design-tokens`).

use crate::write;
use design_tokens::{ui::UiTheme, Rgb};
use std::{fmt::Write, io, path::Path};

pub fn mix(a: Rgb, b: Rgb, part: f32) -> Rgb {
    let one = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * part).round() as u8;
    Rgb {
        r: one(a.r, b.r),
        g: one(a.g, b.g),
        b: one(a.b, b.b),
    }
}

pub fn colours(share: &Path) -> io::Result<()> {
    for (name, theme) in [
        ("LyfeOSLight", UiTheme::light()),
        ("LyfeOSDark", UiTheme::dark()),
    ] {
        let night = UiTheme::dark();
        let mut text = String::from(
            "[ColorEffects:Disabled]\nColorAmount=0\nColorEffect=0\nContrastAmount=0.6\nContrastEffect=1\nIntensityAmount=0.1\nIntensityEffect=2\n\n\
             [ColorEffects:Inactive]\nChangeSelectionColor=false\nEnable=false\n",
        );
        let good = if name == "LyfeOSDark" {
            [143, 212, 164]
        } else {
            [30, 122, 70]
        };
        let warn = if name == "LyfeOSDark" {
            [242, 204, 107]
        } else {
            [122, 82, 0]
        };
        // Name, background, the second background, text, muted text, and what follows the accent.
        let raised = mix(theme.background, theme.text, 0.07);
        let sets = [
            ("Window", theme.background, raised, &theme),
            ("View", theme.surface, theme.background, &theme),
            (
                "Button",
                if name == "LyfeOSDark" {
                    theme.surface_raised
                } else {
                    theme.surface
                },
                raised,
                &theme,
            ),
            ("Header", theme.background, theme.surface, &theme),
            ("Header][Inactive", theme.background, theme.surface, &theme),
            ("Tooltip", theme.surface, theme.background, &theme),
            // The lock screen and the sign-in are always dark.
            (
                "Complementary",
                night.background,
                night.surface_raised,
                &night,
            ),
        ];
        let rgb = |c: Rgb| format!("{},{},{}", c.r, c.g, c.b);
        let list = |c: [u8; 3]| format!("{},{},{}", c[0], c[1], c[2]);
        for (set, back, second, from) in sets {
            write!(
                text,
                "\n[Colors:{set}]\nBackgroundNormal={}\nBackgroundAlternate={}\nDecorationFocus={}\nDecorationHover={}\nForegroundNormal={}\nForegroundInactive={}\nForegroundActive={}\nForegroundLink={}\nForegroundVisited={}\nForegroundNegative={}\nForegroundNeutral={}\nForegroundPositive={}\n",
                rgb(back), rgb(second), rgb(from.focus_ring), rgb(from.focus_ring), rgb(from.text), rgb(from.text_muted),
                rgb(from.accent), rgb(from.accent), rgb(from.text_muted), rgb(from.danger), list(warn), list(good),
            )
            .expect("text takes any text");
        }
        write!(
            text,
            "\n[Colors:Selection]\nBackgroundNormal={0}\nBackgroundAlternate={0}\nDecorationFocus={1}\nDecorationHover={1}\nForegroundNormal={2}\nForegroundInactive={2}\nForegroundActive={2}\nForegroundLink={2}\nForegroundVisited={2}\nForegroundNegative={2}\nForegroundNeutral={2}\nForegroundPositive={2}\n\
             \n[General]\nColorScheme={name}\nName={3}\nshadeSortColumn=true\n\n[KDE]\ncontrast=2\n\
             \n[WM]\nactiveBackground={4}\nactiveForeground={5}\nactiveBlend={4}\ninactiveBackground={4}\ninactiveForeground={6}\ninactiveBlend={4}\n",
            rgb(theme.accent_fill), rgb(theme.focus_ring), rgb(theme.accent_text),
            if name == "LyfeOSDark" { "LyfeOS dark" } else { "LyfeOS light" },
            rgb(theme.background), rgb(theme.text), rgb(theme.text_muted),
        )
        .expect("text takes any text");
        write(
            &share.join(format!("color-schemes/{name}.colors")),
            text.as_bytes(),
        )?;
    }
    Ok(())
}

/// A box that Plasma stretches: four corners, four sides, a middle.
struct Box9 {
    prefix: &'static str,
    round: f32,
    /// Colour class of the scheme, or a colour.
    fill: &'static str,
    opacity: f32,
    /// Strength of the hairline around it.
    line: f32,
    /// A rose mark at the bottom.
    mark: bool,
    /// Clear room around what is painted.
    inset: f32,
}

const CLASSES: &str = ".ColorScheme-Text{color:#17171B}.ColorScheme-Background{color:#F5F5F2}.ColorScheme-ViewBackground{color:#FFFFFF}.ColorScheme-Highlight{color:#1845F5}";

fn paint(fill: &str, opacity: f32, shape: &str) -> String {
    if fill.starts_with('#') {
        format!("<path d=\"{shape}\" fill=\"{fill}\" fill-opacity=\"{opacity}\"/>")
    } else {
        format!("<path d=\"{shape}\" class=\"ColorScheme-{fill}\" fill=\"currentColor\" fill-opacity=\"{opacity}\"/>")
    }
}

/// `y` is where on the drawing this box goes; every box needs its own place.
fn nine(b: &Box9, y: f32) -> String {
    const MID: f32 = 40.0;
    let (r, gap) = (b.round, b.inset);
    let near = r + gap;
    let far = near + MID;
    let id = |part: &str| {
        if b.prefix.is_empty() {
            part.to_owned()
        } else {
            format!("{}-{part}", b.prefix)
        }
    };
    // The clear box keeps a part's size whatever is painted in it.
    let part = |name: &str, x: f32, y: f32, w: f32, h: f32, inside: String| {
        format!("<g id=\"{}\"><rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"#000\" fill-opacity=\"0\"/>{inside}</g>\n", id(name))
    };
    let mut out = String::new();
    // Corner: middle of its circle, and the way it points.
    for (name, cx, cy, dx, dy) in [
        ("topleft", near, near, -1.0, -1.0),
        ("topright", far, near, 1.0, -1.0),
        ("bottomleft", near, far, -1.0, 1.0),
        ("bottomright", far, far, 1.0, 1.0),
    ] {
        let cy = cy + y;
        let turn = i32::from(dx * dy > 0.0);
        let arc = |r: f32, turn: i32| format!("A{r} {r} 0 0 {turn} ");
        let disc = format!(
            "M{cx} {cy}L{} {cy}{}{cx} {}Z",
            cx + dx * r,
            arc(r, turn),
            cy + dy * r
        );
        let s = r - 1.0;
        let ring = format!(
            "M{} {cy}{}{cx} {}L{cx} {}{}{} {cy}Z",
            cx + dx * r,
            arc(r, turn),
            cy + dy * r,
            cy + dy * s,
            arc(s, 1 - turn),
            cx + dx * s
        );
        let inside = paint(b.fill, b.opacity, &disc) + &paint("Text", b.line, &ring);
        out += &part(
            name,
            cx.min(cx + dx * near),
            cy.min(cy + dy * near),
            near,
            near,
            inside,
        );
    }
    let area = |x: f32, y: f32, w: f32, h: f32| format!("M{x} {y}h{w}v{h}h-{w}Z");
    let side = |name: &str, bounds: [f32; 4], fill: String, line: String, more: String| {
        let [x, y, w, h] = bounds;
        part(
            name,
            x,
            y,
            w,
            h,
            paint(b.fill, b.opacity, &fill) + &paint("Text", b.line, &line) + &more,
        )
    };
    let mark = if b.mark {
        paint(
            "#D96C8A",
            1.0,
            &area(near + MID * 0.18, y + far + r - 4.0, MID * 0.64, 3.0),
        )
    } else {
        String::new()
    };
    out += &side(
        "top",
        [near, y, MID, near],
        area(near, y + gap, MID, r),
        area(near, y + gap, MID, 1.0),
        String::new(),
    );
    out += &side(
        "bottom",
        [near, y + far, MID, near],
        area(near, y + far, MID, r),
        area(near, y + far + r - 1.0, MID, 1.0),
        mark,
    );
    out += &side(
        "left",
        [0.0, y + near, near, MID],
        area(gap, y + near, r, MID),
        area(gap, y + near, 1.0, MID),
        String::new(),
    );
    out += &side(
        "right",
        [far, y + near, near, MID],
        area(far, y + near, r, MID),
        area(far + r - 1.0, y + near, 1.0, MID),
        String::new(),
    );
    out + &format!(
        "<g id=\"{}\">{}</g>\n",
        id("center"),
        paint(b.fill, b.opacity, &area(near, y + near, MID, MID))
    )
}

/// Room between a box and what is in it, or its shadow's reach.
fn hints(prefix: &str, sides: [f32; 4], y: f32) -> String {
    let prefix = if prefix.is_empty() {
        String::new()
    } else {
        format!("{prefix}-")
    };
    ["top", "right", "bottom", "left"]
        .iter()
        .zip(sides)
        .enumerate()
        .map(|(n, (side, size))| {
            let x = 200.0 + 40.0 * n as f32;
            format!("<rect id=\"{prefix}hint-{side}-margin\" x=\"{x}\" y=\"{y}\" width=\"{size}\" height=\"{size}\" fill=\"#F0F\"/>\n")
        })
        .collect()
}

/// A soft shadow around a box with these corners.
fn shadow(round: f32, y: f32) -> String {
    const REACH: f32 = 20.0;
    let far = REACH + round;
    let stops: String = (0..=6)
        .map(|n| {
            let part = n as f32 / 6.0;
            let at = (round + REACH * part) / far;
            format!(
                "<stop offset=\"{at}\" stop-color=\"#0A0A14\" stop-opacity=\"{}\"/>",
                0.26 * (1.0 - part) * (1.0 - part)
            )
        })
        .collect();
    let line: String = (0..=6)
        .map(|n| {
            let part = n as f32 / 6.0;
            format!(
                "<stop offset=\"{part}\" stop-color=\"#0A0A14\" stop-opacity=\"{}\"/>",
                0.26 * (1.0 - part) * (1.0 - part)
            )
        })
        .collect();
    let mid = 40.0;
    let (a, b) = (far, far + mid);
    let mut out = String::from("<defs>");
    for (name, cx, cy) in [("a", a, a), ("b", b, a), ("c", a, b), ("d", b, b)] {
        out += &format!("<radialGradient id=\"round{name}\" gradientUnits=\"userSpaceOnUse\" cx=\"{cx}\" cy=\"{}\" r=\"{far}\">{stops}</radialGradient>", cy + y);
    }
    for (name, x1, y1, x2, y2) in [
        ("t", a, y + REACH, a, y),
        ("u", a, y + b + round, a, y + b + far),
        ("l", REACH, y + a, 0.0, y + a),
        ("r", b + round, y + a, b + far, y + a),
    ] {
        out += &format!("<linearGradient id=\"flat{name}\" gradientUnits=\"userSpaceOnUse\" x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\">{line}</linearGradient>");
    }
    out += "</defs>\n";
    // Only the ring outside the box, so it does not darken the box itself.
    for (part, name, cx, cy, dx, dy) in [
        ("topleft", "a", a, a, -1.0, -1.0),
        ("topright", "b", b, a, 1.0, -1.0),
        ("bottomleft", "c", a, b, -1.0, 1.0),
        ("bottomright", "d", b, b, 1.0, 1.0),
    ] {
        let cy = cy + y;
        let turn = if dx * dy > 0.0 { 1 } else { 0 };
        out += &format!(
            "<path id=\"shadow-{part}\" fill=\"url(#round{name})\" d=\"M{} {cy}H{}V{}H{cx}V{}A{round} {round} 0 0 {} {} {cy}Z\"/>\n",
            cx + dx * round, cx + dx * far, cy + dy * far, cy + dy * round, 1 - turn, cx + dx * round
        );
    }
    for (part, name, x, top, w, h) in [
        ("top", "t", a, y, mid, REACH),
        ("bottom", "u", a, y + b + round, mid, REACH),
        ("left", "l", 0.0, y + a, REACH, mid),
        ("right", "r", b + round, y + a, REACH, mid),
    ] {
        // As deep as the corners, but only the outer part is painted.
        let (bx, by) = (
            if part == "right" { b } else { x },
            if part == "bottom" { y + b } else { top },
        );
        let (bw, bh) = if w == mid { (mid, far) } else { (far, mid) };
        out += &format!(
            "<g id=\"shadow-{part}\"><rect x=\"{bx}\" y=\"{by}\" width=\"{bw}\" height=\"{bh}\" fill=\"#000\" fill-opacity=\"0\"/><rect x=\"{x}\" y=\"{top}\" width=\"{w}\" height=\"{h}\" fill=\"url(#flat{name})\"/></g>\n"
        );
    }
    out += &format!("<rect id=\"shadow-center\" x=\"{a}\" y=\"{}\" width=\"{mid}\" height=\"{mid}\" fill=\"#000\" fill-opacity=\"0\"/>\n", a + y);
    out + &hints("shadow", [REACH; 4], y)
}

fn svg(body: &str, height: f32) -> Vec<u8> {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"400\" height=\"{height}\" viewBox=\"0 0 400 {height}\">\n<defs><style id=\"current-color-scheme\" type=\"text/css\">{CLASSES}</style></defs>\n{body}</svg>\n"
    )
    .into_bytes()
}

/// A menu, bar or bubble: the box, its outline for the compositor, a shadow.
fn surface(round: f32, margins: f32) -> Vec<u8> {
    let plain = Box9 {
        prefix: "",
        round,
        fill: "Background",
        opacity: 1.0,
        line: 0.13,
        mark: false,
        inset: 0.0,
    };
    let mask = Box9 {
        prefix: "mask",
        fill: "#000000",
        line: 0.0,
        ..plain
    };
    let mut body = nine(&plain, 0.0) + &nine(&mask, 200.0) + &hints("", [margins; 4], 0.0);
    body += &shadow(round, 400.0);
    svg(&body, 640.0)
}

pub fn plasma(share: &Path) -> io::Result<()> {
    let root = share.join("plasma/desktoptheme/LyfeOS");
    // Plasma asks for these in three flavours; ours is always solid.
    for flavour in ["", "solid/", "opaque/", "translucent/"] {
        write(
            &root.join(format!("{flavour}dialogs/background.svg")),
            &surface(20.0, 8.0),
        )?;
        // Half the height of the bar, so its ends are half circles.
        write(
            &root.join(format!("{flavour}widgets/panel-background.svg")),
            &surface(26.0, 4.0),
        )?;
        write(
            &root.join(format!("{flavour}widgets/tooltip.svg")),
            &surface(14.0, 6.0),
        )?;
        write(
            &root.join(format!("{flavour}widgets/background.svg")),
            &surface(20.0, 12.0),
        )?;
    }
    let mut body = String::new();
    let mut y = 0.0;
    let mut add = |prefix, fill, opacity, mark| {
        body += &nine(
            &Box9 {
                prefix,
                round: 14.0,
                fill,
                opacity,
                line: 0.0,
                mark,
                inset: 5.0,
            },
            y,
        );
        body += &hints(prefix, [4.0; 4], y);
        y += 80.0;
    };
    add("normal", "Text", 0.0, false);
    add("minimized", "Text", 0.0, false);
    add("hover", "Text", 0.1, false);
    add("focus", "Text", 0.12, true);
    add("attention", "#D96C8A", 0.45, false);
    add("progress", "Highlight", 0.35, false);
    write(&root.join("widgets/tasks.svg"), &svg(&body, y))?;

    let mut body = String::new();
    let mut y = 0.0;
    for (prefix, fill, opacity) in [
        ("normal", "Text", 0.0),
        ("hover", "Text", 0.08),
        ("selected", "Text", 0.12),
        ("selected+hover", "Text", 0.16),
    ] {
        body += &nine(
            &Box9 {
                prefix,
                round: 12.0,
                fill,
                opacity,
                line: 0.0,
                mark: false,
                inset: 0.0,
            },
            y,
        );
        body += &hints(prefix, [6.0; 4], y);
        y += 80.0;
    }
    write(&root.join("widgets/viewitem.svg"), &svg(&body, y))?;

    // What marks a widget of the bar whose menu is open.
    let mut body = String::new();
    let mut y = 0.0;
    for prefix in [
        "north-active-tab",
        "south-active-tab",
        "east-active-tab",
        "west-active-tab",
    ] {
        body += &nine(
            &Box9 {
                prefix,
                round: 14.0,
                fill: "Text",
                opacity: 0.12,
                line: 0.0,
                mark: false,
                inset: 5.0,
            },
            y,
        );
        y += 80.0;
    }
    write(&root.join("widgets/tabbar.svg"), &svg(&body, y))
}
