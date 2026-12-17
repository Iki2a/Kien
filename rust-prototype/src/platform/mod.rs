mod audio;
mod bluetooth;
mod brightness;
mod browser_media;
pub mod clipboard;
mod control_volume;
pub mod drop;
pub mod flyouts;
pub mod gaming;
mod media;
pub mod player_audio;
pub mod shell;
pub use audio::start_audio;
pub use bluetooth::start_bluetooth;
pub use brightness::start_brightness;
pub use media::start_media;
struct Apartment(bool);
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}
thread_local! {static APARTMENT:Apartment=Apartment(unsafe{windows::Win32::System::Com::CoInitializeEx(
    None,
    windows::Win32::System::Com::COINIT_MULTITHREADED,
).is_ok()});}
pub fn initialize() {
    APARTMENT.with(|_| {});
}
pub fn probe_brightness() {
    use crate::{
        model::{data_dir, Event},
        runtime::UiSender,
    };
    use std::{
        sync::{
            atomic::{AtomicBool, AtomicIsize, Ordering},
            mpsc, Arc,
        },
        time::{Duration, Instant},
    };
    let (events, rx) = mpsc::channel();
    let (tx, commands) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    start_brightness(
        UiSender {
            tx: events,
            window: Arc::new(AtomicIsize::new(0)),
        },
        stop.clone(),
        commands,
    );
    let baseline = rx.recv_timeout(Duration::from_secs(3)).ok().and_then(|e| {
        if let Event::Brightness(p) = e {
            Some(p)
        } else {
            None
        }
    });
    let report = if let Some(original) = baseline {
        let target = if original < 100 {
            original + 1
        } else {
            original - 1
        };
        let start = Instant::now();
        let _ = tx.send(target);
        let mut elapsed = None;
        while start.elapsed() < Duration::from_secs(3) {
            if let Ok(Event::Brightness(p)) = rx.recv_timeout(Duration::from_millis(100)) {
                if p == target {
                    elapsed = Some(start.elapsed().as_millis());
                    break;
                }
            }
        }
        let _ = tx.send(original);
        let restore = Instant::now();
        let mut restored = false;
        while restore.elapsed() < Duration::from_secs(3) {
            if let Ok(Event::Brightness(p)) = rx.recv_timeout(Duration::from_millis(100)) {
                if p == original {
                    restored = true;
                    break;
                }
            }
        }
        serde_json::json!({"original":original,"target":target,"event_latency_ms":elapsed,"restored":restored})
    } else {
        serde_json::json!({"error":"Brightness not available; no change made"})
    };
    stop.store(true, Ordering::Release);
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(data_dir().join("brightness-probe.json"), report.to_string());
}
