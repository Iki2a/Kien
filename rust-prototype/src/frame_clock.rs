//! One coalesced UI message per compositor refresh, suspended completely at rest.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Condvar, Mutex,
};
use std::thread::JoinHandle;
use std::time::Duration;
pub const WM_FRAME: u32 = 0x8040;
static PENDING: AtomicBool = AtomicBool::new(false);
pub fn acknowledge() {
    PENDING.store(false, Ordering::Release);
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmFlush() -> i32;
}
struct State {
    active: bool,
    desktop: bool,
    slow: bool,
    stop: bool,
}
pub struct FrameClock {
    state: Arc<(Mutex<State>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}
impl FrameClock {
    pub fn new(hwnd: isize) -> Self {
        let state = Arc::new((
            Mutex::new(State {
                active: false,
                desktop: false,
                slow: false,
                stop: false,
            }),
            Condvar::new(),
        ));
        PENDING.store(false, Ordering::Release);
        let shared = state.clone();
        let worker = std::thread::spawn(move || loop {
            let (lock, wake) = &*shared;
            let mut s = lock.lock().unwrap();
            while !s.active && !s.desktop && !s.stop {
                s = wake.wait(s).unwrap();
            }
            if s.stop {
                break;
            }
            let slow = s.slow && !s.desktop;
            drop(s);
            if slow {
                std::thread::sleep(Duration::from_millis(48));
            }
            let before = std::time::Instant::now();
            unsafe {
                if DwmFlush() < 0 {
                    std::thread::sleep(Duration::from_millis(16));
                }
            }
            // DWM can return immediately when composition is unavailable/minimized.
            if before.elapsed() < Duration::from_millis(2) {
                std::thread::sleep(Duration::from_millis(8));
            }
            let state = shared.0.lock().unwrap();
            if !state.active && !state.desktop {
                continue;
            }
            drop(state);
            if !PENDING.swap(true, Ordering::AcqRel) {
                if unsafe { crate::native::PostMessageW(hwnd, WM_FRAME, 0, 0) } == 0 {
                    PENDING.store(false, Ordering::Release);
                }
            }
        });
        Self {
            state,
            worker: Some(worker),
        }
    }
    pub fn active(&self, active: bool) {
        let mut s = self.state.0.lock().unwrap();
        s.active = active;
        if !active {
            s.slow = false;
        }
        drop(s);
        if active {
            self.state.1.notify_one();
        }
    }
    pub fn set_slow(&self, slow: bool) {
        self.state.0.lock().unwrap().slow = slow;
    }
    pub fn desktop(&self, active: bool) {
        let mut state = self.state.0.lock().unwrap();
        if active && !state.desktop {
            self.state.1.notify_one();
        }
        state.desktop = active;
    }
}
impl Drop for FrameClock {
    fn drop(&mut self) {
        {
            let mut s = self.state.0.lock().unwrap();
            s.stop = true;
            s.active = false;
        }
        self.state.1.notify_one();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
