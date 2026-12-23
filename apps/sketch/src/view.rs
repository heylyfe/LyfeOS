use crate::blend::{blend_pixel, BlendMode};
use crate::canvas::Canvas;
use crate::color::Color;
use crate::geometry::{Point, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub zoom: f64,
    pub pan: Point,
    pub rotation_degrees: f64,
    pub flip_horizontal: bool,
    pub pixel_grid: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Point::default(),
            rotation_degrees: 0.0,
            flip_horizontal: false,
            pixel_grid: true,
        }
    }
}

impl View {
    pub fn set_zoom(
        &mut self,
        zoom: f64,
        focus: Point,
        canvas_width: u32,
        canvas_height: u32,
        viewport_width: u32,
        viewport_height: u32,
    ) {
        if !zoom.is_finite() {
            return;
        }
        let anchor = self.screen_to_canvas(
            focus,
            canvas_width,
            canvas_height,
            viewport_width,
            viewport_height,
        );
        self.zoom = zoom.clamp(0.01, 32.0);
        let screen = self.canvas_to_screen(
            anchor,
            canvas_width,
            canvas_height,
            viewport_width,
            viewport_height,
        );
        self.pan.x += focus.x - screen.x;
        self.pan.y += focus.y - screen.y;
    }

    pub fn fit(
        &mut self,
        canvas_width: u32,
        canvas_height: u32,
        viewport_width: u32,
        viewport_height: u32,
    ) {
        if canvas_width == 0 || canvas_height == 0 || viewport_width == 0 || viewport_height == 0 {
            return;
        }
        // Room for the edge of the drawing.
        let room = |size: u32| f64::from(size.saturating_sub(16).max(1));
        self.zoom = (room(viewport_width) / f64::from(canvas_width))
            .min(room(viewport_height) / f64::from(canvas_height))
            .clamp(0.01, 32.0);
        self.pan = Point::default();
    }

    pub fn pan_by(&mut self, delta: Point) {
        if delta.x.is_finite() && delta.y.is_finite() {
            self.pan.x += delta.x;
            self.pan.y += delta.y;
        }
    }

    pub fn reset_rotation(&mut self) {
        self.rotation_degrees = 0.0;
    }

    pub fn canvas_to_screen(
        self,
        point: Point,
        canvas_width: u32,
        canvas_height: u32,
        viewport_width: u32,
        viewport_height: u32,
    ) -> Point {
        let centre = Point::new(
            f64::from(canvas_width) / 2.0,
            f64::from(canvas_height) / 2.0,
        );
        let mut x = point.x - centre.x;
        let y = point.y - centre.y;
        if self.flip_horizontal {
            x = -x;
        }
        let radians = self.rotation_degrees.to_radians();
        let (sin, cos) = radians.sin_cos();
        Point::new(
            f64::from(viewport_width) / 2.0 + self.pan.x + (x * cos - y * sin) * self.zoom,
            f64::from(viewport_height) / 2.0 + self.pan.y + (x * sin + y * cos) * self.zoom,
        )
    }

    pub fn screen_to_canvas(
        self,
        point: Point,
        canvas_width: u32,
        canvas_height: u32,
        viewport_width: u32,
        viewport_height: u32,
    ) -> Point {
        let x = point.x - f64::from(viewport_width) / 2.0 - self.pan.x;
        let y = point.y - f64::from(viewport_height) / 2.0 - self.pan.y;
        let radians = (-self.rotation_degrees).to_radians();
        let (sin, cos) = radians.sin_cos();
        let mut canvas_x = (x * cos - y * sin) / self.zoom;
        let canvas_y = (x * sin + y * cos) / self.zoom;
        if self.flip_horizontal {
            canvas_x = -canvas_x;
        }
        Point::new(
            canvas_x + f64::from(canvas_width) / 2.0,
            canvas_y + f64::from(canvas_height) / 2.0,
        )
    }

    pub fn screen_bounds(
        self,
        rect: Rect,
        canvas_width: u32,
        canvas_height: u32,
        viewport_width: u32,
        viewport_height: u32,
    ) -> Rect {
        if rect.is_empty() {
            return Rect::default();
        }
        let corners = [
            Point::new(f64::from(rect.x), f64::from(rect.y)),
            Point::new(f64::from(rect.right()), f64::from(rect.y)),
            Point::new(f64::from(rect.x), f64::from(rect.bottom())),
            Point::new(f64::from(rect.right()), f64::from(rect.bottom())),
        ];
        let mut minimum_x = f64::INFINITY;
        let mut minimum_y = f64::INFINITY;
        let mut maximum_x = f64::NEG_INFINITY;
        let mut maximum_y = f64::NEG_INFINITY;
        for corner in corners {
            let screen = self.canvas_to_screen(
                corner,
                canvas_width,
                canvas_height,
                viewport_width,
                viewport_height,
            );
            minimum_x = minimum_x.min(screen.x);
            minimum_y = minimum_y.min(screen.y);
            maximum_x = maximum_x.max(screen.x);
            maximum_y = maximum_y.max(screen.y);
        }
        let expansion = if self.zoom > 2.0 { 1 } else { 2 };
        let left = (minimum_x.floor() as i32) - expansion;
        let top = (minimum_y.floor() as i32) - expansion;
        let right = (maximum_x.ceil() as i32) + expansion;
        let bottom = (maximum_y.ceil() as i32) + expansion;
        Rect::new(
            left,
            top,
            right.saturating_sub(left).max(0) as u32,
            bottom.saturating_sub(top).max(0) as u32,
        )
        .intersect(Rect::canvas_bounds(viewport_width, viewport_height))
    }

    pub fn render_region(
        self,
        canvas: &Canvas,
        viewport_width: u32,
        viewport_height: u32,
        region: Rect,
        background: Color,
    ) -> (Rect, Vec<u8>) {
        let region = region.intersect(Rect::canvas_bounds(viewport_width, viewport_height));
        if region.is_empty() {
            return (region, Vec::new());
        }
        let mut output = vec![0; region.width as usize * region.height as usize * 4];
        let nearest = self.zoom > 2.0;
        for y in 0..region.height as i32 {
            for x in 0..region.width as i32 {
                let screen_x = region.x + x;
                let screen_y = region.y + y;
                let source = self.screen_to_canvas(
                    Point::new(f64::from(screen_x) + 0.5, f64::from(screen_y) + 0.5),
                    canvas.width(),
                    canvas.height(),
                    viewport_width,
                    viewport_height,
                );
                let pixel = if nearest {
                    canvas.pixel(source.x.floor() as i32, source.y.floor() as i32)
                } else {
                    sample_bilinear(canvas, source)
                };
                let mut composited =
                    blend_pixel(background.premultiplied(), pixel, BlendMode::Normal, 1.0);
                if self.pixel_grid && self.zoom >= 16.0 && inside_canvas(source, canvas) {
                    let grid_x = distance_to_integer(source.x) * self.zoom < 0.55;
                    let grid_y = distance_to_integer(source.y) * self.zoom < 0.55;
                    if grid_x || grid_y {
                        composited = blend_pixel(
                            composited,
                            Color::rgba(86, 93, 109, 90).premultiplied(),
                            BlendMode::Normal,
                            1.0,
                        );
                    }
                }
                let color = Color::from_premultiplied(composited);
                let index = (y as usize * region.width as usize + x as usize) * 4;
                output[index..index + 4].copy_from_slice(&[color.r, color.g, color.b, color.a]);
            }
        }
        (region, output)
    }
}

fn sample_bilinear(canvas: &Canvas, point: Point) -> [u8; 4] {
    let left = point.x.floor() as i32;
    let top = point.y.floor() as i32;
    let fx = (point.x - f64::from(left)) as f32;
    let fy = (point.y - f64::from(top)) as f32;
    let mut output = [0.0; 4];
    for (x, y, weight) in [
        (left, top, (1.0 - fx) * (1.0 - fy)),
        (left + 1, top, fx * (1.0 - fy)),
        (left, top + 1, (1.0 - fx) * fy),
        (left + 1, top + 1, fx * fy),
    ] {
        let pixel = canvas.pixel(x, y);
        for channel in 0..4 {
            output[channel] += f32::from(pixel[channel]) * weight;
        }
    }
    [
        output[0].round().clamp(0.0, 255.0) as u8,
        output[1].round().clamp(0.0, 255.0) as u8,
        output[2].round().clamp(0.0, 255.0) as u8,
        output[3].round().clamp(0.0, 255.0) as u8,
    ]
}

fn distance_to_integer(value: f64) -> f64 {
    let fraction = value - value.floor();
    fraction.min(1.0 - fraction).abs()
}

fn inside_canvas(point: Point, canvas: &Canvas) -> bool {
    point.x >= 0.0
        && point.y >= 0.0
        && point.x < f64::from(canvas.width())
        && point.y < f64::from(canvas.height())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_canvas_round_trip_with_rotation_and_flip() {
        let view = View {
            zoom: 3.0,
            pan: Point::new(20.0, -10.0),
            rotation_degrees: 33.0,
            flip_horizontal: true,
            pixel_grid: true,
        };
        let canvas = Point::new(30.0, 50.0);
        let screen = view.canvas_to_screen(canvas, 100, 80, 800, 600);
        let round = view.screen_to_canvas(screen, 100, 80, 800, 600);
        assert!((round.x - canvas.x).abs() < 0.0001);
        assert!((round.y - canvas.y).abs() < 0.0001);
    }

    #[test]
    fn zoom_is_clamped_and_fit_centres_the_canvas() {
        let mut view = View::default();
        view.set_zoom(100.0, Point::new(100.0, 100.0), 100, 100, 500, 500);
        assert_eq!(view.zoom, 32.0);
        view.set_zoom(0.0, Point::new(100.0, 100.0), 100, 100, 500, 500);
        assert_eq!(view.zoom, 0.01);
        view.fit(100, 50, 516, 516);
        assert_eq!(view.zoom, 5.0);
        assert_eq!(view.pan, Point::default());
    }

    #[test]
    fn render_region_is_bounded_and_uses_nearest_above_200_percent() {
        let mut canvas = Canvas::new(2, 1);
        canvas.set_pixel(0, 0, [255, 0, 0, 255]);
        canvas.set_pixel(1, 0, [0, 0, 255, 255]);
        let view = View {
            zoom: 4.0,
            ..View::default()
        };
        let (region, pixels) =
            view.render_region(&canvas, 8, 4, Rect::new(0, 0, 8, 4), Color::WHITE);
        assert_eq!(region, Rect::new(0, 0, 8, 4));
        assert_eq!(pixels.len(), 8 * 4 * 4);
        assert!(pixels
            .chunks_exact(4)
            .any(|pixel| pixel == [255, 0, 0, 255]));
        assert!(pixels
            .chunks_exact(4)
            .any(|pixel| pixel == [0, 0, 255, 255]));
    }

    #[test]
    fn dirty_canvas_rect_maps_to_a_clipped_screen_rect() {
        let view = View {
            zoom: 2.0,
            rotation_degrees: 45.0,
            ..View::default()
        };
        let rect = view.screen_bounds(Rect::new(0, 0, 64, 64), 100, 100, 32, 32);
        assert!(rect.x >= 0 && rect.y >= 0);
        assert!(rect.right() <= 32 && rect.bottom() <= 32);
    }
}
