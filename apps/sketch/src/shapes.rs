use crate::color::Color;
use crate::document::{Document, DocumentError, PaintContext};
use crate::geometry::{Point, Rect};
use tiny_skia::{Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line { start: Point, end: Point },
    Rectangle { rect: Rect },
    Ellipse { rect: Rect },
    Polyline { points: Vec<Point>, closed: bool },
}

pub fn draw_shape(
    document: &mut Document,
    context: &PaintContext,
    shape: &Shape,
    color: Color,
    fill: bool,
    outline_width: f32,
) -> Result<bool, DocumentError> {
    if !outline_width.is_finite() || !(0.0..=512.0).contains(&outline_width) {
        return Err(DocumentError(
            "shape outline width must be between 0 and 512".to_owned(),
        ));
    }
    if !fill && outline_width == 0.0 {
        return Err(DocumentError(
            "choose fill or an outline for the shape".to_owned(),
        ));
    }
    let mut builder = PathBuilder::new();
    match shape {
        Shape::Line { start, end } => {
            builder.move_to(start.x as f32, start.y as f32);
            builder.line_to(end.x as f32, end.y as f32);
        }
        Shape::Rectangle { rect } => {
            let rectangle = tiny_skia::Rect::from_xywh(
                rect.x as f32,
                rect.y as f32,
                rect.width as f32,
                rect.height as f32,
            )
            .ok_or_else(|| DocumentError("rectangle is empty or invalid".to_owned()))?;
            builder.push_rect(rectangle);
        }
        Shape::Ellipse { rect } => {
            let rectangle = tiny_skia::Rect::from_xywh(
                rect.x as f32,
                rect.y as f32,
                rect.width as f32,
                rect.height as f32,
            )
            .ok_or_else(|| DocumentError("ellipse is empty or invalid".to_owned()))?;
            builder.push_oval(rectangle);
        }
        Shape::Polyline { points, closed } => {
            if points.len() < 2 {
                return Err(DocumentError(
                    "a polyline needs at least two points".to_owned(),
                ));
            }
            builder.move_to(points[0].x as f32, points[0].y as f32);
            for point in &points[1..] {
                builder.line_to(point.x as f32, point.y as f32);
            }
            if *closed {
                builder.close();
            }
        }
    }
    let path = builder
        .finish()
        .ok_or_else(|| DocumentError("shape path is empty".to_owned()))?;
    let mut pixmap = Pixmap::new(document.width(), document.height())
        .ok_or_else(|| DocumentError("could not allocate the shape buffer".to_owned()))?;
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    paint.anti_alias = true;
    if fill && !matches!(shape, Shape::Line { .. }) {
        pixmap.fill_path(
            &path,
            &paint,
            tiny_skia::FillRule::Winding,
            Transform::default(),
            None,
        );
    }
    if outline_width > 0.0 {
        let stroke = Stroke {
            width: outline_width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::default(), None);
    }
    let width = document.width();
    let height = document.height();
    document.paint_premultiplied(context, width, height, pixmap.data())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_rectangle_ellipse_and_polyline_rasterise() {
        let mut document = Document::new(16, 16).unwrap();
        let context = document.begin_paint().unwrap();
        draw_shape(
            &mut document,
            &context,
            &Shape::Line {
                start: Point::new(1.0, 1.0),
                end: Point::new(12.0, 12.0),
            },
            Color::rgb(255, 0, 0),
            false,
            1.0,
        )
        .unwrap();
        assert!(
            document
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(6, 6)[3]
                > 0
        );

        let mut rectangle = Document::new(16, 16).unwrap();
        let context = rectangle.begin_paint().unwrap();
        draw_shape(
            &mut rectangle,
            &context,
            &Shape::Rectangle {
                rect: Rect::new(2, 2, 8, 8),
            },
            Color::rgb(0, 255, 0),
            true,
            0.0,
        )
        .unwrap();
        assert_eq!(
            rectangle
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(4, 4),
            [0, 255, 0, 255]
        );
        assert_eq!(
            rectangle
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(0, 0),
            [0; 4]
        );

        let mut ellipse = Document::new(16, 16).unwrap();
        let context = ellipse.begin_paint().unwrap();
        draw_shape(
            &mut ellipse,
            &context,
            &Shape::Ellipse {
                rect: Rect::new(1, 1, 14, 14),
            },
            Color::rgb(0, 0, 255),
            true,
            0.0,
        )
        .unwrap();
        assert!(
            ellipse
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(8, 8)[3]
                > 0
        );
        assert_eq!(
            ellipse
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(1, 1),
            [0; 4]
        );

        let mut polyline = Document::new(16, 16).unwrap();
        let context = polyline.begin_paint().unwrap();
        draw_shape(
            &mut polyline,
            &context,
            &Shape::Polyline {
                points: vec![
                    Point::new(1.0, 1.0),
                    Point::new(12.0, 1.0),
                    Point::new(12.0, 12.0),
                ],
                closed: false,
            },
            Color::BLACK,
            false,
            2.0,
        )
        .unwrap();
        assert!(
            polyline
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(12, 6)[3]
                > 0
        );
    }
}
