use std::{
    env, io,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

static CANCEL: AtomicBool = AtomicBool::new(false);
#[link(name = "kernel32")]
extern "system" {
    fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
}
extern "system" fn on_control(event: u32) -> i32 {
    if event > 1 {
        return 0;
    }
    CANCEL.store(true, Ordering::Relaxed);
    1
}
fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [snapshot, output] = &args[..] else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: storage-feed SNAPSHOT OUTPUT",
        ));
    };
    // Console-less callers can use the library callback for cancellation.
    if unsafe { SetConsoleCtrlHandler(on_control, 1) } == 0 {
        return Err(io::Error::last_os_error());
    }
    lyfe_storage::feed::export(snapshot, output, || CANCEL.load(Ordering::Relaxed))
}
