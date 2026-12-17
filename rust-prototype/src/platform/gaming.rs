//! Foreground games suppress the overlay in every window mode.
use crate::native::*;
use std::{
    collections::HashSet,
    sync::{Arc, RwLock},
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::HWND, Graphics::Gdi::*};

fn excluded_app(path: &str) -> bool {
    let path = path.replace('/', "\\").to_lowercase();
    let file = path.rsplit('\\').next().unwrap_or("");
    let name = file.strip_suffix(".exe").unwrap_or(file);
    // Browsers, launchers and creation tools can also use 3D/fullscreen windows.
    if [
        "chrome",
        "msedge",
        "firefox",
        "brave",
        "opera",
        "vivaldi",
        "chromium",
        "steam",
        "steamwebhelper",
        "epicgameslauncher",
        "unrealeditor",
        "unity",
        "unityhub",
        "blender",
        "obs64",
        "vlc",
        "mpv",
        "wallpaper32",
        "wallpaper64",
        "losslessscaling",
        "godot",
        "code",
        "discord",
        "robloxstudio",
        "robloxstudiobeta",
        "robloxplayerinstaller",
        "robloxcrashhandler",
    ]
    .contains(&name)
        || name.ends_with("-editor")
    {
        return true;
    }
    false
}

fn game_identity(path: &str, class: &str) -> bool {
    if excluded_app(path) {
        return false;
    }
    let path = path.replace('/', "\\").to_lowercase();
    let file = path.rsplit('\\').next().unwrap_or("");
    let name = file.strip_suffix(".exe").unwrap_or(file);
    let compact: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if matches!(
        compact.as_str(),
        "scamwithyourfriends" | "scamwithfriends" | "robloxplayerbeta" | "robloxplayer"
    ) {
        return true;
    }
    if name == "windows10universal" && path.contains("\\robloxcorporation.roblox_") {
        return true;
    }
    if matches!(
        class,
        "UnityWndClass" | "UnrealWindow" | "Valve001" | "WINDOWSCLIENT"
    ) {
        return true;
    }
    // Steam also distributes ordinary software. Require a game window class
    // there instead of hiding every fullscreen app installed through Steam.
    let game_library = [
        "\\steamapps\\common\\",
        "\\gog games\\",
        "\\gog galaxy\\games\\",
    ]
    .iter()
    .any(|part| path.contains(part));
    path.contains("\\xboxgames\\")
        || game_library
            && matches!(
                class,
                "SDL_app" | "SDL2" | "SDL3" | "GLFW30" | "SFML_Window" | "grcWindow"
            )
}

// Optional Windows game-history hint. Exact executable paths only; never match
// unrelated programs by basename. Read in a worker so registry enumeration
// cannot stall animation or input. Missing/disabled Game Bar is harmless.
unsafe fn registered_games() -> HashSet<String> {
    use windows::{
        core::{w, PCWSTR, PWSTR},
        Win32::System::Registry::*,
    };
    let mut paths = HashSet::new();
    let mut key = HKEY::default();
    if RegOpenKeyExW(
        HKEY_CURRENT_USER,
        w!("System\\GameConfigStore\\Children"),
        0,
        KEY_READ,
        &mut key,
    )
    .0 != 0
    {
        return paths;
    }
    for index in 0..4096 {
        let mut name = [0u16; 256];
        let mut length = name.len() as u32;
        if RegEnumKeyExW(
            key,
            index,
            PWSTR(name.as_mut_ptr()),
            &mut length,
            None,
            PWSTR::null(),
            None,
            None,
        )
        .0 != 0
        {
            break;
        }
        let mut value = [0u16; 32768];
        let mut bytes = std::mem::size_of_val(&value) as u32;
        if RegGetValueW(
            key,
            PCWSTR(name.as_ptr()),
            w!("MatchedExeFullPath"),
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .0 == 0
        {
            let count = (bytes as usize / 2).min(value.len());
            let path = String::from_utf16_lossy(&value[..count])
                .trim_end_matches('\0')
                .replace('/', "\\")
                .to_lowercase();
            if path.contains('\\') && path.ends_with(".exe") && !excluded_app(&path) {
                paths.insert(path);
            }
        }
    }
    let _ = RegCloseKey(key);
    paths
}

fn classified_game(path: &str, class: &str, registered: &HashSet<String>) -> bool {
    !excluded_app(path) && (game_identity(path, class) || registered.contains(path))
}

pub struct GameDetector {
    identity: Option<(Hwnd, u32, bool, Instant)>,
    registered: Arc<RwLock<HashSet<String>>>,
}
impl Default for GameDetector {
    fn default() -> Self {
        let registered = Arc::new(RwLock::new(HashSet::new()));
        let weak = Arc::downgrade(&registered);
        std::thread::spawn(move || loop {
            let Some(shared) = weak.upgrade() else {
                break;
            };
            let paths = unsafe { registered_games() };
            if let Ok(mut cache) = shared.write() {
                *cache = paths;
            }
            drop(shared);
            std::thread::sleep(Duration::from_secs(30));
        });
        Self {
            identity: None,
            registered,
        }
    }
}
impl GameDetector {
    pub unsafe fn foreground(&mut self, own: Hwnd) -> bool {
        self.hides_for(GetForegroundWindow(), own)
    }
    pub unsafe fn hides_for(&mut self, window: Hwnd, own: Hwnd) -> bool {
        if window == 0 || window == own || IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(window, 14, &mut cloaked as *mut _ as _, 4);
        if cloaked != 0 {
            return false;
        }
        let monitor = MonitorFromWindow(HWND(window as _), MONITOR_DEFAULTTONULL);
        if monitor.is_invalid()
            || monitor != MonitorFromWindow(HWND(own as _), MONITOR_DEFAULTTONULL)
        {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if let Some((old, old_pid, game, checked)) = self.identity {
            if window == old && pid == old_pid && checked.elapsed() < Duration::from_secs(2) {
                return game;
            }
        }
        // Query only the foreground executable identity, never game memory or modules.
        // Retry failed identities instead of permanently caching access failures.
        let path = process_path(window).replace('/', "\\").to_lowercase();
        let class = class_name(window);
        let game = self
            .registered
            .read()
            .map(|paths| classified_game(&path, &class, &paths))
            .unwrap_or_else(|_| game_identity(&path, &class));
        self.identity = Some((window, pid, game, Instant::now()));
        game
    }
}

// Own-process windows exercise the real Win32 geometry/identity checks without
// launching, focusing, injecting into, or changing any installed game.
pub unsafe fn probe_windows(own: Hwnd) -> Vec<(&'static str, bool)> {
    let monitor = MonitorFromWindow(HWND(own as _), MONITOR_DEFAULTTONULL);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(monitor, &mut info).as_bool() {
        return vec![];
    }
    let m = info.rcMonitor;
    let mut windows = Vec::new();
    let mut results = Vec::new();
    let mut detector = GameDetector::default();
    for (name, class, fullscreen) in [
        ("fullscreen_game", "UnityWndClass", true),
        ("fullscreen_app", "KienOrdinaryFullscreenFixture", true),
        ("windowed_game", "UnityWndClass", false),
        ("roblox_windowed_game", "WINDOWSCLIENT", false),
        ("windowed_app", "KienOrdinaryFullscreenFixture", false),
    ] {
        let class = wide(class);
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WndClass {
            style: 0,
            proc: Some(DefWindowProcW),
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: 0,
            cursor: 0,
            background: 0,
            menu: std::ptr::null(),
            class: class.as_ptr(),
        };
        RegisterClassW(&wc);
        let (x, y, w, h) = if fullscreen {
            (m.left, m.top, m.right - m.left, m.bottom - m.top)
        } else {
            (m.left + 100, m.top + 100, 640, 480)
        };
        let window = CreateWindowExW(
            0x08000080,
            class.as_ptr(),
            wide(name).as_ptr(),
            0x80000000,
            x,
            y,
            w,
            h,
            0,
            0,
            instance,
            std::ptr::null(),
        );
        if window == 0 {
            continue;
        }
        ShowWindow(window, 4);
        results.push((name, detector.hides_for(window, own)));
        windows.push(window);
    }
    for window in windows {
        DestroyWindow(window);
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_game_history_matches_exact_paths_and_respects_app_exclusions() {
        let registered = HashSet::from([
            r"c:\games\custom\play.exe".into(),
            r"c:\chrome\chrome.exe".into(),
            r"c:\roblox\robloxstudiobeta.exe".into(),
        ]);
        assert!(classified_game(
            r"c:\games\custom\play.exe",
            "CustomEngine",
            &registered
        ));
        assert!(!classified_game(
            r"c:\tools\play.exe",
            "CustomEngine",
            &registered
        ));
        assert!(!classified_game(
            r"c:\chrome\chrome.exe",
            "Chrome_WidgetWin_1",
            &registered
        ));
        assert!(!classified_game(
            r"c:\roblox\robloxstudiobeta.exe",
            "WINDOWSCLIENT",
            &registered
        ));
        assert!(classified_game("", "WINDOWSCLIENT", &registered));
        assert!(!classified_game("", "UnknownWindow", &registered));
    }
    #[test]
    fn games_are_identified_without_treating_every_fullscreen_app_as_a_game() {
        for (path, class) in [
            (r"D:\Games\Scam With Your Friends.exe", ""),
            (r"D:\Games\Unknown.exe", "UnityWndClass"),
            (r"D:\Games\Unknown.exe", "UnrealWindow"),
            (
                r"C:\Roblox\Versions\version-a\RobloxPlayerBeta.exe",
                "WINDOWSCLIENT",
            ),
            (
                r"C:\Program Files\WindowsApps\ROBLOXCORPORATION.ROBLOX_1\Windows10Universal.exe",
                "",
            ),
            ("", "WINDOWSCLIENT"),
            (
                r"D:\SteamLibrary\steamapps\common\Example\game.exe",
                "SDL_app",
            ),
            (r"D:\XboxGames\Example\Content\game.exe", ""),
        ] {
            assert!(game_identity(path, class), "{path}");
        }
        for (path, class) in [
            (r"C:\Chrome\chrome.exe", "Chrome_WidgetWin_1"),
            (r"C:\Video\vlc.exe", ""),
            (r"C:\Roblox\RobloxStudioBeta.exe", "WINDOWSCLIENT"),
            (r"C:\Roblox\RobloxCrashHandler.exe", ""),
            (r"C:\Other\Windows10Universal.exe", ""),
            (r"C:\Office\powerpnt.exe", ""),
            (r"C:\Editor\Code.exe", "Chrome_WidgetWin_1"),
            (
                r"D:\Steam\steamapps\common\SomeTool\tool.exe",
                "OrdinaryWindow",
            ),
            (
                r"D:\Steam\steamapps\common\Blender\blender.exe",
                "GHOST_WindowClass",
            ),
            (r"D:\Unreal\UnrealEditor.exe", "UnrealWindow"),
        ] {
            assert!(!game_identity(path, class), "{path}");
        }
    }
}
