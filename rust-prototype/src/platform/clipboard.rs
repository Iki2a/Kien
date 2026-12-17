//! Text clipboard access for the in-memory Shelf history.
use crate::native::Hwnd;

pub const WM_CLIPBOARDUPDATE: u32 = 0x031d;
const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 2;
const MAX_UNITS: usize = 16_384;

#[link(name = "user32")]
extern "system" {
    fn AddClipboardFormatListener(hwnd: Hwnd) -> i32;
    fn RemoveClipboardFormatListener(hwnd: Hwnd) -> i32;
    fn OpenClipboard(hwnd: Hwnd) -> i32;
    fn CloseClipboard() -> i32;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn GetClipboardData(format: u32) -> isize;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, memory: isize) -> isize;
}
#[link(name = "kernel32")]
extern "system" {
    fn GlobalSize(memory: isize) -> usize;
    fn GlobalFree(memory: isize) -> isize;
}

pub unsafe fn listen(hwnd: Hwnd) -> bool {
    AddClipboardFormatListener(hwnd) != 0
}
pub unsafe fn stop(hwnd: Hwnd) {
    RemoveClipboardFormatListener(hwnd);
}
pub unsafe fn read_text() -> Option<String> {
    if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 || OpenClipboard(0) == 0 {
        return None;
    }
    let value = (|| {
        let memory = GetClipboardData(CF_UNICODETEXT);
        if memory == 0 {
            return None;
        }
        let count = (GlobalSize(memory) / 2).min(MAX_UNITS);
        if count == 0 {
            return None;
        }
        let ptr = crate::native::GlobalLock(memory) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(ptr, count);
        let end = units.iter().position(|&unit| unit == 0).unwrap_or(count);
        let text = String::from_utf16_lossy(&units[..end]);
        crate::native::GlobalUnlock(memory);
        (!text.trim().is_empty()).then_some(text)
    })();
    CloseClipboard();
    value
}
pub unsafe fn write_text(hwnd: Hwnd, text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    if OpenClipboard(hwnd) == 0 {
        return false;
    }
    let result = (|| {
        let memory = crate::native::GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        if memory == 0 {
            return false;
        }
        let ptr = crate::native::GlobalLock(memory) as *mut u16;
        if ptr.is_null() {
            GlobalFree(memory);
            return false;
        }
        std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
        crate::native::GlobalUnlock(memory);
        if EmptyClipboard() == 0 || SetClipboardData(CF_UNICODETEXT, memory) == 0 {
            GlobalFree(memory);
            return false;
        }
        true
    })();
    CloseClipboard();
    result
}
