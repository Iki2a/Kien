use crate::{
    model::{now_ms, AudioCommand, Event, HudKind},
    native::*,
};
use std::sync::{
    atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering},
    mpsc::Sender,
    OnceLock,
};
pub static AUDIO_READY: AtomicBool = AtomicBool::new(false);
pub static BRIGHTNESS_READY: AtomicBool = AtomicBool::new(false);
static CHANNEL: OnceLock<Sender<AudioCommand>> = OnceLock::new();
static HUD_EVENTS: OnceLock<crate::runtime::UiSender> = OnceLock::new();
static VOLUME_ENABLED: AtomicBool = AtomicBool::new(true);
static BRIGHTNESS_ENABLED: AtomicBool = AtomicBool::new(true);
pub fn set_enabled(volume: bool, brightness: bool) {
    VOLUME_ENABLED.store(volume, Ordering::Relaxed);
    BRIGHTNESS_ENABLED.store(brightness, Ordering::Relaxed);
}
fn use_custom_flyout(
    volume: bool,
    volume_enabled: bool,
    brightness_enabled: bool,
    audio_ready: bool,
    brightness_ready: bool,
) -> bool {
    if volume {
        volume_enabled && audio_ready
    } else {
        brightness_enabled && brightness_ready
    }
}
static NAVIGATION: AtomicI64 = AtomicI64::new(0);
static VOLUME: AtomicI64 = AtomicI64::new(0);
static SWALLOWED: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn keyboard(code: i32, message: usize, data: isize) -> isize {
    if code >= 0 {
        let key = (*(data as *const KeyboardData)).key;
        let down = message == 0x100 || message == 0x104;
        if key == 0x14 && (message == 0x101 || message == 0x105) {
            if let Some(ui) = HUD_EVENTS.get() {
                let enabled =
                    windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x14) & 1 != 0;
                ui.send(Event::Indicator {
                    kind: HudKind::CapsLock,
                    text: format!("Caps Lock {}", if enabled { "on" } else { "off" }),
                });
            }
        }
        let win = GetAsyncKeyState(0x5b) < 0 || GetAsyncKeyState(0x5c) < 0;
        let control = GetAsyncKeyState(0x11) < 0;
        if down && win && ((control && [0x25, 0x27, 0x44, 0x73].contains(&key)) || key == 9) {
            NAVIGATION.store(now_ms() + 2000, Ordering::Relaxed);
        }
        if (0xad..=0xaf).contains(&key) {
            if down {
                VOLUME.store(now_ms(), Ordering::Relaxed);
            }
            let mask = 1 << (key - 0xad);
            if down && VOLUME_ENABLED.load(Ordering::Relaxed) && AUDIO_READY.load(Ordering::Relaxed)
            {
                if CHANNEL
                    .get()
                    .map(|c| {
                        c.send(match key {
                            0xad => AudioCommand::Mute,
                            0xae => AudioCommand::Step(-2),
                            _ => AudioCommand::Step(2),
                        })
                        .is_ok()
                    })
                    .unwrap_or(false)
                {
                    SWALLOWED.fetch_or(mask, Ordering::Relaxed);
                    VOLUME.store(now_ms(), Ordering::Relaxed);
                    return 1;
                }
            } else if !down && SWALLOWED.fetch_and(!mask, Ordering::Relaxed) & mask != 0 {
                return 1;
            }
        }
    }
    CallNextHookEx(0, code, message, data)
}
unsafe extern "system" fn shown(
    _: Handle,
    _: u32,
    hwnd: Hwnd,
    obj: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if hwnd == 0 || obj != 0 || child != 0 || now_ms() < NAVIGATION.load(Ordering::Relaxed) {
        return;
    }
    let class = class_name(hwnd);
    let modern = class == "XamlExplorerHostIslandWindow";
    if !modern && class != "NativeHWNDHost" {
        return;
    }
    let volume = now_ms() - VOLUME.load(Ordering::Relaxed) < 1000;
    if !use_custom_flyout(
        volume,
        VOLUME_ENABLED.load(Ordering::Relaxed),
        BRIGHTNESS_ENABLED.load(Ordering::Relaxed),
        AUDIO_READY.load(Ordering::Relaxed),
        BRIGHTNESS_READY.load(Ordering::Relaxed),
    ) {
        return;
    }
    if process_name(hwnd) != "explorer" {
        return;
    }
    let child_class = wide(if modern {
        "Windows.UI.Composition.DesktopWindowContentBridge"
    } else {
        "DirectUIHWND"
    });
    let child_title = wide("DesktopWindowXamlSource");
    let child = FindWindowExW(
        hwnd,
        0,
        child_class.as_ptr(),
        if modern {
            child_title.as_ptr()
        } else {
            std::ptr::null()
        },
    );
    if child == 0 {
        return;
    }
    let module = GetModuleHandleW(wide("user32.dll").as_ptr());
    let proc = GetProcAddress(module, b"GetWindowBand\0".as_ptr());
    if proc.is_null() {
        return;
    }
    let get: unsafe extern "system" fn(Hwnd, *mut u32) -> i32 = std::mem::transmute(proc);
    let mut band = 0;
    if get(hwnd, &mut band) != 0 && band == 18 {
        ShowWindowAsync(hwnd, 0);
    }
}
pub struct Hooks {
    keyboard: Handle,
    event: Handle,
}
impl Hooks {
    pub unsafe fn new(audio: Sender<AudioCommand>, ui: crate::runtime::UiSender) -> Self {
        let _ = CHANNEL.set(audio);
        let _ = HUD_EVENTS.set(ui);
        Self {
            keyboard: SetWindowsHookExW(13, Some(keyboard), GetModuleHandleW(std::ptr::null()), 0),
            event: SetWinEventHook(0x8002, 0x8002, 0, Some(shown), 0, 0, 2),
        }
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        unsafe {
            if self.keyboard != 0 {
                UnhookWindowsHookEx(self.keyboard);
            }
            if self.event != 0 {
                UnhookWinEvent(self.event);
            }
        }
        AUDIO_READY.store(false, Ordering::Relaxed);
        BRIGHTNESS_READY.store(false, Ordering::Relaxed);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabled_or_unready_hud_leaves_windows_flyouts_alone() {
        assert!(!use_custom_flyout(true, false, true, true, true));
        assert!(!use_custom_flyout(true, true, true, false, true));
        assert!(!use_custom_flyout(false, true, false, true, true));
        assert!(!use_custom_flyout(false, true, true, true, false));
        assert!(use_custom_flyout(true, true, false, true, false));
        assert!(use_custom_flyout(false, false, true, false, true));
    }
}
