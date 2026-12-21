use std::error::Error;
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn from_points(start: Point, end: Point) -> Self {
        Self {
            left: start.x.min(end.x),
            top: start.y.min(end.y),
            right: start.x.max(end.x),
            bottom: start.y.max(end.y),
        }
    }

    pub fn width(self) -> i64 {
        i64::from(self.right) - i64::from(self.left)
    }

    pub fn height(self) -> i64 {
        i64::from(self.bottom) - i64::from(self.top)
    }

    pub fn is_empty(self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }

    pub fn contains(self, point: Point) -> bool {
        point.x >= self.left && point.x < self.right && point.y >= self.top && point.y < self.bottom
    }

    pub fn contains_rect(self, other: Self) -> bool {
        other.left >= self.left
            && other.top >= self.top
            && other.right <= self.right
            && other.bottom <= self.bottom
    }

    pub fn intersection(self, other: Self) -> Option<Self> {
        let rect = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (!rect.is_empty()).then_some(rect)
    }

    pub fn translate(self, x: i32, y: i32) -> Option<Self> {
        Some(Self {
            left: self.left.checked_add(x)?,
            top: self.top.checked_add(y)?,
            right: self.right.checked_add(x)?,
            bottom: self.bottom.checked_add(y)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub id: usize,
    pub bounds: Rect,
    pub dpi_x: u32,
    pub dpi_y: u32,
    pub primary: bool,
}

impl Monitor {
    pub fn new(id: usize, bounds: Rect, dpi: u32, primary: bool) -> Self {
        Self {
            id,
            bounds,
            dpi_x: dpi,
            dpi_y: dpi,
            primary,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeometryError(pub String);

impl fmt::Display for GeometryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for GeometryError {}

pub fn virtual_bounds(monitors: &[Monitor]) -> Result<Rect, GeometryError> {
    let Some(first) = monitors.first() else {
        return Err(GeometryError("no monitors are available".to_owned()));
    };
    let mut bounds = first.bounds;
    for monitor in &monitors[1..] {
        bounds.left = bounds.left.min(monitor.bounds.left);
        bounds.top = bounds.top.min(monitor.bounds.top);
        bounds.right = bounds.right.max(monitor.bounds.right);
        bounds.bottom = bounds.bottom.max(monitor.bounds.bottom);
    }
    if bounds.is_empty() {
        Err(GeometryError("the virtual desktop is empty".to_owned()))
    } else {
        Ok(bounds)
    }
}

pub fn monitor_at(monitors: &[Monitor], point: Point) -> Option<usize> {
    monitors
        .iter()
        .position(|monitor| monitor.bounds.contains(point))
}

pub fn same_topology(left: &[Monitor], right: &[Monitor]) -> bool {
    left == right
}

pub fn physical_to_logical(rect: Rect, monitor: &Monitor) -> Result<Rect, GeometryError> {
    if monitor.dpi_x == 0 || monitor.dpi_y == 0 {
        return Err(GeometryError("monitor DPI must not be zero".to_owned()));
    }
    let local = Rect::new(
        rect.left
            .checked_sub(monitor.bounds.left)
            .ok_or_else(|| GeometryError("coordinate overflow".to_owned()))?,
        rect.top
            .checked_sub(monitor.bounds.top)
            .ok_or_else(|| GeometryError("coordinate overflow".to_owned()))?,
        rect.right
            .checked_sub(monitor.bounds.left)
            .ok_or_else(|| GeometryError("coordinate overflow".to_owned()))?,
        rect.bottom
            .checked_sub(monitor.bounds.top)
            .ok_or_else(|| GeometryError("coordinate overflow".to_owned()))?,
    );
    Ok(Rect::new(
        scale(local.left, monitor.dpi_x)?,
        scale(local.top, monitor.dpi_y)?,
        scale(local.right, monitor.dpi_x)?,
        scale(local.bottom, monitor.dpi_y)?,
    ))
}

pub fn logical_to_physical(rect: Rect, monitor: &Monitor) -> Result<Rect, GeometryError> {
    if monitor.dpi_x == 0 || monitor.dpi_y == 0 {
        return Err(GeometryError("monitor DPI must not be zero".to_owned()));
    }
    Rect::new(
        scale_delta(rect.left, 96, monitor.dpi_x)?,
        scale_delta(rect.top, 96, monitor.dpi_y)?,
        scale_delta(rect.right, 96, monitor.dpi_x)?,
        scale_delta(rect.bottom, 96, monitor.dpi_y)?,
    )
    .translate(monitor.bounds.left, monitor.bounds.top)
    .ok_or_else(|| GeometryError("coordinate overflow".to_owned()))
}

fn scale(value: i32, dpi: u32) -> Result<i32, GeometryError> {
    scale_delta(value, dpi, 96)
}

fn scale_delta(value: i32, from: u32, to: u32) -> Result<i32, GeometryError> {
    if from == 0 || to == 0 {
        return Err(GeometryError("DPI must not be zero".to_owned()));
    }
    let value = i64::from(value);
    let from = i64::from(from);
    let to = i64::from(to);
    let scaled = if value >= 0 {
        (value * to + from / 2) / from
    } else {
        -((-value * to + from / 2) / from)
    };
    i32::try_from(scaled).map_err(|_| GeometryError("scaled coordinate overflow".to_owned()))
}
