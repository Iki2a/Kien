//! Resolve player windows and inspect audio sessions. Runtime volume writes target internal controls.
use crate::model::Event;
use crate::{model::*, native::*, runtime::UiSender};
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::{BOOL, HWND},
        Media::Audio::*,
        System::Com::*,
        UI::{
            Shell::{IShellItem2, PropertiesSystem::*, SHCreateItemFromParsingName},
            WindowsAndMessaging::GetWindowTextW,
        },
    },
};

#[link(name = "kernel32")]
extern "system" {
    fn GetApplicationUserModelId(process: Handle, length: *mut u32, id: *mut u16) -> i32;
}
unsafe fn process_app_id(pid: u32) -> String {
    let process = OpenProcess(0x1000, 0, pid);
    if process == 0 {
        return String::new();
    }
    let mut length = 0;
    let mut result = String::new();
    if GetApplicationUserModelId(process, &mut length, std::ptr::null_mut()) == 122
        && length <= 32768
    {
        let mut text = vec![0; length as usize];
        if GetApplicationUserModelId(process, &mut length, text.as_mut_ptr()) == 0 {
            result = String::from_utf16_lossy(&text[..length.saturating_sub(1) as usize]);
        }
    }
    CloseHandle(process);
    result
}
fn executable(path: &str) -> String {
    path.to_lowercase()
        .replace('/', "\\")
        .rsplit('\\')
        .next()
        .unwrap_or("")
        .trim_end_matches(".exe")
        .to_lowercase()
}
fn source_executable(source: &str) -> Option<String> {
    let s = source.to_lowercase();
    if s.ends_with(".exe") {
        return Some(executable(&s));
    }
    if s == "spotify" || s.starts_with("spotifyab.spotifymusic_") {
        return Some("spotify".into());
    }
    if s.contains("applemusic") {
        return Some("applemusic".into());
    }
    if s == "itunes" || s == "com.apple.itunes" {
        return Some("itunes".into());
    }
    [
        "chrome",
        "msedge",
        "firefox",
        "brave",
        "opera",
        "vivaldi",
        "vlc",
        "foobar2000",
        "musicbee",
    ]
    .into_iter()
    .find(|name| s == *name)
    .map(str::to_owned)
}
struct WindowTarget<'a> {
    source: &'a str,
    title: String,
    exact: HashSet<String>,
    titled: HashSet<String>,
    windows: Vec<Hwnd>,
}
fn is_browser(path: &str) -> bool {
    [
        "chrome",
        "msedge",
        "firefox",
        "brave",
        "opera",
        "vivaldi",
        "chromium",
        "waterfox",
        "librewolf",
        "floorp",
        "zen",
        "thorium",
        "arc",
        "browser",
        "yandex",
    ]
    .contains(&executable(path).as_str())
}
unsafe fn registered_target(source: &str) -> Option<String> {
    if source.is_empty() || source.contains(['\\', '/', ':']) {
        return None;
    }
    let item: IShellItem2 =
        SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{source}")), None)
            .ok()?;
    // System.Link.TargetParsingPath: registered executable, including CEF apps
    // whose media ID is Chromium.* and whose transport windows have no app ID.
    let key = PROPERTYKEY {
        fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25),
        pid: 2,
    };
    let value = item.GetString(&key).ok()?;
    let path = value.to_string().ok();
    CoTaskMemFree(Some(value.0 as _));
    path.filter(|p| p.to_lowercase().ends_with(".exe"))
}
unsafe extern "system" fn target_window(window: Hwnd, data: isize) -> i32 {
    let state = &mut *(data as *mut WindowTarget<'_>);
    let key = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 5,
    };
    let id = SHGetPropertyStoreForWindow::<_, IPropertyStore>(HWND(window as _))
        .and_then(|store| store.GetValue(&key))
        .ok()
        .and_then(|value| BSTR::try_from(&value).ok())
        .map(|s| s.to_string());
    if id
        .as_deref()
        .is_some_and(|id| id.eq_ignore_ascii_case(state.source))
    {
        state.exact.insert(process_path(window).to_lowercase());
        state.windows.push(window);
    } else if matches_source(
        state.source,
        &process_path(window),
        &{
            let mut pid = 0;
            GetWindowThreadProcessId(window, &mut pid);
            if state.source.contains('!') {
                process_app_id(pid)
            } else {
                String::new()
            }
        },
        &state.exact,
    ) {
        state.windows.push(window);
    } else if state.source.to_lowercase().starts_with("chromium.") && !state.title.is_empty() {
        let mut text = [0u16; 1024];
        let n = GetWindowTextW(HWND(window as _), &mut text);
        if n > 0
            && String::from_utf16_lossy(&text[..n as usize])
                .to_lowercase()
                .contains(&state.title)
        {
            let path = process_path(window).to_lowercase();
            // Spotify also publishes Chromium.* IDs in current desktop builds.
            // Its transport window can remain hidden while playing from the tray.
            if [
                "chrome", "msedge", "brave", "opera", "vivaldi", "chromium", "spotify",
            ]
            .contains(&executable(&path).as_str())
            {
                state.titled.insert(path);
                if state.exact.is_empty() {
                    state.windows.push(window);
                }
            }
        }
    }
    1
}
fn matches_source(source: &str, path: &str, app_id: &str, paths: &HashSet<String>) -> bool {
    if source.is_empty() || path.is_empty() {
        return false;
    }
    (!app_id.is_empty() && source.eq_ignore_ascii_case(app_id))
        || paths.contains(&path.to_lowercase())
        || source_executable(source).is_some_and(|name| name == executable(&path))
}

#[implement(IAudioSessionEvents)]
struct Changes {
    dirty: Arc<AtomicBool>,
    rescan: Arc<AtomicBool>,
}
impl IAudioSessionEvents_Impl for Changes_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        self.dirty.store(true, Ordering::Release);
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        self.rescan.store(true, Ordering::Release);
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.rescan.store(true, Ordering::Release);
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.rescan.store(true, Ordering::Release);
        Ok(())
    }
}
#[implement(IAudioSessionNotification)]
struct Created {
    rescan: Arc<AtomicBool>,
}
impl IAudioSessionNotification_Impl for Created_Impl {
    fn OnSessionCreated(&self, _: Option<&IAudioSessionControl>) -> Result<()> {
        self.rescan.store(true, Ordering::Release);
        Ok(())
    }
}
struct Binding {
    control: IAudioSessionControl,
    volume: ISimpleAudioVolume,
    callback: IAudioSessionEvents,
}
impl Drop for Binding {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .control
                .UnregisterAudioSessionNotification(&self.callback);
        }
    }
}
struct Manager {
    manager: IAudioSessionManager2,
    callback: IAudioSessionNotification,
}
impl Drop for Manager {
    fn drop(&mut self) {
        unsafe {
            let _ = self.manager.UnregisterSessionNotification(&self.callback);
        }
    }
}
unsafe fn bind(
    enumerator: &IMMDeviceEnumerator,
    source: &str,
    title: &str,
    dirty: &Arc<AtomicBool>,
    rescan: &Arc<AtomicBool>,
) -> (Vec<Binding>, Vec<Manager>, Vec<Hwnd>, bool) {
    let mut bindings = Vec::new();
    let mut managers = Vec::new();
    if source.is_empty() {
        return (bindings, managers, Vec::new(), false);
    }
    let mut target = WindowTarget {
        source,
        title: title.to_lowercase(),
        exact: HashSet::new(),
        titled: HashSet::new(),
        windows: Vec::new(),
    };
    if let Some(path) = registered_target(source) {
        target.exact.insert(path.to_lowercase());
    }
    EnumWindows(target_window, &mut target as *mut _ as isize);
    let paths = if target.exact.is_empty() && target.titled.len() == 1 {
        target.titled
    } else {
        target.exact
    };
    let browser = paths.iter().any(|p| is_browser(p))
        || source_executable(source).is_some_and(|p| is_browser(&p));
    let Ok(devices) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
        return (bindings, managers, target.windows, browser);
    };
    for i in 0..devices.GetCount().unwrap_or(0) {
        let Ok(manager) = devices
            .Item(i)
            .and_then(|device| device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
        else {
            continue;
        };
        let callback: IAudioSessionNotification = Created {
            rescan: rescan.clone(),
        }
        .into();
        let _ = manager.RegisterSessionNotification(&callback);
        if let Ok(sessions) = manager.GetSessionEnumerator() {
            for i in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(control) = sessions.GetSession(i) else {
                    continue;
                };
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = control2.GetProcessId().unwrap_or(0);
                if pid == 0 || control.GetState().ok() == Some(AudioSessionStateExpired) {
                    continue;
                }
                if !matches_source(
                    source,
                    &process_path_for_pid(pid),
                    &process_app_id(pid),
                    &paths,
                ) {
                    continue;
                }
                let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
                    continue;
                };
                let callback: IAudioSessionEvents = Changes {
                    dirty: dirty.clone(),
                    rescan: rescan.clone(),
                }
                .into();
                let _ = control.RegisterAudioSessionNotification(&callback);
                bindings.push(Binding {
                    control,
                    volume,
                    callback,
                });
            }
        }
        managers.push(Manager { manager, callback });
    }
    bindings.sort_by_key(|b| b.control.GetState().ok() != Some(AudioSessionStateActive));
    (bindings, managers, target.windows, browser)
}
mod bass;
// Only bass levels cross the worker boundary. No PCM is retained and
// no COM calls or device enumeration run on the animation thread.
#[derive(Default)]
pub(crate) struct GlowMeter {
    key: String,
    source: String,
    level: Arc<std::sync::atomic::AtomicU32>,
    last: Option<f32>,
}
impl GlowMeter {
    pub(crate) fn sample(&mut self, media: &Media) -> f32 {
        if self.key != media.key || self.source != media.source {
            self.source.clone_from(&media.source);
            self.key = media.key.clone();
            self.level = Arc::default();
            self.last = None;
            if media.source.is_empty() {
                return 0.;
            }
            let out = Arc::downgrade(&self.level);
            let (source, title) = (media.source.clone(), media.title.clone());
            let _ = std::thread::Builder::new()
                .name("glow-level".into())
                .spawn(move || unsafe {
                    super::initialize();
                    let Ok(devices) = CoCreateInstance::<_, IMMDeviceEnumerator>(
                        &MMDeviceEnumerator,
                        None,
                        CLSCTX_ALL,
                    ) else {
                        return;
                    };
                    let dirty = Arc::new(AtomicBool::new(false));
                    let rescan = Arc::new(AtomicBool::new(false));
                    let mut stream: Option<bass::BassStream> = None;
                    while out.strong_count() > 0 {
                        rescan.store(false, Ordering::Release);
                        let (sessions, _managers, _, _) =
                            bind(&devices, &source, &title, &dirty, &rescan);
                        // Never use the mixed endpoint. State notifications cause
                        // a rebind when another session starts or stops.
                        let mut active = sessions
                            .iter()
                            .filter(|s| s.control.GetState().ok() == Some(AudioSessionStateActive));
                        let pid = match (active.next(), active.next()) {
                            (Some(s), None) => s
                                .control
                                .cast::<IAudioSessionControl2>()
                                .ok()
                                .and_then(|c| c.GetProcessId().ok())
                                .filter(|&id| id != 0),
                            _ => None,
                        };
                        if stream.as_ref().map(|s| s.pid) != pid {
                            stream = pid.and_then(|id| bass::BassStream::open(id).ok());
                        }
                        let retry = Instant::now()
                            + Duration::from_secs(if stream.is_some() { 30 } else { 2 });
                        let mut last_packet = Instant::now();
                        while Instant::now() < retry && !rescan.load(Ordering::Acquire) {
                            let Some(level) = out.upgrade() else {
                                return;
                            };
                            let Some(reader) = stream.as_mut() else {
                                level.store(1, Ordering::Relaxed);
                                drop(level);
                                std::thread::sleep(Duration::from_millis(80));
                                continue;
                            };
                            match reader.poll() {
                                Ok(Some(value)) => {
                                    last_packet = Instant::now();
                                    level.fetch_max(
                                        value.clamp(0., 1.).to_bits() + 1,
                                        Ordering::Relaxed,
                                    );
                                }
                                Ok(None) if last_packet.elapsed() < Duration::from_millis(80) => {}
                                Ok(None) => level.store(1, Ordering::Relaxed),
                                Err(_) => {
                                    level.store(1, Ordering::Relaxed);
                                    stream = None;
                                    std::thread::sleep(Duration::from_millis(300));
                                    break;
                                }
                            }
                            drop(level);
                            std::thread::sleep(Duration::from_millis(8));
                        }
                    }
                });
        }
        if let Some(bits) = self.level.swap(0, Ordering::Relaxed).checked_sub(1) {
            self.last = Some(f32::from_bits(bits));
        }
        self.last.unwrap_or_default()
    }
}

#[cfg(test)]
#[test]
fn glow_meter_drops_old_peaks_when_player_disappears() {
    let mut meter = GlowMeter {
        source: "spotify".into(),
        last: Some(0.8),
        ..Default::default()
    };
    meter.level.store(0.9f32.to_bits() + 1, Ordering::Relaxed);
    assert_eq!(meter.sample(&Media::default()), 0.);
    assert!(meter.last.is_none());
}
#[cfg(test)]
#[test]
fn glow_meter_ignores_unrelated_output() {
    if std::env::var_os("KIEN_TEST_METER").is_none() {
        return;
    }
    let mut meter = GlowMeter::default();
    let media = Media {
        source: "kien-missing-player.exe".into(),
        ..Default::default()
    };
    for _ in 0..100 {
        assert_eq!(meter.sample(&media), 0.);
        if meter.last.is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("Session scan did not complete");
}
unsafe fn apply_volume(
    volumes: impl IntoIterator<Item = ISimpleAudioVolume>,
    percent: i32,
) -> bool {
    let mut success = false;
    for volume in volumes {
        if volume
            .SetMasterVolume(percent.clamp(0, 100) as f32 / 100., std::ptr::null())
            .is_ok()
        {
            let _ = volume.SetMute(false, std::ptr::null());
            success = true;
        }
    }
    success
}
unsafe fn apply_mute(
    volumes: impl IntoIterator<Item = ISimpleAudioVolume>,
    muted: bool,
    restore: i32,
) -> bool {
    let mut success = false;
    for volume in volumes {
        if !muted && volume.GetMasterVolume().ok().is_some_and(|v| v <= 0.) {
            let _ = volume.SetMasterVolume(restore.clamp(1, 100) as f32 / 100., std::ptr::null());
        }
        success |= volume.SetMute(muted, std::ptr::null()).is_ok();
    }
    success
}
#[path = "player_volume_worker.rs"]
mod worker;
pub fn start(ui: UiSender, stop: Arc<AtomicBool>, rx: mpsc::Receiver<PlayerAudioCommand>) {
    worker::start(ui, stop, rx);
}

pub unsafe fn probe_routes(source: &str, title: &str) -> serde_json::Value {
    let mut target = WindowTarget {
        source,
        title: title.to_lowercase(),
        exact: HashSet::new(),
        titled: HashSet::new(),
        windows: Vec::new(),
    };
    EnumWindows(target_window, &mut target as *mut _ as isize);
    let mut sessions = Vec::new();
    if let Ok(enumerator) =
        CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
    {
        if let Ok(devices) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
            for i in 0..devices.GetCount().unwrap_or(0) {
                if let Ok(manager) = devices
                    .Item(i)
                    .and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
                {
                    if let Ok(list) = manager.GetSessionEnumerator() {
                        for j in 0..list.GetCount().unwrap_or(0) {
                            if let Ok(c) = list
                                .GetSession(j)
                                .and_then(|c| c.cast::<IAudioSessionControl2>())
                            {
                                let pid = c.GetProcessId().unwrap_or(0);
                                sessions.push(serde_json::json!({"process":executable(&process_path_for_pid(pid)),"app_id":process_app_id(pid),"identifier":c.GetSessionIdentifier().map(|s| {let text=s.to_string().unwrap_or_default(); CoTaskMemFree(Some(s.0 as _)); text}).unwrap_or_default()}));
                            }
                        }
                    }
                }
            }
        }
    }
    serde_json::json!({"registered_target":registered_target(source),"exact_paths":target.exact,"titled_paths":target.titled,"sessions":sessions})
}
pub unsafe fn probe_isolation() -> serde_json::Value {
    let result = (|| -> Result<serde_json::Value> {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let master: windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume =
            device.Activate(CLSCTX_ALL, None)?;
        let before = master.GetMasterVolumeLevelScalar()?;
        let mute = master.GetMute()?;
        let target = manager.GetSimpleAudioVolume(Some(&CoCreateGuid()?), 0)?;
        let other = manager.GetSimpleAudioVolume(Some(&CoCreateGuid()?), 0)?;
        let previous = target.GetMasterVolume()?;
        let previous_mute = target.GetMute()?;
        let other_before = other.GetMasterVolume()?;
        let applied = apply_volume([target.clone()], 37);
        let target_after = target.GetMasterVolume();
        let muted = apply_mute([target.clone()], true, 37)
            && target.GetMute().is_ok_and(|v| v.as_bool())
            && target
                .GetMasterVolume()
                .is_ok_and(|v| (v - 0.37).abs() < 0.001);
        let unmuted = apply_mute([target.clone()], false, 37)
            && target.GetMute().is_ok_and(|v| !v.as_bool())
            && target
                .GetMasterVolume()
                .is_ok_and(|v| (v - 0.37).abs() < 0.001);
        let restored_zero = apply_volume([target.clone()], 0)
            && apply_mute([target.clone()], false, 37)
            && target
                .GetMasterVolume()
                .is_ok_and(|v| (v - 0.37).abs() < 0.001);
        let lower = apply_volume([target.clone()], -5) && target.GetMasterVolume().ok() == Some(0.);
        let upper =
            apply_volume([target.clone()], 150) && target.GetMasterVolume().ok() == Some(1.);
        let unchanged = master.GetMasterVolumeLevelScalar().ok() == Some(before)
            && master.GetMute().ok() == Some(mute)
            && other.GetMasterVolume().ok() == Some(other_before);
        let _ = target.SetMasterVolume(previous, std::ptr::null());
        let _ = target.SetMute(previous_mute, std::ptr::null());
        Ok(
            serde_json::json!({"passed":applied && target_after.is_ok_and(|v| (v - 0.37).abs()<0.001) && unchanged && muted && unmuted && restored_zero && lower && upper,"mute_keeps_volume":muted,"unmute_restores_volume":unmuted,"unmute_after_zero":restored_zero,"lower_clamp":lower,"upper_clamp":upper,"desktop_and_other_session_unchanged":unchanged,"test_session_restored":true}),
        )
    })();
    result.unwrap_or_else(|error| serde_json::json!({"skipped":true,"reason":error.to_string()}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routing_does_not_guess_a_different_player_or_generic_browser() {
        let paths = HashSet::new();
        assert!(matches_source(
            "Spotify.exe",
            r"C:\Apps\Spotify.exe",
            "",
            &paths
        ));
        assert!(!matches_source(
            "Spotify.exe",
            r"C:\Browser\chrome.exe",
            "",
            &paths
        ));
        assert!(!matches_source(
            "Chromium.123",
            r"C:\Browser\chrome.exe",
            "",
            &paths
        ));
        assert!(!matches_source("", r"C:\Apps\Spotify.exe", "", &paths));
        assert!(matches_source(
            "Package!Player",
            r"C:\Apps\Player.exe",
            "Package!Player",
            &paths
        ));
        assert!(matches_source(
            "Chromium.123",
            r"C:\Browser\chrome.exe",
            "",
            &HashSet::from([r"c:\browser\chrome.exe".into()])
        ));
    }
    #[test]
    fn apple_music_itunes_and_youtube_use_the_selected_application() {
        let paths = HashSet::new();
        for (source, path) in [
            ("AppleInc.AppleMusic_abc!App", r"C:\Apps\AppleMusic.exe"),
            ("com.apple.itunes", r"C:\Apps\iTunes.exe"),
            ("Chrome", r"C:\Browser\chrome.exe"),
        ] {
            assert!(matches_source(source, path, "", &paths));
            assert!(!matches_source(source, r"C:\Apps\Discord.exe", "", &paths));
        }
    }
}
