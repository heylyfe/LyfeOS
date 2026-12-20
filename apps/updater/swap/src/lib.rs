mod backend;

#[cfg(test)]
mod tests;

pub use backend::{
    ReplaceApi, RetryPolicy, Sleeper, StdSleeper, SwapError, SwapErrorKind, SwapOperation,
    Win32Api, WindowsSwap,
};
