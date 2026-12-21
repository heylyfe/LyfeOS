pub mod app;
pub mod calculator;
pub mod clock;
pub mod frontend;
pub mod notes;
pub mod storage;
pub mod time;
#[cfg(windows)]
pub mod windows;

pub use app::{Command, Daily, DailyError, Response};
pub use clock::{Clock, ClockNow};
pub use notes::Notes;
