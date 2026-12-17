//! Direct player controls. Never changes Windows application or endpoint volume.
use crate::native::*;
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::{
    core::*,
    Win32::{Foundation::HWND, System::Com::*, UI::Accessibility::*},
};
// IAccessible2 numerical-value interface (IA2 IDL). Calling the provider
// directly avoids the UIA compatibility proxy's focus/restore behavior.
windows::core::imp::define_interface!(
    AccessibleValue,
    AccessibleValueVtbl,
    0x35855b5b_c566_4fd0_a7b1_e65465600394
);
#[repr(C)]
pub struct AccessibleValueVtbl {
    base: windows::core::IUnknown_Vtbl,
    current: unsafe extern "system" fn(*mut std::ffi::c_void, *mut VARIANT) -> HRESULT,
    set_current: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        std::mem::ManuallyDrop<VARIANT>,
    ) -> HRESULT,
    maximum: unsafe extern "system" fn(*mut std::ffi::c_void, *mut VARIANT) -> HRESULT,
    minimum: unsafe extern "system" fn(*mut std::ffi::c_void, *mut VARIANT) -> HRESULT,
}
unsafe fn native_value(element: &IUIAutomationElement) -> Option<AccessibleValue> {
    let legacy = element
        .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
            UIA_LegacyIAccessiblePatternId,
        )
        .ok()?;
    let accessible = legacy.GetIAccessible().ok()?;
    accessible
        .cast()
        .or_else(|_| {
            accessible
                .cast::<IServiceProvider>()?
                .QueryService::<AccessibleValue>(&IAccessible::IID)
        })
        .ok()
}
unsafe fn native_window_value(window: Hwnd) -> Option<AccessibleValue> {
    let mut raw = std::ptr::null_mut();
    AccessibleObjectFromWindow(
        HWND(window as _),
        0xfffffffcu32,
        &IAccessible::IID,
        &mut raw,
    )
    .ok()?;
    if raw.is_null() {
        return None;
    }
    let root = IAccessible::from_raw(raw);
    let mut queue = std::collections::VecDeque::from([root]);
    let mut visited = 0;
    while let Some(node) = queue.pop_front() {
        visited += 1;
        if visited > 2000 {
            return None;
        }
        let child_self = VARIANT::from(0i32);
        if node
            .get_accName(&child_self)
            .ok()
            .is_some_and(|n| volume_label(&n.to_string()))
            && node
                .get_accRole(&child_self)
                .ok()
                .and_then(|r| i32::try_from(&r).ok())
                == Some(0x33)
        {
            if let Ok(value) = node.cast::<AccessibleValue>().or_else(|_| {
                node.cast::<IServiceProvider>()?
                    .QueryService::<AccessibleValue>(&IAccessible::IID)
            }) {
                return Some(value);
            }
        }
        let count = node.accChildCount().unwrap_or(0).clamp(0, 2000 - visited);
        for start in (0..count).step_by(64) {
            let mut children = vec![VARIANT::default(); (count - start).min(64) as usize];
            let mut got = 0;
            if AccessibleChildren(&node, start, &mut children, &mut got).is_err() {
                continue;
            }
            for child in children.iter().take(got.max(0) as usize) {
                let variant = child.as_raw().Anonymous.Anonymous;
                let next = if variant.vt == 9 {
                    IUnknown::from_raw_borrowed(&variant.Anonymous.pdispVal)
                        .ok_or_else(|| Error::from_hresult(HRESULT(0x80004003u32 as i32)))
                        .and_then(|v| v.cast::<IAccessible>())
                } else {
                    node.get_accChild(child)
                        .and_then(|v| v.cast::<IAccessible>())
                };
                if let Ok(next) = next {
                    if queue.len() < (2000 - visited) as usize {
                        queue.push_back(next);
                    }
                }
            }
        }
    }
    None
}

fn volume_label(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    [
        "volume",
        "volumen",
        "lautstärke",
        "音量",
        "볼륨",
        "громкост",
        "ระดับเสียง",
        "âm lượng",
        "حجم الصوت",
    ]
    .iter()
    .any(|s| n.contains(s))
        && !["microphone", "mic volume", "resize", "progress"]
            .iter()
            .any(|s| n.contains(s))
}
fn mute_state(name: &str) -> Option<bool> {
    let n = name.trim().to_lowercase();
    if [
        "unmute",
        "suarakan",
        "aktifkan suara",
        "bunyikan",
        "取消静音",
        "解除静音",
        "음소거 해제",
    ]
    .iter()
    .any(|s| n.starts_with(s))
    {
        Some(true)
    } else if ["mute", "bisukan", "bisu", "静音", "음소거", "stumm"]
        .iter()
        .any(|s| n.starts_with(s))
    {
        Some(false)
    } else {
        None
    }
}
fn percent(v: f64, min: f64, max: f64) -> Option<i32> {
    (v.is_finite() && min.is_finite() && max.is_finite() && max > min)
        .then(|| ((v - min) / (max - min) * 100.).round().clamp(0., 100.) as i32)
}
fn stepped_raw(p: i32, min: f64, max: f64, step: Option<f64>) -> f64 {
    let raw = min + (max - min) * p.clamp(0, 100) as f64 / 100.;
    let Some(mut step) = step.filter(|s| s.is_finite() && *s > 0. && *s < max - min) else {
        return raw;
    };
    // Accessibility range attributes often arrive as f32. Canonicalize regular
    // grids so a legal 0.4 is not sent as 0.4000000059604645.
    let intervals = (max - min) / step;
    let rounded = intervals.round();
    if rounded > 0. && (intervals - rounded).abs() < 1e-5 {
        step = (max - min) / rounded;
    }
    (min + ((raw - min) / step).round() * step).clamp(min, max)
}
fn title_matches(name: &str, title: &str) -> bool {
    !title.trim().is_empty() && name.to_lowercase().contains(&title.trim().to_lowercase())
}
fn youtube_steps(base: i32, requested: i32) -> (i32, i32) {
    let base = base.clamp(0, 100);
    let requested = requested.clamp(0, 100);
    let steps = if requested == 0 {
        -((base + 4) / 5)
    } else if requested == 100 {
        (100 - base + 4) / 5
    } else {
        ((requested - base) as f64 / 5.).round() as i32
    };
    ((base + steps * 5).clamp(0, 100), steps)
}
struct Control {
    element: IUIAutomationElement,
    range: IUIAutomationRangeValuePattern,
    mute: Option<IUIAutomationElement>,
    document: Option<IUIAutomationElement>,
    window: Hwnd,
    pid: u32,
    minimum: f64,
    maximum: f64,
    small_change: Option<f64>,
    last_raw: Cell<f64>,
    spotify: bool,
    native_value: Option<AccessibleValue>,
}
impl Control {
    unsafe fn defer_readback(&self) -> bool {
        self.spotify
            && (IsWindowVisible(self.window) == 0
                || windows::Win32::UI::WindowsAndMessaging::IsIconic(HWND(self.window as _))
                    .as_bool())
    }
    unsafe fn mute_state(&self) -> Option<bool> {
        self.mute
            .as_ref()?
            .CurrentName()
            .ok()
            .and_then(|n| mute_state(&n.to_string()))
    }
    unsafe fn invoke_mute(&self) -> bool {
        let Some(e) = &self.mute else {
            return false;
        };
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            p.Invoke().is_ok()
        } else if let Ok(p) =
            e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
        {
            p.Toggle().is_ok()
        } else {
            false
        }
    }
    unsafe fn valid(&self, title: &str) -> bool {
        let mut pid = 0;
        GetWindowThreadProcessId(self.window, &mut pid);
        if IsWindow(self.window) == 0 || pid != self.pid {
            return false;
        }
        if let Some(d) = &self.document {
            if !d
                .CurrentName()
                .ok()
                .is_some_and(|n| title_matches(&n.to_string(), title))
            {
                return false;
            }
        }
        true
    }
    unsafe fn read(&self, title: &str) -> Option<(i32, bool)> {
        if !self.valid(title) {
            return None;
        }
        let raw = self.range.CurrentValue().ok()?;
        self.last_raw.set(raw);
        let p = percent(raw, self.minimum, self.maximum)?;
        Some((p, self.mute_state().unwrap_or(false) || p == 0))
    }
    unsafe fn set(&self, p: i32) -> bool {
        let raw = self.minimum + (self.maximum - self.minimum) * p.clamp(0, 100) as f64 / 100.;
        if let Some(value) = &self.native_value {
            let raw = stepped_raw(p, self.minimum, self.maximum, self.small_change);
            return (value.vtable().set_current)(
                value.as_raw(),
                std::mem::ManuallyDrop::new(VARIANT::from(raw)),
            )
            .is_ok();
        }
        self.range.SetValue(raw).is_ok()
    }
}
pub struct ControlVolume {
    automation: Option<IUIAutomation>,
    control: Option<Control>,
    retry: Instant,
    windows: Vec<Hwnd>,
    title: String,
    browser: bool,
    projected: Option<(i32, Instant)>,
    previous_focus: Option<IUIAutomationElement>,
}
impl ControlVolume {
    pub fn new() -> Self {
        Self {
            automation: None,
            control: None,
            retry: Instant::now(),
            windows: Vec::new(),
            title: String::new(),
            browser: false,
            projected: None,
            previous_focus: None,
        }
    }
    pub fn target(&mut self, mut windows: Vec<Hwnd>, title: &str, browser: bool, reset: bool) {
        if reset || self.browser != browser || (browser && self.title != title) {
            self.finish_gesture();
            self.control = None;
            self.projected = None;
            self.retry = Instant::now();
        }
        // Prefer the real app window to hidden transport/utility windows. Minimized
        // app windows remain eligible; no activation or injected input is used.
        unsafe {
            windows.sort_by_key(|w| {
                (
                    IsWindowVisible(*w) == 0,
                    !class_name(*w).starts_with("Chrome_WidgetWin_"),
                )
            });
        }
        self.windows = windows;
        self.title = title.into();
        self.browser = browser;
    }
    fn failed(&mut self) {
        self.finish_gesture();
        self.control = None;
        self.retry = Instant::now() + Duration::from_millis(800);
    }
    unsafe fn connect(&mut self) -> Option<&Control> {
        if self.control.is_some() {
            return self.control.as_ref();
        }
        if Instant::now() < self.retry {
            return None;
        }
        self.retry = Instant::now() + Duration::from_secs(2);
        if self.automation.is_none() {
            let a: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
            let _ = a.SetConnectionTimeout(500);
            let _ = a.SetTransactionTimeout(500);
            self.automation = a.cast().ok();
        }
        let a = self.automation.as_ref()?;
        let sliders = a
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_SliderControlTypeId.0),
            )
            .ok()?;
        let docs = a
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_DocumentControlTypeId.0),
            )
            .ok()?;
        let buttons = a
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_ButtonControlTypeId.0),
            )
            .ok()?;
        for &window in &self.windows {
            if IsWindowVisible(window) == 0 && !class_name(window).starts_with("Chrome_WidgetWin_")
            {
                continue;
            }
            let Ok(root) = a.ElementFromHandle(HWND(window as _)) else {
                continue;
            };
            let roots = if self.browser {
                let Ok(list) = root.FindAll(TreeScope_Descendants, &docs) else {
                    continue;
                };
                (0..list.Length().unwrap_or(0))
                    .filter_map(|i| list.GetElement(i).ok())
                    .filter(|d| {
                        d.CurrentName()
                            .ok()
                            .is_some_and(|n| title_matches(&n.to_string(), &self.title))
                    })
                    .collect::<Vec<_>>()
            } else {
                vec![root]
            };
            for root in roots {
                let Ok(list) = root.FindAll(TreeScope_Descendants, &sliders) else {
                    continue;
                };
                let candidates = (0..list.Length().unwrap_or(0))
                    .filter_map(|i| list.GetElement(i).ok())
                    .filter(|e| {
                        e.CurrentName()
                            .ok()
                            .is_some_and(|n| volume_label(&n.to_string()))
                    })
                    .collect::<Vec<_>>();
                if candidates.len() != 1 {
                    continue;
                }
                let e = &candidates[0];
                let Ok(range) = e
                    .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)
                else {
                    continue;
                };
                if range
                    .CurrentIsReadOnly()
                    .map(|v| v.as_bool())
                    .unwrap_or(true)
                {
                    continue;
                }
                let mut mute = None;
                let mut parent = e.clone();
                if let Ok(walker) = a.ControlViewWalker() {
                    for _ in 0..3 {
                        let Ok(next) = walker.GetParentElement(&parent) else {
                            break;
                        };
                        parent = next;
                        if let Ok(list) = parent.FindAll(TreeScope_Descendants, &buttons) {
                            let matches = (0..list.Length().unwrap_or(0))
                                .filter_map(|i| list.GetElement(i).ok())
                                .filter(|e| {
                                    e.CurrentName()
                                        .ok()
                                        .is_some_and(|n| mute_state(&n.to_string()).is_some())
                                })
                                .collect::<Vec<_>>();
                            if matches.len() == 1 {
                                mute = matches.into_iter().next();
                                break;
                            }
                            if matches.len() > 1 {
                                break;
                            }
                        }
                    }
                }
                let mut pid = 0;
                GetWindowThreadProcessId(window, &mut pid);
                let (Ok(minimum), Ok(maximum)) = (range.CurrentMinimum(), range.CurrentMaximum())
                else {
                    continue;
                };
                if percent(minimum, minimum, maximum).is_none() {
                    continue;
                }
                let small_change = range.CurrentSmallChange().ok();
                let control = Control {
                    element: e.clone(),
                    range,
                    mute,
                    document: if self.browser { Some(root) } else { None },
                    window,
                    pid,
                    minimum,
                    maximum,
                    small_change,
                    last_raw: Cell::new(f64::NAN),
                    spotify: process_name(window) == "spotify",
                    native_value: if process_name(window) == "spotify" {
                        native_value(e).or_else(|| native_window_value(window))
                    } else {
                        None
                    },
                };
                // Do not fall back to a compatibility action that can restore
                // Spotify's window when its direct numerical provider is absent.
                if control.spotify && control.native_value.is_none() {
                    continue;
                }
                if control.read(&self.title).is_some() {
                    self.control = Some(control);
                    return self.control.as_ref();
                }
            }
        }
        None
    }
    pub unsafe fn read(&mut self) -> Option<(i32, bool)> {
        let title = self.title.clone();
        let value = self.connect()?.read(&title);
        if value.is_none() {
            self.failed();
        }
        value
    }
    pub unsafe fn set(&mut self, p: i32) -> bool {
        if self.browser {
            let youtube = self
                .control
                .as_ref()
                .and_then(|c| c.document.as_ref())
                .and_then(|d| unsafe { d.CurrentName().ok() })
                .is_some_and(|n| n.to_string().ends_with(" - YouTube"));
            if youtube {
                let ok = self.set_youtube(p);
                if !ok {
                    self.finish_gesture();
                }
                return ok;
            }
        }
        let title = self.title.clone();
        let Some(c) = self.connect() else {
            return false;
        };
        if !c.valid(&title) {
            self.failed();
            return false;
        }
        if p > 0
            && c.native_value.is_none()
            && !c.defer_readback()
            && c.mute_state() == Some(true)
            && !c.invoke_mute()
        {
            return false;
        }
        let ok = c.set(p);
        if !ok {
            self.failed();
        }
        ok
    }
    // YouTube's custom ARIA slider ignores RangeValue.SetValue. Address its
    // focused slider using app-local Up/Down messages, never global SendInput.
    unsafe fn set_youtube(&mut self, p: i32) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, IsChild, GUITHREADINFO};
        let Some(c) = self.control.as_ref() else {
            return false;
        };
        let Some((actual, _)) = c.read(&self.title) else {
            return false;
        };
        let base = self
            .projected
            .filter(|(v, at)| *v != actual && at.elapsed() < Duration::from_secs(2))
            .map(|v| v.0)
            .unwrap_or(actual);
        let (target, steps) = youtube_steps(base, p);
        if base == target {
            return true;
        }
        let foreground = GetForegroundWindow();
        if !c
            .element
            .CurrentHasKeyboardFocus()
            .is_ok_and(|v| v.as_bool())
        {
            if self.previous_focus.is_none() {
                self.previous_focus = self
                    .automation
                    .as_ref()
                    .and_then(|a| a.GetFocusedElement().ok());
            }
            if c.element.SetFocus().is_err() {
                return false;
            }
            for _ in 0..10 {
                if c.element
                    .CurrentHasKeyboardFocus()
                    .is_ok_and(|v| v.as_bool())
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        if GetForegroundWindow() != foreground {
            SetForegroundWindow(foreground);
            self.finish_gesture();
            return false;
        }
        if !c
            .element
            .CurrentHasKeyboardFocus()
            .is_ok_and(|v| v.as_bool())
        {
            return false;
        }
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(c.window, &mut pid);
        let mut gui = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread, &mut gui).is_err() {
            return false;
        }
        let focused = gui.hwndFocus.0 as Hwnd;
        let mut focused_pid = 0;
        GetWindowThreadProcessId(focused, &mut focused_pid);
        if focused == 0
            || focused_pid != pid
            || (focused != c.window && !IsChild(HWND(c.window as _), gui.hwndFocus).as_bool())
        {
            return false;
        }
        let (key, scan) = if target > base {
            (0x26, 0x48)
        } else {
            (0x28, 0x50)
        };
        for _ in 0..steps.abs() {
            if !c
                .element
                .CurrentHasKeyboardFocus()
                .is_ok_and(|v| v.as_bool())
            {
                return false;
            }
            let flags = 1 | (scan << 16) | (1 << 24);
            if PostMessageW(focused, 0x100, key, flags) == 0 {
                return false;
            }
            if PostMessageW(focused, 0x101, key, flags | (0xc0000000u32 as isize)) == 0 {
                return false;
            }
        }
        self.projected = Some((target, Instant::now()));
        true
    }
    pub fn finish_gesture(&mut self) {
        unsafe {
            if let Some(previous) = self.previous_focus.take() {
                if let Some(c) = self.control.as_ref() {
                    if c.read(&self.title).is_some()
                        && c.element
                            .CurrentHasKeyboardFocus()
                            .is_ok_and(|v| v.as_bool())
                    {
                        let _ = previous.SetFocus();
                    }
                }
            }
            self.projected = None;
        }
    }
    pub unsafe fn mute(&mut self, muted: bool, restore: i32) -> bool {
        if self.defer_readback()
            || self
                .control
                .as_ref()
                .is_some_and(|c| c.native_value.is_some())
        {
            return self.set(if muted { 0 } else { restore.clamp(1, 100) });
        }
        let title = self.title.clone();
        let Some(c) = self.connect() else {
            return false;
        };
        let Some((p, _)) = c.read(&title) else {
            self.failed();
            return false;
        };
        let ok = match c.mute_state() {
            Some(current) if current != muted => c.invoke_mute(),
            Some(_) => muted || p > 0 || c.set(restore.clamp(1, 100)),
            None => c.set(if muted {
                0
            } else if p > 0 {
                p
            } else {
                restore.clamp(1, 100)
            }),
        };
        if !ok {
            self.failed();
        }
        ok
    }
    pub unsafe fn diagnostics(&self) -> serde_json::Value {
        let c = self.control.as_ref();
        serde_json::json!({"browser":self.browser,"title":self.title,"window_count":self.windows.len(),"native_value":c.is_some_and(|c|c.native_value.is_some()),"window_minimized":c.is_some_and(|c|windows::Win32::UI::WindowsAndMessaging::IsIconic(HWND(c.window as _)).as_bool()),"raw":c.map(|c|c.last_raw.get()),"minimum":c.map(|c|c.minimum),"maximum":c.map(|c|c.maximum),"small_change":c.and_then(|c|c.small_change),"mute_action":c.and_then(|c|c.mute.as_ref()).and_then(|e|e.CurrentName().ok()).map(|s|s.to_string())})
    }
    pub fn defer_readback(&self) -> bool {
        unsafe { self.control.as_ref().is_some_and(|c| c.defer_readback()) }
    }
    pub fn expected_percent(&self, p: i32) -> i32 {
        let Some(c) = self.control.as_ref() else {
            return p.clamp(0, 100);
        };
        let rounded = stepped_raw(p, c.minimum, c.maximum, c.small_change);
        percent(rounded, c.minimum, c.maximum).unwrap_or(p.clamp(0, 100))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_values_respect_native_steps_and_float32_metadata() {
        assert_eq!(stepped_raw(37, 0., 1., Some(0.1f32 as f64)), 0.4);
        assert_eq!(stepped_raw(0, 0., 1., Some(0.1)), 0.);
        assert_eq!(stepped_raw(100, 0., 1., Some(0.1)), 1.);
        assert_eq!(stepped_raw(37, 0., 100., Some(1.)), 37.);
        assert_eq!(stepped_raw(37, 0., 1., None), 0.37);
        assert_eq!(stepped_raw(37, 0., 1., Some(f64::NAN)), 0.37);
    }
    #[test]
    fn youtube_steps_are_bounded_preserve_real_scale_and_reach_endpoints() {
        assert_eq!(youtube_steps(55, 30), (30, -5));
        assert_eq!(youtube_steps(53, 30), (28, -5));
        for base in 0..=100 {
            for target in 0..=100 {
                let (actual, steps) = youtube_steps(base, target);
                assert!(steps.abs() <= 20);
                assert!((actual - target).abs() <= 2);
                if target == 0 || target == 100 {
                    assert_eq!(actual, target);
                }
            }
        }
    }
    #[test]
    fn range_and_labels() {
        assert_eq!(percent(0.4, 0., 1.), Some(40));
        assert_eq!(percent(40., 0., 100.), Some(40));
        assert_eq!(percent(f64::NAN, 0., 1.), None);
        assert_eq!(percent(1., 1., 1.), None);
        assert!(volume_label("Change volume"));
        assert!(volume_label("音量"));
        assert!(!volume_label("Microphone volume"));
        assert!(!volume_label("Change progress"));
    }
    #[test]
    fn mute_and_document_guards() {
        assert_eq!(mute_state("Unmute (m)"), Some(true));
        assert_eq!(mute_state("Mute"), Some(false));
        assert!(title_matches("Song - YouTube", "Song"));
        assert!(!title_matches("Other - YouTube", "Song"));
        assert!(!title_matches("YouTube", ""));
    }
}
