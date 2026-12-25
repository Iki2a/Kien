//! A separate native preferences window. The notch owns all persisted settings;
//! this window posts commands and renders an authoritative snapshot.
use crate::{
    icons::{self, Icon},
    model::{
        AppearanceSettings, DesktopLyrics, DesktopStyle, HudKind, HudSettings, LyricMode,
        NotchStyle, OpenMode, Phase, RingMode, Settings, Tab, TodoTask, WidgetKind, WidgetSettings,
    },
    native::*,
    render::Canvas,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::null,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{
        BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, MONITORINFO,
        MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
    },
    UI::WindowsAndMessaging::{GetClientRect, IsWindow, IsZoomed, MINMAXINFO},
};

pub const WM_SETTINGS: u32 = 0x8051;
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(usize)]
pub enum Command {
    Refresh,
    Startup,
    Minimal,
    Mascot,
    Roman,
    LessTime,
    MoreTime,
    Focus,
    Break,
    Shelf,
    Updates,
    StatusRing,
    MusicPage,
    PomodoroPage,
    ShelfPage,
    SizeAuto,
    Size100,
    Size115,
    Size130,
    Size150,
    MinimalIdle,
    ReminderSounds,
    HudVolume,
    HudBrightness,
    HudCapsLock,
    HudBattery = 26,
    HudBluetooth = 28,
    StyleClassic,
    StyleFloating,
    Glass,
    LessTint,
    MoreTint,
    OpenHover,
    OpenClick,
    PageIcons,
    MotionNormal,
    MotionFast,
    LongBreak = 39,
    AutoUpdate = 40,
    RingAuto = 41,
    RingOff = 42,
    LessClipboardText = 43,
    MoreClipboardText = 44,
    ReorderPage = 45,
    TodoPage = 47,
    LessTodoGoal = 52,
    MoreTodoGoal = 53,
    AddTodoTask = 54,
    EditTodoTask = 55,
    DeleteTodoTask = 56,
    RingTodo = 58,
    LessFocusMin = 59,
    MoreFocusMin = 60,
    LessShortBreakMin = 61,
    MoreShortBreakMin = 62,
    LessLongBreakMin = 63,
    MoreLongBreakMin = 64,
    WidgetPage = 65,
    WidgetSetLeft = 66,
    WidgetSetRight = 67,
    WidgetClock1Prev = 68,
    WidgetClock1Next = 69,
    WidgetClock2Prev = 70,
    WidgetClock2Next = 71,
    LyricsStatic = 72,
    LyricsLines = 73,
    LyricsBigWords = 74,
    LyricsLens = 75,
    DesktopEnabled = 76,
    DesktopLines = 80,
    DesktopBigWords = 81,
    DesktopLens = 82,
    DesktopStars = 84,
    DesktopRush = 90,
    ReduceStarMotion = 88,
    DesktopGlow = 89,
}
impl Command {
    pub fn parse(value: usize) -> Option<Self> {
        Some(match value {
            0 => Self::Refresh,
            1 => Self::Startup,
            2 => Self::Minimal,
            3 => Self::Mascot,
            4 => Self::Roman,
            5 => Self::LessTime,
            6 => Self::MoreTime,
            7 => Self::Focus,
            8 => Self::Break,
            9 => Self::Shelf,
            10 => Self::Updates,
            11 => Self::StatusRing,
            12 => Self::MusicPage,
            13 => Self::PomodoroPage,
            14 => Self::ShelfPage,
            15 => Self::SizeAuto,
            16 => Self::Size100,
            17 => Self::Size115,
            18 => Self::Size130,
            19 => Self::Size150,
            20 => Self::MinimalIdle,
            21 => Self::ReminderSounds,
            22 => Self::HudVolume,
            23 => Self::HudBrightness,
            24 => Self::HudCapsLock,
            26 => Self::HudBattery,
            28 => Self::HudBluetooth,
            29 => Self::StyleClassic,
            30 => Self::StyleFloating,
            31 => Self::Glass,
            32 => Self::LessTint,
            33 => Self::MoreTint,
            34 => Self::OpenHover,
            35 => Self::OpenClick,
            36 => Self::PageIcons,
            37 => Self::MotionNormal,
            38 => Self::MotionFast,
            39 => Self::LongBreak,
            40 => Self::AutoUpdate,
            41 => Self::RingAuto,
            42 => Self::RingOff,
            43 => Self::LessClipboardText,
            44 => Self::MoreClipboardText,
            45 => Self::ReorderPage,
            47 => Self::TodoPage,
            52 => Self::LessTodoGoal,
            53 => Self::MoreTodoGoal,
            54 => Self::AddTodoTask,
            55 => Self::EditTodoTask,
            56 => Self::DeleteTodoTask,
            58 => Self::RingTodo,
            59 => Self::LessFocusMin,
            60 => Self::MoreFocusMin,
            61 => Self::LessShortBreakMin,
            62 => Self::MoreShortBreakMin,
            63 => Self::LessLongBreakMin,
            64 => Self::MoreLongBreakMin,
            65 => Self::WidgetPage,
            66 => Self::WidgetSetLeft,
            67 => Self::WidgetSetRight,
            68 => Self::WidgetClock1Prev,
            69 => Self::WidgetClock1Next,
            70 => Self::WidgetClock2Prev,
            71 => Self::WidgetClock2Next,
            72 => Self::LyricsStatic,
            73 => Self::LyricsLines,
            74 => Self::LyricsBigWords,
            75 => Self::LyricsLens,
            76 => Self::DesktopEnabled,
            80 => Self::DesktopLines,
            81 => Self::DesktopBigWords,
            82 => Self::DesktopLens,
            84 => Self::DesktopStars,
            90 => Self::DesktopRush,
            88 => Self::ReduceStarMotion,
            89 => Self::DesktopGlow,
            _ => return None,
        })
    }
    pub fn hud_kind(self) -> Option<HudKind> {
        Some(match self {
            Self::HudVolume => HudKind::Volume,
            Self::HudBrightness => HudKind::Brightness,
            Self::HudCapsLock => HudKind::CapsLock,
            Self::HudBattery => HudKind::Battery,
            Self::HudBluetooth => HudKind::Bluetooth,
            _ => return None,
        })
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    startup: bool,
    minimal: bool,
    minimal_idle: bool,
    notch_size_percent: u16,
    reminder_sounds: bool,
    hud: HudSettings,
    appearance: AppearanceSettings,
    mascot: bool,
    status_ring: bool,
    ring_mode: RingMode,
    music_enabled: bool,
    pomodoro_enabled: bool,
    shelf_enabled: bool,
    todo_enabled: bool,
    widget_enabled: bool,
    widget: WidgetSettings,
    todo_tasks: Vec<TodoTask>,
    todo_done: usize,
    todo_total: usize,
    page_order: Vec<Tab>,
    clipboard_text_limit: usize,
    roman: bool,
    lyric_mode: LyricMode,
    desktop: DesktopLyrics,
    minutes: u32,
    focus_minutes: u32,
    short_break_minutes: u32,
    long_break_minutes: u32,
    running: bool,
    auto_update: bool,
    version: String,
}
impl From<&Settings> for Snapshot {
    fn from(s: &Settings) -> Self {
        let (todo_done, todo_total) = s.todo.ring_counts();
        Self {
            startup: s.startup,
            minimal: s.minimal_view,
            minimal_idle: s.minimal_idle,
            notch_size_percent: s.notch_size_percent,
            reminder_sounds: s.reminder_sounds,
            hud: s.hud.clone(),
            appearance: s.appearance.clone(),
            mascot: s.mascot,
            status_ring: s.status_ring,
            ring_mode: s.ring_mode.unwrap_or(RingMode::Auto),
            music_enabled: s.music_enabled,
            pomodoro_enabled: s.pomodoro_enabled,
            shelf_enabled: s.shelf_enabled,
            todo_enabled: s.todo_enabled,
            widget_enabled: s.widget_enabled,
            widget: s.widget.clone(),
            todo_tasks: s.todo.tasks.clone(),
            todo_done,
            todo_total,
            page_order: s.page_order.clone(),
            clipboard_text_limit: s.clipboard_text_limit,
            roman: s.romanized_lyrics,
            lyric_mode: s.lyric_mode,
            desktop: s.desktop_lyrics,
            minutes: s.timer.minutes,
            focus_minutes: s.timer.focus_minutes,
            short_break_minutes: s.timer.short_break_minutes,
            long_break_minutes: s.timer.long_break_minutes,
            running: s.timer.phase == Phase::Running,
            auto_update: s.auto_update,
            version: crate::updater::display_version(),
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Section {
    General,
    StatusRing,
    Appearance,
    Music,
    Desktop,
    PageOrder,
    Pomodoro,
    Shelf,
    Todo,
    Widget,
    Hud,
    About,
}
impl Section {
    fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::StatusRing => "Status ring",
            Self::Appearance => "Appearance",
            Self::Music => "Music and lyrics",
            Self::Desktop => "Desktop Lyrics",
            Self::PageOrder => "Page order",
            Self::Pomodoro => "Pomodoro",
            Self::Shelf => "Shelf",
            Self::Todo => "To-do",
            Self::Widget => "Widgets",
            Self::Hud => "HUD & popups",
            Self::About => "About",
        }
    }
}

// Dedicated sidebar artwork: keep the white, filled macOS-style symbols
// separate from the notch's lightweight outline controls.
unsafe fn sidebar_icon(canvas: &Canvas, section: Section, x: f32, y: f32) {
    let tile = match section {
        Section::General => 0xff8e8e93,
        Section::StatusRing => 0xff2bc854,
        Section::Appearance => 0xff444448,
        Section::Music => 0xffff2d55,
        Section::Desktop => 0xff7263e8,
        Section::PageOrder => 0xff64748b,
        Section::Pomodoro => 0xff7955f6,
        Section::Shelf => 0xffffbd22,
        Section::Todo => 0xff2bc854,
        Section::Widget => 0xff3b82f6,
        Section::Hud => 0xff2bafd1,
        Section::About => 0xff918d86,
    };
    canvas.rect(x, y, 20., 20., 5., tile);
    let white = 0xfffffcf5;
    match section {
        Section::Hud => {
            canvas.polygon(
                &[
                    (x + 4., y + 13.),
                    (x + 6., y + 10.5),
                    (x + 6., y + 7.),
                    (x + 7., y + 4.),
                    (x + 10., y + 3.),
                    (x + 13., y + 4.),
                    (x + 14., y + 7.),
                    (x + 14., y + 10.5),
                    (x + 16., y + 13.),
                ],
                white,
            );
            canvas.circle(x + 8.5, y + 14., 3., white);
        }
        Section::StatusRing => {
            canvas.arc(x + 4.6, y + 4.6, 10.8, 0., 360., 2.1, white);
        }
        Section::General => {
            icons::draw(canvas, Icon::Settings, x + 3., y + 3., 14., white);
        }
        Section::Appearance => {
            canvas.circle(x + 4., y + 4., 12., white);
            canvas.circle(x + 5.5, y + 5.5, 9., 0xff444448);
            let mut half = vec![(x + 10., y + 10.)];
            half.extend((0..=32).map(|i| {
                let a = std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 32.;
                (x + 10. + a.cos() * 4.5, y + 10. + a.sin() * 4.5)
            }));
            canvas.polygon(&half, white);
        }
        Section::Desktop => {
            canvas.rect(x + 2.8, y + 4., 14.4, 10., 1.8, white);
            canvas.rect(x + 4.1, y + 5.3, 11.8, 7.4, 0.7, tile);
            canvas.rect(x + 6.4, y + 15., 7.2, 1.3, 0.6, white);
            for (u, h) in [(6., 2.), (8., 4.), (10., 6.), (12., 3.)] {
                canvas.rect(x + u, y + 9. - h / 2., 1.2, h, 0.55, white);
            }
        }
        Section::Music => {
            canvas.polygon(
                &[
                    (x + 6.8, y + 5.1),
                    (x + 14.1, y + 3.9),
                    (x + 14.1, y + 6.5),
                    (x + 6.8, y + 7.7),
                ],
                white,
            );
            canvas.line(x + 7.5, y + 6.2, x + 7.5, y + 13.7, 1.7, white);
            canvas.line(x + 13.3, y + 5.3, x + 13.3, y + 12.4, 1.7, white);
            canvas.circle(x + 4.7, y + 12.2, 3.4, white);
            canvas.circle(x + 10.5, y + 10.9, 3.4, white);
        }
        Section::PageOrder => {
            canvas.line(x + 7., y + 8.5, x + 10., y + 6., 1.5, white);
            canvas.line(x + 10., y + 6., x + 13., y + 8.5, 1.5, white);
            canvas.line(x + 7., y + 11.5, x + 10., y + 14., 1.5, white);
            canvas.line(x + 10., y + 14., x + 13., y + 11.5, 1.5, white);
        }
        Section::Pomodoro => {
            canvas.circle(x + 4.6, y + 5.1, 10.8, white);
            for (a, b, c, d) in [
                (8., 3.3, 12., 3.3),
                (10., 3.3, 10., 5.5),
                (13.9, 6.2, 15., 4.7),
            ] {
                canvas.line(x + a, y + b, x + c, y + d, 1.65, white);
            }
            canvas.line(x + 10., y + 7.5, x + 10., y + 10.6, 1.4, 0xff7955f6);
            canvas.line(x + 10., y + 10.6, x + 12., y + 11.8, 1.4, 0xff7955f6);
        }
        Section::Shelf => {
            icons::shelf_tray(canvas, x, y, 20., white, tile);
        }
        Section::Todo => {
            canvas.arc(x + 4., y + 4., 12., 0., 360., 1.7, white);
            canvas.line(x + 7., y + 10., x + 9., y + 12., 1.8, white);
            canvas.line(x + 9., y + 12., x + 14., y + 7., 1.8, white);
        }
        Section::Widget => {
            canvas.rect(x + 4.5, y + 4.5, 4.8, 4.8, 1.2, white);
            canvas.rect(x + 10.7, y + 4.5, 4.8, 4.8, 1.2, white);
            canvas.rect(x + 4.5, y + 10.7, 4.8, 4.8, 1.2, white);
            canvas.rect(x + 10.7, y + 10.7, 4.8, 4.8, 1.2, white);
        }
        Section::About => {
            canvas.circle(x + 4., y + 4., 12., white);
            canvas.circle(x + 9.1, y + 6.1, 1.8, 0xff918d86);
            canvas.rect(x + 9.2, y + 9., 1.6, 4.8, 0.8, 0xff918d86);
        }
    }
}
#[derive(Clone, Copy)]
enum Action {
    Close,
    Minimize,
    Zoom,
    Section(Section),
    PreviewAlbum,
    DragPage(Tab),
    Command(Command),
    TodoEdit(u64),
    TodoDelete(u64),
    TodoPage(i32),
    WidgetSlot(bool),
    WidgetSelect(WidgetKind),
}
#[derive(Clone, Copy)]
struct Hit {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    action: Action,
}
impl Hit {
    fn contains(self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
    }
}
fn switch_hit(width: f32, y: f32, height: f32, command: Command) -> Hit {
    Hit {
        x: width - 96.,
        y: y + (height - 20.) / 2.,
        w: 34.,
        h: 20.,
        action: Action::Command(command),
    }
}
struct Window {
    owner: Hwnd,
    hwnd: Hwnd,
    canvas: Canvas,
    desktop_preview: crate::desktop_lyrics::Preview,
    backdrop: bool,
    glass_backdrop: bool,
    opening: Option<(windows::Foundation::IAsyncAction, Instant)>,
    composited: bool,
    scale: f32,
    width: f32,
    height: f32,
    snapshot: Snapshot,
    section: Section,
    hits: Vec<Hit>,
    mouse: (f32, f32),
    focus: Option<usize>,
    motion: HashMap<usize, Tween>,
    motion_active: bool,
    started: Instant,
    preview_order: Vec<Tab>,
    drag_page: Option<Tab>,
    drag_offset: f32,
    todo_page: usize,
    widget_slot_right: bool,
    update_status: Option<String>,
}
#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    started: Instant,
    duration: Duration,
}
impl Tween {
    fn settled(value: f32, now: Instant) -> Self {
        Self {
            from: value,
            to: value,
            started: now,
            duration: Duration::ZERO,
        }
    }
    fn value_at(self, now: Instant) -> (f32, bool) {
        if self.duration.is_zero() {
            return (self.to, false);
        }
        let t = (now.saturating_duration_since(self.started).as_secs_f32()
            / self.duration.as_secs_f32())
        .clamp(0., 1.);
        let eased = 1. - (1. - t).powi(3);
        (self.from + (self.to - self.from) * eased, t < 1.)
    }
}
const GLASS_SELECTED: u32 = 0x3affffff;
const GLASS_HOVER: u32 = 0x20ffffff;
const GLASS_CONTROL: u32 = 0x24ffffff;
const GLASS_CONTROL_HOVER: u32 = 0x36ffffff;
const GLASS_CONTROL_SELECTED: u32 = 0x4affffff;
const GLASS_DIVIDER: u32 = 0x18ffffff;
const TEXT: u32 = 0xfff1f1f2;
const DIM: u32 = 0xffa4a4aa;
const ACCENT: u32 = 0xff32d074;
const PAGE_ROW_TOP: f32 = 148.;
const PAGE_ROW_STEP: f32 = 56.;
fn page_index(tab: Tab) -> usize {
    match tab {
        Tab::Music => 0,
        Tab::Timer => 1,
        Tab::Shelf => 2,
        Tab::Todo => 3,
        Tab::Widget => 4,
        _ => 0,
    }
}
fn frame_hit(point: (f32, f32), size: (f32, f32), maximized: bool) -> isize {
    let (x, y) = point;
    let (w, h) = size;
    if !maximized {
        let left = x < 5.;
        let right = x >= w - 5.;
        let top = y < 5.;
        let bottom = y >= h - 5.;
        if top && left {
            return 13;
        }
        if top && right {
            return 14;
        }
        if bottom && left {
            return 16;
        }
        if bottom && right {
            return 17;
        }
        if left {
            return 10;
        }
        if right {
            return 11;
        }
        if top {
            return 12;
        }
        if bottom {
            return 15;
        }
    }
    if y < 46. && x > 86. {
        2
    } else {
        1
    }
}
impl Window {
    fn animate(&mut self, key: usize, target: f32, duration_ms: u64) -> f32 {
        let now = Instant::now();
        let motion = self
            .motion
            .entry(key)
            .or_insert_with(|| Tween::settled(target, now));
        let (current, _) = motion.value_at(now);
        if (motion.to - target).abs() > 0.001 {
            *motion = Tween {
                from: current,
                to: target,
                started: now,
                duration: Duration::from_millis(duration_ms),
            };
        }
        let (value, active) = motion.value_at(now);
        self.motion_active |= active;
        value
    }
    unsafe fn refresh_backdrop(&mut self) {
        self.backdrop = if self.glass_backdrop {
            true
        } else {
            self.composited && apply_live_backdrop(self.hwnd)
        };
        let _ = InvalidateRect(HWND(self.hwnd as _), None, false);
    }
    unsafe fn resize_surface(&mut self) {
        let mut rect = windows::Win32::Foundation::RECT::default();
        if GetClientRect(HWND(self.hwnd as _), &mut rect).is_ok()
            && rect.right > 0
            && rect.bottom > 0
            && (rect.right != self.canvas.width || rect.bottom != self.canvas.height)
        {
            if self.composited
                && self
                    .canvas
                    .resize_gpu(rect.right, rect.bottom, self.scale)
                    .is_ok()
            {
                self.width = rect.right as f32 / self.scale;
                self.height = rect.bottom as f32 / self.scale;
                return;
            }
            if let Ok(mut canvas) = Canvas::new(rect.right, rect.bottom, self.scale) {
                self.canvas.detach_gpu();
                if self.composited {
                    let (composited, host) =
                        attach_settings_surface(&mut canvas, self.hwnd, self.scale);
                    self.composited = composited;
                    self.glass_backdrop = host;
                    self.backdrop = host || (composited && apply_live_backdrop(self.hwnd));
                }
                self.canvas = canvas;
                self.width = rect.right as f32 / self.scale;
                self.height = rect.bottom as f32 / self.scale;
            }
        }
    }
    fn hot(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.mouse.0 >= x && self.mouse.0 < x + w && self.mouse.1 >= y && self.mouse.1 < y + h
    }
    unsafe fn text(
        &self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        _bold: bool,
        color: u32,
    ) {
        self.canvas.text(s, x, y, w, h, size, false, color, false)
    }
    unsafe fn label(&self, s: &str, y: f32) {
        let mut chars = s.chars();
        let title = chars
            .next()
            .map(|c| format!("{}{}", c.to_uppercase(), chars.as_str().to_lowercase()))
            .unwrap_or_default();
        self.text(&title, 228., y, self.width - 264., 20., 11., false, DIM);
    }
    unsafe fn toggle_row(
        &mut self,
        y: f32,
        height: f32,
        title: &str,
        detail: &str,
        value: bool,
        command: Command,
    ) {
        let w = self.width - 256.;
        let hit = switch_hit(self.width, y, height, command);
        self.text(
            title,
            242.,
            y + if detail.is_empty() {
                (height - 22.) / 2.
            } else {
                (height - 38.) / 2.
            },
            w - 90.,
            22.,
            12.,
            false,
            TEXT,
        );
        if !detail.is_empty() {
            self.text(
                detail,
                242.,
                y + (height - 38.) / 2. + 20.,
                w - 92.,
                18.,
                10.,
                false,
                DIM,
            );
        }
        let x = hit.x;
        let top = hit.y;
        let progress = self.animate(command as usize, if value { 1. } else { 0. }, 220);
        let hover = self.animate(
            7000 + command as usize,
            if self.hot(x, top, 34., 20.) { 1. } else { 0. },
            140,
        );
        let off_color = crate::visual_effects::blend_color(0x9c606065, 0xc0727278, hover);
        self.canvas.rect(
            x,
            top,
            34.,
            20.,
            10.,
            crate::visual_effects::blend_color(off_color, ACCENT, progress),
        );
        self.canvas
            .circle(x + 2. + 14. * progress, top + 2., 16., 0xfffafafb);
        self.hits.push(hit);
    }
    unsafe fn segmented(&mut self, x: f32, y: f32, width: f32, choices: &[(&str, bool, Command)]) {
        self.canvas.rect(x, y, width, 24., 6., GLASS_CONTROL);
        let cell = width / choices.len() as f32;
        let selected_index = choices.iter().position(|choice| choice.1).unwrap_or(0);
        if self.hot(x, y, width, 24.) {
            let hovered_index = ((self.mouse.0 - x) / cell) as usize;
            if hovered_index != selected_index {
                self.canvas.rect(
                    x + hovered_index as f32 * cell + 2.,
                    y + 2.,
                    cell - 4.,
                    20.,
                    4.,
                    GLASS_CONTROL_HOVER,
                );
            }
        }
        let target = selected_index as f32;
        let position = self.animate(1000 + choices[0].2 as usize, target, 220);
        self.canvas.rect(
            x + 2. + position * cell,
            y + 2.,
            cell - 4.,
            20.,
            4.,
            GLASS_CONTROL_SELECTED,
        );
        for (i, &(label, _, command)) in choices.iter().enumerate() {
            let left = x + i as f32 * cell;
            self.canvas
                .text(label, left, y, cell, 24., 10.5, false, TEXT, true);
            self.hits.push(Hit {
                x: left,
                y,
                w: cell,
                h: 24.,
                action: Action::Command(command),
            });
        }
    }
    unsafe fn button(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        title: &str,
        command: Command,
        enabled: bool,
    ) {
        let hover = self.animate(
            5000 + command as usize,
            if enabled && self.hot(x, y, w, 34.) {
                1.
            } else {
                0.
            },
            150,
        );
        self.canvas.rect(
            x,
            y,
            w,
            34.,
            7.,
            crate::visual_effects::blend_color(GLASS_CONTROL, GLASS_CONTROL_HOVER, hover),
        );
        self.canvas.text(
            title,
            x + 8.,
            y,
            w - 16.,
            34.,
            11.,
            false,
            if enabled { TEXT } else { 0xff626a77 },
            true,
        );
        if enabled {
            self.hits.push(Hit {
                x,
                y,
                w,
                h: 34.,
                action: Action::Command(command),
            });
        }
    }
    unsafe fn mascot(&self, x: f32, y: f32, size: f32) {
        self.canvas.mascot_head(x, y, size);
        for offset in [0.38, 0.62] {
            self.canvas.rect(
                x + size * offset - size * 0.0475,
                y + size * 0.65 - size * 0.09,
                size * 0.095,
                size * 0.18,
                size * 0.0475,
                0xfffff0d3,
            );
        }
    }
    unsafe fn render_shell(&mut self) {
        self.canvas.rect(0., 0., 194., self.height, 0., 0x42080a0e);
        self.canvas.rect(0., 0., self.width, 46., 0., 0x28080a0e);
        self.canvas
            .line(0., 46., self.width, 46., 1., GLASS_DIVIDER);
        self.canvas
            .line(194., 46., 194., self.height, 1., GLASS_DIVIDER);
        self.canvas.text(
            "Kien - Settings",
            88.,
            0.,
            self.width - 176.,
            46.,
            12.,
            false,
            DIM,
            true,
        );
        for (index, (color, action)) in [
            (0xffff5f57, Action::Close),
            (0xffffbd2e, Action::Minimize),
            (0xff28c840, Action::Zoom),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 18. + index as f32 * 20.;
            self.canvas.circle(x, 16., 12., color);
            self.hits.push(Hit {
                x: x - 4.,
                y: 12.,
                w: 20.,
                h: 20.,
                action,
            });
        }

        let groups: &[(&str, &[Section])] = &[
            (
                "ESSENTIALS",
                &[Section::General, Section::Appearance, Section::StatusRing],
            ),
            (
                "NOTCH PAGES",
                &[
                    Section::PageOrder,
                    Section::Music,
                    Section::Widget,
                    Section::Pomodoro,
                    Section::Shelf,
                    Section::Todo,
                ],
            ),
            ("SYSTEM", &[Section::Desktop, Section::Hud, Section::About]),
        ];
        let mut y = 63.;
        for &(heading, sections) in groups {
            self.text(heading, 20., y, 152., 18., 9., false, DIM);
            y += 23.;
            for &section in sections {
                let selected = self.section == section;
                let highlighted = selected || self.hot(12., y, 170., 34.);
                let progress = self.animate(4100 + section as usize, highlighted as u8 as f32, 150);
                let color = crate::visual_effects::blend_color(
                    0x00ffffff,
                    if selected {
                        GLASS_SELECTED
                    } else {
                        GLASS_HOVER
                    },
                    progress,
                );
                self.canvas.rect(12., y, 170., 34., 9., color);
                sidebar_icon(&self.canvas, section, 20., y + 7.);
                self.text(section.title(), 50., y, 126., 34., 12., false, TEXT);
                self.hits.push(Hit {
                    x: 12.,
                    y,
                    w: 170.,
                    h: 34.,
                    action: Action::Section(section),
                });
                y += 38.;
            }
            y += 12.;
        }
    }

    unsafe fn rule(&self, y: f32) {
        self.canvas
            .line(224., y, self.width - 32., y, 1., GLASS_DIVIDER);
    }

    unsafe fn switch_row(
        &mut self,
        y: f32,
        title: &str,
        detail: &str,
        value: bool,
        command: Command,
    ) {
        self.toggle_row(y, 48., title, detail, value, command);
        self.rule(y + 48.);
    }

    unsafe fn picker(
        &mut self,
        y: f32,
        title: &str,
        width: f32,
        choices: &[(&str, bool, Command)],
    ) {
        self.text(
            title,
            242.,
            y,
            self.width - 300. - width,
            48.,
            12.,
            false,
            TEXT,
        );
        self.segmented(self.width - 52. - width, y + 12., width, choices);
        self.rule(y + 48.);
    }

    unsafe fn stepper(
        &mut self,
        y: f32,
        title: &str,
        value: &str,
        minus: (Command, bool),
        plus: (Command, bool),
    ) {
        self.text(title, 242., y, 200., 48., 12., false, TEXT);
        let x = self.width - 198.;
        self.button(x, y + 7., 34., "−", minus.0, minus.1);
        self.canvas
            .text(value, x + 34., y, 72., 48., 12., false, TEXT, true);
        self.button(x + 106., y + 7., 34., "+", plus.0, plus.1);
        self.rule(y + 48.);
    }

    unsafe fn page_order_rows(&mut self) {
        self.label("Notch pages", 126.);
        self.canvas.rect(
            228.,
            PAGE_ROW_TOP,
            self.width - 260.,
            PAGE_ROW_STEP * self.preview_order.len() as f32,
            10.,
            0x12ffffff,
        );
        for index in 1..self.preview_order.len() {
            let y = PAGE_ROW_TOP + index as f32 * PAGE_ROW_STEP;
            self.canvas
                .line(242., y, self.width - 46., y, 1., GLASS_DIVIDER);
        }
        let dragging = self.drag_page;
        let draw_order: Vec<_> = self
            .preview_order
            .iter()
            .copied()
            .filter(|&tab| dragging != Some(tab))
            .chain(dragging)
            .collect();
        for tab in draw_order {
            let index = self
                .preview_order
                .iter()
                .position(|&entry| entry == tab)
                .unwrap_or(0);
            let target_y = PAGE_ROW_TOP + index as f32 * PAGE_ROW_STEP;
            let y = if self.drag_page == Some(tab) {
                (self.mouse.1 - self.drag_offset).clamp(
                    PAGE_ROW_TOP - 4.,
                    PAGE_ROW_TOP + PAGE_ROW_STEP * (self.preview_order.len() - 1) as f32 + 4.,
                )
            } else {
                self.animate(9000 + page_index(tab), target_y, 190)
            };
            let x = 228.;
            let w = self.width - 260.;
            let section = match tab {
                Tab::Music => Section::Music,
                Tab::Timer => Section::Pomodoro,
                Tab::Shelf => Section::Shelf,
                Tab::Todo => Section::Todo,
                Tab::Widget => Section::Widget,
                _ => Section::Shelf,
            };
            let active = match tab {
                Tab::Music => self.snapshot.music_enabled,
                Tab::Timer => self.snapshot.pomodoro_enabled,
                Tab::Shelf => self.snapshot.shelf_enabled,
                Tab::Todo => self.snapshot.todo_enabled,
                Tab::Widget => self.snapshot.widget_enabled,
                _ => false,
            };
            let handle_x = x + w - 50.;
            if self.drag_page == Some(tab) {
                self.canvas.rect(
                    x + 3.,
                    y + 3.,
                    w - 6.,
                    PAGE_ROW_STEP - 6.,
                    8.,
                    GLASS_CONTROL_SELECTED,
                );
            } else if self.hot(handle_x - 14., y, 48., PAGE_ROW_STEP) {
                self.canvas
                    .rect(x + 3., y + 3., w - 6., PAGE_ROW_STEP - 6., 8., GLASS_HOVER);
            }
            sidebar_icon(&self.canvas, section, x + 16., y + 18.);
            self.text(
                section.title(),
                x + 50.,
                y,
                w - 124.,
                PAGE_ROW_STEP,
                12.,
                false,
                if active { TEXT } else { DIM },
            );
            for row in 0..3 {
                for column in 0..2 {
                    self.canvas.circle(
                        handle_x + 3. + column as f32 * 6.,
                        y + 20. + row as f32 * 6.,
                        2.8,
                        if active { DIM } else { 0xff74747c },
                    );
                }
            }
            self.hits.push(Hit {
                x: handle_x - 14.,
                y,
                w: 48.,
                h: PAGE_ROW_STEP,
                action: Action::DragPage(tab),
            });
        }
        let note_y = PAGE_ROW_TOP + PAGE_ROW_STEP * self.preview_order.len() as f32 + 22.;
        self.canvas.arc(228., note_y + 5., 12., 0., 360., 1.2, DIM);
        self.canvas.circle(233.3, note_y + 7.3, 1.5, DIM);
        self.canvas.rect(233.3, note_y + 10., 1.5, 4., 0.75, DIM);
        self.text(
            "Drag the handles to change the page order.",
            248.,
            note_y,
            self.width - 280.,
            22.,
            11.,
            false,
            DIM,
        );
    }
    fn drag_to(&mut self, y: f32) {
        let Some(tab) = self.drag_page else { return };
        let Some(from) = self.preview_order.iter().position(|&entry| entry == tab) else {
            return;
        };
        let target = (((y - self.drag_offset - PAGE_ROW_TOP) / PAGE_ROW_STEP).round() as i32)
            .clamp(0, self.preview_order.len().saturating_sub(1) as i32)
            as usize;
        if from < target {
            self.preview_order[from..=target].rotate_left(1);
        } else if target < from {
            self.preview_order[target..=from].rotate_right(1);
        }
    }

    unsafe fn render(&mut self) {
        self.motion_active = false;
        self.hits.clear();
        self.canvas.clear();
        if !self.composited || !self.backdrop {
            self.canvas
                .rect(0., 0., self.width, self.height, 0., 0xff202328);
        } else {
            self.canvas
                .rect(0., 0., self.width, self.height, 0., 0x8c050608);
        }
        self.render_shell();
        let title = match self.section {
            Section::About => "About Kien",
            Section::Music => "Music & lyrics",
            _ => self.section.title(),
        };
        self.text(title, 224., 64., self.width - 256., 48., 25., false, TEXT);
        let s = self.snapshot.clone();
        let a = &s.appearance;
        match self.section {
            Section::PageOrder => self.page_order_rows(),
            Section::General => {
                self.label("Startup", 126.);
                self.switch_row(148., "Start with Windows", "", s.startup, Command::Startup);
                self.label("Notch", 214.);
                let choices = [
                    ("Auto", 0, Command::SizeAuto),
                    ("100%", 100, Command::Size100),
                    ("115%", 115, Command::Size115),
                    ("130%", 130, Command::Size130),
                    ("150%", 150, Command::Size150),
                ]
                .map(|(label, size, command)| (label, s.notch_size_percent == size, command));
                self.picker(236., "Size", 254., &choices);
                self.switch_row(
                    284.,
                    "Minimal notch",
                    "A smaller pill when nothing is playing.",
                    s.minimal_idle,
                    Command::MinimalIdle,
                );
                self.switch_row(332., "Kien mascot", "", s.mascot, Command::Mascot);
                self.label("Sounds", 398.);
                self.switch_row(
                    420.,
                    "Reminder sounds",
                    "Chime when a Pomodoro session ends.",
                    s.reminder_sounds,
                    Command::ReminderSounds,
                );
            }
            Section::Appearance => {
                self.label("Notch style", 126.);
                self.picker(
                    148.,
                    "Shape",
                    176.,
                    &[
                        (
                            "Classic",
                            a.style == NotchStyle::Classic,
                            Command::StyleClassic,
                        ),
                        (
                            "Floating",
                            a.style == NotchStyle::Floating,
                            Command::StyleFloating,
                        ),
                    ],
                );
                self.switch_row(
                    196.,
                    "Glass",
                    "Translucent tint inside the open notch.",
                    a.glass,
                    Command::Glass,
                );
                self.stepper(
                    244.,
                    "Glass tint",
                    &format!("{}%", a.glass_tint),
                    (Command::LessTint, a.glass && a.glass_tint > 0),
                    (Command::MoreTint, a.glass && a.glass_tint < 100),
                );
                self.label("Notch", 310.);
                self.picker(
                    332.,
                    "Open the notch",
                    176.,
                    &[
                        ("Hover", a.open_mode == OpenMode::Hover, Command::OpenHover),
                        ("Click", a.open_mode == OpenMode::Click, Command::OpenClick),
                    ],
                );
                self.switch_row(
                    380.,
                    "Page icons",
                    "Show page icons when you hover the dots.",
                    a.page_icons,
                    Command::PageIcons,
                );
                self.label("Motion", 446.);
                self.picker(
                    468.,
                    "Animation speed",
                    176.,
                    &[
                        ("Normal", !a.fast_motion, Command::MotionNormal),
                        ("Fast", a.fast_motion, Command::MotionFast),
                    ],
                );
            }
            Section::StatusRing => {
                self.render_status_ring();
            }
            Section::Music => {
                self.label("Notch page", 126.);
                self.switch_row(
                    148.,
                    "Enable Music & lyrics",
                    "",
                    s.music_enabled,
                    Command::MusicPage,
                );
                self.switch_row(
                    196.,
                    "Romanize supported lyrics",
                    "",
                    s.roman,
                    Command::Roman,
                );
                self.label("Preview", 260.);
                self.motion_active = true;
                self.lyric_preview(s.lyric_mode, self.started.elapsed().as_secs_f64());
                self.rule(412.);
                self.picker(
                    412.,
                    "Lyric mode",
                    300.,
                    &[
                        (
                            "Static",
                            s.lyric_mode == LyricMode::Static,
                            Command::LyricsStatic,
                        ),
                        (
                            "Lines",
                            s.lyric_mode == LyricMode::Lines,
                            Command::LyricsLines,
                        ),
                        (
                            "Big Words",
                            s.lyric_mode == LyricMode::BigWords,
                            Command::LyricsBigWords,
                        ),
                        ("Lens", s.lyric_mode == LyricMode::Lens, Command::LyricsLens),
                    ],
                );
            }
            Section::Desktop => {
                self.label("Preview", 126.);
                self.motion_active = true;
                let stars = s.desktop.style == DesktopStyle::Stars;
                let width = (self.width - 258.).min(432.);
                let rows = 170. + width * 9. / 16.;
                let x = 224. + (self.width - 256. - width) / 2.;
                self.desktop_preview.show(
                    &self.canvas,
                    s.desktop,
                    x,
                    154.,
                    width,
                    self.started.elapsed().as_secs_f64(),
                );
                if let Some((ax, ay, side)) = self.desktop_preview.target() {
                    let scale = width / 1600.;
                    self.hits.push(Hit {
                        x: x + ax * scale,
                        y: 154. + ay * scale,
                        w: side * scale,
                        h: side * scale,
                        action: Action::PreviewAlbum,
                    });
                }
                self.switch_row(
                    rows,
                    "Show lyrics on desktop",
                    "Click the album cover to switch between the player and lyrics",
                    s.desktop.enabled,
                    Command::DesktopEnabled,
                );
                self.switch_row(
                    rows + 48.,
                    "Glow",
                    "Move soft light around the screen edges during playback",
                    s.desktop.glow,
                    Command::DesktopGlow,
                );
                self.picker(
                    rows + 96.,
                    "Desktop mode",
                    344.,
                    &[
                        (
                            "Lines",
                            s.desktop.style == DesktopStyle::Lines,
                            Command::DesktopLines,
                        ),
                        (
                            "Big Words",
                            s.desktop.style == DesktopStyle::BigWords,
                            Command::DesktopBigWords,
                        ),
                        (
                            "Lens",
                            s.desktop.style == DesktopStyle::Lens,
                            Command::DesktopLens,
                        ),
                        (
                            "Stars",
                            s.desktop.style == DesktopStyle::Stars,
                            Command::DesktopStars,
                        ),
                        (
                            "Rush",
                            s.desktop.style == DesktopStyle::Rush,
                            Command::DesktopRush,
                        ),
                    ],
                );
                if stars {
                    self.switch_row(
                        rows + 144.,
                        "Reduce motion",
                        "Keep stars steady and remove flashes",
                        s.desktop.reduce_star_motion,
                        Command::ReduceStarMotion,
                    );
                }
            }
            Section::Pomodoro => {
                self.label("Notch page", 126.);
                self.switch_row(
                    148.,
                    "Enable Pomodoro",
                    "",
                    s.pomodoro_enabled,
                    Command::PomodoroPage,
                );
                self.label("Durations", 214.);
                self.stepper(
                    236.,
                    "Focus",
                    &format!("{} min", s.focus_minutes),
                    (Command::LessFocusMin, !s.running && s.focus_minutes > 1),
                    (Command::MoreFocusMin, !s.running && s.focus_minutes < 180),
                );
                self.stepper(
                    284.,
                    "Short break",
                    &format!("{} min", s.short_break_minutes),
                    (
                        Command::LessShortBreakMin,
                        !s.running && s.short_break_minutes > 1,
                    ),
                    (
                        Command::MoreShortBreakMin,
                        !s.running && s.short_break_minutes < 60,
                    ),
                );
                self.stepper(
                    332.,
                    "Long break",
                    &format!("{} min", s.long_break_minutes),
                    (
                        Command::LessLongBreakMin,
                        !s.running && s.long_break_minutes > 1,
                    ),
                    (
                        Command::MoreLongBreakMin,
                        !s.running && s.long_break_minutes < 120,
                    ),
                );
                self.label("Quick presets", 402.);
                let width = (self.width - 306.) / 3.;
                for (index, (label, command)) in [
                    (format!("Focus · {} min", s.focus_minutes), Command::Focus),
                    (
                        format!("Short break · {} min", s.short_break_minutes),
                        Command::Break,
                    ),
                    (
                        format!("Long break · {} min", s.long_break_minutes),
                        Command::LongBreak,
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    self.button(
                        242. + index as f32 * (width + 8.),
                        430.,
                        width,
                        &label,
                        command,
                        !s.running,
                    );
                }
            }
            Section::Shelf => {
                self.label("Notch page", 126.);
                self.switch_row(
                    148.,
                    "Enable Shelf",
                    "",
                    s.shelf_enabled,
                    Command::ShelfPage,
                );
                self.label("Clipboard", 214.);
                self.stepper(
                    236.,
                    "Copied text limit",
                    &format!("{} items", s.clipboard_text_limit),
                    (Command::LessClipboardText, s.clipboard_text_limit > 4),
                    (Command::MoreClipboardText, s.clipboard_text_limit < 99),
                );
            }
            Section::Todo => {
                self.label("Notch page", 126.);
                self.switch_row(148., "Enable To-do", "", s.todo_enabled, Command::TodoPage);
                self.label("Tasks", 214.);
                self.button(242., 236., 105., "+ Add task", Command::AddTodoTask, true);
                self.label("Saved tasks", 287.);
                let task_count = s.todo_tasks.len();
                let page = self.todo_page.min(task_count.saturating_sub(1) / 5);
                for (row, task) in s.todo_tasks.iter().skip(page * 5).take(5).enumerate() {
                    let y = 310. + row as f32 * 45.;
                    self.text(
                        &task.title,
                        242.,
                        y,
                        self.width - 440.,
                        22.,
                        11.,
                        false,
                        TEXT,
                    );
                    let time = task
                        .start_minute
                        .map(|m| format!(" · {:02}:{:02}", m / 60, m % 60))
                        .unwrap_or_default();
                    self.text(
                        &format!("{}{}", task.date.format("%d %b %Y"), time),
                        242.,
                        y + 17.,
                        self.width - 440.,
                        18.,
                        9.,
                        false,
                        DIM,
                    );
                    self.canvas.text(
                        "Edit",
                        self.width - 164.,
                        y,
                        52.,
                        32.,
                        10.,
                        false,
                        TEXT,
                        true,
                    );
                    self.canvas.text(
                        "×",
                        self.width - 94.,
                        y,
                        32.,
                        32.,
                        15.,
                        false,
                        0xffff687d,
                        true,
                    );
                    self.hits.push(Hit {
                        x: self.width - 164.,
                        y,
                        w: 52.,
                        h: 32.,
                        action: Action::TodoEdit(task.id),
                    });
                    self.hits.push(Hit {
                        x: self.width - 94.,
                        y,
                        w: 32.,
                        h: 32.,
                        action: Action::TodoDelete(task.id),
                    });
                    self.rule(y + 39.);
                }
                if task_count > 5 {
                    self.canvas.text(
                        "‹",
                        self.width - 142.,
                        544.,
                        28.,
                        25.,
                        17.,
                        false,
                        TEXT,
                        true,
                    );
                    self.canvas.text(
                        &format!("{} / {}", page + 1, task_count.div_ceil(5)),
                        self.width - 113.,
                        544.,
                        63.,
                        25.,
                        10.,
                        false,
                        DIM,
                        true,
                    );
                    self.canvas.text(
                        "›",
                        self.width - 49.,
                        544.,
                        28.,
                        25.,
                        17.,
                        false,
                        TEXT,
                        true,
                    );
                    self.hits.push(Hit {
                        x: self.width - 142.,
                        y: 544.,
                        w: 28.,
                        h: 25.,
                        action: Action::TodoPage(-1),
                    });
                    self.hits.push(Hit {
                        x: self.width - 49.,
                        y: 544.,
                        w: 28.,
                        h: 25.,
                        action: Action::TodoPage(1),
                    });
                }
            }
            Section::Widget => {
                self.switch_row(
                    112.,
                    "Enable Widgets",
                    "",
                    s.widget_enabled,
                    Command::WidgetPage,
                );
                self.label("Choose widgets", 164.);
                let panel_x = 228.;
                let panel_y = 188.;
                let panel_w = self.width - 264.;
                let panel_h = 256.;
                self.canvas
                    .rect(panel_x, panel_y, panel_w, panel_h, 12., 0x1cffffff);

                for (i, (label, is_right)) in
                    [("Left", false), ("Right", true)].into_iter().enumerate()
                {
                    let px = panel_x + 14. + i as f32 * 82.;
                    let py = panel_y + 12.;
                    let active = self.widget_slot_right == is_right;
                    let hovered = self.hot(px, py, 74., 24.);
                    let bg = if active {
                        0xff1d63b8
                    } else if hovered {
                        GLASS_CONTROL_HOVER
                    } else {
                        GLASS_CONTROL
                    };
                    self.canvas.rect(px, py, 74., 24., 12., bg);
                    self.canvas
                        .text(label, px, py, 74., 24., 11., false, TEXT, true);
                    self.hits.push(Hit {
                        x: px,
                        y: py,
                        w: 74.,
                        h: 24.,
                        action: Action::WidgetSlot(is_right),
                    });
                }

                let cols = 3usize;
                let gap = 12.;
                let card_w = ((panel_w - 28. - gap * (cols as f32 - 1.)) / cols as f32).floor();
                let card_h = 92.;
                let grid_y = panel_y + 46.;
                let active_kind = if self.widget_slot_right {
                    s.widget.right
                } else {
                    s.widget.left
                };
                for (idx, kind) in WidgetKind::ALL.into_iter().enumerate() {
                    let col = idx % cols;
                    let row = idx / cols;
                    let cx = panel_x + 14. + col as f32 * (card_w + gap);
                    let cy = grid_y + row as f32 * (card_h + 10.);
                    let selected = kind == active_kind;
                    let hovered = self.hot(cx, cy, card_w, card_h);
                    if selected {
                        self.canvas.rect(
                            cx - 2.,
                            cy - 2.,
                            card_w + 4.,
                            card_h + 4.,
                            12.,
                            0xff2b7de9,
                        );
                    }
                    self.canvas.rect(
                        cx,
                        cy,
                        card_w,
                        card_h,
                        10.,
                        if selected {
                            0xff1c1f24
                        } else if hovered {
                            0xff2a2d34
                        } else {
                            0xff22252b
                        },
                    );
                    let px = cx + 8.;
                    let py = cy + 8.;
                    let pw = card_w - 16.;
                    let ph = 54.;
                    self.canvas.rect(px, py, pw, ph, 7., 0xff101114);
                    match kind {
                        WidgetKind::Weather => {
                            self.canvas
                                .gradient_rect(px, py, pw, ph, 7., 0xff090b0f, 0xff163775);
                            self.canvas.text(
                                "Jakarta",
                                px + 8.,
                                py + 5.,
                                70.,
                                12.,
                                8.5,
                                false,
                                TEXT,
                                false,
                            );
                            self.canvas.text(
                                "Cloudy",
                                px + 8.,
                                py + 16.,
                                70.,
                                10.,
                                7.,
                                false,
                                DIM,
                                false,
                            );
                            self.canvas.text(
                                "28°",
                                px + 8.,
                                py + 28.,
                                54.,
                                22.,
                                16.,
                                false,
                                TEXT,
                                false,
                            );
                            crate::icons::weather_icon(
                                &self.canvas,
                                "Cloudy",
                                false,
                                px + pw - 30.,
                                py + 5.,
                                24.,
                            );
                            self.canvas.text(
                                "AQI · UV",
                                px + pw - 48.,
                                py + 37.,
                                40.,
                                10.,
                                7.,
                                false,
                                DIM,
                                true,
                            );
                        }
                        WidgetKind::Calendar => {
                            use chrono::Datelike;
                            let today = chrono::Local::now().date_naive();
                            let monday = today
                                - chrono::Duration::days(
                                    today.weekday().num_days_from_monday() as i64
                                );
                            self.canvas.text(
                                "THIS WEEK",
                                px + 8.,
                                py + 5.,
                                pw - 16.,
                                10.,
                                7.,
                                false,
                                DIM,
                                false,
                            );
                            let col = (pw - 16.) / 7.;
                            for (d, lbl) in
                                ["M", "T", "W", "T", "F", "S", "S"].into_iter().enumerate()
                            {
                                let day = monday + chrono::Duration::days(d as i64);
                                let dx = px + 8. + d as f32 * col;
                                self.canvas
                                    .text(lbl, dx, py + 18., col, 10., 7., false, DIM, true);
                                if day == today {
                                    self.canvas.circle(
                                        dx + (col - 13.) / 2.,
                                        py + 31.,
                                        13.,
                                        0xff2b7de9,
                                    );
                                }
                                self.canvas.text(
                                    &day.day().to_string(),
                                    dx,
                                    py + 31.,
                                    col,
                                    13.,
                                    7.5,
                                    false,
                                    TEXT,
                                    true,
                                );
                            }
                        }
                        WidgetKind::Battery => {
                            let p = power();
                            let pct = if p.percent <= 100 { p.percent } else { 0 };
                            let charging = p.ac == 1;
                            self.canvas.text(
                                "BATTERY",
                                px + 8.,
                                py + 5.,
                                pw - 16.,
                                10.,
                                7.,
                                false,
                                DIM,
                                false,
                            );
                            crate::icons::battery_ring(
                                &self.canvas,
                                px + 10.,
                                py + 19.,
                                26.,
                                pct,
                                charging,
                            );
                            self.canvas.text(
                                &format!("{pct}%"),
                                px + 44.,
                                py + 17.,
                                pw - 50.,
                                15.,
                                11.5,
                                false,
                                TEXT,
                                false,
                            );
                            self.canvas.text(
                                if charging { "Charging" } else { "On battery" },
                                px + 44.,
                                py + 33.,
                                pw - 50.,
                                11.,
                                8.,
                                false,
                                if charging { 0xff25d37e } else { DIM },
                                false,
                            );
                        }
                        WidgetKind::Moon => {
                            let moon = crate::model::current_moon();
                            self.canvas.text(
                                "MOON",
                                px + 8.,
                                py + 5.,
                                pw - 16.,
                                10.,
                                7.,
                                false,
                                DIM,
                                false,
                            );
                            crate::icons::moon_phase(
                                &self.canvas,
                                px + 10.,
                                py + 19.,
                                26.,
                                moon.phase,
                            );
                            self.canvas.text(
                                moon.name,
                                px + 44.,
                                py + 17.,
                                pw - 50.,
                                13.,
                                9.5,
                                false,
                                TEXT,
                                false,
                            );
                            self.canvas.text(
                                &format!("{}% lit", moon.lit_percent),
                                px + 44.,
                                py + 32.,
                                pw - 50.,
                                11.,
                                8.,
                                false,
                                0xff9ad0ff,
                                false,
                            );
                        }
                        WidgetKind::WorldClock => {
                            let utc_now = chrono::Utc::now();
                            let t1 = s.widget.world_clock.format_time(utc_now);
                            let t2 = s.widget.world_clock_second.format_time(utc_now);
                            self.canvas.text(
                                "WORLD CLOCK",
                                px + 8.,
                                py + 5.,
                                pw - 16.,
                                10.,
                                7.,
                                false,
                                DIM,
                                false,
                            );
                            self.canvas.circle(px + 8., py + 21., 4., 0xffffbd22);
                            self.canvas.text(
                                s.widget.world_clock.label(),
                                px + 15.,
                                py + 17.,
                                68.,
                                11.,
                                8.,
                                false,
                                TEXT,
                                false,
                            );
                            self.canvas.text(
                                &t1,
                                px + pw - 42.,
                                py + 17.,
                                34.,
                                11.,
                                8.5,
                                false,
                                TEXT,
                                true,
                            );
                            self.canvas.circle(px + 8., py + 36., 4., 0xff7ecbff);
                            self.canvas.text(
                                s.widget.world_clock_second.label(),
                                px + 15.,
                                py + 32.,
                                68.,
                                11.,
                                8.,
                                false,
                                TEXT,
                                false,
                            );
                            self.canvas.text(
                                &t2,
                                px + pw - 42.,
                                py + 32.,
                                34.,
                                11.,
                                8.5,
                                false,
                                TEXT,
                                true,
                            );
                        }
                        WidgetKind::Countdown => {
                            self.canvas.text(
                                "COUNTDOWN",
                                px + 8.,
                                py + 5.,
                                pw - 16.,
                                10.,
                                7.,
                                false,
                                DIM,
                                false,
                            );
                            self.canvas.text(
                                "18",
                                px + 8.,
                                py + 18.,
                                28.,
                                20.,
                                15.,
                                false,
                                TEXT,
                                false,
                            );
                            self.canvas.text(
                                "days",
                                px + 36.,
                                py + 19.,
                                pw - 44.,
                                11.,
                                8.,
                                false,
                                TEXT,
                                false,
                            );
                            self.canvas.text(
                                "to Holiday",
                                px + 36.,
                                py + 30.,
                                pw - 44.,
                                10.,
                                7.,
                                false,
                                DIM,
                                false,
                            );
                        }
                    }
                    self.text(
                        kind.label(),
                        cx + 10.,
                        cy + 66.,
                        card_w - 20.,
                        20.,
                        11.,
                        false,
                        TEXT,
                    );

                    let is_left = kind == s.widget.left;
                    let is_right = kind == s.widget.right;
                    if is_left && is_right {
                        self.canvas
                            .rect(cx + card_w - 30., cy + 4., 26., 16., 8., 0xff1d63b8);
                        self.canvas.text(
                            "L·R",
                            cx + card_w - 30.,
                            cy + 4.,
                            26.,
                            16.,
                            8.5,
                            false,
                            TEXT,
                            true,
                        );
                    } else if is_left || is_right {
                        self.canvas
                            .circle(cx + card_w - 20., cy + 4., 16., 0xff1d63b8);
                        self.canvas.text(
                            if is_left { "L" } else { "R" },
                            cx + card_w - 20.,
                            cy + 4.,
                            16.,
                            16.,
                            8.5,
                            false,
                            TEXT,
                            true,
                        );
                    }

                    self.hits.push(Hit {
                        x: cx,
                        y: cy,
                        w: card_w,
                        h: card_h,
                        action: Action::WidgetSelect(kind),
                    });
                }

                self.label("Options", 460.);
                self.stepper(
                    484.,
                    "World clock, first city",
                    s.widget.world_clock.label(),
                    (Command::WidgetClock1Prev, true),
                    (Command::WidgetClock1Next, true),
                );
                self.stepper(
                    532.,
                    "World clock, second city",
                    s.widget.world_clock_second.label(),
                    (Command::WidgetClock2Prev, true),
                    (Command::WidgetClock2Next, true),
                );
            }
            Section::Hud => {
                for (y, heading, rows) in [
                    (
                        126.,
                        "Indicators",
                        &[
                            ("Volume", HudKind::Volume, Command::HudVolume),
                            ("Brightness", HudKind::Brightness, Command::HudBrightness),
                            ("Caps Lock", HudKind::CapsLock, Command::HudCapsLock),
                        ][..],
                    ),
                    (
                        310.,
                        "Popups",
                        &[
                            ("Battery", HudKind::Battery, Command::HudBattery),
                            ("Bluetooth", HudKind::Bluetooth, Command::HudBluetooth),
                        ][..],
                    ),
                ] {
                    self.label(heading, y);
                    for (index, &(title, kind, command)) in rows.iter().enumerate() {
                        self.switch_row(
                            y + 22. + index as f32 * 48.,
                            title,
                            "",
                            s.hud.enabled(kind),
                            command,
                        );
                    }
                }
            }
            Section::About => {
                self.mascot(242., 134., 76.);
                self.text("Kien", 334., 141., 200., 34., 22., false, TEXT);
                let edition = if cfg!(feature = "production") {
                    "Desktop companion"
                } else {
                    "Local demo"
                };
                self.text(edition, 334., 175., 200., 23., 12., false, DIM);
                self.label("Details", 228.);
                for (y, label, value) in [
                    (250., "Created by", "Iki2a"),
                    (298., "Version", s.version.as_str()),
                ] {
                    self.text(label, 242., y, 200., 48., 12., false, TEXT);
                    self.text(value, self.width - 208., y, 156., 48., 12., false, TEXT);
                    self.rule(y + 48.);
                }
                self.label("Updates", 364.);
                self.switch_row(
                    386.,
                    "Automatic updates",
                    "Checks periodically in installed Kien.",
                    s.auto_update,
                    Command::AutoUpdate,
                );
                let update_status = self.update_status.clone();
                let (button_label, busy, detail) = match update_status.as_deref() {
                    Some(status)
                        if status.starts_with("Checking") || status.starts_with("Downloading") =>
                    {
                        (status, true, None)
                    }
                    Some(status) => ("Check for updates", false, Some(status)),
                    None => ("Check for updates", false, None),
                };
                self.button(242., 448., 185., button_label, Command::Updates, !busy);
                if let Some(detail) = detail {
                    self.text(detail, 440., 448., self.width - 472., 34., 11., false, DIM);
                }
            }
        }
        if let Some(i) = self.focus {
            if let Some(hit) = self.hits.get(i) {
                self.canvas.line(
                    hit.x + 8.,
                    hit.y + hit.h - 3.,
                    hit.x + hit.w - 8.,
                    hit.y + hit.h - 3.,
                    1.5,
                    ACCENT,
                );
            }
        }
    }
    unsafe fn lyric_preview(&self, mode: LyricMode, elapsed: f64) {
        // Pad the loop with adjacent lines so the first and last frames agree.
        static SAMPLE: std::sync::OnceLock<Vec<crate::lyrics::Line>> = std::sync::OnceLock::new();
        let lines = SAMPLE.get_or_init(|| {
            let mut lines = crate::lyrics::lrc(
                "[00:00.00]The city wakes\n[00:03.00]We follow silver clouds\n[00:06.00]Across the morning sky\n[00:09.00]The rain fades away\n[00:12.00]The city wakes\n[00:15.00]We follow silver clouds"
            );
            crate::lyrics::prepare_words(&mut lines,18.);
            lines
        });
        let pos = 3. + (elapsed + 1.55) % 12.;
        let c = &self.canvas;
        let width = 300.;
        let left = (224. + self.width - 32. - width) / 2.;
        let cy = 346.;
        if matches!(mode, LyricMode::Lens | LyricMode::BigWords) {
            c.word_lyrics(
                lines,
                false,
                pos,
                true,
                mode == LyricMode::Lens,
                left,
                cy,
                width,
            );
        } else {
            let active = lines.partition_point(|l| l.at <= pos) - 1;
            let age = ((pos - lines[active].at) / 0.32).min(1.) as f32;
            let visual = active as f32 - (1. - age).powi(3);
            c.begin_lyrics(left, cy - 57.5, width, 115.);
            for (i, line) in lines.iter().enumerate() {
                let offset = i as f32 - visual;
                if offset.abs() >= 1.5 {
                    continue;
                }
                let emphasis = (1. - offset.abs()).max(0.);
                let words = if mode == LyricMode::Lines && i == active {
                    line.words.as_slice()
                } else {
                    &[]
                };
                let alpha = (0.65 + 0.35 * emphasis) * ((1.5 - offset.abs()) * 2.).min(1.);
                let size = 12. + 4. * emphasis;
                let inset = (width - c.measure_text(&line.text, size, true)).max(0.) / 2.;
                c.lyric_text(
                    &line.text,
                    words,
                    pos,
                    left + inset,
                    cy + offset * 27. - 13.,
                    width - inset,
                    26.,
                    size,
                    (((alpha * 255.) as u32) << 24) | 0xffffff,
                );
            }
            c.end_lyrics();
        }
    }

    unsafe fn render_status_ring(&mut self) {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum RingPreview {
            Battery,
            Todo,
            Off,
            Water,
        }
        fn with_alpha(color: u32, opacity: f32) -> u32 {
            let a = (((color >> 24) as f32) * opacity.clamp(0., 1.)).round() as u32;
            (a << 24) | (color & 0x00ffffff)
        }
        unsafe fn draw_water_drop(canvas: &Canvas, cx: f32, cy: f32, h: f32, color: u32) {
            let r = h * 0.30;
            let bulb_y = cy + h * 0.16;
            canvas.circle(cx - r, bulb_y - r, r * 2., color);
            canvas.polygon(
                &[
                    (cx, cy - h * 0.46),
                    (cx + r * 0.96, bulb_y - r * 0.18),
                    (cx - r * 0.96, bulb_y - r * 0.18),
                ],
                color,
            );
        }

        let s = self.snapshot.clone();
        let p = power();
        let pct = if p.percent <= 100 { p.percent } else { 0 };
        let charging = p.ac == 1;
        let low_battery = pct <= 15 && !charging;
        let todo_done = s.todo_done;
        let todo_total = s.todo_total;
        let todo_real_progress = if todo_total > 0 {
            (todo_done as f32 / todo_total as f32).clamp(0., 1.)
        } else {
            0.
        };
        let todo_preview_progress = if todo_done > 0 {
            todo_real_progress
        } else {
            0.62
        };

        let panel_x = 228.;
        let panel_w = self.width - 264.;
        let hero_y = 112.;
        let hero_h = 132.;

        let grid_panel_y = 280.;
        let pad = 14.;
        let gap = 14.;
        let card_w = ((panel_w - pad * 2. - gap) / 2.).floor();
        let card_h = 160.;
        let grid_panel_h = pad * 2. + card_h * 2. + gap;
        let cards: [(RingPreview, usize, usize); 4] = [
            (RingPreview::Battery, 0, 0),
            (RingPreview::Todo, 1, 0),
            (RingPreview::Off, 0, 1),
            (RingPreview::Water, 1, 1),
        ];

        let card_rect = |col: usize, row: usize| -> (f32, f32) {
            (
                panel_x + pad + col as f32 * (card_w + gap),
                grid_panel_y + pad + row as f32 * (card_h + gap),
            )
        };

        let active_mode = match s.ring_mode {
            RingMode::Auto => RingPreview::Battery,
            RingMode::Todo => RingPreview::Todo,
            RingMode::Off => RingPreview::Off,
        };
        let hovered_mode = cards.iter().find_map(|&(mode, col, row)| {
            let (cx, cy) = card_rect(col, row);
            if self.hot(cx, cy, card_w, card_h) {
                Some(mode)
            } else {
                None
            }
        });
        let shown = hovered_mode.unwrap_or(active_mode);
        let is_hover_preview = hovered_mode.is_some() && shown != active_mode;

        // 1. Live Interactive Notch Preview Stage
        let stage_glow = match shown {
            RingPreview::Battery if low_battery => 0xff31161e,
            RingPreview::Battery => 0xff102c22,
            RingPreview::Todo => 0xff0f2c2a,
            RingPreview::Water => 0xff10283f,
            RingPreview::Off => 0xff151821,
        };
        self.canvas.rect(
            panel_x - 1.,
            hero_y - 1.,
            panel_w + 2.,
            hero_h + 2.,
            13.,
            0x20ffffff,
        );
        self.canvas.gradient_rect(
            panel_x, hero_y, panel_w, hero_h, 12., 0xff0b0d12, stage_glow,
        );

        self.canvas.text(
            "NOTCH PREVIEW",
            panel_x + 14.,
            hero_y + 11.,
            130.,
            14.,
            8.5,
            true,
            0x90cbd5e1,
            false,
        );

        // Top-right Live / Preview / Hidden status pill
        let badge_w = if is_hover_preview { 64. } else { 54. };
        let badge_x = panel_x + panel_w - badge_w - 14.;
        let badge_y = hero_y + 10.;
        if is_hover_preview {
            self.canvas
                .rect(badge_x, badge_y, badge_w, 18., 9., 0x28ffffff);
            self.canvas.text(
                "PREVIEW", badge_x, badge_y, badge_w, 18., 8., true, 0xfff1f5f9, true,
            );
        } else if active_mode == RingPreview::Off {
            self.canvas
                .rect(badge_x, badge_y, badge_w, 18., 9., 0x1affffff);
            self.canvas
                .text("OFF", badge_x, badge_y, badge_w, 18., 8., true, DIM, true);
        } else {
            self.canvas
                .rect(badge_x, badge_y, badge_w, 18., 9., 0x2625d37e);
            self.canvas
                .circle(badge_x + 9., badge_y + 6.5, 5., 0xff25d37e);
            self.canvas.text(
                "LIVE",
                badge_x + 14.,
                badge_y,
                badge_w - 18.,
                18.,
                8.,
                true,
                0xff6ee7b7,
                true,
            );
        }

        // Centered realistic Kien notch pill mockup
        let pill_w = 196.;
        let pill_h = 38.;
        let pill_x = panel_x + (panel_w - pill_w) / 2.;
        let pill_y = hero_y + 40.;
        self.canvas.rect(
            pill_x - 1.,
            pill_y - 1.,
            pill_w + 2.,
            pill_h + 2.,
            20.,
            0x28ffffff,
        );
        self.canvas
            .rect(pill_x, pill_y, pill_w, pill_h, 19., 0xff050608);

        let target_vis = if shown == RingPreview::Off { 0. } else { 1. };
        let target_progress = match shown {
            RingPreview::Battery => pct as f32 / 100.,
            RingPreview::Todo => todo_preview_progress,
            RingPreview::Water => 0.68,
            RingPreview::Off => 0.,
        };
        let ring_vis = self.animate(7201, target_vis, 220);
        let ring_prog = self.animate(7200, target_progress, 260);

        if ring_vis > 0.02 {
            let rx = pill_x + 19. - (1. - ring_vis) * 5.;
            let ry = pill_y + 11.;
            let rd = 16.;
            let stroke = 3.2;
            match shown {
                RingPreview::Battery => {
                    let track =
                        with_alpha(if low_battery { 0xff421a22 } else { 0xff174237 }, ring_vis);
                    let fill =
                        with_alpha(if low_battery { 0xffff5b70 } else { 0xff25d37e }, ring_vis);
                    self.canvas.arc(rx, ry, rd, -90., 360., stroke, track);
                    if ring_prog > 0.005 {
                        self.canvas
                            .arc(rx, ry, rd, -90., 360. * ring_prog, stroke, fill);
                    }
                    if charging {
                        let bolt = rd * 0.56;
                        crate::icons::draw(
                            &self.canvas,
                            crate::icons::Icon::Bolt,
                            rx + rd / 2. - bolt * (6.665 / 20.),
                            ry + (rd - bolt) / 2.,
                            bolt,
                            with_alpha(0xffffffff, ring_vis),
                        );
                    }
                }
                RingPreview::Todo => {
                    self.canvas.arc(
                        rx,
                        ry,
                        rd,
                        -90.,
                        360.,
                        stroke,
                        with_alpha(0xff243039, ring_vis),
                    );
                    if ring_prog > 0.005 {
                        self.canvas.arc(
                            rx,
                            ry,
                            rd,
                            -90.,
                            360. * ring_prog,
                            stroke,
                            with_alpha(0xff37d67e, ring_vis),
                        );
                    }
                }
                RingPreview::Water => {
                    self.canvas.arc(
                        rx,
                        ry,
                        rd,
                        -90.,
                        360.,
                        stroke,
                        with_alpha(0xff133247, ring_vis),
                    );
                    if ring_prog > 0.005 {
                        self.canvas.arc(
                            rx,
                            ry,
                            rd,
                            -90.,
                            360. * ring_prog,
                            stroke,
                            with_alpha(0xff38bdf8, ring_vis),
                        );
                    }
                    draw_water_drop(
                        &self.canvas,
                        rx + rd / 2.,
                        ry + rd / 2.,
                        rd * 0.54,
                        with_alpha(0xffbae6fd, ring_vis),
                    );
                }
                RingPreview::Off => {}
            }
        }

        let clock = chrono::Local::now().format("%H:%M").to_string();
        let clock_x = pill_x + 42. - (1. - ring_vis) * 14.;
        let clock_w = pill_w - 84. + (1. - ring_vis) * 28.;
        self.canvas.text(
            &clock,
            clock_x,
            pill_y + 1.,
            clock_w,
            pill_h - 2.,
            15.,
            true,
            TEXT,
            true,
        );

        // Live animated audio waveform bars inside the notch pill preview
        self.motion_active = true;
        let t = self.started.elapsed().as_secs_f32();
        let bar_x = pill_x + pill_w - 30.;
        let bar_cy = pill_y + pill_h / 2.;
        for i in 0..4usize {
            let duration = 0.42 + i as f32 * 0.09;
            let phase = ((t - i as f32 * 0.11).max(0.) / duration) % 2.;
            let wave = 0.5 - 0.5 * (phase * std::f32::consts::PI).cos();
            let low = 3.5 + (i % 3) as f32 * 0.9;
            let high = 11.5 + (i % 2) as f32 * 2.8;
            let h = low + (high - low) * wave;
            self.canvas.rect(
                bar_x + i as f32 * 3.8,
                bar_cy - h / 2.,
                1.8,
                h,
                0.9,
                0xffffffff,
            );
        }

        // Contextual live caption under the notch mockup
        let caption = match shown {
            RingPreview::Battery => format!(
                "Battery · {}% {}",
                pct,
                if charging { "Charging" } else { "On battery" }
            ),
            RingPreview::Todo => {
                if todo_total == 0 {
                    "To-do · No tasks yet (preview fill)".to_owned()
                } else if todo_done > 0 {
                    format!("To-do · {todo_done} of {todo_total} tasks completed")
                } else {
                    format!("To-do · 0 of {todo_total} tasks (preview fill)")
                }
            }
            RingPreview::Off => "Off · Clock only, status ring hidden".to_owned(),
            RingPreview::Water => "Water · Daily hydration tracker (Coming soon)".to_owned(),
        };
        self.canvas.text(
            &caption,
            panel_x + 16.,
            pill_y + 52.,
            panel_w - 32.,
            18.,
            10.,
            false,
            0xffcbd5e1,
            true,
        );

        // 2. Shop-Style Showcase Card Grid (2x2)
        self.label("Choose status ring", 256.);
        self.canvas.rect(
            panel_x,
            grid_panel_y,
            panel_w,
            grid_panel_h,
            12.,
            0x1cffffff,
        );

        for (idx, &(mode, col, row)) in cards.iter().enumerate() {
            let (cx, cy) = card_rect(col, row);
            let selected = mode == active_mode;
            let hovered = self.hot(cx, cy, card_w, card_h);
            let hover = self.animate(7100 + idx, if hovered { 1. } else { 0. }, 140);
            let coming_soon = mode == RingPreview::Water;

            if selected {
                self.canvas
                    .rect(cx - 2., cy - 2., card_w + 4., card_h + 4., 13., 0xff25d37e);
            } else if hover > 0.01 {
                self.canvas.rect(
                    cx - 1.,
                    cy - 1.,
                    card_w + 2.,
                    card_h + 2.,
                    12.,
                    with_alpha(0x44ffffff, hover),
                );
            }

            let base_bg = if selected {
                0xff17211e
            } else if coming_soon {
                0xff191c22
            } else {
                0xff1e2128
            };
            let hover_bg = if selected {
                0xff1c2924
            } else if coming_soon {
                0xff1f2530
            } else {
                0xff262a33
            };
            self.canvas.rect(
                cx,
                cy,
                card_w,
                card_h,
                11.,
                crate::visual_effects::blend_color(base_bg, hover_bg, hover),
            );

            // Top shop-style item preview stage
            let thumb_x = cx + 8.;
            let thumb_y = cy + 8.;
            let thumb_w = card_w - 16.;
            let thumb_h = 92.;
            let thumb_glow = match mode {
                RingPreview::Battery if low_battery => 0xff361720,
                RingPreview::Battery => 0xff103125,
                RingPreview::Todo => 0xff0e302d,
                RingPreview::Water => 0xff0f2c46,
                RingPreview::Off => 0xff171b24,
            };
            self.canvas.rect(
                thumb_x - 0.5,
                thumb_y - 0.5,
                thumb_w + 1.,
                thumb_h + 1.,
                8.5,
                0x16ffffff,
            );
            self.canvas.gradient_rect(
                thumb_x, thumb_y, thumb_w, thumb_h, 8., 0xff0a0c10, thumb_glow,
            );

            // Centered showcase ring preview
            let rd = 52.;
            let rx = thumb_x + (thumb_w - rd) / 2.;
            let ry = thumb_y + (thumb_h - rd) / 2.;
            match mode {
                RingPreview::Battery => {
                    crate::icons::battery_ring(&self.canvas, rx, ry, rd, pct, charging);
                }
                RingPreview::Todo => {
                    self.canvas.arc(rx, ry, rd, -90., 360., 5.6, 0xff243039);
                    let fill_ratio = if todo_done > 0 {
                        todo_real_progress
                    } else {
                        0.62
                    };
                    self.canvas
                        .arc(rx, ry, rd, -90., 360. * fill_ratio, 5.6, 0xff37d67e);
                    let frac = format!("{todo_done}/{todo_total}");
                    self.canvas
                        .text(&frac, rx, ry, rd, rd, 11.5, true, TEXT, true);
                }
                RingPreview::Off => {
                    self.canvas.arc(rx, ry, rd, -90., 360., 4.6, 0xff2c3340);
                    self.canvas.line(
                        rx + 14.,
                        ry + rd - 14.,
                        rx + rd - 14.,
                        ry + 14.,
                        2.8,
                        0xff6b7280,
                    );
                }
                RingPreview::Water => {
                    self.canvas.arc(rx, ry, rd, -90., 360., 5.6, 0xff133145);
                    self.canvas
                        .arc(rx, ry, rd, -90., 360. * 0.68, 5.6, 0xff38bdf8);
                    draw_water_drop(&self.canvas, rx + rd / 2., ry + rd / 2., 24., 0xffbae6fd);
                }
            }

            // Top-right badge inside the thumbnail
            if selected {
                let bx = thumb_x + thumb_w - 24.;
                let by = thumb_y + 7.;
                self.canvas.circle(bx, by, 17., 0xff25d37e);
                self.canvas
                    .line(bx + 4.5, by + 8.7, bx + 7.4, by + 11.6, 1.9, 0xff06150d);
                self.canvas
                    .line(bx + 7.4, by + 11.6, bx + 12.6, by + 5.9, 1.9, 0xff06150d);
            } else if coming_soon {
                let bx = thumb_x + thumb_w - 44.;
                let by = thumb_y + 7.;
                self.canvas.rect(bx, by, 37., 17., 8.5, 0x2a38bdf8);
                self.canvas
                    .text("Soon", bx, by, 37., 17., 8., true, 0xff7dd3fc, true);
            }

            // Bottom item name, live meta, and description
            let tx = cx + 12.;
            let tw = card_w - 24.;
            let (title, desc, meta_text, meta_color) = match mode {
                RingPreview::Battery => (
                    "Battery",
                    "Live charge & low-power alert",
                    format!(
                        "{}% · {}",
                        pct,
                        if charging { "Charging" } else { "Battery" }
                    ),
                    if low_battery {
                        0xffff6b7c
                    } else if charging {
                        0xff37d67e
                    } else {
                        0xff94a3b8
                    },
                ),
                RingPreview::Todo => (
                    "To-do",
                    "Fills smoothly per completed task",
                    if todo_total == 0 {
                        "No tasks".to_owned()
                    } else {
                        format!("{todo_done}/{todo_total} done")
                    },
                    if todo_done > 0 {
                        0xff37d67e
                    } else {
                        0xff94a3b8
                    },
                ),
                RingPreview::Off => (
                    "Off",
                    "Hide the ring next to the clock",
                    "Clock only".to_owned(),
                    0xff7f8594,
                ),
                RingPreview::Water => (
                    "Water",
                    "Daily hydration progress tracker",
                    "Hover to preview".to_owned(),
                    0xff67c3f4,
                ),
            };

            let meta_w = self
                .canvas
                .measure_text(&meta_text, 8.5, false)
                .min(tw * 0.56);
            self.canvas.text(
                title,
                tx,
                cy + 109.,
                tw - meta_w - 8.,
                18.,
                12.5,
                true,
                if coming_soon { 0xffcbd2dc } else { TEXT },
                false,
            );
            self.canvas.text(
                &meta_text,
                tx + tw - meta_w,
                cy + 111.,
                meta_w + 2.,
                15.,
                8.5,
                false,
                meta_color,
                false,
            );
            self.canvas
                .text(desc, tx, cy + 131., tw, 16., 9.5, false, DIM, false);

            // Click target for selectable modes
            let command = match mode {
                RingPreview::Battery => Some(Command::RingAuto),
                RingPreview::Todo => Some(Command::RingTodo),
                RingPreview::Off => Some(Command::RingOff),
                RingPreview::Water => None,
            };
            if let Some(cmd) = command {
                self.hits.push(Hit {
                    x: cx,
                    y: cy,
                    w: card_w,
                    h: card_h,
                    action: Action::Command(cmd),
                });
            }
        }
    }
    unsafe fn activate(&mut self, action: Action) {
        match action {
            Action::Close => {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            }
            Action::Minimize => {
                PostMessageW(self.hwnd, WM_SYSCOMMAND, 0xf020, 0);
            }
            Action::Zoom => {
                PostMessageW(
                    self.hwnd,
                    WM_SYSCOMMAND,
                    if IsZoomed(HWND(self.hwnd as _)).as_bool() {
                        0xf120
                    } else {
                        0xf030
                    },
                    0,
                );
            }
            Action::PreviewAlbum => {
                self.desktop_preview.toggle();
                self.started = Instant::now();
            }
            Action::Section(s) => {
                self.section = s;
                if s == Section::Desktop {
                    self.desktop_preview.reset();
                    self.started = Instant::now();
                }
                self.focus = None;
            }
            Action::DragPage(_) => {}
            Action::TodoEdit(id) => {
                PostMessageW(
                    self.owner,
                    WM_SETTINGS,
                    Command::EditTodoTask as usize,
                    id as isize,
                );
            }
            Action::TodoDelete(id) => {
                PostMessageW(
                    self.owner,
                    WM_SETTINGS,
                    Command::DeleteTodoTask as usize,
                    id as isize,
                );
            }
            Action::TodoPage(delta) => {
                self.todo_page = self
                    .todo_page
                    .saturating_add_signed(delta as isize)
                    .min(self.snapshot.todo_tasks.len().saturating_sub(1) / 5);
            }
            Action::WidgetSlot(right) => {
                self.widget_slot_right = right;
            }
            Action::WidgetSelect(kind) => {
                let cmd = if self.widget_slot_right {
                    Command::WidgetSetRight
                } else {
                    Command::WidgetSetLeft
                };
                PostMessageW(self.owner, WM_SETTINGS, cmd as usize, kind as isize);
            }
            Action::Command(c) => {
                PostMessageW(self.owner, WM_SETTINGS, c as usize, 0);
            }
        }
        let _ = InvalidateRect(HWND(self.hwnd as _), None, false);
    }
}
pub unsafe fn set_update_status(hwnd: Hwnd, status: Option<&str>) {
    if hwnd == 0 || !IsWindow(HWND(hwnd as _)).as_bool() {
        return;
    }
    let ptr = GetWindowLongPtrW(hwnd, -21) as *mut RefCell<Window>;
    if !ptr.is_null() {
        if let Ok(mut data) = (*ptr).try_borrow_mut() {
            let next = status.map(str::to_owned);
            if data.update_status != next {
                data.update_status = next;
                let _ = InvalidateRect(HWND(hwnd as _), None, false);
            }
        }
    }
}
pub unsafe fn sync(hwnd: Hwnd, settings: &Settings) {
    if hwnd == 0 || !IsWindow(HWND(hwnd as _)).as_bool() {
        return;
    }
    let ptr = GetWindowLongPtrW(hwnd, -21) as *mut RefCell<Window>;
    if !ptr.is_null() {
        if let Ok(mut data) = (*ptr).try_borrow_mut() {
            let snapshot = Snapshot::from(settings);
            if snapshot != data.snapshot {
                if data.drag_page.is_none() {
                    data.preview_order = snapshot.page_order.clone();
                }
                if data.section == Section::Desktop
                    && data.snapshot.desktop.style != snapshot.desktop.style
                {
                    data.started = Instant::now() - std::time::Duration::from_millis(3250);
                }
                data.snapshot = snapshot;
                let _ = InvalidateRect(HWND(hwnd as _), None, false);
            }
        }
    }
}
const SETTINGS_APP_WINDOW: u32 = 0x00040000; // WS_EX_APPWINDOW
const NO_REDIRECTION_BITMAP: u32 = 0x00200000; // WS_EX_NOREDIRECTIONBITMAP
#[windows::core::implement(
    windows::Graphics::Effects::IGraphicsEffect,
    windows::Graphics::Effects::IGraphicsEffectSource,
    windows::Win32::System::WinRT::Graphics::Direct2D::IGraphicsEffectD2D1Interop
)]
struct BackdropBlur {
    source: windows::Graphics::Effects::IGraphicsEffectSource,
}

impl windows::Graphics::Effects::IGraphicsEffectSource_Impl for BackdropBlur_Impl {}

impl windows::Graphics::Effects::IGraphicsEffect_Impl for BackdropBlur_Impl {
    fn Name(&self) -> windows::core::Result<windows::core::HSTRING> {
        Ok(windows::core::HSTRING::from("SettingsBlur"))
    }
    fn SetName(&self, _: &windows::core::HSTRING) -> windows::core::Result<()> {
        Ok(())
    }
}

impl windows::Win32::System::WinRT::Graphics::Direct2D::IGraphicsEffectD2D1Interop_Impl
    for BackdropBlur_Impl
{
    fn GetEffectId(&self) -> windows::core::Result<windows::core::GUID> {
        Ok(windows::Win32::Graphics::Direct2D::CLSID_D2D1GaussianBlur)
    }
    fn GetNamedPropertyMapping(
        &self,
        name: &windows::core::PCWSTR,
        index: *mut u32,
        mapping: *mut windows::Win32::System::WinRT::Graphics::Direct2D::GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> windows::core::Result<()> {
        let property = unsafe { name.to_string()? };
        let property_index = match property.as_str() {
            "BlurAmount" => 0,
            "Optimization" => 1,
            "BorderMode" => 2,
            _ => {
                return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                    0x80070057u32 as i32,
                )))
            }
        };
        unsafe {
            *index = property_index;
            *mapping = windows::Win32::System::WinRT::Graphics::Direct2D::GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }
    fn GetPropertyCount(&self) -> windows::core::Result<u32> {
        Ok(3)
    }
    fn GetProperty(
        &self,
        index: u32,
    ) -> windows::core::Result<windows::Foundation::IPropertyValue> {
        use windows::core::Interface;
        match index {
            0 => windows::Foundation::PropertyValue::CreateSingle(BACKDROP_BLUR)?.cast(),
            1 | 2 => windows::Foundation::PropertyValue::CreateUInt32(1)?.cast(),
            _ => Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070057u32 as i32,
            ))),
        }
    }
    fn GetSource(
        &self,
        _: u32,
    ) -> windows::core::Result<windows::Graphics::Effects::IGraphicsEffectSource> {
        Ok(self.source.clone())
    }
    fn GetSourceCount(&self) -> windows::core::Result<u32> {
        Ok(1)
    }
}

unsafe fn create_backdrop_compositor() -> windows::core::Result<windows::UI::Composition::Compositor>
{
    use windows::{
        System::{DispatcherQueue, DispatcherQueueController},
        Win32::System::WinRT::{
            CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE,
            DQTYPE_THREAD_CURRENT,
        },
        UI::Composition::Compositor,
    };

    thread_local! {
        static QUEUE: RefCell<Option<DispatcherQueueController>> = const { RefCell::new(None) };
    }
    if DispatcherQueue::GetForCurrentThread().is_err() {
        QUEUE.with(|queue| -> windows::core::Result<()> {
            *queue.borrow_mut() = Some(CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })?);
            Ok(())
        })?;
    }

    Compositor::new()
}

pub(crate) unsafe fn create_window_backdrop(
    hwnd: Hwnd,
    swap: &windows::Win32::Graphics::Dxgi::IDXGISwapChain1,
) -> windows::core::Result<windows::UI::Composition::Desktop::DesktopWindowTarget> {
    Ok(compose_backdrop(hwnd, swap, None)?.0)
}

pub(crate) const BACKDROP_BLUR: f32 = 28.;

// Settings fills its window. Desktop Lyrics puts the same glass and controls
// over its own wallpaper visual, keeping Explorer outside the sampled stack.
pub(crate) unsafe fn compose_backdrop(
    hwnd: Hwnd,
    swap: &windows::Win32::Graphics::Dxgi::IDXGISwapChain1,
    wallpaper: Option<(&windows::Win32::Graphics::Dxgi::IDXGISwapChain1, f32)>,
) -> windows::core::Result<(
    windows::UI::Composition::Desktop::DesktopWindowTarget,
    windows::UI::Composition::ContainerVisual,
)> {
    use windows::{
        core::Interface,
        Foundation::Numerics::Vector2,
        Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop},
    };
    let compositor = create_backdrop_compositor()?;
    let root = compositor.CreateContainerVisual()?;
    let fill = Vector2 { X: 1., Y: 1. };
    root.SetRelativeSizeAdjustment(fill)?;
    let surface_interop: ICompositorInterop = compositor.cast()?;
    let layer=|chain:&windows::Win32::Graphics::Dxgi::IDXGISwapChain1| -> windows::core::Result<windows::UI::Composition::SpriteVisual>{
        let surface=surface_interop.CreateCompositionSurfaceForSwapChain(chain)?;
        let sprite=compositor.CreateSpriteVisual()?;
        sprite.SetRelativeSizeAdjustment(fill)?;
        sprite.SetBrush(&compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
        Ok(sprite)
    };
    let panel = compositor.CreateContainerVisual()?;
    if let Some((background, r)) = wallpaper {
        root.Children()?.InsertAtBottom(&layer(background)?)?;
        let desc = swap.GetDesc1()?;
        let size = Vector2 {
            X: desc.Width as f32,
            Y: desc.Height as f32,
        };
        panel.SetSize(size)?;
        let shape = compositor.CreateRoundedRectangleGeometry()?;
        shape.SetSize(size)?;
        shape.SetCornerRadius(Vector2 { X: r, Y: r })?;
        panel.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape)?)?;
        panel.SetOpacity(0.)?;
    } else {
        panel.SetRelativeSizeAdjustment(fill)?;
    }
    let glass = compositor.CreateSpriteVisual()?;
    let backdrop = compositor.CreateBackdropBrush()?;
    let source = windows::UI::Composition::CompositionEffectSourceParameter::Create(
        &windows::core::HSTRING::from("backdrop"),
    )?;
    let effect = BackdropBlur {
        source: source.cast()?,
    };
    let graphics_effect: windows::Graphics::Effects::IGraphicsEffect = effect.into();
    let factory = compositor.CreateEffectFactory(&graphics_effect)?;
    let brush = factory.CreateBrush()?;
    brush.SetSourceParameter(&windows::core::HSTRING::from("backdrop"), &backdrop)?;
    glass.SetBrush(&brush)?;
    glass.SetRelativeSizeAdjustment(fill)?;
    panel.Children()?.InsertAtBottom(&glass)?;
    panel.Children()?.InsertAtTop(&layer(swap)?)?;
    root.Children()?.InsertAtTop(&panel)?;
    let interop: ICompositorDesktopInterop = compositor.cast()?;
    let target = interop.CreateDesktopWindowTarget(HWND(hwnd as _), true)?;
    target.SetRoot(&root)?;
    Ok((target, panel))
}

unsafe fn attach_settings_surface(canvas: &mut Canvas, hwnd: Hwnd, scale: f32) -> (bool, bool) {
    match canvas.attach_glass_gpu(hwnd, scale) {
        Ok(()) => return (true, true),
        Err(error) => {
            let _ = std::fs::write(
                crate::model::data_dir().join("settings-backdrop-error.txt"),
                &error,
            );
        }
    }
    if canvas.attach_gpu(hwnd, scale).is_ok() {
        return (true, false);
    }
    SetWindowLongPtrW(hwnd, -20, SETTINGS_APP_WINDOW as isize);
    (false, false)
}

unsafe fn apply_live_backdrop(hwnd: Hwnd) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmEnableBlurBehindWindow, DWM_BB_ENABLE, DWM_BLURBEHIND};

    const SYSTEM_BACKDROP: u32 = 38;
    const NO_SYSTEM_BACKDROP: i32 = 1;
    const ACCENT_POLICY: i32 = 19;
    const DESKTOP_ACRYLIC: i32 = 3;
    const BLUR_BEHIND: i32 = 3;
    const ACRYLIC_BLUR_BEHIND: i32 = 4;

    let margins = windows::Win32::UI::Controls::MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    let _ = windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea(HWND(hwnd as _), &margins);
    if DwmSetWindowAttribute(hwnd, SYSTEM_BACKDROP, &DESKTOP_ACRYLIC as *const _ as _, 4) >= 0 {
        return true;
    }

    DwmSetWindowAttribute(
        hwnd,
        SYSTEM_BACKDROP,
        &NO_SYSTEM_BACKDROP as *const _ as _,
        4,
    );
    // Mica For Everyone 1.x also requests DWM blur before applying its accent policy.
    let blur = DWM_BLURBEHIND {
        dwFlags: DWM_BB_ENABLE,
        fEnable: true.into(),
        ..Default::default()
    };
    let _ = DwmEnableBlurBehindWindow(HWND(hwnd as _), &blur);
    let mut accent = AccentPolicy {
        state: BLUR_BEHIND,
        flags: 0,
        gradient_color: 0x982b2b2b, // ABGR, matching the reference blur tint
        animation_id: 0,
    };
    let mut composition = WindowCompositionAttributeData {
        attribute: ACCENT_POLICY,
        data: &mut accent as *mut _ as _,
        size: std::mem::size_of::<AccentPolicy>(),
    };
    if set_window_composition_attribute(hwnd, &mut composition) != 0 {
        return true;
    }
    let mut acrylic = AccentPolicy {
        state: ACRYLIC_BLUR_BEHIND,
        flags: 2,
        gradient_color: 0x72161514,
        animation_id: 0,
    };
    composition.data = &mut acrylic as *mut _ as _;
    set_window_composition_attribute(hwnd, &mut composition) != 0
}

pub unsafe fn open_about(owner: Hwnd, existing: Hwnd, settings: &Settings) -> Result<Hwnd, String> {
    open_page(owner, existing, settings, true)
}

const SHOW_AFTER_COMMIT: usize = 4;

unsafe fn show_settings(hwnd: Hwnd) {
    ShowWindow(hwnd, 9);
    SetForegroundWindow(hwnd);
    SetTimer(hwnd, 1, 500, null());
    let _ = InvalidateRect(HWND(hwnd as _), None, false);
}

// WM_PAINT skips hidden windows. Present the tinted UI before revealing the
// window, then let the dispatcher commit the blur tree without blocking Kien.
unsafe fn prepare_settings(hwnd: Hwnd, about: bool) {
    let ptr = GetWindowLongPtrW(hwnd, -21) as *mut RefCell<Window>;
    if let Some(cell) = ptr.as_ref() {
        if let Ok(mut data) = cell.try_borrow_mut() {
            if about {
                data.section = Section::About;
                data.focus = None;
            }
            data.resize_surface();
            if data.composited && IsWindowVisible(hwnd) == 0 {
                data.render();
                if let Some(gpu) = data.canvas.desktop_gpu() {
                    gpu.present();
                    if let Some(commit) = gpu.commit_backdrop() {
                        if SetTimer(hwnd, SHOW_AFTER_COMMIT, 16, null()) != 0 {
                            data.opening = Some((commit, Instant::now()));
                            return;
                        }
                    }
                }
            }
        }
    }
    show_settings(hwnd);
}

// Keep the page and scroll state for a quick reopen. A long-hidden settings
// window should not retain its preview textures, text layouts or swap chain.
const RELEASE_SURFACE: usize = 3;
pub unsafe fn hide(hwnd: Hwnd) {
    if hwnd == 0 {
        return;
    }
    KillTimer(hwnd, 1);
    KillTimer(hwnd, 2);
    KillTimer(hwnd, SHOW_AFTER_COMMIT);
    let ptr = GetWindowLongPtrW(hwnd, -21) as *mut RefCell<Window>;
    if let Some(cell) = ptr.as_ref() {
        if let Ok(mut data) = cell.try_borrow_mut() {
            data.opening = None;
        }
    }
    ShowWindow(hwnd, 0);
    SetTimer(hwnd, RELEASE_SURFACE, 5000, null());
}

pub unsafe fn open(owner: Hwnd, existing: Hwnd, settings: &Settings) -> Result<Hwnd, String> {
    open_page(owner, existing, settings, false)
}

unsafe fn open_page(
    owner: Hwnd,
    existing: Hwnd,
    settings: &Settings,
    about: bool,
) -> Result<Hwnd, String> {
    if existing != 0 && IsWindow(HWND(existing as _)).as_bool() {
        KillTimer(existing, RELEASE_SURFACE);
        sync(existing, settings);
        let ptr = GetWindowLongPtrW(existing, -21) as *mut RefCell<Window>;
        if !ptr.is_null() {
            if let Ok(mut data) = (*ptr).try_borrow_mut() {
                data.refresh_backdrop();
            }
        }
        prepare_settings(existing, about);
        return Ok(existing);
    }
    let instance = GetModuleHandleW(null());
    let class = wide("KienPreferences");
    let wc = WndClass {
        style: 3,
        proc: Some(proc),
        cls_extra: 0,
        wnd_extra: 0,
        instance,
        icon: LoadIconW(instance, 1 as _),
        cursor: LoadCursorW(0, 32512 as _),
        background: 0,
        menu: null(),
        class: class.as_ptr(),
    };
    RegisterClassW(&wc);
    let scale = GetDpiForSystem() as f32 / 96.;
    let width = (820. * scale) as i32;
    let height = (700. * scale) as i32;
    let hwnd = CreateWindowExW(
        SETTINGS_APP_WINDOW | NO_REDIRECTION_BITMAP,
        class.as_ptr(),
        wide("Kien - Settings").as_ptr(),
        0x00070000, // WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX
        (GetSystemMetrics(0) - width) / 2,
        (GetSystemMetrics(1) - height) / 2,
        width,
        height,
        0,
        0,
        instance,
        null(),
    );
    if hwnd == 0 {
        return Err(format!("Unable to open settings: {}", GetLastError()));
    }
    // DWM snapshots the unblurred backdrop during its default window
    // transition. Compose live glass from the first visible frame instead.
    let disable_transitions = 1i32;
    DwmSetWindowAttribute(hwnd, 3, &disable_transitions as *const _ as _, 4);
    let dark = 1i32;
    DwmSetWindowAttribute(hwnd, 20, &dark as *const _ as _, 4);
    let corners = 2i32;
    DwmSetWindowAttribute(hwnd, 33, &corners as *const _ as _, 4);
    let border = 0x00474749u32;
    DwmSetWindowAttribute(hwnd, 34, &border as *const _ as _, 4);
    SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x37);
    let mut rect = windows::Win32::Foundation::RECT::default();
    let _ = GetClientRect(HWND(hwnd as _), &mut rect);
    let mut canvas = match Canvas::new(rect.right, rect.bottom, scale) {
        Ok(canvas) => canvas,
        Err(error) => {
            DestroyWindow(hwnd);
            return Err(error);
        }
    };
    let (composited, glass_backdrop) = attach_settings_surface(&mut canvas, hwnd, scale);
    let data = Box::new(RefCell::new(Window {
        owner,
        hwnd,
        canvas,
        backdrop: glass_backdrop || (composited && apply_live_backdrop(hwnd)),
        glass_backdrop,
        composited,
        scale,
        width: rect.right as f32 / scale,
        height: rect.bottom as f32 / scale,
        snapshot: settings.into(),
        preview_order: settings.page_order.clone(),
        drag_page: None,
        drag_offset: 0.,
        todo_page: 0,
        widget_slot_right: false,
        update_status: None,
        section: Section::General,
        hits: vec![],
        mouse: (-1., -1.),
        focus: None,
        motion: HashMap::new(),
        motion_active: false,
        started: Instant::now(),
        desktop_preview: Default::default(),
        opening: None,
    }));
    SetWindowLongPtrW(hwnd, -21, Box::into_raw(data) as isize);
    prepare_settings(hwnd, about);
    Ok(hwnd)
}
unsafe extern "system" fn proc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
    if msg == 0x83 && w != 0 {
        return 0;
    }
    if msg == 0x86 {
        return DefWindowProcW(hwnd, msg, 1, l);
    }
    if matches!(msg, WM_SYSCOMMAND | 0xa1 | 0xa3 | 0x46 | 0x47) {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    if msg == WM_CLOSE {
        hide(hwnd);
        return 0;
    }
    let ptr = GetWindowLongPtrW(hwnd, -21) as *mut RefCell<Window>;
    if msg == WM_DESTROY {
        SetWindowLongPtrW(hwnd, -21, 0);
        if !ptr.is_null() {
            drop(Box::from_raw(ptr));
        }
        return 0;
    }
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    let Ok(mut data) = (*ptr).try_borrow_mut() else {
        return DefWindowProcW(hwnd, msg, w, l);
    };
    match msg {
        0x031e | WM_POWERBROADCAST => {
            // WM_DWMCOMPOSITIONCHANGED | power/sleep resume
            data.refresh_backdrop();
            0
        }
        WM_NCHITTEST => {
            let mut p = Point {
                x: (l as i16) as i32,
                y: ((l >> 16) as i16) as i32,
            };
            ScreenToClient(hwnd, &mut p);
            frame_hit(
                (p.x as f32 / data.scale, p.y as f32 / data.scale),
                (data.width, data.height),
                IsZoomed(HWND(hwnd as _)).as_bool(),
            )
        }
        0x24 => {
            if l != 0 {
                let limits = &mut *(l as *mut MINMAXINFO);
                limits.ptMinTrackSize.x = (760. * data.scale) as i32;
                limits.ptMinTrackSize.y = (700. * data.scale) as i32;
                let monitor = MonitorFromWindow(HWND(hwnd as _), MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut info).as_bool() {
                    limits.ptMaxPosition.x = info.rcWork.left - info.rcMonitor.left;
                    limits.ptMaxPosition.y = info.rcWork.top - info.rcMonitor.top;
                    limits.ptMaxSize.x = info.rcWork.right - info.rcWork.left;
                    limits.ptMaxSize.y = info.rcWork.bottom - info.rcWork.top;
                }
            }
            0
        }
        0x5 => {
            if w == 1 {
                KillTimer(hwnd, 2);
            } else if IsWindowVisible(hwnd) != 0 {
                data.resize_surface();
                let _ = InvalidateRect(HWND(hwnd as _), None, false);
            }
            0
        }
        WM_TIMER => {
            if w == SHOW_AFTER_COMMIT {
                let Some((commit, start)) = &data.opening else {
                    return 0;
                };
                // A stalled compositor must never keep Settings hidden.
                if start.elapsed() < Duration::from_millis(200)
                    && matches!(
                        commit.Status(),
                        Ok(windows::Foundation::AsyncStatus::Started)
                    )
                {
                    return 0;
                }
                KillTimer(hwnd, SHOW_AFTER_COMMIT);
                data.opening = None;
                drop(data);
                show_settings(hwnd);
                return 0;
            }
            if w == RELEASE_SURFACE {
                KillTimer(hwnd, RELEASE_SURFACE);
                if IsWindowVisible(hwnd) == 0 {
                    // resize_surface reattaches the original renderer on reopen.
                    if let Ok(idle) = Canvas::new(8, 8, data.scale) {
                        data.canvas.detach_gpu();
                        data.canvas = idle;
                        data.desktop_preview = Default::default();
                        data.motion.clear();
                    }
                }
                return 0;
            }
            if IsWindowVisible(hwnd) == 0 {
                return 0;
            }
            if w == 1 {
                PostMessageW(data.owner, WM_SETTINGS, Command::Refresh as usize, 0);
                if data.section == Section::Widget {
                    let _ = InvalidateRect(HWND(hwnd as _), None, false);
                }
            } else if w == 2 {
                let _ = InvalidateRect(HWND(hwnd as _), None, false);
            }
            0
        }
        0x14 => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(HWND(hwnd as _), &mut ps);
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                let _ = EndPaint(HWND(hwnd as _), &ps);
                return 0;
            }
            data.resize_surface();
            data.render();
            data.canvas.blit_to(dc.0 as isize);
            let _ = EndPaint(HWND(hwnd as _), &ps);
            if data.motion_active && IsWindowVisible(hwnd) != 0 {
                SetTimer(
                    hwnd,
                    2,
                    if data.section == Section::Desktop {
                        33
                    } else {
                        16
                    },
                    null(),
                );
            } else {
                KillTimer(hwnd, 2);
            }
            0
        }
        WM_MOUSEMOVE => {
            let p = (
                (l as i16) as f32 / data.scale,
                ((l >> 16) as i16) as f32 / data.scale,
            );
            let old = data.hits.iter().position(|h| h.contains(data.mouse));
            let new = data.hits.iter().position(|h| h.contains(p));
            data.mouse = p;
            if data.drag_page.is_some() {
                data.drag_to(p.1);
                let _ = InvalidateRect(HWND(hwnd as _), None, false);
            } else if old != new {
                let _ = InvalidateRect(HWND(hwnd as _), None, false);
            }
            let mut t = TrackMouse {
                size: std::mem::size_of::<TrackMouse>() as u32,
                flags: 2,
                hwnd,
                hover_time: 0,
            };
            TrackMouseEvent(&mut t);
            0
        }
        WM_MOUSELEAVE => {
            data.mouse = (-1., -1.);
            let _ = InvalidateRect(HWND(hwnd as _), None, false);
            0
        }
        WM_LBUTTONDOWN => {
            let p = (
                (l as i16) as f32 / data.scale,
                ((l >> 16) as i16) as f32 / data.scale,
            );
            if data.section == Section::PageOrder {
                if let Some(hit) = data.hits.iter().rev().find(|hit| hit.contains(p)).copied() {
                    if let Action::DragPage(tab) = hit.action {
                        data.drag_page = Some(tab);
                        data.drag_offset = p.1 - hit.y;
                        data.mouse = p;
                        SetCapture(hwnd);
                        let _ = InvalidateRect(HWND(hwnd as _), None, false);
                    }
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let p = (
                (l as i16) as f32 / data.scale,
                ((l >> 16) as i16) as f32 / data.scale,
            );
            data.mouse = p;
            if data.drag_page.is_some() {
                data.drag_to(p.1);
            }
            if let Some(tab) = data.drag_page.take() {
                ReleaseCapture();
                let from = data
                    .snapshot
                    .page_order
                    .iter()
                    .position(|&entry| entry == tab);
                let to = data.preview_order.iter().position(|&entry| entry == tab);
                if let (Some(from), Some(to)) = (from, to) {
                    let release_y = (p.1 - data.drag_offset).clamp(
                        PAGE_ROW_TOP - 4.,
                        PAGE_ROW_TOP + PAGE_ROW_STEP * (data.preview_order.len() - 1) as f32 + 4.,
                    );
                    let target_y = PAGE_ROW_TOP + to as f32 * PAGE_ROW_STEP;
                    data.motion.insert(
                        9000 + page_index(tab),
                        Tween {
                            from: release_y,
                            to: target_y,
                            started: Instant::now(),
                            duration: Duration::from_millis(160),
                        },
                    );
                    if from != to {
                        PostMessageW(
                            data.owner,
                            WM_SETTINGS,
                            Command::ReorderPage as usize,
                            (from | to << 8) as isize,
                        );
                    }
                }
                let _ = InvalidateRect(HWND(hwnd as _), None, false);
                return 0;
            }
            if let Some(action) = data
                .hits
                .iter()
                .rev()
                .find(|h| h.contains(p))
                .map(|h| h.action)
            {
                data.activate(action);
            }
            0
        }
        0x215 => {
            if data.drag_page.take().is_some() {
                data.preview_order = data.snapshot.page_order.clone();
                let _ = InvalidateRect(HWND(hwnd as _), None, false);
            }
            0
        }
        0x100 => {
            match w {
                27 => {
                    hide(hwnd);
                }
                9 => {
                    let count = data.hits.len();
                    if count > 0 {
                        let backwards = GetAsyncKeyState(0x10) < 0;
                        data.focus = Some(match data.focus {
                            Some(i) if backwards => (i + count - 1) % count,
                            Some(i) => (i + 1) % count,
                            None => 0,
                        });
                        let _ = InvalidateRect(HWND(hwnd as _), None, false);
                    }
                }
                13 | 32 => {
                    if let Some(action) =
                        data.focus.and_then(|i| data.hits.get(i).map(|h| h.action))
                    {
                        data.activate(action);
                    }
                }
                _ => {}
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
pub unsafe fn capture(settings: &Settings, directory: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let mut window = Window {
        owner: 0,
        hwnd: 0,
        canvas: Canvas::new(820, 700, 1.)?,
        backdrop: false,
        glass_backdrop: false,
        composited: false,
        scale: 1.,
        width: 820.,
        height: 700.,
        snapshot: settings.into(),
        preview_order: settings.page_order.clone(),
        drag_page: None,
        drag_offset: 0.,
        todo_page: 0,
        widget_slot_right: false,
        update_status: None,
        section: Section::General,
        hits: vec![],
        mouse: (-1., -1.),
        focus: None,
        motion: HashMap::new(),
        motion_active: false,
        started: Instant::now(),
        desktop_preview: Default::default(),
        opening: None,
    };
    for section in [
        Section::General,
        Section::StatusRing,
        Section::Appearance,
        Section::Music,
        Section::Desktop,
        Section::PageOrder,
        Section::Pomodoro,
        Section::Shelf,
        Section::Todo,
        Section::Hud,
        Section::About,
    ] {
        window.section = section;
        if section == Section::Music {
            let saved = window.snapshot.lyric_mode;
            for mode in [
                LyricMode::Static,
                LyricMode::Lines,
                LyricMode::BigWords,
                LyricMode::Lens,
            ] {
                window.snapshot.lyric_mode = mode;
                window.started = Instant::now();
                window.motion.clear();
                window.render();
                window
                    .canvas
                    .save(&directory.join(format!("Settings-Lyrics-{mode:?}.png")));
            }
            window.snapshot.lyric_mode = saved;
        }
        if section == Section::Desktop {
            let desktop = window.snapshot.desktop;
            let host = CreateWindowExW(
                0x08200000,
                wide("STATIC").as_ptr(),
                null(),
                0x80000000,
                0,
                0,
                820,
                700,
                0,
                0,
                GetModuleHandleW(null()),
                null(),
            );
            if host != 0 && window.canvas.attach_gpu(host, 1.).is_ok() {
                for (name, style, seconds) in [
                    ("Desktop Lyrics", desktop.style, 0.),
                    ("Stars", DesktopStyle::Stars, 4.8),
                    ("Rush", DesktopStyle::Rush, 4.8),
                    ("Desktop-Album", DesktopStyle::Lines, 4.4),
                    ("Desktop-Glow", DesktopStyle::Stars, 4.8),
                ] {
                    window.desktop_preview.reset();
                    window.snapshot.desktop.style = style;
                    window.snapshot.desktop.glow = name == "Desktop-Glow";
                    window.started = Instant::now() - std::time::Duration::from_secs_f64(seconds);
                    window.motion.clear();
                    window
                        .canvas
                        .capture_next(&directory.join(format!("Settings-{name}.png")));
                    window.render();
                    window.canvas.blit_to(0);
                }
                window.snapshot.desktop = desktop;
                window.canvas.detach_gpu();
                DestroyWindow(host);
                continue;
            }
            if host != 0 {
                DestroyWindow(host);
            }
        }
        window.motion.clear();
        window.render();
        window.canvas.save(&directory.join(format!(
            "Settings-{}.png",
            section.title().replace(" & ", "-")
        )));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    // Interactive Windows QA only. The capture harness samples the desktop
    // during cold start, rapid reopen and reopen after the GPU release timer.
    #[test]
    #[ignore = "opens a real Settings window on the interactive desktop"]
    fn settings_first_frame() {
        unsafe {
            SetProcessDpiAwarenessContext(-4);
            OleInitialize(null());
            let settings = Settings::default();
            let mut hwnd = 0;
            for wait in [0, 400, 5400] {
                let pump = |window, ms| {
                    let timer = SetTimer(window, 91, ms, null());
                    assert_ne!(timer, 0);
                    let mut msg = Msg::default();
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        if msg.hwnd == window && msg.message == WM_TIMER && msg.wparam == timer {
                            break;
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    KillTimer(window, timer);
                };
                if wait != 0 {
                    hide(hwnd);
                    pump(hwnd, wait);
                }
                hwnd = open(0, hwnd, &settings).unwrap();
                pump(hwnd, 750);
                assert_ne!(IsWindowVisible(hwnd), 0);
                let cell = &*(GetWindowLongPtrW(hwnd, -21) as *const RefCell<Window>);
                assert!(cell.borrow().glass_backdrop);
                assert!(cell.borrow().opening.is_none());
            }
            DestroyWindow(hwnd);
            OleUninitialize();
        }
    }
    #[test]
    fn control_motion_eases_to_target_and_stops() {
        let start = Instant::now();
        let motion = Tween {
            from: 0.,
            to: 1.,
            started: start,
            duration: Duration::from_millis(200),
        };
        assert_eq!(motion.value_at(start), (0., true));
        let (middle, active) = motion.value_at(start + Duration::from_millis(100));
        assert!(active && middle > 0.5 && middle < 1.);
        assert_eq!(
            motion.value_at(start + Duration::from_millis(200)),
            (1., false)
        );
    }
    #[test]
    fn toggles_only_accept_clicks_on_the_switch() {
        for (y, height) in [(95., 52.), (149., 66.), (405., 52.)] {
            let hit = switch_hit(820., y, height, Command::Startup);
            assert!(hit.contains((hit.x + 17., hit.y + 10.)));
            assert!(!hit.contains((242., y + height / 2.)));
            assert!(!hit.contains((hit.x - 1., hit.y + 10.)));
            assert!(!hit.contains((hit.x + 35., hit.y + 10.)));
        }
    }
    #[test]
    fn custom_chrome_keeps_traffic_lights_clickable_and_titlebar_draggable() {
        for x in [24., 44., 64.] {
            assert_eq!(frame_hit((x, 22.), (820., 560.), false), 1);
        }
        assert_eq!(frame_hit((240., 22.), (820., 560.), false), 2);
        assert_eq!(frame_hit((300., 200.), (820., 560.), false), 1);
        assert_eq!(frame_hit((1., 1.), (820., 560.), false), 13);
        assert_eq!(frame_hit((819., 559.), (820., 560.), false), 17);
        assert_eq!(frame_hit((1., 1.), (820., 560.), true), 1);
    }
    #[test]
    fn snapshot_is_read_only_and_tracks_real_preferences() {
        let mut settings = Settings::default();
        let before = serde_json::to_string(&settings).unwrap();
        let first = Snapshot::from(&settings);
        assert_eq!(before, serde_json::to_string(&settings).unwrap());
        settings.mascot = false;
        settings.status_ring = false;
        settings.auto_update = false;
        settings.timer.minutes = 42;
        let second = Snapshot::from(&settings);
        assert_ne!(first, second);
        assert!(!second.mascot);
        assert!(!second.status_ring);
        assert!(!second.auto_update);
        assert_eq!(second.minutes, 42);
        assert_eq!(Command::parse(40), Some(Command::AutoUpdate));
        assert_eq!(Command::parse(41), Some(Command::RingAuto));
        assert_eq!(Command::parse(42), Some(Command::RingOff));
        assert!(Command::parse(999).is_none());
    }
    #[test]
    fn status_ring_cards_register_selectable_modes_and_render() {
        let mut settings = Settings::default();
        settings.mascot = true;
        settings.ring_mode = Some(RingMode::Auto);
        let mut window = Window {
            owner: 0,
            hwnd: 0,
            canvas: unsafe { Canvas::new(820, 700, 1.) }.unwrap(),
            backdrop: false,
            glass_backdrop: false,
            composited: false,
            scale: 1.,
            width: 820.,
            height: 700.,
            snapshot: (&settings).into(),
            preview_order: settings.page_order.clone(),
            drag_page: None,
            drag_offset: 0.,
            todo_page: 0,
            widget_slot_right: false,
            update_status: None,
            section: Section::StatusRing,
            hits: vec![],
            mouse: (-1., -1.),
            focus: None,
            motion: HashMap::new(),
            motion_active: false,
            started: Instant::now(),
            desktop_preview: Default::default(),
            opening: None,
        };
        unsafe { window.render() };
        assert!(window.motion_active);
        let has_cmd = |target: Command| {
            window
                .hits
                .iter()
                .any(|h| matches!(h.action, Action::Command(c) if c == target))
        };
        assert!(has_cmd(Command::RingAuto));
        assert!(has_cmd(Command::RingTodo));
        assert!(has_cmd(Command::RingOff));
    }
}
