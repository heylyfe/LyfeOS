use crate::geometry::{monitor_at, Point, Rect};
use crate::Monitor;
use screenshot_config::CaptureMode;
use std::error::Error;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionMode {
    Region,
    Monitor(usize),
    ActiveWindow,
    Desktop,
}

impl SelectionMode {
    pub fn from_config(mode: CaptureMode, monitors: &[Monitor], point: Point) -> Self {
        match mode {
            CaptureMode::Region => Self::Region,
            CaptureMode::Monitor => Self::Monitor(monitor_at(monitors, point).unwrap_or(0)),
            CaptureMode::ActiveWindow => Self::ActiveWindow,
            CaptureMode::Desktop => Self::Desktop,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Point,
    pub current: Point,
    pub mode: SelectionMode,
    pub desktop: Rect,
    pub monitors: Vec<Monitor>,
    pub active_window: Option<Rect>,
}

impl Selection {
    pub fn new(
        anchor: Point,
        mode: SelectionMode,
        desktop: Rect,
        monitors: Vec<Monitor>,
        active_window: Option<Rect>,
    ) -> Result<Self, SelectionError> {
        if !desktop.contains(anchor) {
            return Err(SelectionError::OutsideDesktop);
        }
        let selection = Self {
            anchor,
            current: anchor,
            mode,
            desktop,
            monitors,
            active_window,
        };
        selection.validate_mode()?;
        Ok(selection)
    }

    pub fn drag(&mut self, point: Point) {
        self.current = point;
    }

    pub fn adjust(&mut self, anchor: Point, current: Point) {
        self.anchor = anchor;
        self.current = current;
        self.mode = SelectionMode::Region;
    }

    pub fn choose(&mut self, mode: SelectionMode) -> Result<(), SelectionError> {
        let previous = self.mode;
        self.mode = mode;
        if let Err(error) = self.validate_mode() {
            self.mode = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn region(&self) -> Result<Rect, SelectionError> {
        let rect = match self.mode {
            SelectionMode::Region => Rect::from_points(self.anchor, self.current),
            SelectionMode::Monitor(index) => {
                self.monitors
                    .get(index)
                    .ok_or(SelectionError::MonitorUnplugged)?
                    .bounds
            }
            SelectionMode::ActiveWindow => {
                self.active_window.ok_or(SelectionError::NoActiveWindow)?
            }
            SelectionMode::Desktop => self.desktop,
        };
        rect.intersection(self.desktop)
            .ok_or(SelectionError::EmptySelection)
    }

    pub fn commit(&self) -> Result<Rect, SelectionError> {
        let rect = self.region()?;
        if rect.is_empty() {
            Err(SelectionError::EmptySelection)
        } else {
            Ok(rect)
        }
    }

    fn validate_mode(&self) -> Result<(), SelectionError> {
        match self.mode {
            SelectionMode::Monitor(index) if self.monitors.get(index).is_none() => {
                Err(SelectionError::MonitorUnplugged)
            }
            SelectionMode::ActiveWindow if self.active_window.is_none() => {
                Err(SelectionError::NoActiveWindow)
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SelectionState {
    #[default]
    Idle,
    Selecting(Selection),
    Cancelled,
    Committed(Rect),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionMachine {
    state: SelectionState,
}

impl Default for SelectionMachine {
    fn default() -> Self {
        Self {
            state: SelectionState::Idle,
        }
    }
}

impl SelectionMachine {
    pub fn state(&self) -> &SelectionState {
        &self.state
    }

    pub fn start(
        &mut self,
        anchor: Point,
        mode: SelectionMode,
        desktop: Rect,
        monitors: Vec<Monitor>,
        active_window: Option<Rect>,
    ) -> Result<(), SelectionError> {
        self.state = SelectionState::Selecting(Selection::new(
            anchor,
            mode,
            desktop,
            monitors,
            active_window,
        )?);
        Ok(())
    }

    pub fn drag(&mut self, point: Point) -> Result<(), SelectionError> {
        self.selecting_mut()?.drag(point);
        Ok(())
    }

    pub fn adjust(&mut self, anchor: Point, current: Point) -> Result<(), SelectionError> {
        self.selecting_mut()?.adjust(anchor, current);
        Ok(())
    }

    pub fn choose(&mut self, mode: SelectionMode) -> Result<(), SelectionError> {
        self.selecting_mut()?.choose(mode)
    }

    pub fn cancel(&mut self) {
        self.state = SelectionState::Cancelled;
    }

    pub fn commit(&mut self) -> Result<Rect, SelectionError> {
        let rect = self.selecting()?.commit()?;
        self.state = SelectionState::Committed(rect);
        Ok(rect)
    }

    pub fn reset(&mut self) {
        self.state = SelectionState::Idle;
    }

    fn selecting(&self) -> Result<&Selection, SelectionError> {
        match &self.state {
            SelectionState::Selecting(selection) => Ok(selection),
            _ => Err(SelectionError::InvalidState),
        }
    }

    fn selecting_mut(&mut self) -> Result<&mut Selection, SelectionError> {
        match &mut self.state {
            SelectionState::Selecting(selection) => Ok(selection),
            _ => Err(SelectionError::InvalidState),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionError {
    InvalidState,
    OutsideDesktop,
    EmptySelection,
    NoActiveWindow,
    MonitorUnplugged,
}

impl fmt::Display for SelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidState => "there is no active selection",
            Self::OutsideDesktop => "the selection starts outside the captured desktop",
            Self::EmptySelection => "drag a region with a non-zero width and height",
            Self::NoActiveWindow => "the active window is no longer available",
            Self::MonitorUnplugged => "the selected monitor was unplugged; try again",
        };
        formatter.write_str(message)
    }
}

impl Error for SelectionError {}
