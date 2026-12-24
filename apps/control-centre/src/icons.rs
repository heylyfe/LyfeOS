//! Original line icons on a 24 by 24 grid. Each is the distance from a point
//! to its lines (negative inside), which gives smooth edges at any size.

use design_tokens::ui::win32::smooth::{arc, dot, line, path, PEN};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Microphone,
    DoNotDisturb,
    WiFi,
    Bluetooth,
    Game,
    Screenshot,
    Speaker,
    Sun,
    Arrow,
    Normal,
    Saver,
    Feather,
    Ai,
}

pub fn distance(icon: Icon, crossed: bool, x: f32, y: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    let at = (x, y);
    let (up, down, right) = ((0.0, -1.0), (0.0, 1.0), (1.0, 0.0));
    let shape = match icon {
        Icon::Microphone => line(at, (12.0, 6.0), (12.0, 11.0), 3.2)
            .min(arc(at, (12.0, 11.0), 6.3, down, FRAC_PI_2))
            .min(path(at, &[(12.0, 17.3), (12.0, 20.8)]))
            .min(path(at, &[(8.8, 20.8), (15.2, 20.8)])),
        Icon::DoNotDisturb => {
            (dot(at, (12.0, 12.0), 8.5).abs() - PEN).min(path(at, &[(8.2, 12.0), (15.8, 12.0)]))
        }
        Icon::WiFi => [5.0, 9.5, 14.0]
            .into_iter()
            .map(|radius| arc(at, (12.0, 18.5), radius, up, FRAC_PI_4))
            .fold(dot(at, (12.0, 18.5), 1.6), f32::min),
        Icon::Bluetooth => path(
            at,
            &[
                (7.2, 7.8),
                (16.6, 16.4),
                (12.0, 20.8),
                (12.0, 3.2),
                (16.6, 7.6),
                (7.2, 16.2),
            ],
        ),
        // A gamepad: a cross on the left, two buttons on the right.
        Icon::Game => (line(at, (8.0, 12.5), (16.0, 12.5), 6.2).abs() - PEN)
            .min(path(at, &[(6.2, 12.5), (10.2, 12.5)]))
            .min(path(at, &[(8.2, 10.5), (8.2, 14.5)]))
            .min(dot(at, (14.2, 14.0), 1.1))
            .min(dot(at, (16.8, 11.2), 1.1)),
        Icon::Screenshot => [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
            .into_iter()
            .map(|(x, y)| {
                let corner = |a: f32, b: f32| (12.0 + a * x, 12.0 + b * y);
                path(at, &[corner(8.0, 4.0), corner(8.0, 8.0), corner(4.0, 8.0)])
            })
            .fold(dot(at, (12.0, 12.0), 3.0), f32::min),
        Icon::Arrow => path(at, &[(7.0, 17.0), (17.0, 7.0)])
            .min(path(at, &[(9.0, 7.0), (17.0, 7.0), (17.0, 15.0)])),
        Icon::Sun => (0..8)
            .map(|ray| {
                let (y, x) = (ray as f32 * FRAC_PI_4).sin_cos();
                let along = |reach: f32| (12.0 + reach * x, 12.0 + reach * y);
                path(at, &[along(7.4), along(9.4)])
            })
            .fold(dot(at, (12.0, 12.0), 4.2).abs() - PEN, f32::min),
        // An ensō: one brush stroke that does not quite close.
        Icon::Normal => arc(at, (12.0, 12.0), 7.8, (-0.5, 0.87), 2.75),
        Icon::Saver => (line(at, (7.4, 12.0), (14.6, 12.0), 5.6).abs() - PEN)
            .min(path(at, &[(21.6, 10.4), (21.6, 13.6)]))
            .min(path(at, &[(6.6, 10.2), (6.6, 13.8)])),
        // A feather: the part that two circles share, and its quill.
        Icon::Feather => {
            let vane = dot(at, (18.5, 15.5), 11.6).max(dot(at, (8.5, 5.5), 11.6));
            (vane.abs() - PEN).min(path(at, &[(14.6, 9.4), (3.8, 20.2)]))
        }
        // A star with four points.
        Icon::Ai => path(
            at,
            &[
                (12.0, 2.8),
                (14.3, 9.7),
                (21.2, 12.0),
                (14.3, 14.3),
                (12.0, 21.2),
                (9.7, 14.3),
                (2.8, 12.0),
                (9.7, 9.7),
                (12.0, 2.8),
            ],
        ),
        Icon::Speaker => {
            let box_part = line(at, (5.0, 10.8), (5.0, 13.2), 1.6);
            // A cone: between two slanted edges, from x = 5 to x = 11.
            let slant = 0.8 * (y - 12.0).abs() - 0.6 * (x - 5.0) - 2.2;
            let cone = slant.max(5.0 - x).max(x - 11.0);
            [3.2, 7.0]
                .into_iter()
                .map(|radius| arc(at, (12.0, 12.0), radius, right, 0.85))
                .fold(box_part.min(cone), f32::min)
        }
    };
    if !crossed {
        return shape;
    }
    // A clear gap beside the stroke keeps it readable.
    let stroke = |radius| line(at, (4.0, 4.0), (20.0, 20.0), radius);
    shape.max(-stroke(2.4)).min(stroke(PEN))
}
