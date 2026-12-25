use std::ffi::c_void;
use std::ptr::{null, null_mut};

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpConnect(
        session: *mut c_void,
        host: *const u16,
        port: u16,
        reserved: u32,
    ) -> *mut c_void;
    fn WinHttpOpenRequest(
        connection: *mut c_void,
        verb: *const u16,
        path: *const u16,
        version: *const u16,
        referer: *const u16,
        accept: *const *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSetTimeouts(
        handle: *mut c_void,
        resolve: i32,
        connect: i32,
        send: i32,
        receive: i32,
    ) -> i32;
    fn WinHttpSetOption(
        handle: *mut c_void,
        option: u32,
        buffer: *const c_void,
        length: u32,
    ) -> i32;
    fn WinHttpSendRequest(
        request: *mut c_void,
        headers: *const u16,
        header_len: u32,
        body: *const c_void,
        body_len: u32,
        total: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: *mut c_void, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: *mut c_void,
        info: u32,
        name: *const u16,
        buffer: *mut c_void,
        size: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpQueryDataAvailable(request: *mut c_void, available: *mut u32) -> i32;
    fn WinHttpReadData(request: *mut c_void, buffer: *mut c_void, size: u32, read: *mut u32)
        -> i32;
    fn WinHttpCloseHandle(handle: *mut c_void) -> i32;
}
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
fn checked(value: *mut c_void) -> Result<Handle, String> {
    if value.is_null() {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(Handle(value))
    }
}
fn ok(value: i32) -> Result<(), String> {
    if value == 0 {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(())
    }
}
pub fn get(url: &str, limit: usize) -> Result<Vec<u8>, String> {
    request(url, limit, None)
}

// Keep credentials scoped to the Spotify API, including on redirects.
pub fn spotify_search(query: &str, token: &str) -> Result<Vec<u8>, String> {
    if token.is_empty() || token.len() > 8192 || !token.bytes().all(|v| v.is_ascii_graphic()) {
        return Err("Invalid Spotify access token".into());
    }
    let url = format!(
        "https://api.spotify.com/v1/search?type=track&limit=10&q={}",
        urlencoding::encode(query)
    );
    request(&url, 1024 * 1024, Some(token))
}

fn request(url: &str, limit: usize, bearer: Option<&str>) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or("HTTPS required")?;
    let (host, path) = rest
        .split_once('/')
        .map(|(h, p)| (h, format!("/{p}")))
        .unwrap_or((rest, "/".into()));
    if host.is_empty() || host.contains('@') {
        return Err("Invalid HTTPS host".into());
    }
    unsafe {
        let session = checked(WinHttpOpen(
            wide(concat!(
                "Kien/",
                env!("CARGO_PKG_VERSION"),
                " (https://github.com/Iki2a/Kien)"
            ))
            .as_ptr(),
            4,
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000))?;
        let connection = checked(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let request = checked(WinHttpOpenRequest(
            connection.0,
            wide("GET").as_ptr(),
            wide(&path).as_ptr(),
            null(),
            null(),
            null(),
            0x00800000,
        ))?;
        let header = bearer.map(|token| wide(&format!("Authorization: Bearer {token}\r\n")));
        let (ptr, len) = if let Some(ref header) = header {
            // WINHTTP_OPTION_REDIRECT_POLICY / WINHTTP_OPTION_REDIRECT_POLICY_NEVER.
            let never = 0u32;
            ok(WinHttpSetOption(
                request.0,
                88,
                (&never as *const u32).cast(),
                4,
            ))?;
            (header.as_ptr(), (header.len() - 1) as u32)
        } else {
            (null(), 0)
        };
        ok(WinHttpSendRequest(request.0, ptr, len, null(), 0, 0, 0))?;
        ok(WinHttpReceiveResponse(request.0, null_mut()))?;
        let mut status = 0u32;
        let mut size = 4u32;
        ok(WinHttpQueryHeaders(
            request.0,
            19 | 0x20000000,
            null(),
            &mut status as *mut _ as _,
            &mut size,
            null_mut(),
        ))?;
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        let mut bytes = Vec::new();
        loop {
            let mut available = 0;
            ok(WinHttpQueryDataAvailable(request.0, &mut available))?;
            if available == 0 {
                break;
            }
            if bytes.len() + available as usize > limit {
                return Err("Response exceeds size limit".into());
            }
            let start = bytes.len();
            bytes.resize(start + available as usize, 0);
            let mut read = 0;
            ok(WinHttpReadData(
                request.0,
                bytes[start..].as_mut_ptr() as _,
                available,
                &mut read,
            ))?;
            bytes.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }
        Ok(bytes)
    }
}
pub fn json(url: &str) -> Result<serde_json::Value, String> {
    serde_json::from_slice(&get(url, 8 * 1024 * 1024)?).map_err(|e| e.to_string())
}
