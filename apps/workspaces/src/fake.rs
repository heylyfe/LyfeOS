use crate::desktop::{Desktop, DesktopError, Monitor, MoveError, Window, WindowId, WindowState};
use crate::geometry::Rect;
use std::collections::BTreeMap;

/// A window in [`FakeDesktop`] plus the misbehaviour to inject.
#[derive(Clone, Debug)]
pub struct FakeWindow {
    pub window: Window,
    /// The app enforces this minimum (width, height).
    pub min_size: Option<(i32, i32)>,
    /// Every move is refused with access denied.
    pub refuse: bool,
    /// The window closes as soon as it is moved.
    pub close_on_move: bool,
    /// The first move lands off by (dx, dy), like a DPI rescale.
    pub first_move_offset: Option<(i32, i32)>,
}

impl FakeWindow {
    pub fn new(id: u64, exe: &str, frame: Rect) -> Self {
        Self {
            window: Window {
                id: WindowId(id),
                exe: exe.into(),
                class: String::new(),
                title: String::new(),
                frame,
                fullscreen: false,
                elevated: false,
                state: WindowState::Normal,
                responding: true,
            },
            min_size: None,
            refuse: false,
            close_on_move: false,
            first_move_offset: None,
        }
    }
}

/// In-memory desktop for tests on any OS.
#[derive(Clone, Debug, Default)]
pub struct FakeDesktop {
    pub monitors: Vec<Monitor>,
    pub windows: BTreeMap<WindowId, FakeWindow>,
    pub exclusive_fullscreen: bool,
    /// After this many successful moves, unplug the monitor with this path.
    pub unplug_after: Option<(usize, String)>,
    /// Every successful `move_window` call, in order.
    pub moves: Vec<(WindowId, Rect)>,
    /// Set once `unplug_after` fired.
    pub unplugged: bool,
}

impl FakeDesktop {
    pub fn add(&mut self, w: FakeWindow) {
        self.windows.insert(w.window.id, w);
    }

    pub fn frame_of(&self, id: u64) -> Option<Rect> {
        self.windows.get(&WindowId(id)).map(|w| w.window.frame)
    }

    /// After an unplug, windows on no monitor are pulled onto the primary
    /// (a simplification of what Windows does).
    fn pull_onscreen(&mut self) {
        let Some(home) = self
            .monitors
            .iter()
            .find(|m| m.primary)
            .or(self.monitors.first())
            .map(|m| m.work_area)
        else {
            return;
        };
        for w in self.windows.values_mut() {
            let f = w.window.frame;
            if !self
                .monitors
                .iter()
                .any(|m| m.bounds.intersection_area(&f) > 0)
            {
                w.window.frame = Rect::new(
                    home.left,
                    home.top,
                    home.left + f.width(),
                    home.top + f.height(),
                );
            }
        }
    }
}

impl Desktop for FakeDesktop {
    fn exclusive_fullscreen_active(&self) -> Result<bool, DesktopError> {
        Ok(self.exclusive_fullscreen)
    }
    fn monitors(&self) -> Result<Vec<Monitor>, DesktopError> {
        Ok(self.monitors.clone())
    }
    fn windows(&self) -> Result<Vec<Window>, DesktopError> {
        Ok(self.windows.values().map(|w| w.window.clone()).collect())
    }
    fn move_window(&mut self, id: WindowId, frame: Rect) -> Result<(), MoveError> {
        let w = self.windows.get_mut(&id).ok_or(MoveError::Gone)?;
        if w.refuse {
            return Err(MoveError::AccessDenied);
        }
        if w.close_on_move {
            self.windows.remove(&id);
            return Err(MoveError::Gone);
        }
        let (mut wd, mut ht) = (frame.width(), frame.height());
        if let Some((mw, mh)) = w.min_size {
            wd = wd.max(mw);
            ht = ht.max(mh);
        }
        let (dx, dy) = w.first_move_offset.take().unwrap_or((0, 0));
        w.window.frame = Rect::new(
            frame.left + dx,
            frame.top + dy,
            frame.left + dx + wd,
            frame.top + dy + ht,
        );
        w.window.state = WindowState::Normal;
        self.moves.push((id, frame));
        if let Some((n, path)) = &self.unplug_after {
            if self.moves.len() == *n {
                let path = path.clone();
                self.monitors.retain(|m| m.device_path != path);
                self.unplug_after = None;
                self.unplugged = true;
            }
        }
        if self.unplugged {
            self.pull_onscreen();
        }
        Ok(())
    }
    fn frame(&self, id: WindowId) -> Result<Rect, MoveError> {
        self.windows
            .get(&id)
            .map(|w| w.window.frame)
            .ok_or(MoveError::Gone)
    }
    fn state(&self, id: WindowId) -> Result<WindowState, MoveError> {
        self.windows
            .get(&id)
            .map(|w| w.window.state)
            .ok_or(MoveError::Gone)
    }
    fn set_state(&mut self, id: WindowId, state: WindowState) -> Result<(), MoveError> {
        let w = self.windows.get_mut(&id).ok_or(MoveError::Gone)?;
        if w.refuse {
            return Err(MoveError::AccessDenied);
        }
        if state == WindowState::Maximized {
            let f = w.window.frame;
            if let Some(m) = self
                .monitors
                .iter()
                .max_by_key(|m| m.bounds.intersection_area(&f))
            {
                w.window.frame = m.work_area;
            }
        }
        w.window.state = state;
        Ok(())
    }
}
