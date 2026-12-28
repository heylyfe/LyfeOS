//! The mouse pointers, in the Xcursor format that every Linux desktop reads.

use design_tokens::ui::logo;
use std::{fs, io, path::Path};

/// Pointer, its hot spot on the 128 grid, and the other names programs use.
const POINTERS: &[(&str, (u32, u32), &[&str])] = &[
    (
        "default",
        (16, 10),
        &["left_ptr", "arrow", "top_left_arrow", "left-arrow"],
    ),
    (
        "help",
        (16, 10),
        &[
            "question_arrow",
            "whats_this",
            "left_ptr_help",
            "d9ce0ab605698f320427677b458ad60b",
        ],
    ),
    (
        "copy",
        (16, 10),
        &[
            "dnd-copy",
            "1081e37283d90000800003c07f3ef6bf",
            "6407b0e94181790501fd1e167b474872",
        ],
    ),
    (
        "alias",
        (16, 10),
        &[
            "dnd-link",
            "link",
            "3085a0e285430894940527032f8b26df",
            "640fb0e74195791501fd1ed57b41487f",
        ],
    ),
    (
        "pointer",
        (50, 12),
        &[
            "hand1",
            "hand2",
            "pointing_hand",
            "e29285e634086352946a0e7090d73106",
            "9d800788f1b08800ae810202380a0822",
        ],
    ),
    (
        "openhand",
        (64, 64),
        &["grab", "5aca4d189052212118709018842178c0"],
    ),
    (
        "closedhand",
        (64, 70),
        &[
            "grabbing",
            "dnd-none",
            "dnd-move",
            "move",
            "fcf21c00b30f7e3f83fe0dfd12e71cff",
            "4498f0e0c1937ffe01fd06f973665830",
        ],
    ),
    ("text", (64, 64), &["xterm", "ibeam"]),
    ("vertical-text", (64, 64), &[]),
    (
        "crosshair",
        (64, 64),
        &["cross", "tcross", "cell", "plus", "color-picker"],
    ),
    (
        "ew-resize",
        (64, 64),
        &[
            "size_hor",
            "e-resize",
            "w-resize",
            "left_side",
            "right_side",
            "sb_h_double_arrow",
            "h_double_arrow",
            "size-hor",
            "028006030e0e7ebffc7f7070c0600140",
        ],
    ),
    (
        "ns-resize",
        (64, 64),
        &[
            "size_ver",
            "n-resize",
            "s-resize",
            "top_side",
            "bottom_side",
            "sb_v_double_arrow",
            "v_double_arrow",
            "size-ver",
            "00008160000006810000408080010102",
        ],
    ),
    (
        "nwse-resize",
        (64, 64),
        &[
            "size_fdiag",
            "nw-resize",
            "se-resize",
            "top_left_corner",
            "bottom_right_corner",
            "size-fdiag",
            "c7088f0f3e6c8088236ef8e1e3e70000",
        ],
    ),
    (
        "nesw-resize",
        (64, 64),
        &[
            "size_bdiag",
            "ne-resize",
            "sw-resize",
            "top_right_corner",
            "bottom_left_corner",
            "size-bdiag",
            "fcf1c3c7cd4491d801f1e1c78f100000",
        ],
    ),
    (
        "col-resize",
        (64, 64),
        &["split_h", "14fef782d02440884392942c11205230"],
    ),
    (
        "row-resize",
        (64, 64),
        &["split_v", "2870a09082c103050810ffdffffe0204"],
    ),
    ("all-scroll", (64, 64), &["size_all", "fleur"]),
    (
        "not-allowed",
        (64, 64),
        &[
            "no-drop",
            "circle",
            "forbidden",
            "crossed_circle",
            "dnd-no-drop",
            "03b6e0fcb3499374a867c041f52298f0",
        ],
    ),
    ("zoom-in", (54, 54), &[]),
    ("zoom-out", (54, 54), &[]),
];
/// What people pick in the settings, and the picture that goes with it.
const SIZES: [u32; 6] = [24, 32, 36, 48, 64, 96];

struct Image {
    nominal: u32,
    size: u32,
    hot: (u32, u32),
    /// Milliseconds until the next picture.
    delay: u32,
    /// Blue, green, red, alpha, with the alpha multiplied in.
    pixels: Vec<u8>,
}

fn draw(svg: &str, nominal: u32, hot: (u32, u32), delay: u32) -> Image {
    let size = nominal * 4 / 3;
    let mut pixels = logo::draw(svg, size);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for value in &mut pixel[..3] {
            *value = (u32::from(*value) * alpha / 255) as u8;
        }
    }
    Image {
        nominal,
        size,
        hot: (hot.0 * size / 128, hot.1 * size / 128),
        delay,
        pixels,
    }
}

/// The Xcursor file: a header, a table of contents, then the pictures.
fn file(images: &[Image]) -> Vec<u8> {
    const IMAGE: u32 = 0xFFFD_0002;
    let mut head: Vec<u32> = vec![
        u32::from_le_bytes(*b"Xcur"),
        16,
        0x1_0000,
        images.len() as u32,
    ];
    let mut at = 16 + 12 * images.len() as u32;
    let mut body = Vec::new();
    for image in images {
        head.extend([IMAGE, image.nominal, at]);
        let chunk = [
            36,
            IMAGE,
            image.nominal,
            1,
            image.size,
            image.size,
            image.hot.0,
            image.hot.1,
            image.delay,
        ];
        body.extend(chunk.iter().flat_map(|n: &u32| n.to_le_bytes()));
        body.extend(&image.pixels);
        at += 36 + image.pixels.len() as u32;
    }
    let mut out: Vec<u8> = head.iter().flat_map(|n| n.to_le_bytes()).collect();
    out.extend(body);
    out
}

/// A blossom whose petals colour one after another.
fn blossom((cx, cy): (f32, f32), r: f32, step: usize) -> String {
    let petal = |k: usize| {
        let turn = std::f32::consts::TAU / 5.0 * k as f32;
        (cx + r * 0.56 * turn.sin(), cy - r * 0.56 * turn.cos())
    };
    let mut svg = String::new();
    for (grow, colours) in [(r * 0.14, ["#17171B"; 2]), (0.0, ["#F2C4D8", "#D96C8A"])] {
        for k in 0..5 {
            let (x, y) = petal(k);
            // First the petals fill, then they empty again.
            let full = if step <= 5 { k < step } else { k >= step - 5 };
            let colour = colours[usize::from(full)];
            svg += &format!(
                "<circle cx=\"{x}\" cy=\"{y}\" r=\"{}\" fill=\"{colour}\"/>\n",
                r * 0.44 + grow
            );
        }
    }
    svg + &format!(
        "<circle cx=\"{cx}\" cy=\"{cy}\" r=\"{}\" fill=\"#F5F5F2\"/>\n",
        r * 0.24
    )
}

pub fn theme(folder: &Path, drawings: &Path) -> io::Result<()> {
    let cursors = folder.join("cursors");
    fs::create_dir_all(&cursors)?;
    fs::write(
        folder.join("index.theme"),
        "[Icon Theme]\nName=LyfeOS pointers\nComment=Round ink arrows, and a blossom while you wait\nInherits=breeze_cursors\n",
    )?;
    let save = |name: &str, others: &[&str], bytes: &[u8]| -> io::Result<()> {
        // Copies, not links: they survive every way of packing the image.
        for name in others.iter().chain([&name]) {
            fs::write(cursors.join(name), bytes)?;
        }
        Ok(())
    };
    for (name, hot, others) in POINTERS {
        let svg = fs::read_to_string(drawings.join(format!("{name}.svg")))?;
        let images: Vec<_> = SIZES
            .iter()
            .map(|&size| draw(&svg, size, *hot, 0))
            .collect();
        save(name, others, &file(&images))?;
    }
    let arrow = fs::read_to_string(drawings.join("default.svg"))?;
    let moving = |hot, svg: &dyn Fn(usize) -> String| {
        let images: Vec<_> = SIZES
            .iter()
            .flat_map(|&size| (0..10).map(move |step| (size, step)))
            .map(|(size, step)| draw(&svg(step), size, hot, 90))
            .collect();
        file(&images)
    };
    save(
        "wait",
        &["watch"],
        &moving((64, 64), &|step| blossom((64.0, 64.0), 50.0, step)),
    )?;
    save(
        "progress",
        &[
            "left_ptr_watch",
            "half-busy",
            "3ecb610c1bf2410f44200f48c40d3599",
            "08e8e1c95fe2fc01f976f1e063a24ccd",
        ],
        &moving((16, 10), &|step| {
            arrow.clone() + &blossom((92.0, 92.0), 27.0, step)
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_reads_back() {
        let image = draw(
            "<circle cx=\"64\" cy=\"64\" r=\"40\" fill=\"#FFFFFF\"/>",
            24,
            (64, 64),
            7,
        );
        let bytes = file(&[image]);
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!(&bytes[..4], b"Xcur");
        let start = word(24) as usize;
        assert_eq!(
            [word(start + 16), word(start + 24), word(start + 32)],
            [32, 16, 7]
        );
        assert_eq!(bytes.len(), start + 36 + 32 * 32 * 4);
        // White where the circle is, nothing in the corner.
        assert_eq!(word(start + 36 + (16 * 32 + 16) * 4), u32::MAX);
        assert_eq!(word(start + 36), 0);
    }

    #[test]
    fn every_petal_fills_once_and_empties_again() {
        let full = |step| blossom((64.0, 64.0), 50.0, step).matches("#D96C8A").count();
        assert_eq!(
            (0..10).map(full).collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5, 4, 3, 2, 1]
        );
    }
}
