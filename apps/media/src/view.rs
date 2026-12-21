pub const MIN_ZOOM: f64 = 0.05;
pub const MAX_ZOOM: f64 = 64.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageLayout {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
pub struct ImageView {
    source_width: u32,
    source_height: u32,
    viewport_width: f64,
    viewport_height: f64,
    scale: f64,
    pan_x: f64,
    pan_y: f64,
    rotation: u8,
    fitted: bool,
}

impl Default for ImageView {
    fn default() -> Self {
        Self {
            source_width: 1,
            source_height: 1,
            viewport_width: 1.0,
            viewport_height: 1.0,
            scale: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            rotation: 0,
            fitted: true,
        }
    }
}

impl ImageView {
    pub fn reset(&mut self, source_width: u32, source_height: u32, width: f64, height: f64) {
        self.source_width = source_width.max(1);
        self.source_height = source_height.max(1);
        self.viewport_width = finite_positive(width);
        self.viewport_height = finite_positive(height);
        self.rotation = 0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.fitted = true;
        self.scale = self.fit_scale();
    }

    pub fn reset_image(&mut self, source_width: u32, source_height: u32) {
        self.reset(
            source_width,
            source_height,
            self.viewport_width,
            self.viewport_height,
        );
    }

    pub fn viewport(&self) -> (f64, f64) {
        (self.viewport_width, self.viewport_height)
    }

    pub fn set_viewport(&mut self, width: f64, height: f64) {
        self.viewport_width = finite_positive(width);
        self.viewport_height = finite_positive(height);
        if self.fitted {
            self.scale = self.fit_scale();
            self.pan_x = 0.0;
            self.pan_y = 0.0;
        }
    }

    pub fn zoom_by(&mut self, factor: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        self.fitted = false;
        self.scale = (self.scale * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    }

    pub fn pan_by(&mut self, x: f64, y: f64) {
        if x.is_finite() && y.is_finite() {
            self.fitted = false;
            self.pan_x += x;
            self.pan_y += y;
        }
    }

    pub fn rotate_clockwise(&mut self) {
        self.rotation = (self.rotation + 1) % 4;
        self.after_rotation();
    }

    pub fn rotate_counterclockwise(&mut self) {
        self.rotation = (self.rotation + 3) % 4;
        self.after_rotation();
    }

    pub fn fit(&mut self) {
        self.fitted = true;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.scale = self.fit_scale();
    }

    pub fn actual_size(&mut self) {
        self.fitted = false;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.scale = 1.0;
    }

    pub fn rotation(&self) -> u8 {
        self.rotation
    }

    pub fn scale(&self) -> f64 {
        self.scale
    }

    pub fn layout(&self) -> ImageLayout {
        let (width, height) = self.rotated_dimensions();
        let width = width as f64 * self.scale;
        let height = height as f64 * self.scale;
        ImageLayout {
            scale: self.scale,
            x: (self.viewport_width - width) / 2.0 + self.pan_x,
            y: (self.viewport_height - height) / 2.0 + self.pan_y,
            width,
            height,
        }
    }

    fn after_rotation(&mut self) {
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        if self.fitted {
            self.scale = self.fit_scale();
        }
    }

    fn fit_scale(&self) -> f64 {
        let (width, height) = self.rotated_dimensions();
        (self.viewport_width / width as f64)
            .min(self.viewport_height / height as f64)
            .min(1.0)
            .clamp(MIN_ZOOM, MAX_ZOOM)
    }

    fn rotated_dimensions(&self) -> (u32, u32) {
        if self.rotation % 2 == 0 {
            (self.source_width, self.source_height)
        } else {
            (self.source_height, self.source_width)
        }
    }
}

fn finite_positive(value: f64) -> f64 {
    if value.is_finite() {
        value.max(1.0)
    } else {
        1.0
    }
}
