//! Draws egui frames into a picture without a window or a GPU, for the pictures
//! and checks of the popup. Test builds only.
use eframe::egui::{self, epaint::ImageData, epaint::Primitive, Color32, TextureId};
use std::collections::HashMap;

#[derive(Default)]
pub struct Canvas {
    textures: HashMap<TextureId, egui::ColorImage>,
}

impl Canvas {
    /// Keeps the textures of a frame. Call for every frame, drawn or not.
    pub fn take(&mut self, output: &egui::FullOutput) {
        for (id, delta) in &output.textures_delta.set {
            let ImageData::Color(patch) = &delta.image;
            match delta.pos {
                None => {
                    self.textures.insert(*id, (**patch).clone());
                }
                Some([x, y]) => {
                    let image = self.textures.get_mut(id).expect("texture exists");
                    let width = image.size[0];
                    for row in 0..patch.size[1] {
                        let from = row * patch.size[0];
                        let to = (y + row) * width + x;
                        image.pixels[to..to + patch.size[0]]
                            .copy_from_slice(&patch.pixels[from..from + patch.size[0]]);
                    }
                }
            }
        }
    }

    pub fn draw(
        &self,
        context: &egui::Context,
        output: egui::FullOutput,
        size: (usize, usize),
    ) -> Vec<u8> {
        let (width, height) = size;
        let scale = output.pixels_per_point;
        let mut pixels = vec![[0.0_f32; 4]; width * height];
        for clipped in context.tessellate(output.shapes, scale) {
            let Primitive::Mesh(mesh) = clipped.primitive else {
                continue;
            };
            let texture = &self.textures[&mesh.texture_id];
            let clip = clipped.clip_rect;
            for triangle in mesh.indices.chunks_exact(3) {
                let v: [_; 3] = std::array::from_fn(|i| mesh.vertices[triangle[i] as usize]);
                let p: [(f32, f32); 3] =
                    std::array::from_fn(|i| (v[i].pos.x * scale, v[i].pos.y * scale));
                let area = edge(p[0], p[1], p[2]);
                if area == 0.0 {
                    continue;
                }
                let span = |a: f32, b: f32, c: f32, low: f32, high: f32, limit: usize| {
                    let from = a.min(b).min(c).max(low * scale).max(0.0).floor() as usize;
                    let to = a.max(b).max(c).min(high * scale).min(limit as f32).ceil() as usize;
                    from..to.min(limit)
                };
                for y in span(p[0].1, p[1].1, p[2].1, clip.min.y, clip.max.y, height) {
                    for x in span(p[0].0, p[1].0, p[2].0, clip.min.x, clip.max.x, width) {
                        let at = (x as f32 + 0.5, y as f32 + 0.5);
                        let w = [
                            edge(p[1], p[2], at) / area,
                            edge(p[2], p[0], at) / area,
                            edge(p[0], p[1], at) / area,
                        ];
                        // Half open, so a shared edge is drawn once.
                        if !(0..3)
                            .all(|i| w[i] > 0.0 || (w[i] == 0.0 && top_left(p, (i + 1) % 3, area)))
                        {
                            continue;
                        }
                        let mix =
                            |f: &dyn Fn(usize) -> f32| w[0] * f(0) + w[1] * f(1) + w[2] * f(2);
                        let texel = sample(texture, mix(&|i| v[i].uv.x), mix(&|i| v[i].uv.y));
                        let source: [f32; 4] = std::array::from_fn(|c| {
                            mix(&|i| f32::from(v[i].color.to_array()[c])) * texel[c] / 255.0
                        });
                        let target = &mut pixels[y * width + x];
                        let keep = 1.0 - source[3] / 255.0;
                        for c in 0..4 {
                            target[c] = source[c] + target[c] * keep;
                        }
                    }
                }
            }
        }
        pixels
            .into_iter()
            .flat_map(|p| {
                let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
                [byte(p[0]), byte(p[1]), byte(p[2]), 255]
            })
            .collect()
    }
}

fn edge(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn top_left(p: [(f32, f32); 3], from: usize, area: f32) -> bool {
    let (a, b) = (p[from], p[(from + 1) % 3]);
    let (dx, dy) = if area > 0.0 {
        (b.0 - a.0, b.1 - a.1)
    } else {
        (a.0 - b.0, a.1 - b.1)
    };
    dy < 0.0 || (dy == 0.0 && dx > 0.0)
}

fn sample(image: &egui::ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [width, height] = image.size;
    let (x, y) = (u * width as f32 - 0.5, v * height as f32 - 0.5);
    let (left, top) = (x.floor(), y.floor());
    let (fx, fy) = (x - left, y - top);
    let texel = |x: f32, y: f32| -> Color32 {
        let x = (x.max(0.0) as usize).min(width - 1);
        let y = (y.max(0.0) as usize).min(height - 1);
        image.pixels[y * width + x]
    };
    let corners = [
        (texel(left, top), (1.0 - fx) * (1.0 - fy)),
        (texel(left + 1.0, top), fx * (1.0 - fy)),
        (texel(left, top + 1.0), (1.0 - fx) * fy),
        (texel(left + 1.0, top + 1.0), fx * fy),
    ];
    std::array::from_fn(|c| {
        corners
            .iter()
            .map(|(color, weight)| f32::from(color.to_array()[c]) * weight)
            .sum()
    })
}
