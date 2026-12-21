use crate::color::Color;
use crate::document::{
    blend_paint_pixel, find_layer, find_layer_mut, Document, DocumentError, PaintContext,
};
use crate::geometry::Point;
use crate::layer::multiply_alpha;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillSample {
    #[default]
    CurrentLayer,
    AllLayers,
}

#[derive(Clone, Copy, Debug)]
pub struct FillOptions {
    pub tolerance: f64,
    pub sample: FillSample,
    pub gap_closing: u32,
    pub contiguous: bool,
}

impl Default for FillOptions {
    fn default() -> Self {
        Self {
            tolerance: 32.0,
            sample: FillSample::CurrentLayer,
            gap_closing: 0,
            contiguous: true,
        }
    }
}

pub fn eyedropper(
    document: &Document,
    point: Point,
    sample: FillSample,
) -> Result<Color, DocumentError> {
    let x = point.x.round() as i32;
    let y = point.y.round() as i32;
    if x < 0 || y < 0 || x >= document.width() as i32 || y >= document.height() as i32 {
        return Err(DocumentError(
            "eyedropper point is outside the canvas".to_owned(),
        ));
    }
    let pixel = match sample {
        FillSample::CurrentLayer => document
            .active_layer()
            .and_then(|layer| layer.canvas())
            .ok_or_else(|| DocumentError("the active layer is not raster".to_owned()))?
            .pixel(x, y),
        FillSample::AllLayers => document
            .composite_region(crate::Rect::new(x, y, 1, 1))
            .pixel(x, y),
    };
    Ok(Color::from_premultiplied(pixel))
}

pub fn fill_bucket(
    document: &mut Document,
    context: &PaintContext,
    seed: Point,
    color: Color,
    options: FillOptions,
) -> Result<bool, DocumentError> {
    let FillOptions {
        tolerance,
        sample,
        gap_closing,
        contiguous,
    } = options;
    if !tolerance.is_finite() || !(0.0..=441.68).contains(&tolerance) {
        return Err(DocumentError(
            "fill tolerance must be between 0 and 441.68".to_owned(),
        ));
    }
    if gap_closing > 5 {
        return Err(DocumentError(
            "gap closing must be between 0 and 5 pixels".to_owned(),
        ));
    }
    let seed_x = seed.x.round() as i32;
    let seed_y = seed.y.round() as i32;
    let width = document.width();
    let height = document.height();
    if seed_x < 0 || seed_y < 0 || seed_x >= width as i32 || seed_y >= height as i32 {
        return Err(DocumentError("fill seed is outside the canvas".to_owned()));
    }
    let sample_canvas = match sample {
        FillSample::CurrentLayer => find_layer(&document.data.layers, context.layer_id())
            .and_then(|layer| layer.canvas())
            .cloned()
            .ok_or_else(|| DocumentError("the fill layer is not raster".to_owned()))?,
        FillSample::AllLayers => document.composite(),
    };
    let target = Color::from_premultiplied(sample_canvas.pixel(seed_x, seed_y));
    let mut similar = vec![false; width as usize * height as usize];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let index = y as usize * width as usize + x as usize;
            let candidate = Color::from_premultiplied(sample_canvas.pixel(x, y));
            similar[index] = candidate.distance(target) <= tolerance;
        }
    }
    let selected = if contiguous {
        let allowed = if gap_closing == 0 {
            similar.clone()
        } else {
            let barriers = similar.iter().map(|value| !value).collect::<Vec<_>>();
            let closed = close_gaps(&barriers, width, height, gap_closing);
            closed.iter().map(|value| !value).collect::<Vec<_>>()
        };
        flood_mask(&allowed, width, height, seed_x, seed_y)
    } else {
        similar
    };
    let selection = document.selection.as_ref();
    let layer = find_layer_mut(&mut document.data.layers, context.layer_id())
        .ok_or_else(|| DocumentError("the fill layer no longer exists".to_owned()))?;
    if layer.locked {
        return Err(DocumentError("the fill layer is locked".to_owned()));
    }
    let alpha_lock = layer.alpha_lock;
    let canvas = layer
        .canvas_mut()
        .ok_or_else(|| DocumentError("the fill layer is not raster".to_owned()))?;
    let mut changed = false;
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            if !selected[y as usize * width as usize + x as usize] {
                continue;
            }
            let mut source = color.premultiplied();
            if let Some(selection) = selection {
                source = multiply_alpha(source, selection.alpha(x, y));
            }
            changed |= blend_paint_pixel(canvas, x, y, source, alpha_lock);
        }
    }
    Ok(changed)
}

fn flood_mask(allowed: &[bool], width: u32, height: u32, seed_x: i32, seed_y: i32) -> Vec<bool> {
    let mut output = vec![false; allowed.len()];
    let mut visited = vec![false; allowed.len()];
    let mut stack = vec![(seed_x, seed_y)];
    visited[seed_y as usize * width as usize + seed_x as usize] = true;
    while let Some((x, y)) = stack.pop() {
        let index = y as usize * width as usize + x as usize;
        if !allowed[index] {
            continue;
        }
        output[index] = true;
        for (next_x, next_y) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
            if next_x < 0 || next_y < 0 || next_x >= width as i32 || next_y >= height as i32 {
                continue;
            }
            let next_index = next_y as usize * width as usize + next_x as usize;
            if !visited[next_index] {
                visited[next_index] = true;
                stack.push((next_x, next_y));
            }
        }
    }
    output
}

fn close_gaps(input: &[bool], width: u32, height: u32, maximum_gap: u32) -> Vec<bool> {
    let mut output = input.to_vec();
    let maximum_gap = maximum_gap as usize;
    for y in 0..height as usize {
        let row = y * width as usize;
        close_line(
            &input[row..row + width as usize],
            maximum_gap,
            |index, value| {
                output[row + index] |= value;
            },
        );
    }
    for x in 0..width as usize {
        let mut line = Vec::with_capacity(height as usize);
        for y in 0..height as usize {
            line.push(input[y * width as usize + x]);
        }
        close_line(&line, maximum_gap, |index, value| {
            output[index * width as usize + x] |= value;
        });
    }
    output
}

fn close_line(line: &[bool], maximum_gap: usize, mut close: impl FnMut(usize, bool)) {
    let mut cursor = 0;
    while cursor < line.len() {
        if line[cursor] {
            cursor += 1;
            continue;
        }
        let start = cursor;
        while cursor < line.len() && !line[cursor] {
            cursor += 1;
        }
        let length = cursor - start;
        if start > 0 && cursor < line.len() && length <= maximum_gap {
            for index in start..cursor {
                close(index, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_respects_tolerance_and_current_layer_sampling() {
        let mut document = Document::new(3, 1).unwrap();
        let context = document.begin_paint().unwrap();
        let canvas = find_layer_mut(&mut document.data.layers, context.layer_id())
            .unwrap()
            .canvas_mut()
            .unwrap();
        canvas.set_pixel(0, 0, Color::rgb(255, 0, 0).premultiplied());
        canvas.set_pixel(1, 0, Color::rgb(250, 0, 0).premultiplied());
        canvas.set_pixel(2, 0, Color::rgb(0, 0, 255).premultiplied());
        fill_bucket(
            &mut document,
            &context,
            Point::new(0.0, 0.0),
            Color::rgb(0, 255, 0),
            FillOptions {
                tolerance: 10.0,
                ..FillOptions::default()
            },
        )
        .unwrap();
        let canvas = document.active_layer().unwrap().canvas().unwrap();
        assert_eq!(canvas.pixel(0, 0), [0, 255, 0, 255]);
        assert_eq!(canvas.pixel(1, 0), [0, 255, 0, 255]);
        assert_eq!(canvas.pixel(2, 0), [0, 0, 255, 255]);
    }

    #[test]
    fn fill_can_sample_the_composite() {
        let mut document = Document::new(2, 1).unwrap();
        let lower = document.active_layer_id();
        find_layer_mut(&mut document.data.layers, lower)
            .unwrap()
            .canvas_mut()
            .unwrap()
            .set_pixel(0, 0, Color::rgb(255, 0, 0).premultiplied());
        find_layer_mut(&mut document.data.layers, lower)
            .unwrap()
            .canvas_mut()
            .unwrap()
            .set_pixel(1, 0, Color::rgb(0, 0, 255).premultiplied());
        let upper = document.add_layer("upper");
        let context = document.begin_paint().unwrap();
        assert_eq!(context.layer_id(), upper);
        fill_bucket(
            &mut document,
            &context,
            Point::new(0.0, 0.0),
            Color::rgb(0, 255, 0),
            FillOptions {
                tolerance: 0.0,
                sample: FillSample::AllLayers,
                ..FillOptions::default()
            },
        )
        .unwrap();
        let canvas = document.active_layer().unwrap().canvas().unwrap();
        assert_eq!(canvas.pixel(0, 0), [0, 255, 0, 255]);
        assert_eq!(canvas.pixel(1, 0), [0; 4]);
    }

    #[test]
    fn gap_closing_prevents_fill_leaks() {
        for (gap_width, gap) in [(1, 1), (3, 3), (1, 3)] {
            let mut document = Document::new(9, 9).unwrap();
            let context = document.begin_paint().unwrap();
            let canvas = find_layer_mut(&mut document.data.layers, context.layer_id())
                .unwrap()
                .canvas_mut()
                .unwrap();
            canvas.fill(Color::WHITE);
            for index in 1..8 {
                canvas.set_pixel(index, 1, [0, 0, 0, 255]);
                canvas.set_pixel(index, 7, [0, 0, 0, 255]);
                canvas.set_pixel(1, index, [0, 0, 0, 255]);
                canvas.set_pixel(7, index, [0, 0, 0, 255]);
            }
            for x in 4..4 + gap_width {
                canvas.set_pixel(x, 1, [255, 255, 255, 255]);
            }
            fill_bucket(
                &mut document,
                &context,
                Point::new(4.0, 4.0),
                Color::rgb(0, 255, 0),
                FillOptions {
                    tolerance: 0.0,
                    gap_closing: gap,
                    ..FillOptions::default()
                },
            )
            .unwrap();
            let canvas = document.active_layer().unwrap().canvas().unwrap();
            assert_eq!(canvas.pixel(4, 4), [0, 255, 0, 255], "gap {gap}");
            assert_eq!(canvas.pixel(0, 0), [255, 255, 255, 255], "gap {gap}");
        }
    }

    #[test]
    fn eyedropper_reads_straight_colour() {
        let mut document = Document::new(1, 1).unwrap();
        let context = document.begin_paint().unwrap();
        find_layer_mut(&mut document.data.layers, context.layer_id())
            .unwrap()
            .canvas_mut()
            .unwrap()
            .set_pixel(0, 0, Color::rgba(200, 100, 50, 128).premultiplied());
        let colour = eyedropper(&document, Point::new(0.0, 0.0), FillSample::CurrentLayer).unwrap();
        assert!(colour.distance(Color::rgba(200, 100, 50, 128)) <= 3.0);
    }
}
