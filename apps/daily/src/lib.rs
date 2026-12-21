pub mod app;
pub mod calculator;
pub mod calendar;
pub mod clock;
pub mod frontend;
pub mod ics;
pub mod notes;
pub mod storage;
pub mod time;
pub mod today;
#[cfg(windows)]
pub mod windows;

pub use app::{Command, Daily, DailyError, Response};
pub use clock::{Clock, ClockNow};
pub use notes::Notes;
