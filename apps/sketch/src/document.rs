use crate::blend::{blend_pixel, BlendMode};
use crate::brush::Dab;
use crate::canvas::{Canvas, MAX_CANVAS_DIMENSION};
use crate::color::Color;
use crate::geometry::Rect;
use crate::history::History;
use crate::layer::{composite_siblings, multiply_alpha, Layer, LayerKind};
use crate::selection::Selection;
use std::error::Error;
use std::fmt;
use std::mem::size_of;

pub const DEFAULT_MEMORY_CAP: usize = 1024 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct DocumentError(pub String);

impl fmt::Display for DocumentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for DocumentError {}

impl From<String> for DocumentError {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for DocumentError {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DocumentData {
    width: u32,
    height: u32,
    pub(crate) layers: Vec<Layer>,
    next_id: u64,
    active_layer: u64,
}

impl DocumentData {
    pub(crate) fn memory_bytes(&self) -> usize {
        size_of::<Self>().saturating_add(self.layers.iter().map(Layer::memory_bytes).sum::<usize>())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaintContext {
    layer_id: u64,
}

impl PaintContext {
    pub fn layer_id(self) -> u64 {
        self.layer_id
    }
}

#[derive(Clone, Debug)]
pub struct DocumentAction {
    before: DocumentData,
}

#[derive(Debug)]
pub struct Document {
    pub(crate) data: DocumentData,
    pub(crate) selection: Option<Selection>,
    pub(crate) history: History,
    memory_cap: usize,
    revision: u64,
    saved_revision: u64,
}

impl Document {
    pub fn new(width: u32, height: u32) -> Result<Self, DocumentError> {
        Self::with_memory_cap(width, height, DEFAULT_MEMORY_CAP)
    }

    pub fn with_memory_cap(
        width: u32,
        height: u32,
        memory_cap: usize,
    ) -> Result<Self, DocumentError> {
        validate_dimensions(width, height)?;
        let layer = Layer::raster(1, "Layer 1", width, height);
        let data = DocumentData {
            width,
            height,
            layers: vec![layer],
            next_id: 2,
            active_layer: 1,
        };
        let document = Self {
            data,
            selection: None,
            history: History::default(),
            memory_cap,
            revision: 0,
            saved_revision: 0,
        };
        if document.base_memory_bytes() > memory_cap {
            return Err(DocumentError(
                "memory cap is too small for the document".to_owned(),
            ));
        }
        Ok(document)
    }

    pub(crate) fn from_parts(
        width: u32,
        height: u32,
        layers: Vec<Layer>,
        active_layer: Option<u64>,
        memory_cap: usize,
    ) -> Result<Self, DocumentError> {
        validate_dimensions(width, height)?;
        if layers.is_empty() {
            return Err(DocumentError("OpenRaster stack has no layers".to_owned()));
        }
        let next_id = layers
            .iter()
            .map(maximum_id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let active_layer = active_layer
            .filter(|id| find_layer(&layers, *id).is_some())
            .or_else(|| layers.last().map(|layer| layer.id))
            .ok_or_else(|| DocumentError("OpenRaster stack has no active layer".to_owned()))?;
        let document = Self {
            data: DocumentData {
                width,
                height,
                layers,
                next_id,
                active_layer,
            },
            selection: None,
            history: History::default(),
            memory_cap,
            revision: 0,
            saved_revision: 0,
        };
        if document.base_memory_bytes() > memory_cap {
            return Err(DocumentError(
                "image and sparse tiles exceed the configured memory cap".to_owned(),
            ));
        }
        Ok(document)
    }

    pub fn width(&self) -> u32 {
        self.data.width
    }

    pub fn height(&self) -> u32 {
        self.data.height
    }

    pub fn layers(&self) -> &[Layer] {
        &self.data.layers
    }

    pub fn layer_count(&self) -> usize {
        fn count(layers: &[Layer]) -> usize {
            layers
                .iter()
                .map(|layer| match &layer.kind {
                    LayerKind::Raster(_) => 1,
                    LayerKind::Group { layers, .. } => 1 + count(layers),
                })
                .sum()
        }
        count(&self.data.layers)
    }

    pub fn active_layer_id(&self) -> u64 {
        self.data.active_layer
    }

    pub fn active_layer(&self) -> Option<&Layer> {
        self.find_layer(self.data.active_layer)
    }

    pub fn set_active_layer(&mut self, id: u64) -> Result<(), DocumentError> {
        if find_layer(&self.data.layers, id).is_none() {
            return Err(DocumentError(format!("layer {id} does not exist")));
        }
        self.data.active_layer = id;
        Ok(())
    }

    pub fn find_layer(&self, id: u64) -> Option<&Layer> {
        find_layer(&self.data.layers, id)
    }

    pub fn add_layer(&mut self, name: &str) -> u64 {
        let id = self.allocate_id();
        self.data
            .layers
            .push(Layer::raster(id, name, self.data.width, self.data.height));
        self.data.active_layer = id;
        id
    }

    pub fn add_group(&mut self, name: &str) -> u64 {
        let id = self.allocate_id();
        self.data.layers.push(Layer::group(id, name));
        self.data.active_layer = id;
        id
    }

    pub fn add_layer_to(&mut self, group_id: u64, name: &str) -> Result<u64, DocumentError> {
        let id = self.allocate_id();
        let layer = Layer::raster(id, name, self.data.width, self.data.height);
        let group = find_layer_mut(&mut self.data.layers, group_id)
            .ok_or_else(|| DocumentError(format!("group {group_id} does not exist")))?;
        match &mut group.kind {
            LayerKind::Group { layers, .. } => layers.push(layer),
            LayerKind::Raster(_) => {
                return Err(DocumentError(
                    "layers can only be added to root or one-level groups".to_owned(),
                ))
            }
        }
        self.data.active_layer = id;
        Ok(id)
    }

    pub fn delete_layer(&mut self, id: u64) -> Result<(), DocumentError> {
        if !delete_in(&mut self.data.layers, id) {
            return Err(DocumentError(format!("layer {id} does not exist")));
        }
        if find_layer(&self.data.layers, self.data.active_layer).is_none() {
            self.data.active_layer = self.data.layers.last().map_or(0, |layer| layer.id);
        }
        if self.data.layers.is_empty() {
            let new_id = self.allocate_id();
            self.data.layers.push(Layer::raster(
                new_id,
                "Layer 1",
                self.data.width,
                self.data.height,
            ));
            self.data.active_layer = new_id;
        }
        Ok(())
    }

    pub fn duplicate_layer(&mut self, id: u64) -> Result<u64, DocumentError> {
        let mut next_id = self.data.next_id;
        let duplicated = duplicate_in(&mut self.data.layers, id, &mut next_id)
            .ok_or_else(|| DocumentError(format!("layer {id} does not exist")))?;
        self.data.next_id = next_id;
        self.data.active_layer = duplicated;
        Ok(duplicated)
    }

    pub fn rename_layer(&mut self, id: u64, name: &str) -> Result<(), DocumentError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 128 {
            return Err(DocumentError(
                "layer names must contain 1 to 128 characters".to_owned(),
            ));
        }
        let layer = find_layer_mut(&mut self.data.layers, id)
            .ok_or_else(|| DocumentError(format!("layer {id} does not exist")))?;
        layer.name = name.to_owned();
        Ok(())
    }

    pub fn reorder_layer(&mut self, id: u64, new_index: usize) -> Result<(), DocumentError> {
        let (parent, old_index) = locate(&self.data.layers, id, None)
            .ok_or_else(|| DocumentError(format!("layer {id} does not exist")))?;
        let siblings = siblings_mut(&mut self.data.layers, parent)
            .ok_or_else(|| DocumentError("layer parent does not exist".to_owned()))?;
        let new_index = new_index.min(siblings.len().saturating_sub(1));
        let layer = siblings.remove(old_index);
        siblings.insert(new_index, layer);
        Ok(())
    }

    pub fn reorder_layer_relative(&mut self, id: u64, delta: i32) -> Result<(), DocumentError> {
        let (parent, old_index) = locate(&self.data.layers, id, None)
            .ok_or_else(|| DocumentError(format!("layer {id} does not exist")))?;
        let length =
            siblings_mut(&mut self.data.layers, parent).map_or(0, |siblings| siblings.len());
        let new_index =
            (old_index as i32 + delta).clamp(0, length.saturating_sub(1) as i32) as usize;
        self.reorder_layer(id, new_index)
    }

    pub fn set_layer_visible(&mut self, id: u64, visible: bool) -> Result<(), DocumentError> {
        self.update_layer(id, |layer| layer.visible = visible)
    }

    pub fn set_layer_opacity(&mut self, id: u64, opacity: f32) -> Result<(), DocumentError> {
        if !opacity.is_finite() {
            return Err(DocumentError("layer opacity must be finite".to_owned()));
        }
        self.update_layer(id, |layer| layer.opacity = opacity.clamp(0.0, 1.0))
    }

    pub fn set_layer_locked(&mut self, id: u64, locked: bool) -> Result<(), DocumentError> {
        self.update_layer(id, |layer| layer.locked = locked)
    }

    pub fn set_layer_alpha_lock(&mut self, id: u64, locked: bool) -> Result<(), DocumentError> {
        self.update_layer(id, |layer| layer.alpha_lock = locked)
    }

    pub fn set_layer_clipping(&mut self, id: u64, clipping: bool) -> Result<(), DocumentError> {
        self.update_layer(id, |layer| layer.clipping = clipping)
    }

    pub fn set_layer_blend_mode(&mut self, id: u64, mode: BlendMode) -> Result<(), DocumentError> {
        self.update_layer(id, |layer| layer.blend_mode = mode)
    }

    pub fn set_group_expanded(&mut self, id: u64, expanded: bool) -> Result<(), DocumentError> {
        let layer = find_layer_mut(&mut self.data.layers, id)
            .ok_or_else(|| DocumentError(format!("layer {id} does not exist")))?;
        match &mut layer.kind {
            LayerKind::Group {
                expanded: current, ..
            } => *current = expanded,
            LayerKind::Raster(_) => return Err(DocumentError("layer is not a group".to_owned())),
        }
        Ok(())
    }

    pub fn merge_down(&mut self, id: u64) -> Result<u64, DocumentError> {
        let (parent, index) = locate(&self.data.layers, id, None)
            .ok_or_else(|| DocumentError(format!("layer {id} does not exist")))?;
        if index == 0 {
            return Err(DocumentError(
                "there is no layer below to merge into".to_owned(),
            ));
        }
        let width = self.data.width;
        let height = self.data.height;
        let siblings = siblings_mut(&mut self.data.layers, parent)
            .ok_or_else(|| DocumentError("layer parent does not exist".to_owned()))?;
        let (below_slice, above_slice) = siblings.split_at_mut(index);
        let below = &mut below_slice[index - 1];
        let above = &mut above_slice[0];
        rasterize_content(below, width, height);
        rasterize_content(above, width, height);
        let above_canvas = above
            .canvas()
            .cloned()
            .ok_or_else(|| DocumentError("above layer is not raster".to_owned()))?;
        let above_mode = above.blend_mode;
        let above_opacity = above.opacity;
        let above_clipping = above.clipping;
        let below_canvas = below
            .canvas_mut()
            .ok_or_else(|| DocumentError("below layer is not raster".to_owned()))?;
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let backdrop = below_canvas.pixel(x, y);
                let mut source = above_canvas.pixel(x, y);
                if above_clipping {
                    source = multiply_alpha(source, f32::from(backdrop[3]) / 255.0);
                }
                let blended = blend_pixel(backdrop, source, above_mode, above_opacity);
                below_canvas.set_pixel(x, y, blended);
            }
        }
        let below_id = below.id;
        siblings.remove(index);
        self.data.active_layer = below_id;
        Ok(below_id)
    }

    pub fn flatten(&mut self) -> u64 {
        let canvas = self.composite();
        let id = self.allocate_id();
        let mut layer = Layer::raster(id, "Flattened", self.data.width, self.data.height);
        layer.kind = LayerKind::Raster(canvas);
        self.data.layers.clear();
        self.data.layers.push(layer);
        self.data.active_layer = id;
        self.selection = None;
        id
    }

    pub fn composite(&self) -> Canvas {
        self.composite_region(Rect::canvas_bounds(self.width(), self.height()))
    }

    pub fn composite_region(&self, rect: Rect) -> Canvas {
        let mut output = Canvas::new(self.width(), self.height());
        let rect = rect.intersect(output.bounds());
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                output.set_pixel(x, y, composite_siblings(&self.data.layers, x, y, [0; 4]));
            }
        }
        output.take_dirty();
        output
    }

    pub fn take_dirty(&mut self) -> Vec<Rect> {
        let mut output = Vec::new();
        take_dirty_in(&mut self.data.layers, &mut output);
        output
    }

    pub fn mark_all_dirty(&mut self) {
        for layer in &mut self.data.layers {
            layer.mark_all_dirty();
        }
    }

    pub fn begin_action(&self) -> DocumentAction {
        DocumentAction {
            before: self.data.clone(),
        }
    }

    pub fn commit_action(
        &mut self,
        action: DocumentAction,
        label: &str,
    ) -> Result<bool, DocumentError> {
        let before = action.before;
        if self.data == before {
            return Ok(false);
        }
        let base_bytes = self.base_memory_bytes();
        if base_bytes > self.memory_cap {
            self.data = before;
            self.mark_all_dirty();
            return Err(DocumentError(
                "operation exceeds the canvas memory cap; change was rolled back".to_owned(),
            ));
        }
        let after = self.data.clone();
        self.history
            .push(label, before, after, base_bytes, self.memory_cap);
        self.revision = self.revision.saturating_add(1);
        Ok(true)
    }

    pub fn cancel_action(&mut self, action: DocumentAction) {
        self.data = action.before;
        self.mark_all_dirty();
    }

    pub fn perform<T>(
        &mut self,
        label: &str,
        operation: impl FnOnce(&mut Self) -> Result<T, DocumentError>,
    ) -> Result<T, DocumentError> {
        let action = self.begin_action();
        match operation(self) {
            Ok(value) => {
                self.commit_action(action, label)?;
                Ok(value)
            }
            Err(error) => {
                self.cancel_action(action);
                Err(error)
            }
        }
    }

    pub fn undo(&mut self) -> Option<String> {
        let label = self.history.undo(&mut self.data)?;
        self.revision = self.revision.saturating_add(1);
        self.mark_all_dirty();
        Some(label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let label = self.history.redo(&mut self.data)?;
        self.revision = self.revision.saturating_add(1);
        self.mark_all_dirty();
        Some(label)
    }

    pub fn history_count(&self) -> usize {
        self.history.len()
    }

    pub fn redo_count(&self) -> usize {
        self.history.redo_len()
    }

    pub fn history_labels(&self) -> impl Iterator<Item = &str> {
        self.history.labels()
    }

    pub fn history_bytes(&self) -> usize {
        self.history.bytes()
    }

    pub fn memory_bytes(&self) -> usize {
        self.base_memory_bytes()
            .saturating_add(self.history.bytes())
    }

    pub fn memory_cap(&self) -> usize {
        self.memory_cap
    }

    pub fn set_memory_cap(&mut self, cap: usize) -> Result<usize, DocumentError> {
        let base = self.base_memory_bytes();
        if base > cap {
            return Err(DocumentError(
                "memory cap is below the current canvas and selection size".to_owned(),
            ));
        }
        self.memory_cap = cap;
        Ok(self.history.evict(base, cap))
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_changed(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
    }

    pub fn begin_paint(&self) -> Result<PaintContext, DocumentError> {
        let layer = self
            .active_layer()
            .ok_or_else(|| DocumentError("there is no active layer".to_owned()))?;
        if layer.locked {
            return Err(DocumentError("the active layer is locked".to_owned()));
        }
        if layer.canvas().is_none() {
            return Err(DocumentError(
                "select a raster layer before painting".to_owned(),
            ));
        }
        Ok(PaintContext { layer_id: layer.id })
    }

    pub fn paint_dab(
        &mut self,
        context: &PaintContext,
        dab: &Dab,
        color: Color,
        erase: bool,
    ) -> Result<bool, DocumentError> {
        let selection = self.selection.as_ref();
        let layer = find_layer_mut(&mut self.data.layers, context.layer_id)
            .ok_or_else(|| DocumentError("the stroke layer no longer exists".to_owned()))?;
        if layer.locked {
            return Err(DocumentError("the stroke layer is locked".to_owned()));
        }
        let alpha_lock = layer.alpha_lock;
        let canvas = layer
            .canvas_mut()
            .ok_or_else(|| DocumentError("the stroke layer is not raster".to_owned()))?;
        let minimum_x = (dab.centre.x - f64::from(dab.radius) - 1.0).floor() as i32;
        let maximum_x = (dab.centre.x + f64::from(dab.radius) + 1.0).ceil() as i32;
        let minimum_y = (dab.centre.y - f64::from(dab.radius) - 1.0).floor() as i32;
        let maximum_y = (dab.centre.y + f64::from(dab.radius) + 1.0).ceil() as i32;
        let mut changed = false;
        for y in minimum_y..=maximum_y {
            for x in minimum_x..=maximum_x {
                let coverage = dab.coverage(x, y);
                if coverage <= 0.0 {
                    continue;
                }
                let mask = selection.map_or(1.0, |selection| selection.alpha(x, y));
                let alpha = coverage * dab.opacity * dab.flow * mask;
                if alpha <= 0.0 {
                    continue;
                }
                if erase {
                    changed |= canvas.erase(x, y, alpha);
                } else {
                    let alpha_byte = (f32::from(color.a) * alpha).round().clamp(0.0, 255.0) as u8;
                    let source = Color::rgba(color.r, color.g, color.b, alpha_byte).premultiplied();
                    changed |= blend_paint_pixel(canvas, x, y, source, alpha_lock);
                }
            }
        }
        Ok(changed)
    }

    pub(crate) fn paint_premultiplied(
        &mut self,
        context: &PaintContext,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<bool, DocumentError> {
        if width != self.width()
            || height != self.height()
            || rgba.len() != width as usize * height as usize * 4
        {
            return Err(DocumentError(
                "shape buffer dimensions do not match the canvas".to_owned(),
            ));
        }
        let selection = self.selection.as_ref();
        let layer = find_layer_mut(&mut self.data.layers, context.layer_id)
            .ok_or_else(|| DocumentError("the stroke layer no longer exists".to_owned()))?;
        if layer.locked {
            return Err(DocumentError("the stroke layer is locked".to_owned()));
        }
        let alpha_lock = layer.alpha_lock;
        let canvas = layer
            .canvas_mut()
            .ok_or_else(|| DocumentError("the stroke layer is not raster".to_owned()))?;
        let mut changed = false;
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let index = (y as usize * width as usize + x as usize) * 4;
                let mut source = [
                    rgba[index],
                    rgba[index + 1],
                    rgba[index + 2],
                    rgba[index + 3],
                ];
                if source[3] == 0 {
                    continue;
                }
                if let Some(selection) = selection {
                    source = multiply_alpha(source, selection.alpha(x, y));
                }
                changed |= blend_paint_pixel(canvas, x, y, source, alpha_lock);
            }
        }
        Ok(changed)
    }

    pub(crate) fn base_memory_bytes(&self) -> usize {
        self.data
            .memory_bytes()
            .saturating_add(self.selection.as_ref().map_or(0, Selection::memory_bytes))
    }

    fn update_layer(
        &mut self,
        id: u64,
        update: impl FnOnce(&mut Layer),
    ) -> Result<(), DocumentError> {
        let layer = find_layer_mut(&mut self.data.layers, id)
            .ok_or_else(|| DocumentError(format!("layer {id} does not exist")))?;
        update(layer);
        Ok(())
    }

    fn allocate_id(&mut self) -> u64 {
        let id = self.data.next_id;
        self.data.next_id = self.data.next_id.saturating_add(1);
        id
    }
}

pub(crate) fn blend_paint_pixel(
    canvas: &mut Canvas,
    x: i32,
    y: i32,
    source: [u8; 4],
    alpha_lock: bool,
) -> bool {
    let destination = canvas.pixel(x, y);
    if !alpha_lock {
        return canvas.blend(x, y, source, BlendMode::Normal, 1.0);
    }
    if destination[3] == 0 || source[3] == 0 {
        return false;
    }
    let blended = blend_pixel(destination, source, BlendMode::Normal, 1.0);
    let alpha = destination[3];
    let factor = f32::from(alpha) / f32::from(blended[3]);
    canvas.set_pixel(
        x,
        y,
        [
            (f32::from(blended[0]) * factor).round() as u8,
            (f32::from(blended[1]) * factor).round() as u8,
            (f32::from(blended[2]) * factor).round() as u8,
            alpha,
        ],
    )
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), DocumentError> {
    if width == 0 || height == 0 || width > MAX_CANVAS_DIMENSION || height > MAX_CANVAS_DIMENSION {
        return Err(DocumentError(
            "canvas dimensions must be between 1 and 8192 pixels".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn find_layer(layers: &[Layer], id: u64) -> Option<&Layer> {
    for layer in layers {
        if layer.id == id {
            return Some(layer);
        }
        if let LayerKind::Group { layers, .. } = &layer.kind {
            if let Some(found) = find_layer(layers, id) {
                return Some(found);
            }
        }
    }
    None
}

pub(crate) fn find_layer_mut(layers: &mut [Layer], id: u64) -> Option<&mut Layer> {
    for layer in layers {
        if layer.id == id {
            return Some(layer);
        }
        if let LayerKind::Group { layers, .. } = &mut layer.kind {
            if let Some(found) = find_layer_mut(layers, id) {
                return Some(found);
            }
        }
    }
    None
}

fn maximum_id(layer: &Layer) -> u64 {
    match &layer.kind {
        LayerKind::Raster(_) => layer.id,
        LayerKind::Group { layers, .. } => layers
            .iter()
            .map(maximum_id)
            .max()
            .unwrap_or(layer.id)
            .max(layer.id),
    }
}

fn locate(layers: &[Layer], id: u64, parent: Option<u64>) -> Option<(Option<u64>, usize)> {
    for (index, layer) in layers.iter().enumerate() {
        if layer.id == id {
            return Some((parent, index));
        }
        if let LayerKind::Group { layers, .. } = &layer.kind {
            if let Some(found) = locate(layers, id, Some(layer.id)) {
                return Some(found);
            }
        }
    }
    None
}

fn siblings_mut(layers: &mut Vec<Layer>, parent: Option<u64>) -> Option<&mut Vec<Layer>> {
    match parent {
        None => Some(layers),
        Some(id) => match &mut find_layer_mut(layers, id)?.kind {
            LayerKind::Group { layers, .. } => Some(layers),
            LayerKind::Raster(_) => None,
        },
    }
}

fn delete_in(layers: &mut Vec<Layer>, id: u64) -> bool {
    if let Some(index) = layers.iter().position(|layer| layer.id == id) {
        layers.remove(index);
        return true;
    }
    for layer in layers {
        if let LayerKind::Group { layers, .. } = &mut layer.kind {
            if delete_in(layers, id) {
                return true;
            }
        }
    }
    false
}

fn duplicate_in(layers: &mut Vec<Layer>, id: u64, next_id: &mut u64) -> Option<u64> {
    if let Some(index) = layers.iter().position(|layer| layer.id == id) {
        let mut duplicate = layers[index].clone();
        refresh_ids(&mut duplicate, next_id);
        let duplicated = duplicate.id;
        layers.insert(index + 1, duplicate);
        return Some(duplicated);
    }
    for layer in layers {
        if let LayerKind::Group { layers, .. } = &mut layer.kind {
            if let Some(duplicated) = duplicate_in(layers, id, next_id) {
                return Some(duplicated);
            }
        }
    }
    None
}

fn refresh_ids(layer: &mut Layer, next_id: &mut u64) {
    layer.id = *next_id;
    *next_id = next_id.saturating_add(1);
    if let LayerKind::Group { layers, .. } = &mut layer.kind {
        for child in layers {
            refresh_ids(child, next_id);
        }
    }
}

fn rasterize_content(layer: &mut Layer, width: u32, height: u32) {
    let LayerKind::Group { layers, .. } = &layer.kind else {
        return;
    };
    let mut canvas = Canvas::new(width, height);
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            canvas.set_pixel(x, y, composite_siblings(layers, x, y, [0; 4]));
        }
    }
    canvas.take_dirty();
    layer.kind = LayerKind::Raster(canvas);
}

fn take_dirty_in(layers: &mut [Layer], output: &mut Vec<Rect>) {
    for layer in layers {
        for rect in layer.take_dirty() {
            if !output.contains(&rect) {
                output.push(rect);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BrushTip, Dab};

    fn dab(x: f64, y: f64) -> Dab {
        Dab {
            centre: crate::Point::new(x, y),
            radius: 2.0,
            hardness: 1.0,
            opacity: 1.0,
            flow: 1.0,
            tip: BrushTip::Round,
            wet_edges: false,
        }
    }

    #[test]
    fn layer_crud_groups_merge_and_flatten() {
        let mut document = Document::new(2, 2).unwrap();
        let first = document.active_layer_id();
        document.active_layer_mut_for_test(|canvas| canvas.fill(Color::rgb(0, 0, 255)));
        let second = document.add_layer("second");
        document.active_layer_mut_for_test(|canvas| canvas.fill(Color::rgb(255, 0, 0)));
        document.set_layer_opacity(second, 0.5).unwrap();
        assert_eq!(document.composite().pixel(0, 0), [128, 0, 128, 255]);
        let duplicate = document.duplicate_layer(second).unwrap();
        assert_ne!(duplicate, second);
        document.reorder_layer(duplicate, 0).unwrap();
        document.delete_layer(duplicate).unwrap();
        let group = document.add_group("group");
        let child = document.add_layer_to(group, "child").unwrap();
        assert!(document.add_layer_to(child, "nested").is_err());
        assert!(document.find_layer(child).unwrap().canvas().is_some());
        document.set_active_layer(second).unwrap();
        let merged = document.merge_down(second).unwrap();
        assert_eq!(merged, first);
        document.flatten();
        assert_eq!(document.layers().len(), 1);
    }

    #[test]
    fn alpha_lock_clips_paint_to_existing_alpha() {
        let mut document = Document::new(3, 1).unwrap();
        let context = document.begin_paint().unwrap();
        document.active_layer_mut_for_test(|canvas| {
            canvas.set_pixel(0, 0, [255, 255, 255, 128]);
        });
        document
            .set_layer_alpha_lock(context.layer_id(), true)
            .unwrap();
        document
            .paint_dab(&context, &dab(1.0, 0.0), Color::rgb(255, 0, 0), false)
            .unwrap();
        assert_eq!(
            document
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(1, 0),
            [0; 4]
        );
        assert_eq!(
            document
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(0, 0),
            [128, 0, 0, 128]
        );
    }

    #[test]
    fn undo_redo_round_trip_restores_tiles_and_properties() {
        let mut document = Document::new(64, 64).unwrap();
        document
            .perform("paint", |document| {
                let context = document.begin_paint()?;
                document.paint_dab(&context, &dab(10.0, 10.0), Color::rgb(255, 0, 0), false)?;
                document.set_layer_opacity(context.layer_id(), 0.5)
            })
            .unwrap();
        let painted = document
            .active_layer()
            .unwrap()
            .canvas()
            .unwrap()
            .pixel(10, 10);
        assert_ne!(painted, [0; 4]);
        assert_eq!(document.history_count(), 1);
        assert_eq!(document.undo().as_deref(), Some("paint"));
        assert_eq!(
            document
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(10, 10),
            [0; 4]
        );
        assert_eq!(document.active_layer().unwrap().opacity, 1.0);
        assert_eq!(document.redo_count(), 1);
        assert_eq!(document.redo().as_deref(), Some("paint"));
        assert_eq!(
            document
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(10, 10),
            painted
        );
        assert_eq!(document.active_layer().unwrap().opacity, 0.5);
    }

    #[test]
    fn memory_cap_evicts_oldest_history_and_rolls_back_overflow() {
        let mut document = Document::with_memory_cap(64, 64, 70_000).unwrap();
        for index in 0..3 {
            document
                .perform("dab", |document| {
                    let context = document.begin_paint()?;
                    document.paint_dab(
                        &context,
                        &dab(10.0 + f64::from(index) * 4.0, 10.0),
                        Color::rgb(255, 0, 0),
                        false,
                    )?;
                    Ok(())
                })
                .unwrap();
        }
        assert!(document.history_count() < 3);
        assert!(document.memory_bytes() <= document.memory_cap());
        let mut tiny = Document::with_memory_cap(64, 64, 10_000).unwrap();
        let result = tiny.perform("too large", |document| {
            let context = document.begin_paint()?;
            document.paint_dab(&context, &dab(10.0, 10.0), Color::WHITE, false)?;
            Ok(())
        });
        assert!(result.is_err());
        assert!(tiny.active_layer().unwrap().canvas().unwrap().is_empty());
    }

    #[test]
    fn composite_region_only_allocates_requested_tiles() {
        let mut document = Document::new(128, 128).unwrap();
        document.active_layer_mut_for_test(|canvas| canvas.fill(Color::WHITE));
        let region = document.composite_region(Rect::new(0, 0, 64, 64));
        assert_eq!(region.allocated_tiles(), 1);
        assert_eq!(region.pixel(0, 0), [255, 255, 255, 255]);
        assert_eq!(region.pixel(65, 65), [0; 4]);
    }

    impl Document {
        fn active_layer_mut_for_test(&mut self, operation: impl FnOnce(&mut Canvas)) {
            let id = self.active_layer_id();
            operation(
                find_layer_mut(&mut self.data.layers, id)
                    .unwrap()
                    .canvas_mut()
                    .unwrap(),
            );
        }
    }
}
