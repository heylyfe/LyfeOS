mod xml;

use super::{encode_png, temporary_path, FileError, MAX_FILE_BYTES};
use crate::document::Document;
use crate::files::png::decode_png;
use crate::{BlendMode, Canvas, Layer, LayerKind};
use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::Path;
use xml::XmlNode;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub fn save_ora(document: &Document, path: &Path) -> Result<(), FileError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = temporary_path(path);
    let result = (|| {
        let file = File::create(&temporary)?;
        write_ora(document, file)?;
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

pub fn load_ora(path: &Path, memory_cap: usize) -> Result<Document, FileError> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err(FileError("OpenRaster file exceeds 300 MiB".to_owned()));
    }
    let mut archive = ZipArchive::new(file)?;
    if archive.len() > 10_000 {
        return Err(FileError(
            "OpenRaster archive exceeds 10000 entries".to_owned(),
        ));
    }
    let mimetype = read_entry(&mut archive, "mimetype", 64)?;
    if mimetype != b"image/openraster" {
        return Err(FileError("archive is not an OpenRaster image".to_owned()));
    }
    let stack_bytes = read_entry(&mut archive, "stack.xml", 1024 * 1024)?;
    let stack_text = std::str::from_utf8(&stack_bytes)
        .map_err(|error| FileError(format!("stack.xml is not UTF-8: {error}")))?;
    let document_node = xml::parse(stack_text)?;
    let image = document_node
        .children
        .iter()
        .find(|node| node.name == "image")
        .ok_or_else(|| FileError("stack.xml has no image element".to_owned()))?;
    let width =
        parse_attribute(image, "w")?.ok_or_else(|| FileError("image has no width".to_owned()))?;
    let height =
        parse_attribute(image, "h")?.ok_or_else(|| FileError("image has no height".to_owned()))?;
    let stack = image
        .children
        .iter()
        .find(|node| node.name == "stack")
        .ok_or_else(|| FileError("image has no root stack".to_owned()))?;
    let mut next_id = 1;
    let mut active = None;
    let mut remaining_memory = memory_cap;
    let layers = load_children(
        stack,
        &mut archive,
        width,
        height,
        &mut next_id,
        &mut active,
        &mut remaining_memory,
    )?;
    Document::from_parts(width, height, layers, active, memory_cap).map_err(FileError::from)
}

fn write_ora(document: &Document, file: File) -> Result<(), FileError> {
    let mut archive = ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    archive.start_file("mimetype", stored)?;
    archive.write_all(b"image/openraster")?;
    let mut body = String::new();
    for layer in document.layers() {
        write_layer(
            &mut archive,
            layer,
            document.active_layer_id(),
            deflated,
            &mut body,
            2,
        )?;
    }
    let stack = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<image version=\"0.0.1\" w=\"{}\" h=\"{}\" name=\"Sketch\" xmlns:sketch=\"https://lyfeos.local/sketch/1\">\n  <stack name=\"root\" isolation=\"isolate\">\n{}  </stack>\n</image>\n",
        document.width(),
        document.height(),
        body
    );
    archive.start_file("stack.xml", deflated)?;
    archive.write_all(stack.as_bytes())?;
    archive.start_file("mergedimage.png", deflated)?;
    archive.write_all(&encode_png(&document.composite())?)?;
    let file = archive.finish()?;
    file.sync_all()?;
    Ok(())
}

fn write_layer<W: Write + Seek>(
    archive: &mut ZipWriter<W>,
    layer: &Layer,
    active: u64,
    options: SimpleFileOptions,
    output: &mut String,
    depth: usize,
) -> Result<(), FileError> {
    let indentation = "  ".repeat(depth);
    let selected = if layer.id == active {
        " selected=\"true\""
    } else {
        ""
    };
    let common = format!(
        "name=\"{}\" opacity=\"{:.6}\" visibility=\"{}\" composite-op=\"{}\" sketch:locked=\"{}\" sketch:alpha-lock=\"{}\" sketch:clipping=\"{}\"{}",
        escape_xml(&layer.name),
        layer.opacity,
        if layer.visible { "visible" } else { "hidden" },
        layer.blend_mode.open_raster_name(),
        layer.locked,
        layer.alpha_lock,
        layer.clipping,
        selected
    );
    match &layer.kind {
        LayerKind::Raster(canvas) => {
            let source = format!("data/layer-{}.png", layer.id);
            archive.start_file(&source, options)?;
            archive.write_all(&encode_png(canvas)?)?;
            output.push_str(&format!(
                "{indentation}<layer {common} x=\"0\" y=\"0\" src=\"{source}\" />\n"
            ));
        }
        LayerKind::Group { layers, expanded } => {
            output.push_str(&format!(
                "{indentation}<stack {common} isolation=\"isolate\" sketch:expanded=\"{expanded}\">\n"
            ));
            for child in layers {
                write_layer(archive, child, active, options, output, depth + 1)?;
            }
            output.push_str(&format!("{indentation}</stack>\n"));
        }
    }
    Ok(())
}

fn load_children<R: Read + Seek>(
    stack: &XmlNode,
    archive: &mut ZipArchive<R>,
    width: u32,
    height: u32,
    next_id: &mut u64,
    active: &mut Option<u64>,
    remaining_memory: &mut usize,
) -> Result<Vec<Layer>, FileError> {
    let mut layers = Vec::new();
    for node in &stack.children {
        if node.name != "layer" && node.name != "stack" {
            continue;
        }
        let id = *next_id;
        *next_id = next_id.saturating_add(1);
        let name = node.attribute("name").unwrap_or("Layer");
        let selected = node.attribute("selected") == Some("true");
        let mut layer = if node.name == "stack" {
            let children = load_children(
                node,
                archive,
                width,
                height,
                next_id,
                active,
                remaining_memory,
            )?;
            let mut layer = Layer::group(id, name);
            layer.kind = LayerKind::Group {
                layers: children,
                expanded: node.attribute("sketch:expanded") != Some("false"),
            };
            layer
        } else {
            let source = node
                .attribute("src")
                .ok_or_else(|| FileError(format!("layer {name} has no PNG source")))?;
            if source.contains("..") || source.starts_with('/') {
                return Err(FileError("unsafe OpenRaster layer path".to_owned()));
            }
            let bytes = read_entry(archive, source, MAX_FILE_BYTES)?;
            let source_canvas = decode_png(&bytes)?;
            let offset_x = parse_attribute(node, "x")?.unwrap_or(0);
            let offset_y = parse_attribute(node, "y")?.unwrap_or(0);
            let canvas = place_layer(source_canvas, width, height, offset_x, offset_y);
            let mut layer = Layer::raster(id, name, width, height);
            layer.kind = LayerKind::Raster(canvas);
            layer
        };
        apply_common(&mut layer, node)?;
        if layer.canvas().is_some() {
            let bytes = layer.memory_bytes();
            if bytes > *remaining_memory {
                return Err(FileError(
                    "OpenRaster layers exceed the configured memory cap".to_owned(),
                ));
            }
            *remaining_memory -= bytes;
        }
        if selected {
            *active = Some(id);
        }
        layers.push(layer);
    }
    Ok(layers)
}

fn apply_common(layer: &mut Layer, node: &XmlNode) -> Result<(), FileError> {
    layer.visible = node.attribute("visibility") != Some("hidden");
    if let Some(opacity) = node.attribute("opacity") {
        let opacity = opacity
            .parse::<f32>()
            .map_err(|_| FileError("invalid OpenRaster layer opacity".to_owned()))?;
        if !opacity.is_finite() {
            return Err(FileError(
                "OpenRaster layer opacity is not finite".to_owned(),
            ));
        }
        layer.opacity = opacity.clamp(0.0, 1.0);
    }
    if let Some(mode) = node.attribute("composite-op") {
        layer.blend_mode = BlendMode::from_open_raster_name(mode);
    }
    layer.locked = node.attribute("sketch:locked") == Some("true");
    layer.alpha_lock = node.attribute("sketch:alpha-lock") == Some("true");
    layer.clipping = node.attribute("sketch:clipping") == Some("true");
    Ok(())
}

fn place_layer(source: Canvas, width: u32, height: u32, offset_x: i32, offset_y: i32) -> Canvas {
    let mut output = Canvas::new(width, height);
    for y in 0..source.height() as i32 {
        for x in 0..source.width() as i32 {
            output.set_pixel(x + offset_x, y + offset_y, source.pixel(x, y));
        }
    }
    output.take_dirty();
    output
}

fn read_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    maximum: u64,
) -> Result<Vec<u8>, FileError> {
    let entry = archive.by_name(name)?;
    if entry.size() > maximum {
        return Err(FileError(format!(
            "OpenRaster entry {name} exceeds the {maximum} byte limit"
        )));
    }
    let mut bytes = Vec::new();
    entry
        .take(maximum.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > maximum {
        return Err(FileError(format!(
            "OpenRaster entry {name} exceeds its limit"
        )));
    }
    Ok(bytes)
}

fn parse_attribute<T: std::str::FromStr>(
    node: &XmlNode,
    name: &str,
) -> Result<Option<T>, FileError> {
    node.attribute(name)
        .map(|value| {
            value
                .parse::<T>()
                .map_err(|_| FileError(format!("invalid OpenRaster attribute: {name}")))
        })
        .transpose()
}

fn escape_xml(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            character => output.push(character),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::find_layer_mut;
    use crate::{Color, DEFAULT_MEMORY_CAP};

    fn temporary_directory(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("sketch-ora-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn open_raster_save_load_round_trip_preserves_layers_and_pixels() {
        let root = temporary_directory("roundtrip");
        let path = root.join("test.ora");
        let mut document = Document::new(2, 2).unwrap();
        let lower = document.active_layer_id();
        find_layer_mut(&mut document.data.layers, lower)
            .unwrap()
            .canvas_mut()
            .unwrap()
            .fill(Color::rgb(0, 0, 255));
        let upper = document.add_layer("A & <B>");
        document
            .set_layer_blend_mode(upper, BlendMode::Multiply)
            .unwrap();
        document.set_layer_alpha_lock(upper, true).unwrap();
        document.set_layer_clipping(upper, true).unwrap();
        document.set_layer_opacity(upper, 0.5).unwrap();
        find_layer_mut(&mut document.data.layers, upper)
            .unwrap()
            .canvas_mut()
            .unwrap()
            .fill(Color::rgb(128, 128, 128));
        let group = document.add_group("Group");
        let child = document.add_layer_to(group, "Child").unwrap();
        find_layer_mut(&mut document.data.layers, child)
            .unwrap()
            .canvas_mut()
            .unwrap()
            .set_pixel(0, 0, Color::rgb(255, 0, 0).premultiplied());
        document.set_active_layer(upper).unwrap();
        let expected = document.composite().pixel(0, 0);
        save_ora(&document, &path).unwrap();
        let loaded = load_ora(&path, DEFAULT_MEMORY_CAP).unwrap();
        assert_eq!(loaded.width(), 2);
        assert_eq!(loaded.height(), 2);
        assert_eq!(loaded.layers().len(), 3);
        let loaded_upper = loaded.find_layer(upper).unwrap();
        assert_eq!(loaded_upper.name, "A & <B>");
        assert_eq!(loaded_upper.blend_mode, BlendMode::Multiply);
        assert!(loaded_upper.alpha_lock);
        assert!(loaded_upper.clipping);
        assert_eq!(loaded_upper.opacity, 0.5);
        assert_eq!(loaded.active_layer().unwrap().name, "A & <B>");
        let actual = loaded.composite().pixel(0, 0);
        assert!(actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| (i16::from(a) - i16::from(b)).abs() <= 1));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn open_raster_load_stops_when_accumulated_layers_exceed_the_cap() {
        let root = temporary_directory("memory-cap");
        let path = root.join("test.ora");
        let mut one_layer = Document::new(64, 64).unwrap();
        let lower = one_layer.active_layer_id();
        find_layer_mut(&mut one_layer.data.layers, lower)
            .unwrap()
            .canvas_mut()
            .unwrap()
            .fill(Color::rgb(255, 0, 0));
        let one_layer_bytes = one_layer.memory_bytes();
        let mut two_layers = Document::new(64, 64).unwrap();
        let lower = two_layers.active_layer_id();
        find_layer_mut(&mut two_layers.data.layers, lower)
            .unwrap()
            .canvas_mut()
            .unwrap()
            .fill(Color::rgb(255, 0, 0));
        let upper = two_layers.add_layer("Upper");
        find_layer_mut(&mut two_layers.data.layers, upper)
            .unwrap()
            .canvas_mut()
            .unwrap()
            .fill(Color::rgb(0, 0, 255));
        save_ora(&two_layers, &path).unwrap();
        assert!(load_ora(&path, one_layer_bytes).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cropped_layers_are_placed_at_their_offsets() {
        let mut source = Canvas::new(1, 1);
        source.set_pixel(0, 0, [255, 0, 0, 255]);
        let placed = place_layer(source, 3, 3, -1, 2);
        assert_eq!(placed.pixel(0, 2), [0; 4]);
        let placed = place_layer(
            {
                let mut source = Canvas::new(1, 1);
                source.set_pixel(0, 0, [255, 0, 0, 255]);
                source
            },
            3,
            3,
            1,
            1,
        );
        assert_eq!(placed.pixel(1, 1), [255, 0, 0, 255]);
    }
}
