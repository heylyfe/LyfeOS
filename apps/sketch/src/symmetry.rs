use crate::geometry::Point;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Symmetry {
    #[default]
    None,
    Vertical {
        centre: Point,
    },
    Horizontal {
        centre: Point,
    },
    Both {
        centre: Point,
    },
    Radial {
        spokes: u8,
        centre: Point,
    },
}

impl Symmetry {
    pub fn radial(spokes: u8, centre: Point) -> Self {
        Self::Radial {
            spokes: spokes.clamp(2, 16),
            centre,
        }
    }

    pub fn centre(self) -> Option<Point> {
        match self {
            Self::None => None,
            Self::Vertical { centre }
            | Self::Horizontal { centre }
            | Self::Both { centre }
            | Self::Radial { centre, .. } => Some(centre),
        }
    }

    pub fn move_centre(&mut self, centre: Point) {
        match self {
            Self::None => {}
            Self::Vertical { centre: current }
            | Self::Horizontal { centre: current }
            | Self::Both { centre: current }
            | Self::Radial {
                centre: current, ..
            } => *current = centre,
        }
    }

    pub fn positions(self, point: Point) -> Vec<Point> {
        match self {
            Self::None => vec![point],
            Self::Vertical { centre } => {
                deduplicate(vec![point, Point::new(2.0 * centre.x - point.x, point.y)])
            }
            Self::Horizontal { centre } => {
                deduplicate(vec![point, Point::new(point.x, 2.0 * centre.y - point.y)])
            }
            Self::Both { centre } => deduplicate(vec![
                point,
                Point::new(2.0 * centre.x - point.x, point.y),
                Point::new(point.x, 2.0 * centre.y - point.y),
                Point::new(2.0 * centre.x - point.x, 2.0 * centre.y - point.y),
            ]),
            Self::Radial { spokes, centre } => {
                let spokes = spokes.clamp(2, 16);
                deduplicate(
                    (0..spokes)
                        .map(|spoke| {
                            point.rotate(centre, f64::from(spoke) * 2.0 * PI / f64::from(spokes))
                        })
                        .collect(),
                )
            }
        }
    }
}

fn deduplicate(points: Vec<Point>) -> Vec<Point> {
    let mut output = Vec::new();
    for point in points {
        if !output.contains(&point) {
            output.push(point);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_horizontal_and_both_mirror_around_movable_centre() {
        let point = Point::new(3.0, 4.0);
        let centre = Point::new(10.0, 20.0);
        assert_eq!(
            Symmetry::Vertical { centre }.positions(point),
            vec![point, Point::new(17.0, 4.0)]
        );
        assert_eq!(
            Symmetry::Horizontal { centre }.positions(point),
            vec![point, Point::new(3.0, 36.0)]
        );
        assert_eq!(Symmetry::Both { centre }.positions(point).len(), 4);
        let mut symmetry = Symmetry::Both { centre };
        symmetry.move_centre(Point::new(0.0, 0.0));
        assert_eq!(symmetry.centre(), Some(Point::new(0.0, 0.0)));
    }

    #[test]
    fn radial_spokes_are_clamped_and_include_the_source() {
        let centre = Point::new(5.0, 5.0);
        let point = Point::new(6.0, 5.0);
        let positions = Symmetry::radial(8, centre).positions(point);
        assert_eq!(positions.len(), 8);
        assert_eq!(positions[0], point);
        assert!((positions[2].x - 5.0).abs() < 0.0001);
        assert!((positions[2].y - 6.0).abs() < 0.0001);
        assert_eq!(Symmetry::radial(1, centre).positions(point).len(), 2);
        assert_eq!(Symmetry::radial(20, centre).positions(point).len(), 16);
    }

    #[test]
    fn symmetry_on_the_centre_does_not_duplicate_dabs() {
        let centre = Point::new(2.0, 3.0);
        assert_eq!(Symmetry::Both { centre }.positions(centre), vec![centre]);
        assert_eq!(Symmetry::radial(16, centre).positions(centre).len(), 1);
    }
}
