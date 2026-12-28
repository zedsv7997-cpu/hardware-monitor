//! Reads the sensors in a thread of its own, because now and then the energy meters take a second to answer. The
//! windows would not react to the mouse meanwhile.

use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::PostMessageW,
};

use crate::sensors::{Reading, Sensors};

pub struct Reader {
    /// Whether to report the reading
    requests: Sender<bool>,
    readings: Receiver<Reading>,
}

impl Reader {
    /// `window` gets `message` when there is something to `take`.
    pub fn new(window: HWND, message: u32) -> Self {
        let (requests, requested) = channel();
        let (finished, readings) = channel();
        let window = window.0 as usize; // only a number may go to another thread
        thread::spawn(move || {
            let mut sensors = Sensors::default();
            for report in requested {
                let reading = sensors.read();
                if report {
                    let _ = finished.send(reading);
                    let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
                }
            }
        });
        Self { requests, readings }
    }

    /// Lets the averages count from here.
    pub fn begin(&self) {
        let _ = self.requests.send(false);
    }

    pub fn request(&self) {
        let _ = self.requests.send(true);
    }

    /// The newest reading that has arrived
    pub fn take(&self) -> Option<Reading> {
        self.readings.try_iter().last()
    }
}
