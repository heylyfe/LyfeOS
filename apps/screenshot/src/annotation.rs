use crate::geometry::{Point, Rect};
use crate::image::{ClipboardPayload, Frame, ImageError};
use crate::theme::{Bgra, ScreenshotColors};
use font8x8::{UnicodeFonts, BASIC_FONTS, LATIN_FONTS};
use std::error::Error;
use std::fmt;

pub const MAX_ANNOTATIONS: usize = 64;
pub const MAX_TEXT_CHARS: usize = 256;
pub const MAX_PEN_POINTS: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Annotation {
    Arrow { start: Point, end: Point },
    Outline(Rect),
    Pen(Vec<Point>),
    Text { at: Point, text: String },
    Step(Point),
    Blur(Rect),
    Redact(Rect),
}

#[derive(Clone, Debug)]
pub struct AnnotationDocument {
    frame: Frame,
    operations: Vec<Annotation>,
    colors: ScreenshotColors,
}

impl AnnotationDocument {
    pub fn new(frame: Frame) -> Self {
        Self {
            frame,
            operations: Vec::new(),
            colors: ScreenshotColors::default(),
        }
    }

    pub fn operations(&self) -> &[Annotation] {
        &self.operations
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn step_count(&self) -> usize {
        self.operations
            .iter()
            .filter(|operation| matches!(operation, Annotation::Step(_)))
            .count()
    }

    #[cfg(windows)]
    pub(crate) fn set_colors(&mut self, colors: ScreenshotColors) {
        self.colors = colors;
    }

    pub fn add(&mut self, annotation: Annotation) -> Result<(), AnnotationError> {
        if self.operations.len() >= MAX_ANNOTATIONS {
            return Err(AnnotationError::TooManyOperations);
        }
        let annotation = self.validate(annotation)?;
        self.operations.push(annotation);
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        self.operations.pop().is_some()
    }

    pub fn render(&self) -> Result<Frame, ImageError> {
        let mut pixels = self.frame.pixels().to_vec();
        let mut step = 0;
        for operation in &self.operations {
            match operation {
                Annotation::Arrow { start, end } => {
                    draw_arrow(
                        &mut pixels,
                        self.frame.stride(),
                        self.frame.width(),
                        self.frame.height(),
                        *start,
                        *end,
                        self.colors.cobalt,
                    );
                }
                Annotation::Outline(rect) => {
                    fill_rect(
                        &mut pixels,
                        self.frame.stride(),
                        self.frame.width(),
                        self.frame.height(),
                        *rect,
                        self.colors.cobalt,
                        3,
                    );
                }
                Annotation::Pen(points) => {
                    for segment in points.windows(2) {
                        draw_line(
                            &mut pixels,
                            self.frame.stride(),
                            self.frame.width(),
                            self.frame.height(),
                            segment[0],
                            segment[1],
                            self.colors.cobalt,
                        );
                    }
                }
                Annotation::Text { at, text } => draw_text(
                    &mut pixels,
                    self.frame.stride(),
                    self.frame.width(),
                    self.frame.height(),
                    *at,
                    text,
                    self.colors,
                ),
                Annotation::Step(at) => {
                    step += 1;
                    draw_step_marker(
                        &mut pixels,
                        self.frame.stride(),
                        self.frame.width(),
                        self.frame.height(),
                        *at,
                        step,
                        self.colors,
                    );
                }
                Annotation::Blur(rect) => blur_rect(
                    &mut pixels,
                    self.frame.stride(),
                    self.frame.width(),
                    self.frame.height(),
                    *rect,
                ),
                Annotation::Redact(rect) => fill_rect(
                    &mut pixels,
                    self.frame.stride(),
                    self.frame.width(),
                    self.frame.height(),
                    *rect,
                    self.colors.ink,
                    0,
                ),
            }
        }
        Frame::new(
            self.frame.width(),
            self.frame.height(),
            self.frame.stride(),
            pixels,
        )
    }

    pub fn into_payload(&self) -> Result<ClipboardPayload, ImageError> {
        ClipboardPayload::new(self.render()?)
    }

    fn validate(&self, annotation: Annotation) -> Result<Annotation, AnnotationError> {
        let width = self.frame.width() as i32;
        let height = self.frame.height() as i32;
        let frame = Rect::new(0, 0, width, height);
        let point_valid = |point: Point| frame.contains(point);
        let area = |rect: Rect| {
            let rect = Rect::from_points(
                Point::new(rect.left, rect.top),
                Point::new(rect.right, rect.bottom),
            );
            if rect.is_empty() || !frame.contains_rect(rect) {
                Err(AnnotationError::OutsideImage)
            } else {
                Ok(rect)
            }
        };
        match annotation {
            Annotation::Arrow { start, end } => {
                if !point_valid(start) || !point_valid(end) || start == end {
                    Err(AnnotationError::OutsideImage)
                } else {
                    Ok(Annotation::Arrow { start, end })
                }
            }
            Annotation::Outline(rect) => Ok(Annotation::Outline(area(rect)?)),
            Annotation::Pen(points) => {
                if !(2..=MAX_PEN_POINTS).contains(&points.len())
                    || points.iter().any(|point| !point_valid(*point))
                {
                    Err(AnnotationError::InvalidPen)
                } else {
                    Ok(Annotation::Pen(points))
                }
            }
            Annotation::Blur(rect) => Ok(Annotation::Blur(area(rect)?)),
            Annotation::Redact(rect) => Ok(Annotation::Redact(area(rect)?)),
            Annotation::Step(at) => {
                if point_valid(at) {
                    Ok(Annotation::Step(at))
                } else {
                    Err(AnnotationError::OutsideImage)
                }
            }
            Annotation::Text { at, text } => {
                if !point_valid(at) {
                    return Err(AnnotationError::OutsideImage);
                }
                let length = text.chars().count();
                if length == 0 || length > MAX_TEXT_CHARS {
                    return Err(AnnotationError::InvalidText);
                }
                // The typographic signs that keyboards and pasted text bring.
                let text = text
                    .replace(['‘', '’'], "'")
                    .replace(['“', '”'], "\"")
                    .replace(['–', '—'], "-")
                    .replace('…', "...")
                    .replace('œ', "oe")
                    .replace('Œ', "OE");
                if text
                    .chars()
                    .any(|character| character != '\n' && glyph(character).is_none())
                {
                    return Err(AnnotationError::UnsupportedText);
                }
                Ok(Annotation::Text { at, text })
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnnotationError {
    TooManyOperations,
    OutsideImage,
    InvalidPen,
    InvalidText,
    UnsupportedText,
}

impl fmt::Display for AnnotationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::TooManyOperations => "an annotation can contain at most 64 operations",
            Self::OutsideImage => "the annotation is outside the image or empty",
            Self::InvalidPen => "a pen stroke needs 2-4096 points inside the image",
            Self::InvalidText => "annotation text must contain 1-256 characters",
            Self::UnsupportedText => "only western letters, numbers and signs can be drawn",
        };
        formatter.write_str(message)
    }
}

impl Error for AnnotationError {}

fn glyph(character: char) -> Option<[u8; 8]> {
    match character {
        ' '..='~' => BASIC_FONTS.get(character),
        '\u{a0}'..='ÿ' => LATIN_FONTS.get(character),
        _ => None,
    }
}

fn fill_rect(
    pixels: &mut [u8],
    stride: usize,
    width: u32,
    height: u32,
    rect: Rect,
    color: Bgra,
    outline_width: i32,
) {
    let frame = Rect::new(0, 0, width as i32, height as i32);
    let Some(rect) = rect.intersection(frame) else {
        return;
    };
    for y in rect.top..rect.bottom {
        for x in rect.left..rect.right {
            let edge = outline_width > 0
                && (x - rect.left < outline_width
                    || rect.right - x <= outline_width
                    || y - rect.top < outline_width
                    || rect.bottom - y <= outline_width);
            if outline_width == 0 || edge {
                set_pixel(pixels, stride, width, height, x, y, color);
            }
        }
    }
}

fn draw_arrow(
    pixels: &mut [u8],
    stride: usize,
    width: u32,
    height: u32,
    start: Point,
    end: Point,
    color: Bgra,
) {
    draw_line(pixels, stride, width, height, start, end, color);
    let angle = f64::from(end.y - start.y).atan2(f64::from(end.x - start.x));
    for offset in [2.55, -2.55] {
        let head = Point::new(
            end.x - (12.0 * (angle + offset).cos()).round() as i32,
            end.y - (12.0 * (angle + offset).sin()).round() as i32,
        );
        draw_line(pixels, stride, width, height, end, head, color);
    }
}

fn draw_line(
    pixels: &mut [u8],
    stride: usize,
    width: u32,
    height: u32,
    start: Point,
    end: Point,
    color: Bgra,
) {
    let thickness = 2;
    let dx = (end.x - start.x).abs();
    let sx = if start.x < end.x { 1 } else { -1 };
    let dy = -(end.y - start.y).abs();
    let sy = if start.y < end.y { 1 } else { -1 };
    let mut error = dx + dy;
    let (mut x, mut y) = (start.x, start.y);
    loop {
        for offset_y in -thickness..=thickness {
            for offset_x in -thickness..=thickness {
                if offset_x * offset_x + offset_y * offset_y <= thickness * thickness {
                    set_pixel(
                        pixels,
                        stride,
                        width,
                        height,
                        x + offset_x,
                        y + offset_y,
                        color,
                    );
                }
            }
        }
        if x == end.x && y == end.y {
            break;
        }
        let twice = 2 * error;
        if twice >= dy {
            error += dy;
            x += sx;
        }
        if twice <= dx {
            error += dx;
            y += sy;
        }
    }
}

fn draw_step_marker(
    pixels: &mut [u8],
    stride: usize,
    width: u32,
    height: u32,
    at: Point,
    number: usize,
    colors: ScreenshotColors,
) {
    let radius = if number < 10 { 12 } else { 16 };
    for y in -radius..=radius {
        for x in -radius..=radius {
            let distance = x * x + y * y;
            if distance <= radius * radius {
                let color = if distance >= (radius - 2) * (radius - 2) {
                    colors.ink
                } else {
                    colors.cobalt
                };
                set_pixel(pixels, stride, width, height, at.x + x, at.y + y, color);
            }
        }
    }
    let label = number.to_string();
    let scale = 2;
    let label_width = label.chars().count() as i32 * 8 * scale;
    for (column, character) in label.chars().enumerate() {
        let Some(rows) = BASIC_FONTS.get(character) else {
            continue;
        };
        for (row, bits) in rows.iter().enumerate() {
            for column_bit in 0..8 {
                if bits & (1 << column_bit) == 0 {
                    continue;
                }
                for scale_y in 0..scale {
                    for scale_x in 0..scale {
                        let x = at.x - label_width / 2
                            + (column * 8 + column_bit) as i32 * scale
                            + scale_x;
                        let y = at.y - 4 * scale + row as i32 * scale + scale_y;
                        set_pixel(pixels, stride, width, height, x, y, colors.on_accent);
                    }
                }
            }
        }
    }
}

fn draw_text(
    pixels: &mut [u8],
    stride: usize,
    width: u32,
    height: u32,
    at: Point,
    text: &str,
    colors: ScreenshotColors,
) {
    let lines = text.split('\n').collect::<Vec<_>>();
    let columns = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(1);
    let background = Rect::new(
        at.x - 4,
        at.y - 4,
        at.x + columns as i32 * 16 + 4,
        at.y + lines.len() as i32 * 16 + 4,
    );
    fill_rect(pixels, stride, width, height, background, colors.paper, 0);
    for (line_index, line) in lines.iter().enumerate() {
        for (column, character) in line.chars().enumerate() {
            let Some(rows) = glyph(character) else {
                continue;
            };
            for (row, bits) in rows.iter().enumerate() {
                for column_bit in 0..8 {
                    if bits & (1 << column_bit) == 0 {
                        continue;
                    }
                    for scale_y in 0..2 {
                        for scale_x in 0..2 {
                            let x = at.x + (column * 8 + column_bit) as i32 * 2 + scale_x;
                            let y = at.y + (line_index * 8 + row) as i32 * 2 + scale_y;
                            set_pixel(pixels, stride, width, height, x, y, colors.ink);
                        }
                    }
                }
            }
        }
    }
}

/// One flat colour for each block: a soft blur leaves letters readable.
fn blur_rect(pixels: &mut [u8], stride: usize, width: u32, height: u32, rect: Rect) {
    const BLOCK: usize = 16;
    let frame = Rect::new(0, 0, width as i32, height as i32);
    let Some(rect) = rect.intersection(frame) else {
        return;
    };
    for top in (rect.top..rect.bottom).step_by(BLOCK) {
        for left in (rect.left..rect.right).step_by(BLOCK) {
            let block = (top..(top + BLOCK as i32).min(rect.bottom)).flat_map(|y| {
                (left..(left + BLOCK as i32).min(rect.right))
                    .map(move |x| y as usize * stride + x as usize * 4)
            });
            let mut totals = [0_u32; 4];
            let mut count = 0_u32;
            for index in block.clone() {
                for (total, value) in totals.iter_mut().zip(&pixels[index..index + 4]) {
                    *total += u32::from(*value);
                }
                count += 1;
            }
            let average = totals.map(|total| (total / count) as u8);
            for index in block {
                pixels[index..index + 4].copy_from_slice(&average);
            }
        }
    }
}

fn set_pixel(
    pixels: &mut [u8],
    stride: usize,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    color: Bgra,
) {
    if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
        return;
    }
    let index = y as usize * stride + x as usize * 4;
    pixels[index..index + 4].copy_from_slice(&color.channels());
}
