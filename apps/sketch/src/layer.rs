use crate::blend::{blend_pixel, BlendMode};
use crate::canvas::Canvas;
use crate::geometry::Rect;

#[derive(Clone, Debug, PartialEq)]
pub enum LayerKind {
    Raster(Canvas),
    Group { layers: Vec<Layer>, expanded: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub locked: bool,
    pub alpha_lock: bool,
    pub clipping: bool,
    pub blend_mode: BlendMode,
    pub kind: LayerKind,
}

impl Layer {
    pub fn raster(id: u64, name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            id,
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: false,
            alpha_lock: false,
            clipping: false,
            blend_mode: BlendMode::Normal,
            kind: LayerKind::Raster(Canvas::new(width, height)),
        }
    }

    pub fn group(id: u64, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            visible: true,
            opacity: 1.0,
            locked: false,
            alpha_lock: false,
            clipping: false,
            blend_mode: BlendMode::Normal,
            kind: LayerKind::Group {
                layers: Vec::new(),
                expanded: true,
            },
        }
    }

    pub fn canvas(&self) -> Option<&Canvas> {
        match &self.kind {
            LayerKind::Raster(canvas) => Some(canvas),
            LayerKind::Group { .. } => None,
        }
    }

    pub fn canvas_mut(&mut self) -> Option<&mut Canvas> {
        match &mut self.kind {
            LayerKind::Raster(canvas) => Some(canvas),
            LayerKind::Group { .. } => None,
        }
    }

    pub fn is_group(&self) -> bool {
        matches!(self.kind, LayerKind::Group { .. })
    }

    pub fn memory_bytes(&self) -> usize {
        match &self.kind {
            LayerKind::Raster(canvas) => canvas.memory_bytes(),
            LayerKind::Group { layers, .. } => layers.iter().map(Self::memory_bytes).sum(),
        }
    }

    pub fn mark_all_dirty(&mut self) {
        match &mut self.kind {
            LayerKind::Raster(canvas) => canvas.mark_all_dirty(),
            LayerKind::Group { layers, .. } => {
                for layer in layers {
                    layer.mark_all_dirty();
                }
            }
        }
    }

    pub fn take_dirty(&mut self) -> Vec<Rect> {
        match &mut self.kind {
            LayerKind::Raster(canvas) => canvas.take_dirty(),
            LayerKind::Group { layers, .. } => {
                let mut dirty = Vec::new();
                for layer in layers {
                    dirty.extend(layer.take_dirty());
                }
                dirty
            }
        }
    }

    pub fn children(&self) -> Option<&[Layer]> {
        match &self.kind {
            LayerKind::Group { layers, .. } => Some(layers),
            LayerKind::Raster(_) => None,
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Layer>> {
        match &mut self.kind {
            LayerKind::Group { layers, .. } => Some(layers),
            LayerKind::Raster(_) => None,
        }
    }
}

pub(crate) fn composite_siblings(layers: &[Layer], x: i32, y: i32, initial: [u8; 4]) -> [u8; 4] {
    let mut output = initial;
    for layer in layers {
        if !layer.visible {
            continue;
        }
        let mut source = match &layer.kind {
            LayerKind::Raster(canvas) => canvas.pixel(x, y),
            LayerKind::Group { layers, .. } => composite_siblings(layers, x, y, [0; 4]),
        };
        if layer.clipping {
            source = multiply_alpha(source, f32::from(output[3]) / 255.0);
        }
        output = blend_pixel(output, source, layer.blend_mode, layer.opacity);
    }
    output
}

pub(crate) fn multiply_alpha(pixel: [u8; 4], factor: f32) -> [u8; 4] {
    let factor = factor.clamp(0.0, 1.0);
    [
        (f32::from(pixel[0]) * factor).round() as u8,
        (f32::from(pixel[1]) * factor).round() as u8,
        (f32::from(pixel[2]) * factor).round() as u8,
        (f32::from(pixel[3]) * factor).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    #[test]
    fn layer_opacity_and_visibility_composite() {
        let mut lower = Layer::raster(1, "lower", 1, 1);
        lower.canvas_mut().unwrap().fill(Color::rgb(0, 0, 255));
        let mut upper = Layer::raster(2, "upper", 1, 1);
        upper.canvas_mut().unwrap().fill(Color::rgb(255, 0, 0));
        upper.opacity = 0.5;
        let layers = vec![lower, upper];
        assert_eq!(
            composite_siblings(&layers, 0, 0, [0; 4]),
            [128, 0, 128, 255]
        );
        let mut hidden = layers.clone();
        hidden[1].visible = false;
        assert_eq!(composite_siblings(&hidden, 0, 0, [0; 4]), [0, 0, 255, 255]);
    }

    #[test]
    fn clipping_uses_the_composite_below() {
        let mut clipped = Layer::raster(1, "clipped", 1, 1);
        clipped.clipping = true;
        clipped.canvas_mut().unwrap().fill(Color::rgb(255, 0, 0));
        assert_eq!(composite_siblings(&[clipped.clone()], 0, 0, [0; 4]), [0; 4]);
        let mut lower = Layer::raster(2, "lower", 1, 1);
        lower.canvas_mut().unwrap().fill(Color::rgb(0, 0, 255));
        assert_eq!(
            composite_siblings(&[lower, clipped], 0, 0, [0; 4]),
            [255, 0, 0, 255]
        );
    }

    #[test]
    fn groups_composite_their_children_first() {
        let mut child = Layer::raster(1, "child", 1, 1);
        child.canvas_mut().unwrap().fill(Color::rgb(255, 0, 0));
        let mut group = Layer::group(2, "group");
        group.children_mut().unwrap().push(child);
        group.opacity = 0.5;
        let mut lower = Layer::raster(3, "lower", 1, 1);
        lower.canvas_mut().unwrap().fill(Color::rgb(0, 0, 255));
        assert_eq!(
            composite_siblings(&[lower, group], 0, 0, [0; 4]),
            [128, 0, 128, 255]
        );
    }
}
