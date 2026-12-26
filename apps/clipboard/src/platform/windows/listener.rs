use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use crate::platform::{ClipboardError, ClipboardListener, Waker};

const WM_QUIT: u32 = 0x0012;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_CLIPBOARDUPDATE: u32 = 0x031d;
const GWLP_USERDATA: i32 = -21;

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        extended_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        parameter: *mut c_void,
    ) -> *mut c_void;
    fn DestroyWindow(window: *mut c_void) -> i32;
    fn DefWindowProcW(window: *mut c_void, message: u32, wparam: usize, lparam: isize) -> isize;
    fn SetWindowLongPtrW(window: *mut c_void, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(window: *mut c_void, index: i32) -> isize;
    fn AddClipboardFormatListener(window: *mut c_void) -> i32;
    fn RemoveClipboardFormatListener(window: *mut c_void) -> i32;
    fn GetMessageW(message: *mut Message, window: *mut c_void, minimum: u32, maximum: u32) -> i32;
    fn TranslateMessage(message: *const Message) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn PostQuitMessage(exit_code: i32);
    fn PostThreadMessageW(thread_id: u32, message: u32, wparam: usize, lparam: isize) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetCurrentThreadId() -> u32;
    fn GetLastError() -> u32;
}

#[repr(C)]
struct WndClassW {
    style: u32,
    window_procedure: Option<unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize>,
    class_extra: i32,
    window_extra: i32,
    instance: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
struct CreateStructW {
    create_params: *mut c_void,
    instance: *mut c_void,
    menu: *mut c_void,
    parent: *mut c_void,
    height: i32,
    width: i32,
    y: i32,
    x: i32,
    style: i32,
    name: *const u16,
    class: *const u16,
    extended_style: u32,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Message {
    window: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: Point,
    private: u32,
}

struct Ready {
    result: Result<(), ClipboardError>,
    thread_id: u32,
}

struct ListenerParameter {
    sender: mpsc::Sender<()>,
    waker: Option<Waker>,
    ownership: Arc<AtomicBool>,
}

pub struct WindowsClipboardListener {
    thread: Option<JoinHandle<()>>,
    thread_id: u32,
    receiver: Receiver<()>,
    running: bool,
    waker: Option<Waker>,
}

impl Default for WindowsClipboardListener {
    fn default() -> Self {
        let (_sender, receiver) = mpsc::channel();
        Self {
            thread: None,
            thread_id: 0,
            receiver,
            running: false,
            waker: None,
        }
    }
}

impl ClipboardListener for WindowsClipboardListener {
    fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    fn start(&mut self) -> Result<(), ClipboardError> {
        if self.running {
            return Ok(());
        }
        let (sender, receiver) = mpsc::channel();
        let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
        let waker = self.waker.clone();
        let thread = thread::spawn(move || listener_main(sender, waker, ready_sender));
        let ready = ready_receiver
            .recv()
            .map_err(|_| ClipboardError::Unavailable("listener startup"))?;
        self.thread_id = ready.thread_id;
        self.receiver = receiver;
        match ready.result {
            Ok(()) => {
                self.thread = Some(thread);
                self.running = true;
                Ok(())
            }
            Err(error) => {
                let _ = thread.join();
                Err(error)
            }
        }
    }

    fn stop(&mut self) -> Result<(), ClipboardError> {
        if !self.running {
            return Ok(());
        }
        if unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) } == 0 {
            return Err(ClipboardError::Os {
                operation: "stop listener",
                code: unsafe { GetLastError() },
            });
        }
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| ClipboardError::Unavailable("listener shutdown"))?;
        }
        self.running = false;
        Ok(())
    }

    fn take_changed(&mut self) -> bool {
        self.receiver.try_iter().last().is_some()
    }

    fn is_running(&self) -> bool {
        self.running
    }
}

impl Drop for WindowsClipboardListener {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn listener_main(sender: mpsc::Sender<()>, waker: Option<Waker>, ready: mpsc::SyncSender<Ready>) {
    let thread_id = unsafe { GetCurrentThreadId() };
    let class_name: Vec<u16> = "ClipboardForegroundListener\0".encode_utf16().collect();
    let instance = unsafe { GetModuleHandleW(null()) };
    let class = WndClassW {
        style: 0,
        window_procedure: Some(listener_window_procedure),
        class_extra: 0,
        window_extra: 0,
        instance,
        icon: null_mut(),
        cursor: null_mut(),
        background: null_mut(),
        menu_name: null(),
        class_name: class_name.as_ptr(),
    };
    unsafe {
        RegisterClassW(&class);
    }
    let ownership = Arc::new(AtomicBool::new(false));
    let parameter = Box::into_raw(Box::new(ListenerParameter {
        sender,
        waker,
        ownership: Arc::clone(&ownership),
    }));
    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            (-3_isize) as *mut c_void,
            null_mut(),
            instance,
            parameter.cast(),
        )
    };
    if window.is_null() {
        if !ownership.load(Ordering::Acquire) {
            unsafe {
                drop(Box::from_raw(parameter));
            }
        }
        let _ = ready.send(Ready {
            result: Err(last_error("create listener window")),
            thread_id,
        });
        return;
    }
    if unsafe { AddClipboardFormatListener(window) } == 0 {
        let error = last_error("add clipboard listener");
        unsafe {
            DestroyWindow(window);
        }
        let _ = ready.send(Ready {
            result: Err(error),
            thread_id,
        });
        return;
    }
    if ready
        .send(Ready {
            result: Ok(()),
            thread_id,
        })
        .is_err()
    {
        unsafe {
            RemoveClipboardFormatListener(window);
            DestroyWindow(window);
        }
        return;
    }
    let mut message = unsafe { std::mem::zeroed::<Message>() };
    loop {
        let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if result <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    unsafe {
        RemoveClipboardFormatListener(window);
        DestroyWindow(window);
    }
}

unsafe extern "system" fn listener_window_procedure(
    window: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == WM_NCCREATE {
        let create = unsafe { &*(lparam as *const CreateStructW) };
        let parameter = create.create_params as *mut ListenerParameter;
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, parameter as isize);
            if let Some(parameter) = parameter.as_mut() {
                parameter.ownership.store(true, Ordering::Release);
            }
        }
    } else if message == WM_CLIPBOARDUPDATE {
        let parameter =
            unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const ListenerParameter;
        if let Some(parameter) = unsafe { parameter.as_ref() } {
            let _ = parameter.sender.send(());
            if let Some(waker) = &parameter.waker {
                waker();
            }
        }
        return 0;
    } else if message == WM_NCDESTROY {
        let parameter =
            unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *mut ListenerParameter;
        if !parameter.is_null() {
            unsafe {
                drop(Box::from_raw(parameter));
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            }
        }
        unsafe {
            PostQuitMessage(0);
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn last_error(operation: &'static str) -> ClipboardError {
    ClipboardError::Os {
        operation,
        code: unsafe { GetLastError() },
    }
}
