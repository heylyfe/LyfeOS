//! Draws what the Linux LyfeOS shows, from the same logos and the same rose as
//! the apps: `lyfeos-linux-art <folder> [pictures]`. The folder is laid out
//! like `/`. Nothing it makes goes in Git.

mod cursor;
mod sound;
mod theme;
mod xfce;

use backgrounds_core::{
    paint::Canvas,
    pictures,
    rose::{self, Glyphs},
    Source,
};
use design_tokens::ui::{bloom, logo, startup::Startup};
use noto_sans_mono_bitmap::{get_raster, get_raster_width, FontWeight, RasterHeight};
use std::{fs, io, path::Path};

/// Our logos on the names that programs ask for. Steam, Lutris, Bazaar and
/// other people's logos stay theirs.
const APPS: &[(&str, &[&str])] = &[
    (
        "explorer",
        &[
            "org.kde.dolphin",
            "system-file-manager",
            "file-manager",
            "org.xfce.thunar",
            "org.xfce.filemanager",
        ],
    ),
    // Not "preferences-desktop": that would also stand in for every page of
    // KDE's settings, instead of KDE's own sign for it.
    ("settings", &["systemsettings", "org.xfce.settings.manager"]),
    (
        "notepad",
        &["kwrite", "accessories-text-editor", "text-editor"],
    ),
    ("notes", &["kate"]),
    ("archive", &["ark", "utilities-file-archiver"]),
    (
        "screenshot",
        &[
            "spectacle",
            "org.kde.spectacle",
            "applets-screenshooter",
            "org.xfce.screenshooter",
        ],
    ),
    (
        "calculator",
        &["accessories-calculator", "kcalc", "org.kde.kcalc"],
    ),
    ("calendar", &["office-calendar", "org.kde.korganizer"]),
    (
        "clock",
        &["preferences-system-time", "org.kde.kclock", "clock"],
    ),
    ("search", &["kfind", "system-search", "org.xfce.appfinder"]),
    (
        "storage",
        &[
            "filelight",
            "org.gnome.DiskUtility",
            "partitionmanager",
            "btrfs-assistant",
            "org.xfce.volman",
        ],
    ),
    ("clipboard", &["klipper"]),
    ("packages", &["plasmadiscover", "system-software-install"]),
    (
        "updates",
        &[
            "system-software-update",
            "io.github.rfrench3.bazzite-updater",
        ],
    ),
    ("preview", &["okular", "org.kde.gwenview", "gwenview"]),
    (
        "media",
        &["multimedia-player", "org.kde.haruna", "org.kde.elisa"],
    ),
    (
        "mail",
        &["internet-mail", "mail-client", "org.xfce.mailreader"],
    ),
    ("network", &["preferences-system-network"]),
    ("weather", &["weather-app"]),
    (
        "keyboard",
        &[
            "preferences-desktop-keyboard",
            "input-keyboard-app",
            "org.xfce.settings.keyboard",
        ],
    ),
    (
        "mouse",
        &[
            "preferences-desktop-mouse",
            "input-remapper",
            "org.xfce.settings.mouse",
        ],
    ),
    (
        "privacy",
        &[
            "preferences-security",
            "firewall-config",
            "org.xfce.ScreenSaver",
        ],
    ),
    ("bell", &["org.xfce.notification"]),
    ("window", &["org.xfce.xfwm4", "org.xfce.xfwm4-tweaks"]),
    ("workspaces", &["org.xfce.workspaces"]),
    (
        "ease",
        &[
            "preferences-desktop-accessibility",
            "org.xfce.settings.accessibility",
        ],
    ),
    (
        "backgrounds",
        &["preferences-desktop-wallpaper", "org.xfce.xfdesktop"],
    ),
    (
        "launcher",
        &["lyfeos-launcher", "start-here-kde", "start-here"],
    ),
    ("jarvis", &["lyfeos-jarvis"]),
    ("control-centre", &["org.lyfeos.performance"]),
    ("lyfeos", &["lyfeos", "distributor-logo"]),
];
const DRAWN: &[(&str, &str, &[&str])] = &[
    (
        "terminal",
        "apps",
        &[
            "utilities-terminal",
            "org.kde.konsole",
            "org.xfce.terminal",
            "org.xfce.terminalemulator",
            "org.xfce.terminal-settings",
        ],
    ),
    (
        "monitor",
        "apps",
        &[
            "utilities-system-monitor",
            "org.kde.plasma-systemmonitor",
            "btop",
            "nvtop",
            "org.xfce.taskmanager",
        ],
    ),
    ("info", "apps", &["hwinfo", "org.kde.kinfocenter"]),
    ("help", "apps", &["help-browser", "system-help"]),
    ("key", "apps", &["kwalletmanager"]),
    ("emoji", "apps", &["preferences-desktop-emoticons"]),
    (
        "folder",
        "places",
        &["folder", "inode-directory", "folder-blue"],
    ),
    ("folder-open", "places", &["folder-open"]),
    (
        "folder-documents",
        "places",
        &["folder-documents", "folder-text"],
    ),
    (
        "folder-download",
        "places",
        &["folder-download", "folder-downloads"],
    ),
    ("folder-music", "places", &["folder-music", "folder-sound"]),
    (
        "folder-pictures",
        "places",
        &["folder-pictures", "folder-image", "folder-images"],
    ),
    (
        "folder-videos",
        "places",
        &["folder-videos", "folder-video"],
    ),
    ("folder-games", "places", &["folder-games"]),
    (
        "folder-network",
        "places",
        &["folder-network", "folder-remote", "network-workgroup"],
    ),
    ("user-desktop", "places", &["user-desktop"]),
    ("user-home", "places", &["user-home", "folder-home"]),
    ("user-trash", "places", &["user-trash"]),
    ("user-trash-full", "places", &["user-trash-full"]),
];
const SIZES: [u32; 9] = [16, 22, 24, 32, 48, 64, 96, 128, 256];

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let out = args.next().expect("which folder?");
    let share = Path::new(&out).join("usr/share");
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    icons(&share.join("icons"), here)?;
    cursor::theme(
        &share.join("icons/LyfeOS-pointers"),
        &here.join("svg/cursors"),
    )?;
    sound::theme(&share.join("sounds/LyfeOS"))?;
    boot(&share)?;
    write(&share.join("lyfeos/rose.txt"), terminal_rose().as_bytes())?;
    theme::colours(&share)?;
    theme::plasma(&share)?;
    xfce::themes(&share)?;
    previews(&share)?;
    if let Some(folder) = args.next() {
        photos(&share, Path::new(&folder))?;
    }
    Ok(())
}

pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().expect("a file in a folder"))?;
    fs::write(path, bytes)
}

fn png(size: (u32, u32), kind: png::ColorType, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, size.0, size.1);
    encoder.set_color(kind);
    let mut writer = encoder.write_header().expect("a vector takes any bytes");
    writer.write_image_data(pixels).expect("the size matches");
    drop(writer);
    out
}

fn icon(svg: &str, size: u32) -> Vec<u8> {
    let mut pixels = logo::draw(svg, size);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    png((size, size), png::ColorType::Rgba, &pixels)
}

fn icons(themes: &Path, here: &Path) -> io::Result<()> {
    let logos = here.join("../../../../crates/design-tokens/art/logos");
    let mut all = Vec::new();
    for (name, names) in APPS {
        all.push((logos.join(format!("{name}.svg")), "apps", *names));
    }
    for (name, kind, names) in DRAWN {
        all.push((here.join(format!("svg/icons/{name}.svg")), *kind, *names));
    }
    // Two themes, because the small grey signs of KDE come in two shades.
    for (theme, rest) in [("LyfeOS", "breeze"), ("LyfeOS-dark", "breeze-dark")] {
        let mut folders = Vec::new();
        let mut about = String::new();
        for size in SIZES {
            for kind in ["apps", "places"] {
                let context = if kind == "apps" {
                    "Applications"
                } else {
                    "Places"
                };
                about +=
                    &format!("\n[{size}/{kind}]\nSize={size}\nContext={context}\nType=Fixed\n");
                folders.push(format!("{size}/{kind}"));
            }
        }
        about += "\n[big/apps]\nSize=256\nMinSize=97\nMaxSize=512\nContext=Applications\nType=Scalable\n";
        folders.push("big/apps".into());
        let head = format!(
            "[Icon Theme]\nName={theme}\nComment=The little objects of LyfeOS\nInherits={rest},hicolor\nFollowsColorScheme=true\nExample=folder\nDirectories={}\n",
            folders.join(",")
        );
        write(
            &themes.join(theme).join("index.theme"),
            (head + &about).as_bytes(),
        )?;
    }
    for (file, kind, names) in all {
        let svg = fs::read_to_string(&file)?;
        for size in SIZES {
            let picture = icon(&svg, size);
            for theme in ["LyfeOS", "LyfeOS-dark"] {
                for name in names {
                    let folder = themes.join(theme).join(format!("{size}/{kind}"));
                    write(&folder.join(format!("{name}.png")), &picture)?;
                    if size == 256 && kind == "apps" {
                        write(
                            &themes.join(theme).join(format!("big/apps/{name}.png")),
                            &picture,
                        )?;
                    }
                }
            }
        }
    }
    let share = themes.parent().expect("icons are in share");
    write(
        &share.join("pixmaps/lyfeos.svg"),
        &fs::read(logos.join("lyfeos.svg"))?,
    )
}

/// The small picture of each theme in KDE's settings: a window and the bar.
fn previews(share: &Path) -> io::Result<()> {
    const SIZE: (usize, usize) = (1200, 676);
    for (id, inside, frame, line) in [
        ("org.lyfeos.desktop", 0x232329, 0x17171B, 0x3A3A44),
        ("org.lyfeos.light.desktop", 0xFFFFFF, 0xF5F5F2, 0xD8D8D2),
    ] {
        let mut canvas = Canvas::new(SIZE.0, SIZE.1);
        canvas.fade([0x17, 0x17, 0x1B], [0x33, 0x14, 0x2B]);
        // Left, top, width, height, corner, colour.
        let mut boxes = vec![
            (238, 58, 724, 464, 38, line),
            (240, 60, 720, 460, 36, frame),
            (240, 140, 720, 380, 36, inside),
            (240, 140, 720, 60, 0, inside),
            (292, 60, 24, 52, 0, 0xD96C8A),
            (290, 180, 180, 34, 17, 0x1845F5),
            (290, 244, 140, 16, 8, line),
            (290, 292, 160, 16, 8, line),
            (290, 340, 120, 16, 8, line),
        ];
        for n in 0..5 {
            let turn = std::f32::consts::TAU * n as f32 / 5.0;
            boxes.push((
                890 + (13.0 * turn.sin()) as i32,
                88 - (13.0 * turn.cos()) as i32,
                24,
                24,
                12,
                0xF2C4D8,
            ));
        }
        for (x, w) in [(32, 80), (420, 360), (988, 180)] {
            boxes.push((x - 2, 576, w + 4, 76, 38, line));
            boxes.push((x, 578, w, 72, 36, frame));
        }
        boxes.push((50, 592, 44, 44, 14, 0x1845F5));
        for (n, colour) in [0xF2A05E, 0x1845F5, 0xD96C8A, 0x8FD4A4]
            .into_iter()
            .enumerate()
        {
            boxes.push((458 + 80 * n as i32, 592, 44, 44, 14, colour));
        }
        for (left, top, w, h, corner, colour) in boxes {
            for y in top..top + h {
                for x in left..left + w {
                    let far = |at: i32, start: i32, len: i32| {
                        let at = at as f32 + 0.5 - start as f32;
                        (corner as f32 - at)
                            .max(at - (len - corner) as f32)
                            .max(0.0)
                    };
                    let part = (corner as f32 + 0.5 - far(x, left, w).hypot(far(y, top, h)))
                        .clamp(0.0, 1.0);
                    let at = (y as usize * SIZE.0 + x as usize) * 3;
                    for (k, value) in canvas.pixels[at..at + 3].iter_mut().enumerate() {
                        let ink = (colour >> (16 - 8 * k) & 0xFF) as f32;
                        *value =
                            (f32::from(*value) + (ink - f32::from(*value)) * part).round() as u8;
                    }
                }
            }
        }
        let picture = png(
            (SIZE.0 as u32, SIZE.1 as u32),
            png::ColorType::Rgb,
            &canvas.pixels,
        );
        let folder = share.join(format!("plasma/look-and-feel/{id}/contents/previews"));
        write(&folder.join("preview.png"), &picture)?;
        write(&folder.join("fullscreenpreview.png"), &picture)?;
    }
    Ok(())
}

/// The letters the rose is made of.
fn glyphs(size: RasterHeight) -> Glyphs {
    let (width, height) = (get_raster_width(FontWeight::Regular, size), size.val());
    let masks = (b' '..=b'~')
        .map(|c| {
            get_raster(c as char, FontWeight::Regular, size)
                .expect("plain letters are in the font")
                .rows()
                .flatten()
                .copied()
                .collect()
        })
        .collect();
    Glyphs {
        width,
        height,
        masks,
    }
}

/// The rose beside the facts that `fastfetch` prints, without the empty edges.
fn terminal_rose() -> String {
    let whole = bloom::still(&bloom::Frame::new(72, 28));
    let ink = |x: usize, y: usize| whole.cells[y * whole.w + x].ch != ' ';
    let columns = |x: &usize| (0..whole.h).any(|y| ink(*x, y));
    let rows = |y: &usize| (0..whole.w).any(|x| ink(x, *y));
    let left = (0..whole.w).find(columns).unwrap_or(0);
    let right = (0..whole.w).rfind(columns).unwrap_or(0);
    let mut rose = bloom::Frame::new(right + 1 - left, 0);
    for y in (0..whole.h).filter(rows) {
        rose.cells
            .extend_from_slice(&whole.cells[y * whole.w + left..=y * whole.w + right]);
        rose.h += 1;
    }
    // fastfetch draws beside it, so it must not clear lines.
    bloom::render(&rose, true).replace("\x1b[2K", "")
}

/// The rose from power-on to the desktop. It is a bud while the PC starts,
/// opens when that is done, waits open at the sign-in, and is blown away as
/// the desktop comes.
fn boot(share: &Path) -> io::Result<()> {
    const BUD: [f32; 2] = [1.9, 2.6];
    const OPEN: f32 = 4.9;
    const AWAY: [f32; 2] = [6.4, 7.6];
    let letters = glyphs(RasterHeight::Size16);
    let grid = bloom::Frame::new(120, 44);
    let picture = |t: f32| {
        let size = (grid.w * letters.width, grid.h * letters.height);
        let mut canvas = Canvas::new(size.0, size.1);
        canvas.fade([0x17, 0x17, 0x1B], [0x17, 0x17, 0x1B]);
        rose::draw(
            &mut canvas,
            &bloom::at(&grid, t),
            &letters,
            size.0 as isize / 2,
            size.1 as isize / 2,
        );
        png(
            (size.0 as u32, size.1 as u32),
            png::ColorType::Rgb,
            &canvas.pixels,
        )
    };
    let between = |[a, b]: [f32; 2], n: usize, of: usize| a + (b - a) * n as f32 / of as f32;

    // Plymouth shows the throbber in a loop, and once the system is up it opens
    // the bud: 12 frames, 0.4 seconds.
    let theme = share.join("plymouth/themes/lyfeos");
    for n in 0..48 {
        let turn = std::f32::consts::TAU * n as f32 / 48.0;
        let t = BUD[0] + (BUD[1] - BUD[0]) * (0.5 - turn.cos() / 2.0);
        write(
            &theme.join(format!("throbber-{:04}.png", n + 1)),
            &picture(t),
        )?;
    }
    for n in 0..12 {
        let t = between([BUD[0], OPEN], n + 1, 12);
        write(
            &theme.join(format!("startup-animation-{:04}.png", n + 1)),
            &picture(t),
        )?;
    }

    // After the password the rose blows away.
    let splash = share.join("plasma/look-and-feel/org.lyfeos.desktop/contents/splash/images");
    for n in 0..30 {
        write(
            &splash.join(format!("away-{n:02}.png")),
            &picture(between(AWAY, n, 29)),
        )?;
    }

    // Sign-in, and a wallpaper to pick.
    let mut still = Canvas::new(3840, 2160);
    rose::still(Startup::Bloom, &mut still, &glyphs(RasterHeight::Size32));
    wallpaper(
        share,
        "Bloom",
        "LyfeOS",
        &png((3840, 2160), png::ColorType::Rgb, &still.pixels),
        "png",
    )?;

    // Lock screen and sign-in: room for the clock and the password.
    let letters = glyphs(RasterHeight::Size32);
    let grid = bloom::Frame::new(3240 / letters.width, 1728 / letters.height);
    still.fade([0x17, 0x17, 0x1B], [0x33, 0x14, 0x2B]);
    rose::draw(&mut still, &bloom::still(&grid), &letters, 3080, 1180);
    wallpaper(
        share,
        "Bloom aside",
        "LyfeOS",
        &png((3840, 2160), png::ColorType::Rgb, &still.pixels),
        "png",
    )
}

fn wallpaper(share: &Path, name: &str, by: &str, bytes: &[u8], ending: &str) -> io::Result<()> {
    let folder = share
        .join("wallpapers")
        .join(format!("LyfeOS-{}", name.replace(' ', "-")));
    let about = format!(
        "{{\n  \"KPlugin\": {{\n    \"Authors\": [{{ \"Name\": \"{by}\" }}],\n    \"Id\": \"LyfeOS-{}\",\n    \"Name\": \"{name}\"\n  }}\n}}\n",
        name.replace(' ', "-")
    );
    write(&folder.join("metadata.json"), about.as_bytes())?;
    write(
        &folder.join(format!("contents/images/3840x2160.{ending}")),
        bytes,
    )
}

fn photos(share: &Path, folder: &Path) -> io::Result<()> {
    for picture in pictures(folder) {
        if let Source::File(file) = &picture.source {
            let by = picture.by.as_deref().unwrap_or("Unknown");
            let ending = file
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            wallpaper(share, &picture.name, by, &fs::read(file)?, &ending)?;
        }
    }
    Ok(())
}
