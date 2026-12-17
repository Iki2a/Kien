use crate::native::*;
use windows::{
    core::*,
    Win32::{
        Foundation::HWND,
        System::Com::*,
        UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager},
    },
};
pub struct Browser {
    last: Hwnd,
    manager: Option<IVirtualDesktopManager>,
}
impl Browser {
    pub fn new() -> Self {
        Self {
            last: 0,
            manager: unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok() },
        }
    }
    unsafe fn valid(&self, h: Hwnd) -> bool {
        if h == 0 || IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, 14, &mut cloaked as *mut _ as _, 4);
        cloaked == 0
            && self
                .manager
                .as_ref()
                .map(|m| {
                    m.IsWindowOnCurrentVirtualDesktop(HWND(h as _))
                        .map(|b| b.as_bool())
                        .unwrap_or(true)
                })
                .unwrap_or(true)
    }
    pub unsafe fn current(&mut self, own: Hwnd) -> bool {
        let h = GetForegroundWindow();
        if h == 0 {
            return self.valid(self.last);
        }
        if h == own {
            return self.valid(self.last);
        }
        let name = process_name(h);
        let class = class_name(h);
        if [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "TaskListThumbnailWnd",
            "MultitaskingViewFrame",
            "XamlExplorerHostIslandWindow",
        ]
        .contains(&class.as_str())
            && (name == "explorer" || name == "shellexperiencehost")
        {
            return self.valid(self.last);
        }
        let known = [
            "chrome",
            "msedge",
            "firefox",
            "brave",
            "opera",
            "vivaldi",
            "iexplore",
            "chromium",
            "waterfox",
            "librewolf",
            "floorp",
            "zen",
            "thorium",
            "arc",
            "browser",
            "360chrome",
            "yandex",
        ];
        if known.contains(&name.as_str()) && self.valid(h) {
            self.last = h;
            true
        } else {
            self.last = 0;
            false
        }
    }
}
// Explorer private interfaces are queried defensively and released on every attempt.
unsafe fn release(p: *mut std::ffi::c_void) {
    if !p.is_null() {
        let v = *(p as *mut *mut *mut std::ffi::c_void);
        let f: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
            std::mem::transmute(*v.add(2));
        f(p);
    }
}
pub unsafe fn pin(hwnd: Hwnd) -> bool {
    let mut shell = std::ptr::null_mut();
    let cls = GUID::from_u128(0xc2f03a33_21f5_47fa_b4bb_156362a2f239);
    let iid = GUID::from_u128(0x6d5140c1_7436_11ce_8034_00aa006009fa);
    let activation = co_create_raw(&cls, &iid, &mut shell);
    if activation < 0 {
        let _ = std::fs::write(
            crate::model::data_dir().join("pin-error.txt"),
            format!("Activation: {activation:#x}"),
        );
        return false;
    }
    let vt = *(shell as *mut *mut *mut std::ffi::c_void);
    let query: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        *const GUID,
        *const GUID,
        *mut *mut std::ffi::c_void,
    ) -> i32 = std::mem::transmute(*vt.add(3));
    let vid = GUID::from_u128(0x1841c6d7_4f9d_42c0_af41_8747538f10e5);
    let pid = GUID::from_u128(0x4ce81583_1e4c_4632_a621_07a53543148f);
    let service = GUID::from_u128(0xb5a399e7_1c87_46b8_88e9_fc5747b171bd);
    let mut views = std::ptr::null_mut();
    let mut pins = std::ptr::null_mut();
    let mut view = std::ptr::null_mut();
    let mut ok = false;
    let view_result = query(shell, &vid, &vid, &mut views);
    let pin_result = query(shell, &service, &pid, &mut pins);
    let mut detail = format!("Views: {view_result:#x}, pins: {pin_result:#x}");
    if view_result >= 0 && pin_result >= 0 {
        let vt = *(views as *mut *mut *mut std::ffi::c_void);
        let get: unsafe extern "system" fn(
            *mut std::ffi::c_void,
            Hwnd,
            *mut *mut std::ffi::c_void,
        ) -> i32 = std::mem::transmute(*vt.add(6));
        let result = get(views, hwnd, &mut view);
        detail.push_str(&format!(", window: {result:#x}"));
        if result >= 0 && !view.is_null() {
            let vt = *(pins as *mut *mut *mut std::ffi::c_void);
            let pin: unsafe extern "system" fn(
                *mut std::ffi::c_void,
                *mut std::ffi::c_void,
            ) -> i32 = std::mem::transmute(*vt.add(7));
            let result = pin(pins, view);
            detail.push_str(&format!(", pin: {result:#x}"));
            ok = result >= 0;
        }
    }
    release(view);
    release(pins);
    release(views);
    release(shell);
    if !ok {
        let _ = std::fs::write(crate::model::data_dir().join("pin-error.txt"), detail);
    }
    ok
}
#[link(name = "ole32")]
extern "system" {
    #[link_name = "CoCreateInstance"]
    fn create(
        cls: *const GUID,
        outer: *mut std::ffi::c_void,
        context: u32,
        iid: *const GUID,
        result: *mut *mut std::ffi::c_void,
    ) -> i32;
}
unsafe fn co_create_raw(cls: *const GUID, iid: *const GUID, p: *mut *mut std::ffi::c_void) -> i32 {
    create(cls, std::ptr::null_mut(), 23, iid, p)
}
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}
fn current_user_id() -> Option<String> {
    let user = std::env::var("USERNAME").ok()?;
    let user = user.trim();
    if user.is_empty() {
        return None;
    }
    match std::env::var("USERDOMAIN") {
        Ok(domain) if !domain.trim().is_empty() => Some(format!("{}\\{}", domain.trim(), user)),
        _ => Some(user.to_owned()),
    }
}
fn startup_task_xml(user_id: &str, exe_path: &str) -> String {
    let user = xml_escape(user_id);
    let exe = xml_escape(exe_path);
    format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n",
            "<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n",
            "  <Triggers>\r\n",
            "    <LogonTrigger>\r\n",
            "      <Enabled>true</Enabled>\r\n",
            "      <UserId>{user}</UserId>\r\n",
            "    </LogonTrigger>\r\n",
            "  </Triggers>\r\n",
            "  <Principals>\r\n",
            "    <Principal id=\"Author\">\r\n",
            "      <UserId>{user}</UserId>\r\n",
            "      <LogonType>InteractiveToken</LogonType>\r\n",
            "      <RunLevel>LeastPrivilege</RunLevel>\r\n",
            "    </Principal>\r\n",
            "  </Principals>\r\n",
            "  <Settings>\r\n",
            "    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n",
            "    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n",
            "    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n",
            "    <AllowHardTerminate>false</AllowHardTerminate>\r\n",
            "    <StartWhenAvailable>true</StartWhenAvailable>\r\n",
            "    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\r\n",
            "    <AllowStartOnDemand>true</AllowStartOnDemand>\r\n",
            "    <Enabled>true</Enabled>\r\n",
            "    <Hidden>false</Hidden>\r\n",
            "    <RunOnlyIfIdle>false</RunOnlyIfIdle>\r\n",
            "    <WakeToRun>false</WakeToRun>\r\n",
            "    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n",
            "    <Priority>4</Priority>\r\n",
            "  </Settings>\r\n",
            "  <Actions Context=\"Author\">\r\n",
            "    <Exec>\r\n",
            "      <Command>{exe}</Command>\r\n",
            "      <Arguments>--startup</Arguments>\r\n",
            "    </Exec>\r\n",
            "  </Actions>\r\n",
            "</Task>\r\n"
        ),
        user = user,
        exe = exe
    )
}
fn schtasks_path() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
        .join("System32\\schtasks.exe")
}
fn startup_task_name() -> &'static str {
    if cfg!(feature = "production") {
        "Kien-Startup"
    } else {
        "KienRustPrototype-Startup"
    }
}
fn delete_startup_task(name: &str) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(schtasks_path())
        .args(["/Delete", "/TN", name, "/F"])
        .creation_flags(0x08000000)
        .output();
}
fn create_high_priority_logon_task(exe_path: &str) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    let user_id = current_user_id()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "Missing USERNAME"))?;
    let xml = startup_task_xml(&user_id, exe_path);
    let mut utf16 = Vec::with_capacity(2 + xml.len() * 2);
    utf16.extend_from_slice(&[0xff, 0xfe]);
    for unit in xml.encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    let temp = std::env::temp_dir().join(format!("kien-startup-{}.xml", std::process::id()));
    std::fs::write(&temp, &utf16)?;
    let output = std::process::Command::new(schtasks_path())
        .args(["/Create", "/TN", startup_task_name(), "/XML"])
        .arg(&temp)
        .arg("/F")
        .creation_flags(0x08000000)
        .output();
    let _ = std::fs::remove_file(&temp);
    let output = output?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        Err(std::io::Error::other(format!(
            "schtasks failed: {} {}",
            stderr.trim(),
            stdout.trim()
        )))
    }
}
fn set_run_registry(enable: bool, exe_path: Option<&str>) -> std::io::Result<()> {
    use windows::Win32::System::Registry::*;
    unsafe {
        let mut key = HKEY::default();
        let status = RegCreateKeyW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            &mut key,
        );
        if status.0 != 0 {
            return Err(std::io::Error::from_raw_os_error(status.0 as i32));
        }
        let name = crate::native::wide(if cfg!(feature = "production") {
            "Kien"
        } else {
            "KienRustPrototype"
        });
        let result = if enable {
            let exe = exe_path.unwrap_or_default();
            let path = format!("\"{exe}\" --startup");
            let bytes: Vec<u8> = path
                .encode_utf16()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes)
                .collect();
            RegSetValueExW(key, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(&bytes))
        } else {
            RegDeleteValueW(key, PCWSTR(name.as_ptr()))
        };
        if cfg!(feature = "production") {
            let _ = RegDeleteValueW(key, w!("NotchLiteV2"));
        }
        let _ = RegCloseKey(key);
        if result.0 == 0 || (!enable && result.0 == 2) {
            Ok(())
        } else {
            Err(std::io::Error::from_raw_os_error(result.0 as i32))
        }
    }
}
pub fn startup(enable: bool) -> std::io::Result<()> {
    if cfg!(feature = "production") {
        delete_startup_task("NotchLiteV2-Startup");
    }
    if !enable {
        delete_startup_task(startup_task_name());
        return set_run_registry(false, None);
    }
    let exe = std::env::current_exe()?.display().to_string();
    // Register an immediate Above-Normal priority Logon task so Kien bypasses
    // Windows' ~10s CurrentVersion\Run delay and launches ahead of heavy startup apps.
    match create_high_priority_logon_task(&exe) {
        Ok(()) => {
            // Remove the slower Run key so Kien is never launched twice.
            let _ = set_run_registry(false, None);
            Ok(())
        }
        Err(_) => {
            // Fall back to HKCU\...\Run if Task Scheduler is restricted by policy.
            delete_startup_task(startup_task_name());
            set_run_registry(true, Some(&exe))
        }
    }
}
#[cfg(test)]
mod startup_tests {
    use super::*;
    #[test]
    fn high_priority_logon_task_xml_escapes_and_sets_immediate_above_normal_boot() {
        let xml = startup_task_xml("PC\\User&1", "C:\\Program Files\\Kien & Friends\\Kien.exe");
        assert!(xml.contains("<LogonTrigger>"));
        assert!(!xml.contains("<Delay>"));
        assert!(xml.contains("<Priority>4</Priority>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<UserId>PC\\User&amp;1</UserId>"));
        assert!(xml.contains("<Command>C:\\Program Files\\Kien &amp; Friends\\Kien.exe</Command>"));
        assert!(xml.contains("<Arguments>--startup</Arguments>"));
    }
}
