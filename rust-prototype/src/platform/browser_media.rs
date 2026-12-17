//! Identify browser video pages when SMTC omits PlaybackType. Only inspect a
//! browser window whose active page title matches the current media title.
use crate::native::*;
use windows::{
    core::{Interface, VARIANT},
    Win32::{
        Foundation::HWND,
        System::Com::*,
        UI::{Accessibility::*, WindowsAndMessaging::GetWindowTextW},
    },
};

fn youtube_video_url(value: &str) -> bool {
    let value = value.trim();
    let value = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
        .unwrap_or(value);
    let (host, path) = value.split_once('/').unwrap_or((value, ""));
    let host = host.to_ascii_lowercase();
    let route = path.split(['?', '#']).next().unwrap_or("");
    matches!(
        host.as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com"
    ) && (route == "watch" || route.starts_with("shorts/") || route.starts_with("live/"))
        || host == "youtu.be" && !route.is_empty()
}
struct Candidate {
    title: String,
    processes: Vec<&'static str>,
    windows: Vec<Hwnd>,
}
unsafe extern "system" fn candidate(hwnd: Hwnd, param: isize) -> i32 {
    let state = &mut *(param as *mut Candidate);
    if IsWindowVisible(hwnd) == 0 || !state.processes.contains(&process_name(hwnd).as_str()) {
        return 1;
    }
    let mut text = [0u16; 1024];
    let n = GetWindowTextW(HWND(hwnd as _), &mut text);
    if n > 0
        && String::from_utf16_lossy(&text[..n as usize])
            .to_lowercase()
            .contains(&state.title)
    {
        state.windows.push(hwnd);
    }
    1
}
pub fn is_video(source: &str, title: &str) -> bool {
    let source = source.to_ascii_lowercase();
    let browsers = [
        "chrome", "msedge", "brave", "firefox", "vivaldi", "opera", "chromium",
    ];
    let processes: Vec<_> = browsers
        .into_iter()
        .filter(|p| source.contains(p) || source.contains("chromium"))
        .collect();
    if processes.is_empty() {
        return false;
    }
    if title.trim().is_empty() {
        return false;
    }
    unsafe {
        let mut state = Candidate {
            title: title.to_lowercase(),
            processes,
            windows: vec![],
        };
        EnumWindows(candidate, &mut state as *mut _ as isize);
        if state.windows.is_empty() {
            return false;
        }
        let Ok(automation) =
            CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        let _ = automation.SetConnectionTimeout(500);
        let _ = automation.SetTransactionTimeout(500);
        let Ok(base) = automation.cast::<IUIAutomation>() else {
            return false;
        };
        let Ok(condition) = base.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_EditControlTypeId.0),
        ) else {
            return false;
        };
        for hwnd in state.windows.into_iter().take(2) {
            let result = (|| -> windows::core::Result<bool> {
                let root = base.ElementFromHandle(HWND(hwnd as _))?;
                let address = root.FindFirst(TreeScope_Descendants, &condition)?;
                let value = address
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)?
                    .CurrentValue()?;
                Ok(youtube_video_url(&value.to_string()))
            })();
            if result.unwrap_or(false) {
                return true;
            }
        }
    }
    false
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn video_routes_exclude_music_and_unrelated_hosts() {
        for url in [
            "https://www.youtube.com/watch?v=abc",
            "youtube.com/shorts/abc",
            "https://youtu.be/abc",
            "https://m.youtube.com/live/abc",
        ] {
            assert!(youtube_video_url(url));
        }
        for url in [
            "https://music.youtube.com/watch?v=abc",
            "https://youtube.com.evil.com/watch?v=x",
            "https://youtube.com/results?search_query=watch",
            "https://example.com/watch?v=x",
            "https://www.youtube.com/",
        ] {
            assert!(!youtube_video_url(url));
        }
    }
}
