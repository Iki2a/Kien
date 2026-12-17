#![allow(non_snake_case, dead_code)]
use std::{ffi::c_void, ptr::null};
pub type Hwnd = isize;
pub type Handle = isize;
pub const WM_UI_EVENT: u32 = 0x8001;
pub const WM_FOCUS_EVENT: u32 = 0x8002;
pub const WM_CREATE: u32 = 1;
pub const WM_DESTROY: u32 = 2;
pub const WM_CLOSE: u32 = 0x10;
pub const WM_SYSCOMMAND: u32 = 0x112;
pub const SC_CLOSE: usize = 0xf060;
pub const WM_TIMER: u32 = 0x113;
pub const WM_PAINT: u32 = 0xf;
pub const WM_MOUSEMOVE: u32 = 0x200;
pub const WM_LBUTTONDOWN: u32 = 0x201;
pub const WM_LBUTTONUP: u32 = 0x202;
pub const WM_MOUSELEAVE: u32 = 0x2a3;
pub const WM_RBUTTONUP: u32 = 0x205;
pub const WM_LBUTTONDBLCLK: u32 = 0x203;
pub const WM_NCHITTEST: u32 = 0x84;
pub const WM_MOUSEWHEEL: u32 = 0x20a;
pub const WM_MOUSEHWHEEL: u32 = 0x20e;
pub const WM_DROPFILES: u32 = 0x233;
pub const WM_TRAY: u32 = 0x8010;
pub const WM_POWERBROADCAST: u32 = 0x218;
pub const TIMER_CLOCK: usize = 1;
pub const TIMER_ANIMATION: usize = 2;
pub const TIMER_COLLAPSE: usize = 3;
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Size {
    pub cx: i32,
    pub cy: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Margins {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct AccentPolicy {
    pub state: i32,
    pub flags: i32,
    pub gradient_color: u32,
    pub animation_id: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WindowCompositionAttributeData {
    pub attribute: i32,
    pub data: *mut c_void,
    pub size: usize,
}
#[repr(C)]
#[derive(Default)]
pub struct Msg {
    pub hwnd: Hwnd,
    pub message: u32,
    pub wparam: usize,
    pub lparam: isize,
    pub time: u32,
    pub pt: Point,
    pub private: u32,
}
pub type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;
#[repr(C)]
pub struct WndClass {
    pub style: u32,
    pub proc: Option<WndProc>,
    pub cls_extra: i32,
    pub wnd_extra: i32,
    pub instance: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub background: Handle,
    pub menu: *const u16,
    pub class: *const u16,
}
#[repr(C)]
pub struct TrackMouse {
    pub size: u32,
    pub flags: u32,
    pub hwnd: Hwnd,
    pub hover_time: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BlendFunction {
    pub operation: u8,
    pub flags: u8,
    pub alpha: u8,
    pub format: u8,
}
#[repr(C)]
#[derive(Default)]
pub struct BitmapInfoHeader {
    pub size: u32,
    pub width: i32,
    pub height: i32,
    pub planes: u16,
    pub bits: u16,
    pub compression: u32,
    pub image_size: u32,
    pub xppm: i32,
    pub yppm: i32,
    pub colors: u32,
    pub important: u32,
}
#[repr(C)]
pub struct BitmapInfo {
    pub header: BitmapInfoHeader,
    pub colors: [u32; 1],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PowerStatus {
    pub ac: u8,
    pub flag: u8,
    pub percent: u8,
    pub reserved: u8,
    pub life: u32,
    pub full_life: u32,
}
#[repr(C)]
pub struct NotifyIcon {
    pub size: u32,
    pub hwnd: Hwnd,
    pub id: u32,
    pub flags: u32,
    pub callback: u32,
    pub icon: Handle,
    pub tip: [u16; 128],
    pub state: u32,
    pub state_mask: u32,
    pub info: [u16; 256],
    pub version: u32,
    pub info_title: [u16; 64],
    pub info_flags: u32,
    pub guid: [u8; 16],
    pub balloon_icon: Handle,
}
impl Default for NotifyIcon {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
pub struct DropFiles {
    pub offset: u32,
    pub point: Point,
    pub nonclient: i32,
    pub wide: i32,
}
#[repr(C)]
pub struct KeyboardData {
    pub key: u32,
    pub scan: u32,
    pub flags: u32,
    pub time: u32,
    pub extra: usize,
}
pub type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;
pub type WinEventProc = unsafe extern "system" fn(Handle, u32, Hwnd, i32, i32, u32, u32);
#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(class: *const WndClass) -> u16;
    pub fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: Handle,
        instance: Handle,
        param: *const c_void,
    ) -> Hwnd;
    pub fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub fn DestroyWindow(hwnd: Hwnd) -> i32;
    pub fn ShowWindow(hwnd: Hwnd, show: i32) -> i32;
    pub fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const Msg) -> i32;
    pub fn DispatchMessageW(msg: *const Msg) -> isize;
    pub fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, h: i32, flags: u32)
        -> i32;
    pub fn GetSystemMetrics(index: i32) -> i32;
    pub fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    pub fn GetDpiForSystem() -> u32;
    pub fn GetCursorPos(point: *mut Point) -> i32;
    pub fn WindowFromPoint(point: Point) -> Hwnd;
    pub fn ScreenToClient(hwnd: Hwnd, point: *mut Point) -> i32;
    pub fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    pub fn SetTimer(hwnd: Hwnd, id: usize, milliseconds: u32, callback: *const c_void) -> usize;
    pub fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
    pub fn TrackMouseEvent(track: *mut TrackMouse) -> i32;
    pub fn SetCapture(hwnd: Hwnd) -> Hwnd;
    pub fn ReleaseCapture() -> i32;
    pub fn GetAsyncKeyState(key: i32) -> i16;
    pub fn GetForegroundWindow() -> Hwnd;
    pub fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    pub fn GetClassNameW(hwnd: Hwnd, name: *mut u16, length: i32) -> i32;
    pub fn IsWindow(hwnd: Hwnd) -> i32;
    pub fn IsWindowVisible(hwnd: Hwnd) -> i32;
    pub fn IsIconic(hwnd: Hwnd) -> i32;
    pub fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
    pub fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    pub fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    pub fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
    pub fn MessageBoxW(hwnd: Hwnd, text: *const u16, title: *const u16, flags: u32) -> i32;
    pub fn CreatePopupMenu() -> Handle;
    pub fn AppendMenuW(menu: Handle, flags: u32, id: usize, label: *const u16) -> i32;
    pub fn TrackPopupMenu(
        menu: Handle,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: Hwnd,
        rect: *const Rect,
    ) -> u32;
    pub fn DestroyMenu(menu: Handle) -> i32;
    pub fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    pub fn RegisterWindowMessageW(name: *const u16) -> u32;
    pub fn EnumWindows(
        callback: unsafe extern "system" fn(Hwnd, isize) -> i32,
        param: isize,
    ) -> i32;
    pub fn SetWinEventHook(
        min: u32,
        max: u32,
        module: Handle,
        proc: Option<WinEventProc>,
        pid: u32,
        tid: u32,
        flags: u32,
    ) -> Handle;
    pub fn UnhookWinEvent(hook: Handle) -> i32;
    pub fn SetWindowsHookExW(
        id: i32,
        proc: Option<HookProc>,
        module: Handle,
        thread: u32,
    ) -> Handle;
    pub fn CallNextHookEx(hook: Handle, code: i32, message: usize, data: isize) -> isize;
    pub fn UnhookWindowsHookEx(hook: Handle) -> i32;
    pub fn ShowWindowAsync(hwnd: Hwnd, show: i32) -> i32;
    pub fn GetDC(hwnd: Hwnd) -> Handle;
    pub fn ReleaseDC(hwnd: Hwnd, dc: Handle) -> i32;
    pub fn UpdateLayeredWindow(
        hwnd: Hwnd,
        dst: Handle,
        point: *const Point,
        size: *const Size,
        src: Handle,
        origin: *const Point,
        color: u32,
        blend: *const BlendFunction,
        flags: u32,
    ) -> i32;
    pub fn keybd_event(key: u8, scan: u8, flags: u32, extra: usize);
    pub fn FindWindowExW(parent: Hwnd, after: Hwnd, class: *const u16, title: *const u16) -> Hwnd;
    pub fn SetFocus(hwnd: Hwnd) -> Hwnd;
}
pub unsafe fn set_window_composition_attribute(
    hwnd: Hwnd,
    data: *mut WindowCompositionAttributeData,
) -> i32 {
    let user32 = GetModuleHandleW(wide("user32.dll").as_ptr());
    if user32 == 0 {
        return 0;
    }
    let proc = GetProcAddress(user32, b"SetWindowCompositionAttribute\0".as_ptr());
    if proc.is_null() {
        return 0;
    }
    let func: unsafe extern "system" fn(Hwnd, *mut WindowCompositionAttributeData) -> i32 =
        std::mem::transmute(proc);
    func(hwnd, data)
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> Handle;
    pub fn GetProcAddress(module: Handle, name: *const u8) -> *const c_void;
    pub fn GetSystemPowerStatus(status: *mut PowerStatus) -> i32;
    pub fn GetCurrentProcessId() -> u32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    pub fn CloseHandle(handle: Handle) -> i32;
    pub fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        path: *mut u16,
        size: *mut u32,
    ) -> i32;
    pub fn CreateMutexW(attributes: *const c_void, owner: i32, name: *const u16) -> Handle;
    pub fn GetLastError() -> u32;
    pub fn GlobalAlloc(flags: u32, size: usize) -> Handle;
    pub fn GlobalLock(memory: Handle) -> *mut c_void;
    pub fn GlobalUnlock(memory: Handle) -> i32;
    pub fn GetLocaleInfoEx(locale: *const u16, lctype: u32, data: *mut u16, len: i32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(dc: Handle) -> Handle;
    pub fn DeleteDC(dc: Handle) -> i32;
    pub fn CreateDIBSection(
        dc: Handle,
        info: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: Handle,
        offset: u32,
    ) -> Handle;
    pub fn SelectObject(dc: Handle, object: Handle) -> Handle;
    pub fn DeleteObject(object: Handle) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(message: u32, data: *const NotifyIcon) -> i32;
    pub fn ShellExecuteW(
        hwnd: Hwnd,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        directory: *const u16,
        show: i32,
    ) -> Handle;
    pub fn DragAcceptFiles(hwnd: Hwnd, accept: i32);
    pub fn DragQueryFileW(drop: Handle, index: u32, name: *mut u16, count: u32) -> u32;
    pub fn DragFinish(drop: Handle);
    pub fn SHCreateMemStream(bytes: *const u8, size: u32) -> *mut c_void;
}
#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(hwnd: Hwnd, attribute: u32, data: *const c_void, size: u32)
        -> i32;
    pub fn DwmGetWindowAttribute(hwnd: Hwnd, attribute: u32, data: *mut c_void, size: u32) -> i32;
    pub fn DwmExtendFrameIntoClientArea(hwnd: Hwnd, margins: *const Margins) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    pub fn OleInitialize(reserved: *const c_void) -> i32;
    pub fn OleUninitialize();
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub unsafe fn error_dialog(text: &str) {
    MessageBoxW(
        0,
        wide(text).as_ptr(),
        wide(crate::model::app_name()).as_ptr(),
        0x10,
    );
}
pub unsafe fn open_file(path: &str) {
    ShellExecuteW(
        0,
        wide("open").as_ptr(),
        wide(path).as_ptr(),
        null(),
        null(),
        1,
    );
}
pub unsafe fn power() -> PowerStatus {
    let mut p = PowerStatus::default();
    p.percent = 255;
    GetSystemPowerStatus(&mut p);
    p
}
pub unsafe fn user_country_code() -> String {
    let mut buf = [0u16; 16];
    let n = GetLocaleInfoEx(null(), 0x005A, buf.as_mut_ptr(), buf.len() as i32);
    if n > 1 {
        String::from_utf16_lossy(&buf[..(n - 1) as usize])
    } else {
        "ID".into()
    }
}
pub unsafe fn process_path(hwnd: Hwnd) -> String {
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    process_path_for_pid(pid)
}
pub unsafe fn process_path_for_pid(pid: u32) -> String {
    let handle = OpenProcess(0x1000, 0, pid);
    if handle == 0 {
        return String::new();
    };
    let mut buffer = vec![0u16; 1024];
    let mut count = buffer.len() as u32;
    let result = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut count);
    CloseHandle(handle);
    if result == 0 {
        return String::new();
    };
    String::from_utf16_lossy(&buffer[..count as usize])
}
pub unsafe fn process_name(hwnd: Hwnd) -> String {
    let path = process_path(hwnd);
    std::path::Path::new(&path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}
pub unsafe fn class_name(hwnd: Hwnd) -> String {
    let mut b = [0u16; 256];
    let n = GetClassNameW(hwnd, b.as_mut_ptr(), 256);
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
pub unsafe fn files_from_drop(drop: Handle) -> Vec<String> {
    let count = DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0);
    let mut out = Vec::new();
    for i in 0..count {
        let len = DragQueryFileW(drop, i, std::ptr::null_mut(), 0);
        let mut b = vec![0u16; len as usize + 1];
        let n = DragQueryFileW(drop, i, b.as_mut_ptr(), len + 1);
        if n > 0 {
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
    }
    out
}
