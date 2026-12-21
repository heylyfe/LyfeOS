use crate::geometry::Point;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const BUILTIN_BRUSHES: [&str; 8] = [
    "Pencil",
    "Ink pen",
    "Marker",
    "Airbrush",
    "Soft round",
    "Watercolour-ish",
    "Pixel",
    "Eraser",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrushTip {
    #[default]
    Round,
    Soft,
    Pixel,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub x: f64,
    pub y: f64,
}

impl CurvePoint {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Curve {
    pub points: Vec<CurvePoint>,
}

impl Default for Curve {
    fn default() -> Self {
        Self::constant(1.0)
    }
}

impl Curve {
    pub fn new(mut points: Vec<CurvePoint>) -> Self {
        points.sort_by(|a, b| a.x.total_cmp(&b.x));
        Self { points }
    }

    pub fn constant(value: f64) -> Self {
        Self {
            points: vec![CurvePoint::new(0.0, value), CurvePoint::new(1.0, value)],
        }
    }

    pub fn evaluate(&self, input: f64) -> f64 {
        let Some(first) = self.points.first() else {
            return 1.0;
        };
        let input = input.clamp(0.0, 1.0);
        if input <= first.x {
            return first.y;
        }
        for pair in self.points.windows(2) {
            let a = pair[0];
            let b = pair[1];
            if input <= b.x {
                let span = b.x - a.x;
                if span <= f64::EPSILON {
                    return b.y;
                }
                let amount = (input - a.x) / span;
                return a.y + (b.y - a.y) * amount;
            }
        }
        self.points.last().map_or(1.0, |point| point.y)
    }

    fn validate(&self) -> Result<(), String> {
        if self.points.is_empty() || self.points.len() > 64 {
            return Err("dynamics curves need 1 to 64 points".to_owned());
        }
        if self.points.iter().any(|point| {
            !point.x.is_finite()
                || !point.y.is_finite()
                || !(0.0..=1.0).contains(&point.x)
                || !(0.0..=8.0).contains(&point.y)
        }) {
            return Err("dynamics curve points are outside their allowed ranges".to_owned());
        }
        if self.points.windows(2).any(|pair| pair[0].x > pair[1].x) {
            return Err("dynamics curve points must be sorted by x".to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dynamics {
    pub pressure_to_size: Curve,
    pub tilt_to_size: Curve,
    pub speed_to_size: Curve,
    pub pressure_to_opacity: Curve,
    pub tilt_to_opacity: Curve,
    pub speed_to_opacity: Curve,
    pub pressure_to_flow: Curve,
    pub tilt_to_flow: Curve,
    pub speed_to_flow: Curve,
}

impl Dynamics {
    fn validate(&self) -> Result<(), String> {
        [
            &self.pressure_to_size,
            &self.tilt_to_size,
            &self.speed_to_size,
            &self.pressure_to_opacity,
            &self.tilt_to_opacity,
            &self.speed_to_opacity,
            &self.pressure_to_flow,
            &self.tilt_to_flow,
            &self.speed_to_flow,
        ]
        .into_iter()
        .try_for_each(|curve| curve.validate())
    }

    fn multipliers(&self, input: &InputSample) -> (f64, f64, f64) {
        let pressure = f64::from(input.pressure.clamp(0.0, 1.0));
        let tilt = f64::from(input.tilt.clamp(0.0, 1.0));
        let speed = f64::from(input.speed.clamp(0.0, 1.0));
        (
            (self.pressure_to_size.evaluate(pressure)
                * self.tilt_to_size.evaluate(tilt)
                * self.speed_to_size.evaluate(speed))
            .clamp(0.01, 8.0),
            (self.pressure_to_opacity.evaluate(pressure)
                * self.tilt_to_opacity.evaluate(tilt)
                * self.speed_to_opacity.evaluate(speed))
            .clamp(0.0, 1.0),
            (self.pressure_to_flow.evaluate(pressure)
                * self.tilt_to_flow.evaluate(tilt)
                * self.speed_to_flow.evaluate(speed))
            .clamp(0.0, 1.0),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Brush {
    pub name: String,
    pub tip: BrushTip,
    pub size: f64,
    pub hardness: f64,
    pub opacity: f64,
    pub flow: f64,
    pub spacing: f64,
    pub jitter: f64,
    pub stabiliser: f64,
    pub lazy_mouse: f64,
    pub wet_edges: bool,
    pub eraser: bool,
    pub dynamics: Dynamics,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            name: "Custom".to_owned(),
            tip: BrushTip::Round,
            size: 12.0,
            hardness: 0.8,
            opacity: 1.0,
            flow: 1.0,
            spacing: 0.08,
            jitter: 0.0,
            stabiliser: 0.0,
            lazy_mouse: 0.0,
            wet_edges: false,
            eraser: false,
            dynamics: Dynamics::default(),
        }
    }
}

impl Brush {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() || self.name.chars().count() > 64 {
            return Err("brush names must contain 1 to 64 characters".to_owned());
        }
        if !self.size.is_finite() || !(0.5..=512.0).contains(&self.size) {
            return Err("brush size must be between 0.5 and 512".to_owned());
        }
        for (name, value) in [
            ("hardness", self.hardness),
            ("opacity", self.opacity),
            ("flow", self.flow),
            ("jitter", self.jitter),
        ] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(format!("brush {name} must be between 0 and 1"));
            }
        }
        if !self.spacing.is_finite() || !(0.01..=2.0).contains(&self.spacing) {
            return Err("brush spacing must be between 0.01 and 2".to_owned());
        }
        if !self.stabiliser.is_finite() || !(0.0..=100.0).contains(&self.stabiliser) {
            return Err("stabiliser must be between 0 and 100".to_owned());
        }
        if !self.lazy_mouse.is_finite() || !(0.0..=512.0).contains(&self.lazy_mouse) {
            return Err("lazy mouse string must be between 0 and 512".to_owned());
        }
        self.dynamics.validate()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputSample {
    pub position: Point,
    pub pressure: f32,
    pub tilt: f32,
    pub speed: f32,
}

impl InputSample {
    pub fn mouse(position: Point) -> Self {
        Self {
            position,
            pressure: 1.0,
            tilt: 0.0,
            speed: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dab {
    pub centre: Point,
    pub radius: f32,
    pub hardness: f32,
    pub opacity: f32,
    pub flow: f32,
    pub tip: BrushTip,
    pub wet_edges: bool,
}

impl Dab {
    pub(crate) fn coverage(&self, x: i32, y: i32) -> f32 {
        let px = f64::from(x) + 0.5;
        let py = f64::from(y) + 0.5;
        let dx = px - self.centre.x;
        let dy = py - self.centre.y;
        let radius = f64::from(self.radius.max(0.5));
        if self.tip == BrushTip::Pixel {
            return if dx.abs() <= radius && dy.abs() <= radius {
                1.0
            } else {
                0.0
            };
        }
        let distance = dx.hypot(dy);
        if distance > radius + 0.5 {
            return 0.0;
        }
        let hardness = f64::from(self.hardness.clamp(0.0, 1.0));
        let inner = radius * hardness;
        let edge = (radius - inner + 0.5).max(0.001);
        let linear = if distance <= inner {
            1.0
        } else {
            ((radius + 0.5 - distance) / edge).clamp(0.0, 1.0)
        };
        let mut coverage = linear * linear * (3.0 - 2.0 * linear);
        if self.tip == BrushTip::Soft {
            coverage *= coverage;
        }
        if self.wet_edges {
            let ring_width = radius * 0.25 + 0.5;
            let ring = (1.0 - (distance - radius * 0.78).abs() / ring_width).clamp(0.0, 1.0);
            coverage = (coverage + ring * 0.35 * (1.0 - coverage)).clamp(0.0, 1.0);
        }
        coverage as f32
    }
}

#[derive(Clone, Debug)]
pub struct StrokeStabiliser {
    smoothing: f64,
    output: Option<Point>,
}

impl StrokeStabiliser {
    pub fn new(smoothing: f64) -> Self {
        Self {
            smoothing: smoothing.clamp(0.0, 100.0),
            output: None,
        }
    }

    pub fn reset(&mut self) {
        self.output = None;
    }

    pub fn push(&mut self, input: Point) -> Point {
        let Some(previous) = self.output else {
            self.output = Some(input);
            return input;
        };
        if self.smoothing == 0.0 {
            self.output = Some(input);
            return input;
        }
        let weight = self.smoothing / 100.0 * 0.95;
        let output = Point::new(
            previous.x * weight + input.x * (1.0 - weight),
            previous.y * weight + input.y * (1.0 - weight),
        );
        self.output = Some(output);
        output
    }

    pub fn output(&self) -> Option<Point> {
        self.output
    }
}

#[derive(Clone, Debug)]
pub struct LazyMouse {
    string_length: f64,
    anchor: Option<Point>,
}

impl LazyMouse {
    pub fn new(string_length: f64) -> Self {
        Self {
            string_length: string_length.max(0.0),
            anchor: None,
        }
    }

    pub fn reset(&mut self) {
        self.anchor = None;
    }

    pub fn push(&mut self, input: Point) -> Option<Point> {
        if self.string_length == 0.0 {
            self.anchor = Some(input);
            return Some(input);
        }
        let Some(anchor) = self.anchor else {
            self.anchor = Some(input);
            return Some(input);
        };
        let distance = anchor.distance(input);
        if distance <= self.string_length {
            return None;
        }
        let ratio = (distance - self.string_length) / distance;
        let output = Point::new(
            anchor.x + (input.x - anchor.x) * ratio,
            anchor.y + (input.y - anchor.y) * ratio,
        );
        self.anchor = Some(output);
        Some(output)
    }

    pub fn finish(&mut self, input: Point) -> Point {
        self.anchor = Some(input);
        input
    }
}

#[derive(Clone, Debug)]
pub struct BrushEngine {
    pub brush: Brush,
    stabiliser: StrokeStabiliser,
    lazy: LazyMouse,
    last_position: Option<Point>,
    residual: f64,
    random: u64,
}

impl BrushEngine {
    pub fn new(brush: Brush) -> Self {
        let stabiliser = StrokeStabiliser::new(brush.stabiliser);
        let lazy = LazyMouse::new(brush.lazy_mouse);
        Self {
            brush,
            stabiliser,
            lazy,
            last_position: None,
            residual: 0.0,
            random: 0x4b1d_92e3_71a4_c638,
        }
    }

    pub fn begin(&mut self, sample: InputSample) -> Vec<Dab> {
        self.stabiliser.reset();
        self.lazy.reset();
        self.last_position = None;
        self.residual = 0.0;
        let position = self.stabiliser.push(sample.position);
        let position = self.lazy.push(position).unwrap_or(sample.position);
        self.last_position = Some(position);
        vec![self.emit(position, &sample)]
    }

    pub fn advance(&mut self, sample: InputSample) -> Vec<Dab> {
        let stabilized = self.stabiliser.push(sample.position);
        let Some(target) = self.lazy.push(stabilized) else {
            return Vec::new();
        };
        let Some(start) = self.last_position else {
            self.last_position = Some(target);
            return vec![self.emit(target, &sample)];
        };
        let distance = start.distance(target);
        if distance <= f64::EPSILON {
            return Vec::new();
        }
        let (size_multiplier, _, _) = self.brush.dynamics.multipliers(&sample);
        let spacing = (self.brush.size * size_multiplier * self.brush.spacing).max(0.5);
        let mut output = Vec::new();
        let mut travelled = 0.0;
        while self.residual + distance - travelled >= spacing {
            let step = (spacing - self.residual).max(0.0);
            travelled += step;
            let amount = travelled / distance;
            let position = Point::new(
                start.x + (target.x - start.x) * amount,
                start.y + (target.y - start.y) * amount,
            );
            output.push(self.emit(position, &sample));
            self.residual = 0.0;
        }
        self.residual += distance - travelled;
        self.last_position = Some(target);
        output
    }

    pub fn finish(&mut self, sample: InputSample) -> Vec<Dab> {
        let stabilized = self.stabiliser.push(sample.position);
        let target = self.lazy.finish(stabilized);
        let Some(previous) = self.last_position else {
            self.last_position = Some(target);
            return vec![self.emit(target, &sample)];
        };
        self.last_position = Some(target);
        self.residual = 0.0;
        if previous.distance(target) <= 0.01 {
            Vec::new()
        } else {
            vec![self.emit(target, &sample)]
        }
    }

    fn emit(&mut self, position: Point, sample: &InputSample) -> Dab {
        let (size, opacity, flow) = self.brush.dynamics.multipliers(sample);
        let jitter = self.brush.jitter * self.brush.size * size;
        let x = (self.next_random() - 0.5) * 2.0 * jitter;
        let y = (self.next_random() - 0.5) * 2.0 * jitter;
        let size_jitter = 1.0 + (self.next_random() - 0.5) * self.brush.jitter;
        Dab {
            centre: Point::new(position.x + x, position.y + y),
            radius: (self.brush.size * size * size_jitter * 0.5).max(0.5) as f32,
            hardness: self.brush.hardness as f32,
            opacity: (self.brush.opacity * opacity).clamp(0.0, 1.0) as f32,
            flow: (self.brush.flow * flow).clamp(0.0, 1.0) as f32,
            tip: self.brush.tip,
            wet_edges: self.brush.wet_edges,
        }
    }

    fn next_random(&mut self) -> f64 {
        let mut value = self.random;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.random = value;
        (value as f64) / (u64::MAX as f64)
    }
}

pub fn builtin_brush(name: &str) -> Option<Brush> {
    let mut brush = Brush {
        name: name.to_owned(),
        ..Brush::default()
    };
    match name {
        "Pencil" => {
            brush.size = 4.0;
            brush.hardness = 0.85;
            brush.opacity = 0.9;
            brush.flow = 0.85;
            brush.jitter = 0.03;
            brush.dynamics.pressure_to_size =
                Curve::new(vec![CurvePoint::new(0.0, 0.25), CurvePoint::new(1.0, 1.0)]);
            brush.dynamics.tilt_to_opacity =
                Curve::new(vec![CurvePoint::new(0.0, 1.0), CurvePoint::new(1.0, 0.45)]);
        }
        "Ink pen" => {
            brush.size = 3.0;
            brush.hardness = 1.0;
            brush.spacing = 0.05;
            brush.dynamics.pressure_to_size =
                Curve::new(vec![CurvePoint::new(0.0, 0.1), CurvePoint::new(1.0, 1.0)]);
            brush.dynamics.pressure_to_opacity =
                Curve::new(vec![CurvePoint::new(0.0, 0.2), CurvePoint::new(1.0, 1.0)]);
        }
        "Marker" => {
            brush.size = 12.0;
            brush.hardness = 0.65;
            brush.opacity = 0.65;
            brush.flow = 0.8;
            brush.spacing = 0.1;
            brush.dynamics.pressure_to_opacity =
                Curve::new(vec![CurvePoint::new(0.0, 0.5), CurvePoint::new(1.0, 1.0)]);
        }
        "Airbrush" => {
            brush.tip = BrushTip::Soft;
            brush.size = 36.0;
            brush.hardness = 0.0;
            brush.opacity = 0.35;
            brush.flow = 0.08;
            brush.spacing = 0.04;
            brush.dynamics.speed_to_flow =
                Curve::new(vec![CurvePoint::new(0.0, 1.0), CurvePoint::new(1.0, 0.45)]);
        }
        "Soft round" => {
            brush.tip = BrushTip::Soft;
            brush.size = 24.0;
            brush.hardness = 0.1;
            brush.opacity = 0.8;
            brush.flow = 0.35;
            brush.spacing = 0.05;
        }
        "Watercolour-ish" => {
            brush.tip = BrushTip::Soft;
            brush.size = 30.0;
            brush.hardness = 0.0;
            brush.opacity = 0.65;
            brush.flow = 0.08;
            brush.spacing = 0.06;
            brush.wet_edges = true;
            brush.dynamics.pressure_to_flow =
                Curve::new(vec![CurvePoint::new(0.0, 0.4), CurvePoint::new(1.0, 1.0)]);
        }
        "Pixel" => {
            brush.tip = BrushTip::Pixel;
            brush.size = 1.0;
            brush.hardness = 1.0;
            brush.spacing = 0.05;
            brush.stabiliser = 0.0;
        }
        "Eraser" => {
            brush.name = name.to_owned();
            brush.size = 20.0;
            brush.hardness = 0.8;
            brush.eraser = true;
        }
        _ => return None,
    }
    Some(brush)
}

pub fn load_brush(path: &Path) -> Result<Brush, String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > 64 * 1024 {
        return Err("brush JSON exceeds 64 KiB".to_owned());
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let brush: Brush = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    brush.validate()?;
    Ok(brush)
}

pub fn save_brush(path: &Path, brush: &Brush) -> Result<(), String> {
    brush.validate()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut bytes = serde_json::to_vec_pretty(brush).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, bytes).map_err(|error| error.to_string())?;
    fs::rename(temporary, path).map_err(|error| error.to_string())
}

pub fn write_builtin_brushes(directory: &Path) -> Result<Vec<PathBuf>, String> {
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let mut paths = Vec::new();
    for name in BUILTIN_BRUSHES {
        let brush = builtin_brush(name).ok_or_else(|| "missing built-in brush".to_owned())?;
        let filename = format!("{}.json", name.to_lowercase().replace(' ', "-"));
        let path = directory.join(filename);
        if !path.exists() {
            save_brush(&path, &brush)?;
        }
        paths.push(path);
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(x: f64, pressure: f32) -> InputSample {
        InputSample {
            position: Point::new(x, 0.0),
            pressure,
            tilt: 0.0,
            speed: 0.0,
        }
    }

    #[test]
    fn editable_curves_interpolate_and_clamp() {
        let curve = Curve::new(vec![CurvePoint::new(1.0, 1.0), CurvePoint::new(0.0, 0.0)]);
        assert_eq!(curve.evaluate(0.5), 0.5);
        assert_eq!(curve.evaluate(-1.0), 0.0);
        assert_eq!(curve.evaluate(2.0), 1.0);
    }

    #[test]
    fn pressure_changes_dab_size_and_opacity() {
        let brush = builtin_brush("Ink pen").unwrap();
        let mut engine = BrushEngine::new(brush);
        let light = engine.begin(sample(0.0, 0.1)).remove(0);
        let mut heavy_engine = BrushEngine::new(engine.brush.clone());
        let heavy = heavy_engine.begin(sample(0.0, 1.0)).remove(0);
        assert!(heavy.radius > light.radius);
        assert!(heavy.opacity > light.opacity);
    }

    #[test]
    fn stabiliser_zero_is_exact_and_weighted_output_converges() {
        let mut exact = StrokeStabiliser::new(0.0);
        assert_eq!(exact.push(Point::new(2.0, 3.0)), Point::new(2.0, 3.0));
        assert_eq!(exact.push(Point::new(8.0, 9.0)), Point::new(8.0, 9.0));
        let mut weighted = StrokeStabiliser::new(60.0);
        weighted.push(Point::new(0.0, 0.0));
        let first = weighted.push(Point::new(100.0, 0.0));
        assert!(first.x > 0.0 && first.x < 100.0);
        let mut last = first;
        for _ in 0..100 {
            last = weighted.push(Point::new(100.0, 0.0));
        }
        assert!((last.x - 100.0).abs() < 0.01);
    }

    #[test]
    fn lazy_mouse_drags_a_bounded_string() {
        let mut lazy = LazyMouse::new(10.0);
        assert_eq!(lazy.push(Point::new(0.0, 0.0)), Some(Point::new(0.0, 0.0)));
        assert_eq!(lazy.push(Point::new(5.0, 0.0)), None);
        assert_eq!(
            lazy.push(Point::new(20.0, 0.0)),
            Some(Point::new(10.0, 0.0))
        );
        assert_eq!(lazy.finish(Point::new(20.0, 0.0)), Point::new(20.0, 0.0));
    }

    #[test]
    fn spacing_interpolates_dabs() {
        let mut brush = builtin_brush("Soft round").unwrap();
        brush.size = 10.0;
        brush.spacing = 0.5;
        brush.jitter = 0.0;
        let mut engine = BrushEngine::new(brush);
        engine.begin(sample(0.0, 1.0));
        let dabs = engine.advance(sample(20.0, 1.0));
        assert!(dabs.len() >= 3);
        assert!(dabs
            .windows(2)
            .all(|pair| { (pair[1].centre.x - pair[0].centre.x - 5.0).abs() < 0.001 }));
    }

    #[test]
    fn all_builtin_brushes_are_valid_json() {
        let root = std::env::temp_dir().join(format!("sketch-brush-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = write_builtin_brushes(&root).unwrap();
        assert_eq!(paths.len(), BUILTIN_BRUSHES.len());
        for (path, name) in paths.iter().zip(BUILTIN_BRUSHES) {
            assert_eq!(load_brush(path).unwrap().name, name);
        }
        assert_eq!(builtin_brush("Pixel").unwrap().tip, BrushTip::Pixel);
        assert!(builtin_brush("Eraser").unwrap().eraser);
        assert!(builtin_brush("Watercolour-ish").unwrap().wet_edges);
        let mut edited = load_brush(&paths[0]).unwrap();
        edited.size = 99.0;
        save_brush(&paths[0], &edited).unwrap();
        write_builtin_brushes(&root).unwrap();
        assert_eq!(load_brush(&paths[0]).unwrap().size, 99.0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn pixel_and_wet_edge_coverage_are_distinct() {
        let pixel = Dab {
            centre: Point::new(0.5, 0.5),
            radius: 0.5,
            hardness: 1.0,
            opacity: 1.0,
            flow: 1.0,
            tip: BrushTip::Pixel,
            wet_edges: false,
        };
        assert_eq!(pixel.coverage(0, 0), 1.0);
        assert_eq!(pixel.coverage(1, 0), 0.0);
        let mut wet = pixel.clone();
        wet.tip = BrushTip::Soft;
        wet.radius = 4.0;
        wet.wet_edges = true;
        assert!(wet.coverage(3, 0) > 0.0);
    }
}
