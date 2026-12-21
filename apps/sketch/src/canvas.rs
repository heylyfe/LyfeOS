use crate::blend::{blend_pixel, BlendMode};
use crate::color::Color;
use crate::geometry::Rect;
use std::collections::BTreeMap;
use std::mem::size_of;

pub const TILE_SIZE: u32 = 64;
pub const MAX_CANVAS_DIMENSION: u32 = 8192;
const TILE_PIXELS: usize = (TILE_SIZE * TILE_SIZE) as usize;
const TILE_BYTES: usize = TILE_PIXELS * 4;
pub type TileCoord = (u32, u32);

#[derive(Clone, Debug, PartialEq)]
struct Tile {
    pixels: Box<[u8; TILE_BYTES]>,
    nonempty: u32,
}

impl Tile {
    fn new() -> Self {
        Self {
            pixels: Box::new([0; TILE_BYTES]),
            nonempty: 0,
        }
    }

    fn get(&self, x: u32, y: u32) -> [u8; 4] {
        let index = (y * TILE_SIZE + x) as usize * 4;
        self.pixels[index..index + 4].try_into().unwrap_or([0; 4])
    }

    fn set(&mut self, x: u32, y: u32, pixel: [u8; 4]) -> bool {
        let index = (y * TILE_SIZE + x) as usize * 4;
        let old: [u8; 4] = self.pixels[index..index + 4].try_into().unwrap_or([0; 4]);
        if old == pixel {
            return false;
        }
        if old[3] == 0 && pixel[3] != 0 {
            self.nonempty += 1;
        } else if old[3] != 0 && pixel[3] == 0 {
            self.nonempty -= 1;
        }
        self.pixels[index..index + 4].copy_from_slice(&pixel);
        true
    }
}

#[derive(Clone, Debug)]
pub struct Canvas {
    width: u32,
    height: u32,
    tiles: BTreeMap<TileCoord, Tile>,
    dirty: std::collections::BTreeSet<TileCoord>,
}

impl PartialEq for Canvas {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width && self.height == other.height && self.tiles == other.tiles
    }
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        assert!(
            width > 0 && height > 0,
            "canvas dimensions must be non-zero"
        );
        assert!(
            width <= MAX_CANVAS_DIMENSION && height <= MAX_CANVAS_DIMENSION,
            "canvas dimensions exceed 8192"
        );
        Self {
            width,
            height,
            tiles: BTreeMap::new(),
            dirty: std::collections::BTreeSet::new(),
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn bounds(&self) -> Rect {
        Rect::canvas_bounds(self.width, self.height)
    }

    pub fn allocated_tiles(&self) -> usize {
        self.tiles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    pub fn memory_bytes(&self) -> usize {
        self.tiles
            .len()
            .saturating_mul(TILE_BYTES + size_of::<Tile>() + size_of::<TileCoord>() + 48)
            .saturating_add(size_of::<Self>())
    }

    pub fn pixel(&self, x: i32, y: i32) -> [u8; 4] {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return [0; 4];
        }
        let (tile_x, tile_y, local_x, local_y) = Self::locate(x as u32, y as u32);
        self.tiles
            .get(&(tile_x, tile_y))
            .map_or([0; 4], |tile| tile.get(local_x, local_y))
    }

    pub fn set_pixel(&mut self, x: i32, y: i32, pixel: [u8; 4]) -> bool {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return false;
        }
        let pixel = if pixel[3] == 0 { [0; 4] } else { pixel };
        let (tile_x, tile_y, local_x, local_y) = Self::locate(x as u32, y as u32);
        let coordinate = (tile_x, tile_y);
        if pixel == [0; 4] && !self.tiles.contains_key(&coordinate) {
            return false;
        }
        let (changed, empty) = {
            let tile = self.tiles.entry(coordinate).or_insert_with(Tile::new);
            let changed = tile.set(local_x, local_y, pixel);
            (changed, tile.nonempty == 0)
        };
        if empty {
            self.tiles.remove(&coordinate);
        }
        if changed {
            self.dirty.insert(coordinate);
        }
        changed
    }

    pub fn blend(
        &mut self,
        x: i32,
        y: i32,
        source: [u8; 4],
        mode: BlendMode,
        opacity: f32,
    ) -> bool {
        let backdrop = self.pixel(x, y);
        let blended = blend_pixel(backdrop, source, mode, opacity);
        self.set_pixel(x, y, blended)
    }

    pub fn erase(&mut self, x: i32, y: i32, alpha: f32) -> bool {
        let backdrop = self.pixel(x, y);
        if backdrop == [0; 4] {
            return false;
        }
        let remaining = 1.0 - alpha.clamp(0.0, 1.0);
        let pixel = [
            (f32::from(backdrop[0]) * remaining).round() as u8,
            (f32::from(backdrop[1]) * remaining).round() as u8,
            (f32::from(backdrop[2]) * remaining).round() as u8,
            (f32::from(backdrop[3]) * remaining).round() as u8,
        ];
        self.set_pixel(x, y, pixel)
    }

    pub fn fill(&mut self, color: Color) {
        self.fill_rect(self.bounds(), color);
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        let rect = rect.intersect(self.bounds());
        let pixel = color.premultiplied();
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                self.set_pixel(x, y, pixel);
            }
        }
    }

    pub fn clear(&mut self) {
        if !self.tiles.is_empty() {
            self.tiles.clear();
            self.mark_all_dirty();
        }
    }

    pub fn take_dirty(&mut self) -> Vec<Rect> {
        std::mem::take(&mut self.dirty)
            .into_iter()
            .map(|(tile_x, tile_y)| self.tile_rect(tile_x, tile_y))
            .collect()
    }

    pub fn mark_all_dirty(&mut self) {
        for tile_y in 0..self.height.div_ceil(TILE_SIZE) {
            for tile_x in 0..self.width.div_ceil(TILE_SIZE) {
                self.dirty.insert((tile_x, tile_y));
            }
        }
    }

    pub fn mark_dirty(&mut self, rect: Rect) {
        let rect = rect.intersect(self.bounds());
        if rect.is_empty() {
            return;
        }
        let first_x = (rect.x.max(0) as u32) / TILE_SIZE;
        let first_y = (rect.y.max(0) as u32) / TILE_SIZE;
        let last_x = ((rect.right() - 1).max(0) as u32) / TILE_SIZE;
        let last_y = ((rect.bottom() - 1).max(0) as u32) / TILE_SIZE;
        for tile_y in first_y..=last_y {
            for tile_x in first_x..=last_x {
                self.dirty.insert((tile_x, tile_y));
            }
        }
    }

    pub fn to_straight_rgba(&self) -> Vec<u8> {
        let mut output = vec![0; self.width as usize * self.height as usize * 4];
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                let color = Color::from_premultiplied(self.pixel(x, y));
                let index = (y as usize * self.width as usize + x as usize) * 4;
                output[index..index + 4].copy_from_slice(&[color.r, color.g, color.b, color.a]);
            }
        }
        output
    }

    pub fn to_premultiplied_rgba(&self) -> Vec<u8> {
        let mut output = vec![0; self.width as usize * self.height as usize * 4];
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                let index = (y as usize * self.width as usize + x as usize) * 4;
                output[index..index + 4].copy_from_slice(&self.pixel(x, y));
            }
        }
        output
    }

    pub fn from_straight_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Self, String> {
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(format!(
                "RGBA buffer has {} bytes; expected {expected}",
                rgba.len()
            ));
        }
        let mut canvas = Self::new(width, height);
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let index = (y as usize * width as usize + x as usize) * 4;
                let color = Color::rgba(
                    rgba[index],
                    rgba[index + 1],
                    rgba[index + 2],
                    rgba[index + 3],
                );
                canvas.set_pixel(x, y, color.premultiplied());
            }
        }
        canvas.take_dirty();
        Ok(canvas)
    }

    pub fn from_premultiplied_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Self, String> {
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(format!(
                "RGBA buffer has {} bytes; expected {expected}",
                rgba.len()
            ));
        }
        let mut canvas = Self::new(width, height);
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let index = (y as usize * width as usize + x as usize) * 4;
                canvas.set_pixel(
                    x,
                    y,
                    [
                        rgba[index],
                        rgba[index + 1],
                        rgba[index + 2],
                        rgba[index + 3],
                    ],
                );
            }
        }
        canvas.take_dirty();
        Ok(canvas)
    }

    fn locate(x: u32, y: u32) -> (u32, u32, u32, u32) {
        (x / TILE_SIZE, y / TILE_SIZE, x % TILE_SIZE, y % TILE_SIZE)
    }

    fn tile_rect(&self, tile_x: u32, tile_y: u32) -> Rect {
        let x = tile_x * TILE_SIZE;
        let y = tile_y * TILE_SIZE;
        Rect::new(
            x as i32,
            y as i32,
            TILE_SIZE.min(self.width - x),
            TILE_SIZE.min(self.height - y),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_tiles_are_sparse_and_removed() {
        let mut canvas = Canvas::new(8192, 8192);
        assert_eq!(canvas.allocated_tiles(), 0);
        assert_eq!(canvas.memory_bytes(), size_of::<Canvas>());
        canvas.set_pixel(65, 65, Color::WHITE.premultiplied());
        assert_eq!(canvas.allocated_tiles(), 1);
        assert_eq!(canvas.pixel(65, 65), [255, 255, 255, 255]);
        canvas.set_pixel(65, 65, [0; 4]);
        assert_eq!(canvas.allocated_tiles(), 0);
    }

    #[test]
    fn dirty_tracking_is_per_tile_and_clipped() {
        let mut canvas = Canvas::new(65, 65);
        canvas.set_pixel(0, 0, [255, 0, 0, 255]);
        canvas.set_pixel(64, 64, [0, 255, 0, 255]);
        let dirty = canvas.take_dirty();
        assert_eq!(
            dirty,
            vec![Rect::new(0, 0, 64, 64), Rect::new(64, 64, 1, 1)]
        );
        assert!(canvas.take_dirty().is_empty());
    }

    #[test]
    fn straight_rgba_round_trip() {
        let mut canvas = Canvas::new(2, 1);
        canvas.set_pixel(0, 0, Color::rgba(200, 100, 50, 128).premultiplied());
        canvas.set_pixel(1, 0, Color::rgb(1, 2, 3).premultiplied());
        let bytes = canvas.to_straight_rgba();
        let decoded = Canvas::from_straight_rgba(2, 1, &bytes).unwrap();
        assert!(
            (Color::from_premultiplied(decoded.pixel(0, 0))
                .distance(Color::rgba(200, 100, 50, 128)))
                <= 3.0
        );
        assert_eq!(decoded.pixel(1, 0), [1, 2, 3, 255]);
    }

    #[test]
    fn normal_blend_and_erase_update_pixels() {
        let mut canvas = Canvas::new(1, 1);
        canvas.blend(0, 0, [255, 0, 0, 128], BlendMode::Normal, 1.0);
        assert_eq!(canvas.pixel(0, 0), [255, 0, 0, 128]);
        canvas.erase(0, 0, 0.5);
        assert_eq!(canvas.pixel(0, 0), [128, 0, 0, 64]);
    }
}
