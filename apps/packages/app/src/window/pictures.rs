//! Threads that fetch icons and screenshots. What shows now comes first, and
//! what was scrolled past is not fetched at all.

use super::{post, News};
use crate::net;
use backgrounds_core::{photo, wallpaper::Com32};
use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex};
use windows_sys::Win32::Foundation::HWND;

/// A picture's address and its size. An icon is a square that keeps what is
/// see-through; anything else is cropped to its size.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub address: String,
    pub width: i32,
    pub height: i32,
}

impl Key {
    pub fn icon(address: String, side: i32) -> Self {
        Self {
            address,
            width: side,
            height: side,
        }
    }
}

#[derive(Default)]
struct Queue {
    wanted: Vec<Key>,
    busy: HashSet<Key>,
}

#[derive(Clone, Default)]
pub struct Orders(Arc<(Mutex<Queue>, Condvar)>);

impl Orders {
    pub fn start(window: HWND) -> Self {
        let orders = Self::default();
        let window = window as isize;
        for _ in 0..6 {
            let orders = orders.clone();
            std::thread::spawn(move || {
                // Pictures cannot be read without it.
                let _com = Com32::start();
                while orders.work(window).is_some() {}
            });
        }
        std::thread::spawn(net::clean);
        orders
    }

    /// Everything that is needed now, the most important one first.
    pub fn want(&self, mut keys: Vec<Key>) {
        let (queue, bell) = &*self.0;
        if let Ok(mut queue) = queue.lock() {
            keys.retain(|key| !queue.busy.contains(key));
            keys.reverse();
            queue.wanted = keys;
            bell.notify_all();
        }
    }

    /// Makes one picture. `None` when the window is gone.
    fn work(&self, window: isize) -> Option<()> {
        let (queue, bell) = &*self.0;
        let mut open = queue.lock().ok()?;
        let key = loop {
            match open.wanted.pop() {
                Some(key) => break key,
                None => open = bell.wait(open).ok()?,
            }
        };
        open.busy.insert(key.clone());
        drop(open);
        let (width, height) = (key.width as u32, key.height as u32);
        let pixels = net::picture(&key.address).and_then(|bytes| {
            if width == height {
                photo::read_icon(&bytes, width).ok()
            } else {
                photo::read_bytes(&bytes, width, height).ok()
            }
        });
        queue.lock().ok()?.busy.remove(&key);
        post(window, News::Picture(key, pixels)).then_some(())
    }
}
