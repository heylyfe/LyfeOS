use crate::canvas::{Canvas, MAX_CANVAS_DIMENSION};
use crate::color::Color;
use crate::document::{find_layer, find_layer_mut, Document, DocumentError, PaintContext};
use crate::geometry::{Point, Rect};
use crate::layer::multiply_alpha;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::mem::size_of;

#[derive(Clone, Debug)]
pub struct SelectionError(pub String);

impl fmt::Display for SelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for SelectionError {}

impl From<SelectionError> for DocumentError {
    fn from(error: SelectionError) -> Self {
        Self(error.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resampling {
    #[default]
    Nearest,
    Bilinear,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub translate: Point,
    pub scale: f64,
    pub rotation_degrees: f64,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            translate: Point::default(),
            scale: 1.0,
            rotation_degrees: 0.0,
            flip_horizontal: false,
            flip_vertical: false,
        }
    }
}

impl Transform {
    fn validate(self) -> Result<(), SelectionError> {
        if !self.scale.is_finite()
            || !(0.01..=100.0).contains(&self.scale)
            || !self.rotation_degrees.is_finite()
            || !self.translate.x.is_finite()
            || !self.translate.y.is_finite()
        {
            return Err(SelectionError("invalid selection transform".to_owned()));
        }
        Ok(())
    }

    fn inverse(self, point: Point, centre: Point) -> Point {
        let mut x = point.x - centre.x - self.translate.x;
        let mut y = point.y - centre.y - self.translate.y;
        let radians = (-self.rotation_degrees).to_radians();
        let (sin, cos) = radians.sin_cos();
        let rotated_x = x * cos - y * sin;
        let rotated_y = x * sin + y * cos;
        x = rotated_x / self.scale;
        y = rotated_y / self.scale;
        if self.flip_horizontal {
            x = -x;
        }
        if self.flip_vertical {
            y = -y;
        }
        Point::new(centre.x + x, centre.y + y)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    width: u32,
    height: u32,
    mask: Vec<u8>,
}

impl Selection {
    pub fn new(width: u32, height: u32) -> Result<Self, SelectionError> {
        validate_dimensions(width, height)?;
        let length = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| SelectionError("selection dimensions overflow".to_owned()))?;
        Ok(Self {
            width,
            height,
            mask: vec![0; length],
        })
    }

    pub fn all(width: u32, height: u32) -> Result<Self, SelectionError> {
        let mut selection = Self::new(width, height)?;
        selection.mask.fill(255);
        Ok(selection)
    }

    pub fn from_mask(width: u32, height: u32, mask: Vec<u8>) -> Result<Self, SelectionError> {
        let selection = Self::new(width, height)?;
        if mask.len() != selection.mask.len() {
            return Err(SelectionError(
                "selection mask length does not match dimensions".to_owned(),
            ));
        }
        Ok(Self {
            width,
            height,
            mask,
        })
    }

    pub fn rectangle(width: u32, height: u32, rect: Rect) -> Result<Self, SelectionError> {
        let mut selection = Self::new(width, height)?;
        let rect = rect.intersect(Rect::canvas_bounds(width, height));
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                selection.set(x, y, 255);
            }
        }
        Ok(selection)
    }

    pub fn ellipse(width: u32, height: u32, rect: Rect) -> Result<Self, SelectionError> {
        let mut selection = Self::new(width, height)?;
        let rect = rect.intersect(Rect::canvas_bounds(width, height));
        if rect.is_empty() {
            return Ok(selection);
        }
        let centre_x = f64::from(rect.x) + f64::from(rect.width) / 2.0;
        let centre_y = f64::from(rect.y) + f64::from(rect.height) / 2.0;
        let radius_x = f64::from(rect.width) / 2.0;
        let radius_y = f64::from(rect.height) / 2.0;
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                let dx = (f64::from(x) + 0.5 - centre_x) / radius_x;
                let dy = (f64::from(y) + 0.5 - centre_y) / radius_y;
                if dx * dx + dy * dy <= 1.0 {
                    selection.set(x, y, 255);
                }
            }
        }
        Ok(selection)
    }

    pub fn lasso(width: u32, height: u32, points: &[Point]) -> Result<Self, SelectionError> {
        if points.len() < 3 {
            return Err(SelectionError(
                "a lasso needs at least three points".to_owned(),
            ));
        }
        let mut selection = Self::new(width, height)?;
        let minimum_x = points
            .iter()
            .map(|point| point.x)
            .fold(f64::INFINITY, f64::min)
            .floor() as i32;
        let maximum_x = points
            .iter()
            .map(|point| point.x)
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil() as i32;
        let minimum_y = points
            .iter()
            .map(|point| point.y)
            .fold(f64::INFINITY, f64::min)
            .floor() as i32;
        let maximum_y = points
            .iter()
            .map(|point| point.y)
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil() as i32;
        let bounds = Rect::new(
            minimum_x,
            minimum_y,
            maximum_x.saturating_sub(minimum_x).max(0) as u32,
            maximum_y.saturating_sub(minimum_y).max(0) as u32,
        )
        .intersect(Rect::canvas_bounds(width, height));
        for y in bounds.y..bounds.bottom() {
            for x in bounds.x..bounds.right() {
                if point_in_polygon(Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5), points) {
                    selection.set(x, y, 255);
                }
            }
        }
        Ok(selection)
    }

    pub fn magic_wand(
        canvas: &Canvas,
        seed: Point,
        tolerance: f64,
        contiguous: bool,
    ) -> Result<Self, SelectionError> {
        if !tolerance.is_finite() || !(0.0..=441.68).contains(&tolerance) {
            return Err(SelectionError(
                "wand tolerance must be between 0 and 441.68".to_owned(),
            ));
        }
        let x = seed.x.round() as i32;
        let y = seed.y.round() as i32;
        if x < 0 || y < 0 || x >= canvas.width() as i32 || y >= canvas.height() as i32 {
            return Err(SelectionError("wand seed is outside the canvas".to_owned()));
        }
        let target = Color::from_premultiplied(canvas.pixel(x, y));
        let mut selection = Self::new(canvas.width(), canvas.height())?;
        if contiguous {
            let mut stack = vec![(x, y)];
            selection.set(x, y, 1);
            while let Some((current_x, current_y)) = stack.pop() {
                let color = Color::from_premultiplied(canvas.pixel(current_x, current_y));
                if color.distance(target) > tolerance {
                    continue;
                }
                selection.set(current_x, current_y, 255);
                for (next_x, next_y) in [
                    (current_x - 1, current_y),
                    (current_x + 1, current_y),
                    (current_x, current_y - 1),
                    (current_x, current_y + 1),
                ] {
                    if next_x >= 0
                        && next_y >= 0
                        && next_x < canvas.width() as i32
                        && next_y < canvas.height() as i32
                        && selection.get(next_x, next_y) == 0
                    {
                        selection.set(next_x, next_y, 1);
                        stack.push((next_x, next_y));
                    }
                }
            }
            for value in &mut selection.mask {
                if *value == 1 {
                    *value = 0;
                }
            }
        } else {
            for y in 0..canvas.height() as i32 {
                for x in 0..canvas.width() as i32 {
                    let color = Color::from_premultiplied(canvas.pixel(x, y));
                    if color.distance(target) <= tolerance {
                        selection.set(x, y, 255);
                    }
                }
            }
        }
        Ok(selection)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn mask(&self) -> &[u8] {
        &self.mask
    }

    pub fn memory_bytes(&self) -> usize {
        size_of::<Self>().saturating_add(self.mask.len())
    }

    pub fn is_empty(&self) -> bool {
        self.mask.iter().all(|value| *value == 0)
    }

    pub fn alpha(&self, x: i32, y: i32) -> f32 {
        f32::from(self.get(x, y)) / 255.0
    }

    pub fn get(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return 0;
        }
        self.mask[y as usize * self.width as usize + x as usize]
    }

    pub fn set(&mut self, x: i32, y: i32, value: u8) {
        if x >= 0 && y >= 0 && x < self.width as i32 && y < self.height as i32 {
            self.mask[y as usize * self.width as usize + x as usize] = value;
        }
    }

    pub fn invert(&mut self) {
        for value in &mut self.mask {
            *value = 255 - *value;
        }
    }

    pub fn inverted(&self) -> Self {
        let mut output = self.clone();
        output.invert();
        output
    }

    pub fn feather(&self, radius: u32) -> Result<Self, SelectionError> {
        if radius > 256 {
            return Err(SelectionError(
                "feather radius must be between 0 and 256".to_owned(),
            ));
        }
        if radius == 0 {
            return Ok(self.clone());
        }
        let radius = radius as i32;
        let divisor = (radius * 2 + 1) as u32;
        let mut horizontal = vec![0; self.mask.len()];
        for y in 0..self.height as i32 {
            let mut sum = 0u32;
            for offset in -radius..=radius {
                sum += u32::from(self.get(clamp_coordinate(offset, self.width), y));
            }
            for x in 0..self.width as i32 {
                let index = y as usize * self.width as usize + x as usize;
                horizontal[index] = ((sum + divisor / 2) / divisor) as u8;
                let outgoing = clamp_coordinate(x - radius, self.width);
                let incoming = clamp_coordinate(x + radius + 1, self.width);
                sum = sum.saturating_sub(u32::from(self.get(outgoing, y)));
                sum = sum.saturating_add(u32::from(self.get(incoming, y)));
            }
        }
        let mut output = Self::new(self.width, self.height)?;
        for x in 0..self.width as i32 {
            let mut sum = 0u32;
            for offset in -radius..=radius {
                let y = clamp_coordinate(offset, self.height);
                sum += u32::from(horizontal[y as usize * self.width as usize + x as usize]);
            }
            for y in 0..self.height as i32 {
                let index = y as usize * self.width as usize + x as usize;
                output.mask[index] = ((sum + divisor / 2) / divisor) as u8;
                let outgoing = clamp_coordinate(y - radius, self.height) as usize;
                let incoming = clamp_coordinate(y + radius + 1, self.height) as usize;
                sum = sum.saturating_sub(u32::from(
                    horizontal[outgoing * self.width as usize + x as usize],
                ));
                sum = sum.saturating_add(u32::from(
                    horizontal[incoming * self.width as usize + x as usize],
                ));
            }
        }
        Ok(output)
    }

    pub fn bounds(&self) -> Option<Rect> {
        let mut minimum_x = self.width as i32;
        let mut minimum_y = self.height as i32;
        let mut maximum_x = -1;
        let mut maximum_y = -1;
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                if self.get(x, y) != 0 {
                    minimum_x = minimum_x.min(x);
                    minimum_y = minimum_y.min(y);
                    maximum_x = maximum_x.max(x);
                    maximum_y = maximum_y.max(y);
                }
            }
        }
        if maximum_x < minimum_x || maximum_y < minimum_y {
            None
        } else {
            Some(Rect::new(
                minimum_x,
                minimum_y,
                (maximum_x - minimum_x + 1) as u32,
                (maximum_y - minimum_y + 1) as u32,
            ))
        }
    }

    pub fn transformed(
        &self,
        transform: Transform,
        resampling: Resampling,
    ) -> Result<Self, SelectionError> {
        transform.validate()?;
        let centre = selection_centre(self.bounds(), self.width, self.height);
        let mut output = Self::new(self.width, self.height)?;
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                let source = transform.inverse(Point::new(f64::from(x), f64::from(y)), centre);
                let value = sample_mask(self, source, resampling);
                output.set(x, y, value);
            }
        }
        Ok(output)
    }
}

impl Document {
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    pub fn set_selection(&mut self, selection: Option<Selection>) -> Result<(), DocumentError> {
        if let Some(selection) = &selection {
            if selection.width() != self.width() || selection.height() != self.height() {
                return Err(DocumentError(
                    "selection dimensions do not match the canvas".to_owned(),
                ));
            }
        }
        let previous = std::mem::replace(&mut self.selection, selection);
        let base = self.base_memory_bytes();
        if base > self.memory_cap() {
            self.selection = previous;
            return Err(DocumentError(
                "selection exceeds the configured memory cap".to_owned(),
            ));
        }
        self.history.evict(base, self.memory_cap());
        Ok(())
    }

    pub fn select_all(&mut self) -> Result<(), DocumentError> {
        let selection = Selection::all(self.width(), self.height())?;
        self.set_selection(Some(selection))
    }

    pub fn select_none(&mut self) {
        self.selection = None;
    }

    pub fn invert_selection(&mut self) -> Result<(), DocumentError> {
        let selection = match &self.selection {
            Some(selection) => selection.inverted(),
            None => Selection::all(self.width(), self.height())?,
        };
        self.set_selection(Some(selection))
    }

    pub fn feather_selection(&mut self, radius: u32) -> Result<(), DocumentError> {
        let selection = self
            .selection
            .as_ref()
            .ok_or_else(|| DocumentError("there is no selection to feather".to_owned()))?;
        let feathered = selection.feather(radius)?;
        self.set_selection(Some(feathered))
    }

    pub fn transform_selection(
        &mut self,
        context: &PaintContext,
        transform: Transform,
        resampling: Resampling,
    ) -> Result<(), DocumentError> {
        transform.validate()?;
        let selection = self
            .selection
            .clone()
            .ok_or_else(|| DocumentError("there is no selection to transform".to_owned()))?;
        let transformed = selection.transformed(transform, resampling)?;
        let retained = self
            .data
            .memory_bytes()
            .saturating_add(transformed.memory_bytes());
        if retained > self.memory_cap() {
            return Err(DocumentError(
                "transformed selection exceeds the configured memory cap".to_owned(),
            ));
        }
        let width = self.width();
        let height = self.height();
        let centre = selection_centre(selection.bounds(), width, height);
        let source = find_layer(&self.data.layers, context.layer_id())
            .and_then(|layer| layer.canvas())
            .cloned()
            .ok_or_else(|| DocumentError("the selection layer is not raster".to_owned()))?;
        let layer = find_layer_mut(&mut self.data.layers, context.layer_id())
            .ok_or_else(|| DocumentError("the selection layer no longer exists".to_owned()))?;
        if layer.locked {
            return Err(DocumentError("the selection layer is locked".to_owned()));
        }
        let canvas = layer
            .canvas_mut()
            .ok_or_else(|| DocumentError("the selection layer is not raster".to_owned()))?;
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                if selection.get(x, y) != 0 {
                    canvas.set_pixel(x, y, [0; 4]);
                }
            }
        }
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                if transformed.get(x, y) == 0 {
                    continue;
                }
                let source_point =
                    transform.inverse(Point::new(f64::from(x), f64::from(y)), centre);
                let pixel = sample_selection_pixel(&source, &selection, source_point, resampling);
                if pixel[3] != 0 {
                    canvas.blend(x, y, pixel, crate::BlendMode::Normal, 1.0);
                }
            }
        }
        self.selection = Some(transformed);
        let base = self.base_memory_bytes();
        self.history.evict(base, self.memory_cap());
        Ok(())
    }
}

fn sample_selection_pixel(
    canvas: &Canvas,
    selection: &Selection,
    point: Point,
    resampling: Resampling,
) -> [u8; 4] {
    match resampling {
        Resampling::Nearest => {
            let x = point.x.round() as i32;
            let y = point.y.round() as i32;
            multiply_alpha(canvas.pixel(x, y), selection.alpha(x, y))
        }
        Resampling::Bilinear => {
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
                let pixel = multiply_alpha(canvas.pixel(x, y), selection.alpha(x, y));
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
    }
}

fn sample_mask(selection: &Selection, point: Point, resampling: Resampling) -> u8 {
    match resampling {
        Resampling::Nearest => selection.get(point.x.round() as i32, point.y.round() as i32),
        Resampling::Bilinear => {
            let left = point.x.floor() as i32;
            let top = point.y.floor() as i32;
            let fx = point.x - f64::from(left);
            let fy = point.y - f64::from(top);
            let value = f64::from(selection.get(left, top)) * (1.0 - fx) * (1.0 - fy)
                + f64::from(selection.get(left + 1, top)) * fx * (1.0 - fy)
                + f64::from(selection.get(left, top + 1)) * (1.0 - fx) * fy
                + f64::from(selection.get(left + 1, top + 1)) * fx * fy;
            value.round().clamp(0.0, 255.0) as u8
        }
    }
}

fn selection_centre(bounds: Option<Rect>, width: u32, height: u32) -> Point {
    bounds.map_or(
        Point::new(
            f64::from(width.saturating_sub(1)) / 2.0,
            f64::from(height.saturating_sub(1)) / 2.0,
        ),
        |bounds| {
            Point::new(
                f64::from(bounds.x) + f64::from(bounds.width.saturating_sub(1)) / 2.0,
                f64::from(bounds.y) + f64::from(bounds.height.saturating_sub(1)) / 2.0,
            )
        },
    )
}

fn point_in_polygon(point: Point, polygon: &[Point]) -> bool {
    let mut inside = false;
    let mut previous = polygon[polygon.len() - 1];
    for current in polygon {
        if (current.y > point.y) != (previous.y > point.y) {
            let crossing_x = (previous.x - current.x) * (point.y - current.y)
                / (previous.y - current.y)
                + current.x;
            if point.x < crossing_x {
                inside = !inside;
            }
        }
        previous = *current;
    }
    inside
}

fn clamp_coordinate(value: i32, maximum: u32) -> i32 {
    value.clamp(0, maximum as i32 - 1)
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), SelectionError> {
    if width == 0 || height == 0 || width > MAX_CANVAS_DIMENSION || height > MAX_CANVAS_DIMENSION {
        return Err(SelectionError(
            "selection dimensions must be between 1 and 8192".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BrushTip, Dab};

    #[test]
    fn rectangle_ellipse_lasso_and_invert_masks() {
        let rectangle = Selection::rectangle(5, 5, Rect::new(1, 1, 3, 3)).unwrap();
        assert_eq!(rectangle.get(1, 1), 255);
        assert_eq!(rectangle.get(0, 0), 0);
        let ellipse = Selection::ellipse(5, 5, Rect::new(0, 0, 5, 5)).unwrap();
        assert_eq!(ellipse.get(2, 2), 255);
        assert_eq!(ellipse.get(0, 0), 0);
        let lasso = Selection::lasso(
            5,
            5,
            &[
                Point::new(0.0, 0.0),
                Point::new(4.0, 0.0),
                Point::new(4.0, 4.0),
            ],
        )
        .unwrap();
        assert_eq!(lasso.get(1, 1), 255);
        assert_eq!(lasso.get(0, 4), 0);
        assert_eq!(rectangle.inverted().get(0, 0), 255);
        assert_eq!(rectangle.inverted().get(1, 1), 0);
    }

    #[test]
    fn feather_softens_a_mask() {
        let selection = Selection::rectangle(5, 5, Rect::new(2, 0, 1, 5)).unwrap();
        let feathered = selection.feather(1).unwrap();
        assert!(feathered.get(1, 2) > 0);
        assert!(feathered.get(1, 2) < 255);
        assert_eq!(feathered.get(2, 2), 85);
    }

    #[test]
    fn magic_wand_honours_tolerance_and_contiguity() {
        let mut canvas = Canvas::new(4, 1);
        canvas.fill(Color::rgb(255, 0, 0));
        canvas.set_pixel(2, 0, Color::rgb(0, 0, 255).premultiplied());
        let contiguous = Selection::magic_wand(&canvas, Point::new(0.0, 0.0), 5.0, true).unwrap();
        assert_eq!(contiguous.get(0, 0), 255);
        assert_eq!(contiguous.get(1, 0), 255);
        assert_eq!(contiguous.get(2, 0), 0);
        assert_eq!(contiguous.get(3, 0), 0);
        let global = Selection::magic_wand(&canvas, Point::new(0.0, 0.0), 5.0, false).unwrap();
        assert_eq!(global.get(3, 0), 255);
    }

    #[test]
    fn painting_is_clipped_to_the_selection() {
        let mut document = Document::new(3, 1).unwrap();
        document
            .set_selection(Some(
                Selection::rectangle(3, 1, Rect::new(0, 0, 1, 1)).unwrap(),
            ))
            .unwrap();
        let context = document.begin_paint().unwrap();
        let dab = Dab {
            centre: Point::new(1.0, 0.0),
            radius: 2.0,
            hardness: 1.0,
            opacity: 1.0,
            flow: 1.0,
            tip: BrushTip::Round,
            wet_edges: false,
        };
        document
            .paint_dab(&context, &dab, Color::rgb(255, 0, 0), false)
            .unwrap();
        let canvas = document.active_layer().unwrap().canvas().unwrap();
        assert_ne!(canvas.pixel(0, 0), [0; 4]);
        assert_eq!(canvas.pixel(1, 0), [0; 4]);
        assert_eq!(canvas.pixel(2, 0), [0; 4]);
    }

    #[test]
    fn selection_memory_is_capped_and_evicts_oldest_history() {
        let mut template = Document::new(64, 64).unwrap();
        template
            .perform("add layer", |document| {
                document.add_layer("Layer 2");
                Ok(())
            })
            .unwrap();
        let selection = Selection::all(64, 64).unwrap();
        let cap = template
            .memory_bytes()
            .saturating_add(selection.memory_bytes())
            .saturating_sub(1);
        let mut document = Document::with_memory_cap(64, 64, cap).unwrap();
        document
            .perform("add layer", |document| {
                document.add_layer("Layer 2");
                Ok(())
            })
            .unwrap();
        assert_eq!(document.history_count(), 1);
        document.set_selection(Some(selection)).unwrap();
        assert_eq!(document.history_count(), 0);
        assert!(document.memory_bytes() <= cap);

        let base = Document::new(1, 1).unwrap().memory_bytes();
        let mut tiny = Document::with_memory_cap(1, 1, base).unwrap();
        assert!(tiny.select_all().is_err());
        assert!(tiny.selection().is_none());
    }

    #[test]
    fn move_flip_and_bilinear_transform_selection_contents() {
        let mut document = Document::new(3, 1).unwrap();
        document.active_layer().unwrap();
        let context = document.begin_paint().unwrap();
        find_layer_mut(&mut document.data.layers, context.layer_id())
            .unwrap()
            .canvas_mut()
            .unwrap()
            .set_pixel(0, 0, [255, 0, 0, 255]);
        document
            .set_selection(Some(
                Selection::rectangle(3, 1, Rect::new(0, 0, 1, 1)).unwrap(),
            ))
            .unwrap();
        document
            .transform_selection(
                &context,
                Transform {
                    translate: Point::new(2.0, 0.0),
                    ..Transform::default()
                },
                Resampling::Nearest,
            )
            .unwrap();
        let canvas = document.active_layer().unwrap().canvas().unwrap();
        assert_eq!(canvas.pixel(0, 0), [0; 4]);
        assert_eq!(canvas.pixel(2, 0), [255, 0, 0, 255]);
        assert_eq!(document.selection().unwrap().get(2, 0), 255);

        let mut flip = Document::new(2, 1).unwrap();
        let context = flip.begin_paint().unwrap();
        find_layer_mut(&mut flip.data.layers, context.layer_id())
            .unwrap()
            .canvas_mut()
            .unwrap()
            .set_pixel(0, 0, [255, 0, 0, 255]);
        flip.select_all().unwrap();
        flip.transform_selection(
            &context,
            Transform {
                flip_horizontal: true,
                ..Transform::default()
            },
            Resampling::Nearest,
        )
        .unwrap();
        assert_eq!(
            flip.active_layer().unwrap().canvas().unwrap().pixel(1, 0),
            [255, 0, 0, 255]
        );

        let mut bilinear = Document::new(2, 1).unwrap();
        let context = bilinear.begin_paint().unwrap();
        find_layer_mut(&mut bilinear.data.layers, context.layer_id())
            .unwrap()
            .canvas_mut()
            .unwrap()
            .set_pixel(0, 0, [255, 0, 0, 255]);
        bilinear.select_all().unwrap();
        bilinear
            .transform_selection(
                &context,
                Transform {
                    translate: Point::new(0.5, 0.0),
                    ..Transform::default()
                },
                Resampling::Bilinear,
            )
            .unwrap();
        assert!(
            bilinear
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(1, 0)[3]
                > 0
        );
    }

    #[test]
    fn rotate_and_scale_selection_contents() {
        let mut rotated = Document::new(2, 2).unwrap();
        let context = rotated.begin_paint().unwrap();
        find_layer_mut(&mut rotated.data.layers, context.layer_id())
            .unwrap()
            .canvas_mut()
            .unwrap()
            .set_pixel(0, 0, [255, 0, 0, 255]);
        rotated.select_all().unwrap();
        rotated
            .transform_selection(
                &context,
                Transform {
                    rotation_degrees: 90.0,
                    ..Transform::default()
                },
                Resampling::Nearest,
            )
            .unwrap();
        assert_eq!(
            rotated
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(1, 0),
            [255, 0, 0, 255]
        );

        let mut scaled = Document::new(3, 3).unwrap();
        let context = scaled.begin_paint().unwrap();
        find_layer_mut(&mut scaled.data.layers, context.layer_id())
            .unwrap()
            .canvas_mut()
            .unwrap()
            .set_pixel(0, 0, [255, 0, 0, 255]);
        scaled.select_all().unwrap();
        scaled
            .transform_selection(
                &context,
                Transform {
                    translate: Point::new(2.0, 2.0),
                    scale: 2.0,
                    ..Transform::default()
                },
                Resampling::Nearest,
            )
            .unwrap();
        assert_eq!(
            scaled.active_layer().unwrap().canvas().unwrap().pixel(1, 1),
            [255, 0, 0, 255]
        );
    }
}
