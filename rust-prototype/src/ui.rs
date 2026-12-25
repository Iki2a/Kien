use crate::{
    lyrics::{Line, Lookup},
    model::*,
    native::*,
    platform::shell::Browser,
    render::Canvas,
    runtime::{Runtime, UiSender},
};
use std::{
    ptr::null,
    sync::{
        atomic::{AtomicIsize, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
const WHITE: u32 = 0xffffffff;
const DIM: u32 = 0xffb5b5be;
const RED: u32 = 0xffff4c61;
const MUSIC_PINK: u32 = 0xffff2d55;
const GREEN: u32 = 0xff25d37e;
const WM_SHELF_DRAG: u32 = 0x8030;
const WM_SHELF_DRAG_DONE: u32 = 0x8031;
const HEADER_BATTERY_X: f32 = 138.;
const HEADER_CLOCK_X: f32 = 160.;
const FLOATING_CONTENT_SCALE: f32 = 0.92;
const MINIMAL_HEIGHT: f32 = 9.;
const SHELF_DROP_ZONE: (f32, f32, f32, f32, f32) = (48., 32.7, 340., 78.4, 15.2);
const BATTERY_DIAMETER: f32 = 12.;
const BATTERY_STROKE: f32 = 2.6;
const POMODORO_RING_SEGMENTS: usize = 48;
const POMODORO_RING_PERIOD_SECS: f32 = 12.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeadingIndicator {
    Mascot,
    Battery,
    Hidden,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EyeSize {
    Normal,
    Minimal,
    Indicator,
}
fn leading_indicator(mascot: bool, battery: bool) -> LeadingIndicator {
    if mascot {
        LeadingIndicator::Mascot
    } else if battery {
        LeadingIndicator::Battery
    } else {
        LeadingIndicator::Hidden
    }
}
fn eye_tracking_layout(
    minimal: bool,
    idle: bool,
    width: f32,
    height: f32,
) -> ((f32, f32), f32, (f32, f32)) {
    if minimal {
        ((617. / 2., height / 2.), 112., (1.25, 0.9))
    } else if idle {
        ((617. / 2., height / 2. + 3.6), 190., (3.2, 2.4))
    } else {
        (((617. - width) / 2. + 21., 16.), 190., (3.2, 2.4))
    }
}
fn timer_palette(timer: &Timer) -> (u32, u32) {
    match timer.kind {
        TimerKind::Break if timer.minutes >= 15 => (0xffffb878, 0xffffe3e6),
        TimerKind::Break => (0xff7ecbff, 0xff78e5bc),
        _ => (0xffa75aff, 0xfff27ac5),
    }
}
fn rotating_ring_mix(segment: usize, count: usize, phase: f32) -> f32 {
    let position = (segment as f32 + 0.5) / count as f32;
    0.5 - 0.5 * (std::f32::consts::TAU * (position - phase)).cos()
}
fn pomodoro_pulse(elapsed_secs: f32) -> (f32, f32) {
    let wave = 0.5 - 0.5 * (std::f32::consts::TAU * elapsed_secs / 3.).cos();
    (7. + 4. * wave, 0.55 + 0.45 * wave)
}
fn focus_bar_fill(progress: f32, index: usize) -> f32 {
    (2. * (progress - index as f32)).clamp(0., 1.)
}
fn break_bar_fill(progress: f32, index: usize) -> f32 {
    (2. * (progress - index as f32 - 0.5)).clamp(0., 1.)
}
fn update_menu_label(message: &str) -> &'static str {
    if message.starts_with("Checking") {
        "Checking for updates..."
    } else if message.contains("up to date") {
        "Up to date - Check again"
    } else if message.contains("installed version") {
        "Updates require an installed copy"
    } else {
        "Update failed - Try again"
    }
}
fn todo_time(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}
fn format_time_mask(digits: &str) -> String {
    let b = digits.as_bytes();
    let ch = |i: usize| b.get(i).map(|&c| c as char).unwrap_or('_');
    format!(
        "{}{}:{}{} - {}{}:{}{}",
        ch(0),
        ch(1),
        ch(2),
        ch(3),
        ch(4),
        ch(5),
        ch(6),
        ch(7)
    )
}
fn valid_time_digit(digits: &str, ch: char) -> bool {
    if !ch.is_ascii_digit() {
        return false;
    }
    let pos = digits.len();
    match pos {
        0 | 4 => matches!(ch, '0'..='2'),
        1 | 5 => {
            if digits.as_bytes().get(pos - 1) == Some(&b'2') {
                matches!(ch, '0'..='3')
            } else {
                true
            }
        }
        2 | 6 => matches!(ch, '0'..='5'),
        3 | 7 => true,
        _ => false,
    }
}
fn todo_input_parts(input: &str) -> Option<(String, Option<u16>, Option<u16>)> {
    let mut parts = input.splitn(2, '|');
    let title = parts.next()?.trim().to_owned();
    if title.is_empty() {
        return None;
    }
    let parse_time = |s: &str| -> Option<u16> {
        let (h, m) = s.trim().split_once(':')?;
        let h: u16 = h.parse().ok()?;
        let m: u16 = m.parse().ok()?;
        if h < 24 && m < 60 {
            Some(h * 60 + m)
        } else {
            None
        }
    };
    if let Some(times) = parts.next() {
        let (start, end) = times
            .trim()
            .split_once('-')
            .map(|(a, b)| (a, Some(b)))
            .unwrap_or((times, None));
        let start = parse_time(start)?;
        let end = end.map(parse_time).transpose_option()?;
        if end.is_some_and(|value| value <= start) {
            return None;
        }
        Some((title, Some(start), end))
    } else {
        Some((title, None, None))
    }
}
trait TransposeOption<T> {
    fn transpose_option(self) -> Option<Option<T>>;
}
impl<T> TransposeOption<T> for Option<Option<T>> {
    fn transpose_option(self) -> Option<Option<T>> {
        match self {
            Some(Some(v)) => Some(Some(v)),
            Some(None) => None,
            None => Some(None),
        }
    }
}
fn header_water_x(clock_width: f32) -> f32 {
    let gap = HEADER_CLOCK_X - (HEADER_BATTERY_X + BATTERY_DIAMETER + BATTERY_STROKE / 2.);
    HEADER_CLOCK_X + clock_width + gap + 0.5
}
fn content_point(point: (f32, f32), scale: f32, center_y: f32) -> (f32, f32) {
    (
        308.5 + (point.0 - 308.5) / scale,
        center_y + (point.1 - center_y) / scale,
    )
}
const HOVER_GRACE_MS: u32 = 700;

fn hover_expired(last_inside: &mut Instant, now: Instant, inside_or_busy: bool) -> bool {
    if inside_or_busy {
        *last_inside = now;
    }
    now.saturating_duration_since(*last_inside) >= Duration::from_millis(HOVER_GRACE_MS as u64)
}

fn click_to_open(mode: OpenMode, browser_active: bool) -> bool {
    browser_active || mode == OpenMode::Click
}
fn floating_in_context(
    appearance: &AppearanceSettings,
    browser_active: bool,
    open_or_transitioning: bool,
) -> bool {
    appearance.floating() && (!browser_active || open_or_transitioning)
}
struct Transition {
    from: (f32, f32),
    to: (f32, f32),
    started: Instant,
    duration: f32,
    growing: bool,
}
impl Transition {
    fn value(&self, now: Instant) -> ((f32, f32), bool) {
        let t = (now.duration_since(self.started).as_secs_f32() / self.duration).clamp(0., 1.);
        let e = if self.growing {
            let u = 1. - t;
            1. - (u * u * u - u * 0.16 * (std::f32::consts::PI * u).sin())
        } else {
            if t < 0.5 {
                4. * t * t * t
            } else {
                1. - (-2. * t + 2.).powi(3) / 2.
            }
        };
        (
            (
                self.from.0 + (self.to.0 - self.from.0) * e,
                self.from.1 + (self.to.1 - self.from.1) * e,
            ),
            t < 1.,
        )
    }
}
static WINDOW: AtomicIsize = AtomicIsize::new(0);
#[derive(Clone, Copy)]
struct PageMotion {
    outgoing: Tab,
    started: Instant,
    direction: f32,
    speed: f32,
}
struct PagePose {
    out_opacity: f32,
    out_x: f32,
    opacity: f32,
    x: f32,
    y: f32,
    scale: f32,
    active: bool,
}
impl PageMotion {
    fn pose(&self, now: Instant) -> PagePose {
        let elapsed = now.duration_since(self.started).as_secs_f32() * self.speed;
        let fade = (elapsed / 0.23).clamp(0., 1.);
        let t = (elapsed / 0.35).clamp(0., 1.);
        let u = 1. - t;
        let spring = 1. - (u * u * u - u * 0.2 * (std::f32::consts::PI * u).sin());
        PagePose {
            out_opacity: (1. - elapsed / 0.175).clamp(0., 1.),
            out_x: -self.direction * 10. * (elapsed / 0.19).clamp(0., 1.).powi(3),
            opacity: 1. - (1. - fade).powi(3),
            x: self.direction * 12. * (1. - spring),
            y: 5. * (1. - spring),
            scale: 0.96 + 0.04 * spring,
            active: elapsed < 0.35,
        }
    }
}
#[derive(Clone, Copy)]
struct TimerRoundMotion {
    from_progress: f32,
    to_progress: f32,
    from_index: f32,
    to_index: f32,
    started: Instant,
    speed: f32,
}
impl TimerRoundMotion {
    fn value(&self, now: Instant) -> (f32, f32, bool) {
        let t = (now.saturating_duration_since(self.started).as_secs_f32() * self.speed / 0.38)
            .clamp(0., 1.);
        let eased = crate::visual_effects::smooth(t);
        (
            self.from_progress + (self.to_progress - self.from_progress) * eased,
            self.from_index + (self.to_index - self.from_index) * eased,
            t < 1.,
        )
    }
}
#[derive(Clone, Copy)]
enum Action {
    Settings,
    Desktop,
    Tab(Tab),
    Navigate(i32),
    Previous,
    Toggle,
    Next,
    Roman,
    Seek,
    PlayerVolume,
    PlayerMute,
    TimerToggle,
    Reset,
    FocusRound(u8),
    BreakRound(u8),
    LongBreak,
    Custom,
    Clear,
    ShelfSelect(usize),
    ShelfView(ShelfView),
    CopyClipboard(usize),
    Open(usize),
    Remove(usize),
    Dismiss,
    TimerNext,
    Level,
    Mute,
    TodoAdd,
    TodoEdit,
    TodoEditTask(u64),
    TodoToggle(u64),
    TodoDelete(u64),
    TodoFocusTitle,
    TodoFocusTime,
    TodoToggleDaily,
    TodoCancel,
    TodoSave,
}
fn adjacent_tab(tab: Tab, direction: i32, settings: &Settings) -> Tab {
    let tabs = settings.notch_tabs();
    if tabs.is_empty() {
        return tab;
    }
    let current = if tab == Tab::Lyrics { Tab::Music } else { tab };
    let Some(index) = tabs.iter().position(|&t| t == current) else {
        return tabs[0];
    };
    tabs[(index as i32 + direction).rem_euclid(tabs.len() as i32) as usize]
}
fn bottom_nav_items(settings: &Settings) -> Vec<(usize, Option<Tab>)> {
    let mut items: Vec<_> = settings
        .page_order
        .iter()
        .copied()
        .filter(|&tab| settings.appearance.page_icons && settings.page_enabled(tab))
        .map(|tab| (page_index(tab), Some(tab)))
        .collect();
    items.push((5, None));
    items
}
fn minimal_notch(settings: &Settings, browser: bool, playing: bool, phase: Phase) -> bool {
    settings.minimal_view && browser || settings.minimal_idle && compact_is_idle(playing, phase)
}
fn caps_lock_state(message: &str) -> Option<bool> {
    match message {
        "Caps Lock on" => Some(true),
        "Caps Lock off" => Some(false),
        _ => None,
    }
}
fn page_index(tab: Tab) -> usize {
    match tab {
        Tab::Timer => 1,
        Tab::Shelf => 2,
        Tab::Todo => 3,
        Tab::Widget => 4,
        _ => 0,
    }
}
fn page_direction(from: Tab, to: Tab, settings: &Settings) -> f32 {
    let tabs = settings.notch_tabs();
    let count = tabs.len();
    let from = tabs
        .iter()
        .position(|&tab| tab == from || tab == Tab::Music && from == Tab::Lyrics)
        .unwrap_or(0);
    let to = tabs
        .iter()
        .position(|&tab| tab == to || tab == Tab::Music && to == Tab::Lyrics)
        .unwrap_or(0);
    if count <= 1 || (to + count - from) % count == 1 {
        1.
    } else {
        -1.
    }
}
fn nearby_arrows(tab: Tab, expanded: bool, mouse: (f32, f32), left: f32, w: f32) -> [bool; 2] {
    let near = |direction| {
        let h = navigation_hit(direction, left, w);
        mouse.0 >= h.x - 2.
            && mouse.0 < h.x + h.w + 2.
            && mouse.1 >= h.y - 2.
            && mouse.1 < h.y + h.h + 2.
    };
    [
        expanded
            && matches!(
                tab,
                Tab::Music | Tab::Timer | Tab::Shelf | Tab::Todo | Tab::Widget
            )
            && near(-1),
        expanded
            && matches!(
                tab,
                Tab::Music | Tab::Timer | Tab::Shelf | Tab::Todo | Tab::Widget
            )
            && near(1),
    ]
}
fn navigation_hit(direction: i32, left: f32, w: f32) -> Hit {
    Hit {
        x: if direction < 0 {
            left + 8.
        } else {
            left + w - 28.
        },
        y: 51.,
        w: 20.,
        h: 22.,
        action: Action::Navigate(direction),
    }
}
#[derive(Default)]
struct WheelNavigation {
    accumulated: [i32; 2],
    last: Option<Instant>,
    latched: bool,
    fired: Option<Instant>,
}
impl WheelNavigation {
    fn feed(&mut self, delta: i32, horizontal: bool, now: Instant) -> Option<i32> {
        if delta == 0 {
            return None;
        }
        if self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_millis(240))
            || self.latched
                && self.fired.is_some_and(|fired| {
                    now.saturating_duration_since(fired) >= Duration::from_millis(450)
                })
        {
            self.accumulated = [0, 0];
            self.latched = false;
        }
        self.last = Some(now);
        if self.latched {
            return None;
        }
        let total = &mut self.accumulated[horizontal as usize];
        if total.signum() != delta.signum() {
            *total = 0;
        }
        *total = total.saturating_add(delta);
        if total.abs() < 120 {
            return None;
        }
        self.latched = true;
        self.fired = Some(now);
        Some(total.signum() * if horizontal { 1 } else { -1 })
    }
}
#[derive(Clone, Copy)]
struct TodoRingMotion {
    from: f32,
    to: f32,
    started: Instant,
    duration: Duration,
    pulse_started: Option<Instant>,
    pulse_complete: bool,
}
impl TodoRingMotion {
    fn settled(progress: f32) -> Self {
        let p = progress.clamp(0., 1.);
        Self {
            from: p,
            to: p,
            started: Instant::now(),
            duration: Duration::ZERO,
            pulse_started: None,
            pulse_complete: false,
        }
    }
    fn set(&mut self, target: f32, now: Instant, fast: bool) {
        let target = target.clamp(0., 1.);
        if (self.to - target).abs() <= 0.0005 {
            return;
        }
        let current = self.value(now);
        self.from = current;
        self.to = target;
        self.started = now;
        self.duration = Duration::from_millis(if fast { 280 } else { 440 });
        if target > current + 0.0005 {
            self.pulse_started = Some(now);
            self.pulse_complete = target >= 0.999;
        } else {
            self.pulse_started = None;
            self.pulse_complete = false;
        }
    }
    fn value(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return self.to;
        }
        let t = (now.saturating_duration_since(self.started).as_secs_f32()
            / self.duration.as_secs_f32())
        .clamp(0., 1.);
        let eased = 1. - (1. - t).powi(3);
        (self.from + (self.to - self.from) * eased).clamp(0., 1.)
    }
    fn pulse(&self, now: Instant) -> Option<(f32, bool)> {
        let started = self.pulse_started?;
        let t = now.saturating_duration_since(started).as_secs_f32() / 0.52;
        (t < 1.).then_some((t.clamp(0., 1.), self.pulse_complete))
    }
    fn active(&self, now: Instant) -> bool {
        let sweeping =
            !self.duration.is_zero() && now.saturating_duration_since(self.started) < self.duration;
        sweeping || self.pulse(now).is_some()
    }
}
fn compact_is_idle(playing: bool, phase: Phase) -> bool {
    !playing && phase != Phase::Running
}
fn dock_hit(x: f32, tab: Option<Tab>, progress: f32) -> Option<Hit> {
    // The gear is at the outer end, clear of the page dots even during reveal.
    (progress > 0.001 && (tab.is_none() || progress > 0.35)).then_some(Hit {
        x: x - 3.,
        y: 117.,
        w: if tab.is_none() { 44. } else { 36. },
        h: 31.,
        action: tab.map(Action::Tab).unwrap_or(Action::Settings),
    })
}
fn bottom_nav_hover(main_page: bool, point: (f32, f32), height: f32, reveal: f32) -> bool {
    let (half_width, top) = if reveal > 0.001 {
        (124., 110.)
    } else {
        (32., 116.)
    };
    main_page
        && (point.0 - 617. / 2.).abs() <= half_width
        && point.1 >= top
        && point.1 <= height + 2.
}
fn swipe_pages_shelf(tab: Tab, count: usize, left: f32, point: (f32, f32)) -> bool {
    if tab != Tab::Shelf || count <= 5 {
        return false;
    }
    let (x, y, w, h, r) = SHELF_DROP_ZONE;
    let px = point.0 - left - x;
    let py = point.1 - y;
    if px < 0. || py < 0. || px > w || py > h {
        return false;
    }
    let dx = (px - w / 2.).abs() - (w / 2. - r);
    let dy = (py - h / 2.).abs() - (h / 2. - r);
    dx.max(0.).powi(2) + dy.max(0.).powi(2) <= r * r
}
fn shelf_page_after(page: usize, count: usize, direction: i32) -> usize {
    let last = count.saturating_sub(1) / 5;
    page.min(last)
        .saturating_add_signed(direction as isize)
        .min(last)
}
fn remove_dragged_shelf_path(items: &mut Vec<String>, path: &str) -> bool {
    if let Some(index) = items
        .iter()
        .position(|item| item.eq_ignore_ascii_case(path))
    {
        items.remove(index);
        true
    } else {
        false
    }
}
fn remove_dragged_shelf_paths(items: &mut Vec<String>, paths: &[String]) -> bool {
    let mut removed = false;
    for path in paths {
        removed |= remove_dragged_shelf_path(items, path);
    }
    removed
}
fn shelf_drag_paths(shelf: &[String], selected: &[String], index: usize) -> Vec<String> {
    let Some(path) = shelf.get(index) else {
        return vec![];
    };
    let in_selection = selected.iter().any(|p| p.eq_ignore_ascii_case(path));
    if in_selection && selected.len() > 1 {
        let grouped: Vec<String> = shelf
            .iter()
            .filter(|item| selected.iter().any(|p| p.eq_ignore_ascii_case(item)))
            .cloned()
            .collect();
        if !grouped.is_empty() {
            return grouped;
        }
    }
    vec![path.clone()]
}
fn lyric_visible_range(position: f32, count: usize) -> std::ops::Range<usize> {
    if count == 0 {
        return 0..0;
    }
    let center = (position.round().max(0.) as usize).min(count - 1);
    center.saturating_sub(1)..center.saturating_add(2).min(count)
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
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}
fn player_percent_at(hit: Hit, x: f32) -> i32 {
    (((x - hit.x - 4.) / (hit.w - 8.).max(1.)).clamp(0., 1.) * 100.).round() as i32
}
struct Level {
    brightness: bool,
    percent: i32,
    shown: f32,
    until: Instant,
}
struct ShelfClear {
    items: Vec<String>,
    clips: Vec<ClipboardEntry>,
    started: Instant,
}
const SHELF_CLEAR_SECONDS: f32 = 0.78;
#[derive(Clone, Copy, PartialEq, Eq)]
enum ShelfView {
    Files,
    Clipboard,
}
#[derive(Clone, Copy)]
struct ShelfViewMotion {
    outgoing: ShelfView,
    started: Instant,
}
const SHELF_VIEW_SECONDS: f32 = 0.26;
#[derive(Clone)]
struct ClipboardEntry {
    text: String,
    copied: Instant,
}
fn record_clipboard(entries: &mut Vec<ClipboardEntry>, text: String, now: Instant, limit: usize) {
    if text.trim().is_empty() {
        return;
    }
    entries.retain(|entry| entry.text != text);
    entries.insert(0, ClipboardEntry { text, copied: now });
    entries.truncate(limit.max(4));
}
struct App {
    desktop: crate::desktop_lyrics::Desktop,
    hwnd: Hwnd,
    canvas: Canvas,
    scale: f32,
    x: i32,
    settings: Settings,
    media: Media,
    runtime: Runtime,
    rx: mpsc::Receiver<Event>,
    sender: UiSender,
    lookup: Lookup,
    lines: Vec<Line>,
    roman: bool,
    label: String,
    lyric_status: String,
    lyric_scroll: Option<crate::visual_effects::LyricScroll>,
    tab: Tab,
    expanded: bool,
    browser: Browser,
    browser_active: bool,
    game_detector: crate::platform::gaming::GameDetector,
    game_hidden: bool,
    minimal: bool,
    width: f32,
    height: f32,
    target: (f32, f32),
    transition: Option<Transition>,
    page_motion: Option<PageMotion>,
    nav_fades: [crate::visual_effects::HoverFade; 2],
    bottom_nav: crate::visual_effects::Presence,
    bottom_nav_fades: [crate::visual_effects::HoverFade; 6],
    music_mode_fades: [crate::visual_effects::HoverFade; 2],
    bottom_nav_open: bool,
    settings_window: Hwnd,
    navigation_scroll: WheelNavigation,
    completion_fades: [crate::visual_effects::HoverFade; 2],
    shelf_fade: crate::visual_effects::HoverFade,
    shelf_drop: Option<Instant>,
    shelf_drop_fraction: f32,
    shelf_clear: Option<ShelfClear>,
    shelf_clear_hover: crate::visual_effects::HoverFade,
    drag_active: bool,
    hits: Vec<Hit>,
    mouse: (f32, f32),
    hover_seen: Option<Instant>,
    last_pointer: Option<(f32, f32)>,
    settings_press: Option<(f32, f32)>,
    mouse_idle: crate::visual_effects::MouseIdle,
    eyes_sleep: crate::visual_effects::EyeFade,
    eyes_bored: crate::visual_effects::EyeFade,
    eye_gaze: (f32, f32),
    idle_presence: crate::visual_effects::Presence,
    mascot_presence: crate::visual_effects::Presence,
    wave_presence: crate::visual_effects::Presence,
    timer_presence: crate::visual_effects::Presence,
    timer_round_motion: Option<TimerRoundMotion>,
    shelf_page: usize,
    shelf_selected: Vec<String>,
    shelf_anchor: Option<usize>,
    shelf_view: ShelfView,
    shelf_view_motion: Option<ShelfViewMotion>,
    clipboard: Vec<ClipboardEntry>,
    clipboard_page: usize,
    level: Option<Level>,
    volume: i32,
    muted: bool,
    player_volume: PlayerVolume,
    player_volume_shown: f32,
    player_volume_drag: Option<Hit>,
    brightness: i32,
    notice: Option<(DeviceNotice, Instant)>,
    device_queue: std::collections::VecDeque<DeviceNotice>,
    info: Option<(String, Instant)>,
    update_status: Option<(String, Instant)>,
    start: Instant,
    completion_started: Option<Instant>,
    clock_key: String,
    pin_attempts: u32,
    pinned: bool,
    ac: u8,
    animation: bool,
    frame_clock: crate::frame_clock::FrameClock,
    last_frame: Instant,
    compact_frame: Option<Instant>,
    frame_times: Vec<f64>,
    draw_times: Vec<f64>,
    custom_input: Option<String>,
    todo_input: Option<String>,
    todo_time_input: String,
    todo_focus_time: bool,
    todo_daily: bool,
    todo_edit_id: Option<u64>,
    todo_edit_mode: bool,
    todo_trash_hover: Option<(u64, Instant)>,
    todo_complete_anim: Option<(u64, Instant)>,
    todo_ring_motion: TodoRingMotion,
    todo_notified: Vec<(u64, chrono::NaiveDate)>,
    todo_date: chrono::NaiveDate,
    todo_scroll: usize,
    weather: WeatherData,
    holiday: HolidayData,
    diagnostics: bool,
    last_report: Instant,
    explorer_message: u32,
    capture_dir: Option<std::path::PathBuf>,
    benchmark_step: Option<u32>,
    benchmark_saved_timer: Option<Timer>,
}
impl App {
    unsafe fn bottom_navigation(&mut self, left: f32, w: f32, progress: f32) {
        if progress <= 0.001 {
            return;
        }
        use crate::icons::Icon;
        let center = left + w / 2.;
        let items = bottom_nav_items(&self.settings);
        let width = items.len() as f32 * 36. + 16.;
        self.canvas.begin_page(
            progress,
            0.,
            5. * (1. - progress),
            0.96 + 0.04 * progress,
            center,
            130.,
        );
        self.canvas
            .rect(center - width / 2., 117., width, 26., 13., 0xff121316);
        self.canvas.rect(
            center - width / 2. + 1.,
            118.,
            width - 2.,
            24.,
            12.,
            0xff0b0c0e,
        );
        if items.len() > 1 {
            self.canvas.line(
                center + width / 2. - 44.,
                124.,
                center + width / 2. - 44.,
                136.,
                1.,
                0xff27292e,
            );
        }
        for (position, (i, tab)) in items.into_iter().enumerate() {
            let icon = match i {
                0 => Icon::MusicNote,
                1 => Icon::Stopwatch,
                2 => Icon::Shelf,
                3 => Icon::Target,
                4 => Icon::Grid,
                _ => Icon::Settings,
            };
            let x = center - width / 2. + 11. + position as f32 * 36.;
            let selected = tab == Some(self.tab);
            let hover = if selected {
                0.
            } else {
                self.bottom_nav_fades[i].value(Instant::now())
            };
            let page_color = match i {
                0 => MUSIC_PINK, // Music and lyrics
                1 => 0xff7955f6, // Pomodoro
                2 => 0xffffbd22, // Shelf
                3 => 0xff37d67e, // To-do
                4 => 0xff3b82f6, // Widgets
                _ => 0xff8e8e93, // Settings / General
            };
            let base = if selected { page_color } else { 0xffa3aab6 };
            let color = crate::visual_effects::blend_color(base, 0xffdce3e8, hover * 0.35);
            let (icon_x, icon_y, icon_size) = if i == 2 {
                (x + 6., 121., 18.)
            } else {
                (x + 8., 123., 14.)
            };
            if hover > 0.001 {
                self.canvas.begin_page(hover * 0.65, 0., 0., 1., 0., 0.);
                crate::icons::glow(&self.canvas, icon, icon_x, icon_y, icon_size);
                self.canvas.end_page();
            }
            crate::icons::draw(&self.canvas, icon, icon_x, icon_y, icon_size, color);
            if let Some(hit) = dock_hit(x, tab, progress) {
                self.hits.push(hit);
            }
        }
        self.canvas.end_page();
    }
    unsafe fn open_preferences(&mut self) {
        match crate::settings_ui::open(self.hwnd, self.settings_window, &self.settings) {
            Ok(hwnd) => self.settings_window = hwnd,
            Err(error) => error_dialog(&error),
        }
        self.expanded = false;
        self.bottom_nav_open = false;
        self.bottom_nav.set(false, Instant::now());
        self.wake();
    }
    unsafe fn preference_command(&mut self, command: crate::settings_ui::Command, param: isize) {
        use crate::settings_ui::Command;
        if let Some(kind) = command.hud_kind() {
            self.settings.hud.toggle(kind);
            self.reconcile_hud();
            self.settings.save();
            crate::settings_ui::sync(self.settings_window, &self.settings);
            self.wake();
            return;
        }
        match command {
            Command::Refresh => {
                crate::settings_ui::sync(self.settings_window, &self.settings);
                return;
            }
            Command::Startup => {
                let value = !self.settings.startup;
                match crate::platform::shell::startup(value) {
                    Ok(()) => self.settings.startup = value,
                    Err(e) => error_dialog(&e.to_string()),
                }
            }
            Command::Minimal => self.settings.minimal_view = !self.settings.minimal_view,
            Command::StyleClassic => self.settings.appearance.style = NotchStyle::Classic,
            Command::StyleFloating => self.settings.appearance.style = NotchStyle::Floating,
            Command::Glass => self.settings.appearance.glass = !self.settings.appearance.glass,
            Command::LessTint => {
                self.settings.appearance.glass_tint =
                    self.settings.appearance.glass_tint.saturating_sub(5)
            }
            Command::MoreTint => {
                self.settings.appearance.glass_tint = self
                    .settings
                    .appearance
                    .glass_tint
                    .saturating_add(5)
                    .min(100)
            }
            Command::OpenHover => self.settings.appearance.open_mode = OpenMode::Hover,
            Command::OpenClick => self.settings.appearance.open_mode = OpenMode::Click,
            Command::PageIcons => {
                self.settings.appearance.page_icons = !self.settings.appearance.page_icons
            }
            Command::MotionNormal => self.settings.appearance.fast_motion = false,
            Command::MotionFast => self.settings.appearance.fast_motion = true,
            Command::MinimalIdle => self.settings.minimal_idle = !self.settings.minimal_idle,
            Command::ReminderSounds => {
                self.settings.reminder_sounds = !self.settings.reminder_sounds
            }
            Command::SizeAuto
            | Command::Size100
            | Command::Size115
            | Command::Size130
            | Command::Size150 => {
                self.settings.notch_size_percent = match command {
                    Command::Size100 => 100,
                    Command::Size115 => 115,
                    Command::Size130 => 130,
                    Command::Size150 => 150,
                    _ => 0,
                };
                self.resize(GetDpiForSystem() as f32 / 96.);
            }
            Command::StatusRing => {
                self.settings.status_ring = !self.settings.status_ring;
                self.settings.ring_mode = Some(if self.settings.status_ring {
                    RingMode::Auto
                } else {
                    RingMode::Off
                });
            }
            Command::RingAuto => {
                self.settings.status_ring = true;
                self.settings.ring_mode = Some(RingMode::Auto);
            }
            Command::RingTodo => {
                self.settings.status_ring = true;
                self.settings.ring_mode = Some(RingMode::Todo);
            }
            Command::RingOff => {
                self.settings.status_ring = false;
                self.settings.ring_mode = Some(RingMode::Off);
            }
            Command::MusicPage => self.settings.music_enabled = !self.settings.music_enabled,
            Command::PomodoroPage => {
                self.settings.pomodoro_enabled = !self.settings.pomodoro_enabled;
                if !self.settings.pomodoro_enabled {
                    if self.settings.timer.phase == Phase::Running {
                        self.settings.timer.toggle();
                    }
                    self.settings.timer.alert = false;
                }
            }
            Command::ShelfPage => self.settings.shelf_enabled = !self.settings.shelf_enabled,
            Command::TodoPage => self.settings.todo_enabled = !self.settings.todo_enabled,
            Command::WidgetPage => {
                self.settings.widget_enabled = !self.settings.widget_enabled;
                self.runtime
                    .widget_enabled
                    .store(self.settings.widget_enabled, Ordering::Release);
            }
            Command::WidgetSetLeft => {
                if let Some(kind) = WidgetKind::from_index(param as usize) {
                    self.settings.widget.left = kind;
                }
            }
            Command::WidgetSetRight => {
                if let Some(kind) = WidgetKind::from_index(param as usize) {
                    self.settings.widget.right = kind;
                }
            }
            Command::WidgetClock1Prev => {
                self.settings.widget.world_clock = self.settings.widget.world_clock.prev();
            }
            Command::WidgetClock1Next => {
                self.settings.widget.world_clock = self.settings.widget.world_clock.next();
            }
            Command::WidgetClock2Prev => {
                self.settings.widget.world_clock_second =
                    self.settings.widget.world_clock_second.prev();
            }
            Command::WidgetClock2Next => {
                self.settings.widget.world_clock_second =
                    self.settings.widget.world_clock_second.next();
            }
            Command::LessTodoGoal => {
                self.settings.todo.daily_goal =
                    self.settings.todo.daily_goal.saturating_sub(1).max(1)
            }
            Command::MoreTodoGoal => {
                self.settings.todo.daily_goal = (self.settings.todo.daily_goal + 1).min(99)
            }
            Command::AddTodoTask => {
                self.switch_tab(Tab::Todo);
                self.expanded = true;
                self.todo_edit_mode = false;
                self.todo_trash_hover = None;
                self.todo_input = Some(String::new());
                self.todo_time_input.clear();
                self.todo_focus_time = false;
                self.todo_daily = true;
                self.todo_edit_id = None;
                KillTimer(self.hwnd, TIMER_COLLAPSE);
                SetForegroundWindow(self.hwnd);
                SetFocus(self.hwnd);
            }
            Command::EditTodoTask => {
                let id = param as u64;
                self.switch_tab(Tab::Todo);
                self.expanded = true;
                if let Some(task) = self.settings.todo.tasks.iter().find(|task| task.id == id) {
                    self.todo_date = task.date;
                    self.todo_input = Some(task.title.clone());
                    self.todo_time_input = match (task.start_minute, task.end_minute) {
                        (Some(start), Some(end)) => format!(
                            "{:02}{:02}{:02}{:02}",
                            start / 60,
                            start % 60,
                            end / 60,
                            end % 60
                        ),
                        (Some(start), None) => format!("{:02}{:02}", start / 60, start % 60),
                        _ => String::new(),
                    };
                    self.todo_focus_time = false;
                    self.todo_daily = task.daily;
                    self.todo_edit_id = Some(id);
                    KillTimer(self.hwnd, TIMER_COLLAPSE);
                    SetForegroundWindow(self.hwnd);
                    SetFocus(self.hwnd);
                }
            }
            Command::DeleteTodoTask => {
                self.settings.todo.delete(param as u64);
            }
            Command::ReorderPage => self
                .settings
                .move_page((param as usize) & 0xff, ((param as usize) >> 8) & 0xff),
            Command::LessClipboardText => {
                self.settings.clipboard_text_limit =
                    self.settings.clipboard_text_limit.saturating_sub(1).max(4);
                self.clipboard.truncate(self.settings.clipboard_text_limit);
                self.clipboard_page = 0;
            }
            Command::MoreClipboardText => {
                self.settings.clipboard_text_limit =
                    self.settings.clipboard_text_limit.saturating_add(1).min(99)
            }
            Command::Mascot => {
                self.settings.mascot = !self.settings.mascot;
                self.eyes_sleep = Default::default();
                self.eyes_bored = Default::default();
                self.mouse_idle = Default::default();
            }
            Command::DesktopEnabled => {
                self.settings.desktop_lyrics.enabled = !self.settings.desktop_lyrics.enabled
            }
            Command::DesktopLines => self.settings.desktop_lyrics.style = DesktopStyle::Lines,
            Command::DesktopBigWords => self.settings.desktop_lyrics.style = DesktopStyle::BigWords,
            Command::DesktopLens => self.settings.desktop_lyrics.style = DesktopStyle::Lens,
            Command::DesktopGlow => self.settings.desktop_lyrics.glow ^= true,
            Command::ReduceStarMotion => self.settings.desktop_lyrics.reduce_star_motion ^= true,
            Command::DesktopRush => self.settings.desktop_lyrics.style = DesktopStyle::Rush,
            Command::DesktopStars => self.settings.desktop_lyrics.style = DesktopStyle::Stars,
            Command::LyricsStatic => self.settings.lyric_mode = LyricMode::Static,
            Command::LyricsLines => self.settings.lyric_mode = LyricMode::Lines,
            Command::LyricsBigWords => self.settings.lyric_mode = LyricMode::BigWords,
            Command::LyricsLens => self.settings.lyric_mode = LyricMode::Lens,
            Command::Roman => {
                self.roman = !self.roman;
                self.settings.romanized_lyrics = self.roman;
            }
            Command::LessTime | Command::MoreTime
                if self.settings.timer.phase != Phase::Running =>
            {
                let delta = if command == Command::MoreTime { 1 } else { -1 };
                let minutes = (self.settings.timer.minutes as i32 + delta).clamp(1, 180) as u32;
                self.settings.timer.select(TimerKind::Custom, minutes);
            }
            Command::Focus | Command::Break | Command::LongBreak
                if self.settings.timer.phase != Phase::Running =>
            {
                let (kind, minutes) = match command {
                    Command::Focus => (TimerKind::Focus, self.settings.timer.focus_minutes),
                    Command::LongBreak => {
                        self.settings.timer.completed_focus_sessions = 4;
                        (TimerKind::Break, self.settings.timer.long_break_minutes)
                    }
                    _ => (TimerKind::Break, self.settings.timer.short_break_minutes),
                };
                self.settings.timer.select(kind, minutes);
            }
            Command::LessFocusMin | Command::MoreFocusMin
                if self.settings.timer.phase != Phase::Running =>
            {
                let delta = if command == Command::MoreFocusMin {
                    1
                } else {
                    -1
                };
                let minutes =
                    (self.settings.timer.focus_minutes as i32 + delta).clamp(1, 180) as u32;
                self.settings.timer.focus_minutes = minutes;
                if self.settings.timer.kind == TimerKind::Focus {
                    self.settings.timer.select(TimerKind::Focus, minutes);
                }
            }
            Command::LessShortBreakMin | Command::MoreShortBreakMin
                if self.settings.timer.phase != Phase::Running =>
            {
                let delta = if command == Command::MoreShortBreakMin {
                    1
                } else {
                    -1
                };
                let minutes =
                    (self.settings.timer.short_break_minutes as i32 + delta).clamp(1, 60) as u32;
                let was_short = self.settings.timer.kind == TimerKind::Break
                    && !(self.settings.timer.completed_focus_sessions > 0
                        && self
                            .settings
                            .timer
                            .completed_focus_sessions
                            .is_multiple_of(4));
                self.settings.timer.short_break_minutes = minutes;
                if was_short {
                    self.settings.timer.select(TimerKind::Break, minutes);
                }
            }
            Command::LessLongBreakMin | Command::MoreLongBreakMin
                if self.settings.timer.phase != Phase::Running =>
            {
                let delta = if command == Command::MoreLongBreakMin {
                    1
                } else {
                    -1
                };
                let minutes =
                    (self.settings.timer.long_break_minutes as i32 + delta).clamp(1, 120) as u32;
                let was_long = self.settings.timer.kind == TimerKind::Break
                    && self.settings.timer.completed_focus_sessions > 0
                    && self
                        .settings
                        .timer
                        .completed_focus_sessions
                        .is_multiple_of(4);
                self.settings.timer.long_break_minutes = minutes;
                if was_long {
                    self.settings.timer.select(TimerKind::Break, minutes);
                }
            }
            Command::Shelf => {
                self.switch_tab(Tab::Shelf);
                self.expanded = true;
                crate::settings_ui::hide(self.settings_window);
            }
            Command::Updates => self.runtime.updater.check(),
            Command::AutoUpdate => {
                self.settings.auto_update = !self.settings.auto_update;
                self.runtime
                    .updater
                    .set_automatic(self.settings.auto_update);
            }
            _ => {}
        }
        self.reconcile_pages();
        self.minimal = self.minimal_mode();
        self.sync_desktop();
        self.settings.save();
        crate::settings_ui::sync(self.settings_window, &self.settings);
        self.wake();
    }
    fn swipe_at(&mut self, direction: i32, point: (f32, f32)) {
        let count = if self.shelf_view == ShelfView::Clipboard {
            self.clipboard.len()
        } else {
            self.settings.shelf.len()
        };
        if swipe_pages_shelf(
            self.tab,
            if self.shelf_view == ShelfView::Clipboard && count > 4 {
                count + 1
            } else {
                count
            },
            (617. - self.width) / 2.,
            point,
        ) {
            if self.shelf_view == ShelfView::Clipboard {
                let last = count.saturating_sub(1) / 4;
                self.clipboard_page = self
                    .clipboard_page
                    .saturating_add_signed(direction as isize)
                    .min(last);
            } else {
                self.shelf_page = shelf_page_after(self.shelf_page, count, direction);
            }
        } else {
            self.navigate(direction);
        }
    }
    unsafe fn pointer_over_notch(&self) -> Option<(f32, f32)> {
        if self.game_hidden {
            return None;
        }
        let mut point = Point::default();
        if GetCursorPos(&mut point) == 0 || ScreenToClient(self.hwnd, &mut point) == 0 {
            return None;
        }
        let x = self.canvas.pointer_x(point.x as f32 / self.scale);
        let y = point.y as f32 / self.scale;
        self.notch_contains(x, y).then(|| self.layout_point(x, y))
    }
    // Playback keeps posting frames. A low-priority leave message or timer
    // can arrive late, so also enforce the grace period on the frame clock.
    unsafe fn reconcile_hover(&mut self, now: Instant) {
        if !self.expanded {
            self.hover_seen = None;
            return;
        }
        let Some(mut seen) = self.hover_seen else {
            return;
        };
        let busy = self.drag_active
            || self.last_pointer.is_some()
            || self.player_volume_drag.is_some()
            || self.shelf_clear.is_some()
            || self.custom_input.is_some()
            || self.todo_input.is_some();
        if hover_expired(&mut seen, now, busy || self.pointer_over_notch().is_some()) {
            self.hover_seen = None;
            self.mouse = (-1., -1.);
            self.navigation_scroll = Default::default();
            self.expanded = false;
            KillTimer(self.hwnd, TIMER_COLLAPSE);
            self.wake();
        } else {
            self.hover_seen = Some(seen);
        }
    }
    unsafe fn track_pointer_leave(&self) {
        let mut track = TrackMouse {
            size: std::mem::size_of::<TrackMouse>() as u32,
            flags: 2,
            hwnd: self.hwnd,
            hover_time: 0,
        };
        TrackMouseEvent(&mut track);
    }
    unsafe fn navigation_button(&mut self, direction: i32, left: f32, w: f32) {
        use crate::icons::Icon;
        let index = if direction < 0 { 0 } else { 1 };
        let available = self.settings.notch_tabs().len() > 1;
        let hover = self.nav_fades[index].value(Instant::now());
        let hit = navigation_hit(direction, left, w);
        if !available {
            return;
        }
        if hover <= 0.001 {
            self.hits.push(hit);
            return;
        }
        self.canvas
            .begin_page(hover, direction as f32 * 3. * (1. - hover), 0., 1., 0., 0.);
        let side = 11.2;
        crate::icons::draw(
            &self.canvas,
            if direction < 0 {
                Icon::ArrowLeft
            } else {
                Icon::ArrowRight
            },
            hit.x + (hit.w - side) / 2.,
            hit.y + (hit.h - side) / 2.,
            side,
            WHITE,
        );
        self.canvas.end_page();
        if available {
            self.hits.push(hit);
        }
    }
    fn update_effects(&mut self, now: Instant) -> bool {
        let main_page = self.expanded
            && !self.drag_active
            && matches!(
                self.tab,
                Tab::Music | Tab::Timer | Tab::Shelf | Tab::Todo | Tab::Widget
            )
            && self.level.is_none()
            && self.notice.is_none()
            && self.info.is_none()
            && !self.settings.timer.alert;
        let reveal = self.bottom_nav.value(now);
        self.bottom_nav_open = bottom_nav_hover(main_page, self.mouse, self.height, reveal);
        self.bottom_nav.set(self.bottom_nav_open, now);
        self.idle_presence.set(
            compact_is_idle(self.media.playing, self.settings.timer.phase),
            now,
        );
        self.mascot_presence.set(self.settings.mascot, now);
        self.wave_presence
            .set(self.media.playing && self.settings.music_enabled, now);
        self.timer_presence
            .set(self.settings.timer.phase == Phase::Running, now);
        self.todo_ring_motion.set(
            self.settings.todo.ring_progress(),
            now,
            self.settings.appearance.fast_motion,
        );
        let w = self.target().0;
        let left = (617. - w) / 2.;
        let interactive = self.settings.notch_tabs().len() > 1
            && self.expanded
            && self.level.is_none()
            && self.notice.is_none()
            && self.info.is_none()
            && !self.settings.timer.alert;
        let near = nearby_arrows(
            self.tab,
            interactive && !self.drag_active,
            self.mouse,
            left,
            w,
        );
        let mut active = self.bottom_nav.active(now)
            || self.settings.mascot && (self.eyes_sleep.active(now) || self.eyes_bored.active(now));
        if !self.expanded {
            self.todo_edit_mode = false;
            self.todo_complete_anim = None;
        }
        if let Some((_, started)) = self.todo_complete_anim {
            if now.saturating_duration_since(started).as_secs_f32() < 0.38 {
                active = true;
            } else {
                self.todo_complete_anim = None;
            }
        }
        let mut mode_hot = [false; 2];
        if self.expanded && !self.drag_active && matches!(self.tab, Tab::Music | Tab::Lyrics) {
            for hit in &self.hits {
                if hit.contains(self.mouse.0, self.mouse.1)
                    && !self.media_button_disabled(hit.action)
                {
                    match (self.tab, hit.action) {
                        (Tab::Music, Action::Tab(Tab::Lyrics))
                        | (Tab::Lyrics, Action::Tab(Tab::Music)) => mode_hot[0] = true,
                        (Tab::Music, Action::Desktop) => mode_hot[1] = true,
                        _ => {}
                    }
                }
            }
        }
        for (fade, hot) in self.music_mode_fades.iter_mut().zip(mode_hot) {
            fade.set(hot, now);
            active |= fade.active(now);
        }
        let mut dock_hot = [false; 6];
        if self.expanded
            && self.tab == Tab::Todo
            && self.todo_edit_mode
            && self.todo_input.is_none()
        {
            let visible = self.visible_todo_tasks();
            let start = self.todo_scroll.min(visible.len().saturating_sub(3));
            let card_x = left + 202.;
            let card_w = 199.;
            let card_y = 34.;
            let mut hovered_id = None;
            for (row, task) in visible.iter().skip(start).take(3).enumerate() {
                let y = card_y + 6. + row as f32 * 23.;
                if self.hovered(card_x + card_w - 27., y - 1., 24., 22.) {
                    hovered_id = Some(task.id);
                    break;
                }
            }
            match (hovered_id, self.todo_trash_hover) {
                (Some(id), Some((cur, _))) if cur == id => {
                    active = true;
                }
                (Some(id), _) => {
                    self.todo_trash_hover = Some((id, now));
                    active = true;
                }
                (None, _) => {
                    self.todo_trash_hover = None;
                }
            }
        } else {
            self.todo_trash_hover = None;
        }
        let items = bottom_nav_items(&self.settings);
        let width = items.len() as f32 * 36. + 16.;
        for (position, (i, _)) in items.into_iter().enumerate() {
            dock_hot[i] = main_page
                && reveal > 0.1
                && self.hovered(
                    617. / 2. - width / 2. + 11. + position as f32 * 36.,
                    118.,
                    30.,
                    24.,
                );
        }
        for (fade, hot) in self.bottom_nav_fades.iter_mut().zip(dock_hot) {
            fade.set(hot, now);
            active |= fade.active(now);
        }
        active |= [
            &self.idle_presence,
            &self.mascot_presence,
            &self.wave_presence,
            &self.timer_presence,
        ]
        .iter()
        .any(|motion| motion.active(now))
            || self.todo_ring_motion.active(now);
        if let Some(motion) = self.timer_round_motion {
            if motion.value(now).2 {
                active = true;
            } else {
                self.timer_round_motion = None;
            }
        }
        for (i, fade) in self.nav_fades.iter_mut().enumerate() {
            fade.set(near[i], now);
            active |= fade.active(now);
        }
        let completion = self.settings.timer.alert
            && self.level.is_none()
            && self.notice.is_none()
            && self.info.is_none();
        let hot = [
            completion && self.hovered(left + 170., 16., 26., 26.),
            completion && self.hovered(left + 204., 14., 62., 30.),
        ];
        for (fade, hot) in self.completion_fades.iter_mut().zip(hot) {
            fade.set(hot, now);
            active |= fade.active(now);
        }
        let shelf = interactive && self.tab == Tab::Shelf;
        if let Some(motion) = self.shelf_view_motion {
            if now.saturating_duration_since(motion.started).as_secs_f32() >= SHELF_VIEW_SECONDS {
                self.shelf_view_motion = None;
            } else {
                active = true;
            }
        }
        let shelf_count = if self.shelf_view == ShelfView::Clipboard {
            self.clipboard.len()
        } else {
            self.settings.shelf.len()
        };
        let clear_hot = shelf
            && shelf_count > 0
            && self.shelf_clear.is_none()
            && self.shelf_view_motion.is_none()
            && !self.drag_active
            && self.hovered(self.shelf_clear_x(left), 3., 50., 22.);
        self.shelf_clear_hover.set(clear_hot, now);
        active |= self.shelf_clear_hover.active(now);
        if let Some(clear) = &self.shelf_clear {
            if now.saturating_duration_since(clear.started).as_secs_f32() >= SHELF_CLEAR_SECONDS {
                self.shelf_clear = None;
            }
            active = true;
        }
        if let Some(dropped) = self.shelf_drop {
            if !shelf || now.duration_since(dropped).as_secs_f32() * 0.7 >= 2. {
                self.shelf_drop = None;
            } else {
                active = true;
            }
        }
        let shelf_hot = shelf && self.shelf_drop.is_none() && self.drag_active;
        self.shelf_fade.set(shelf_hot, now);
        active |= self.shelf_fade.active(now);
        active
    }
    fn animate_timer_round_to(&mut self, target_progress: f32, target_index: f32) {
        let timer = &self.settings.timer;
        let now = Instant::now();
        let long_break = timer.kind == TimerKind::Break
            && timer.completed_focus_sessions > 0
            && timer.completed_focus_sessions.is_multiple_of(4);
        let completed = if long_break
            && timer.completed_focus_sessions > 0
            && timer.completed_focus_sessions.is_multiple_of(4)
        {
            4
        } else {
            timer.completed_focus_sessions % 4
        };
        let current_index = if timer.kind == TimerKind::Break {
            completed.saturating_sub(1).min(3) as f32
        } else {
            completed.min(3) as f32
        };
        let settled_progress = if long_break {
            3.5
        } else if timer.kind == TimerKind::Break {
            (completed as f32 - 0.5).max(0.)
        } else {
            completed as f32
        };
        let (from_progress, from_index) = self
            .timer_round_motion
            .map(|motion| {
                let (progress, index, _) = motion.value(now);
                (progress, index)
            })
            .unwrap_or((settled_progress, current_index));
        self.timer_round_motion = Some(TimerRoundMotion {
            from_progress,
            to_progress: target_progress,
            from_index,
            to_index: target_index,
            started: now,
            speed: self.settings.appearance.motion_speed(),
        });
    }
    fn select_timer_round(&mut self, round: u32, break_mode: bool) {
        let max_round = if break_mode { 3 } else { 4 };
        if !(1..=max_round).contains(&round) {
            return;
        }
        let timer = &self.settings.timer;
        let already_selected = if break_mode {
            timer.kind == TimerKind::Break
                && timer.minutes == timer.short_break_minutes
                && timer.completed_focus_sessions % 4 == round
        } else {
            timer.kind == TimerKind::Focus && timer.completed_focus_sessions % 4 == round - 1
        };
        if already_selected {
            return;
        }
        let target_progress = round as f32 - if break_mode { 0.5 } else { 1. };
        let target_index = round as f32 - 1. + if break_mode { 33. / 43.5 } else { 0. };
        self.animate_timer_round_to(target_progress, target_index);
        self.custom_input = None;
        if break_mode {
            self.settings.timer.select_break_round(round);
        } else {
            self.settings.timer.select_focus_round(round);
        }
    }
    fn select_timer_long_break(&mut self) {
        let timer = &self.settings.timer;
        if timer.kind == TimerKind::Break
            && timer.completed_focus_sessions > 0
            && timer.completed_focus_sessions.is_multiple_of(4)
        {
            return;
        }
        self.animate_timer_round_to(3.5, 3.);
        self.custom_input = None;
        self.settings.timer.completed_focus_sessions = 4;
        self.settings
            .timer
            .select(TimerKind::Break, self.settings.timer.long_break_minutes);
    }
    fn save_todo_input(&mut self) -> bool {
        let Some(title) = self.todo_input.as_deref() else {
            return false;
        };
        let combined = if self.todo_time_input.is_empty() {
            title.to_owned()
        } else if self.todo_time_input.len() == 4 {
            let d = &self.todo_time_input;
            format!("{title} | {}:{}", &d[0..2], &d[2..4])
        } else if self.todo_time_input.len() == 8 {
            let d = &self.todo_time_input;
            format!(
                "{title} | {}:{}-{}:{}",
                &d[0..2],
                &d[2..4],
                &d[4..6],
                &d[6..8]
            )
        } else {
            return false;
        };
        let Some((title, start, end)) = todo_input_parts(&combined) else {
            return false;
        };
        if let Some(id) = self.todo_edit_id.take() {
            if let Some(task) = self
                .settings
                .todo
                .tasks
                .iter_mut()
                .find(|task| task.id == id)
            {
                task.title = title;
                task.date = self.todo_date;
                task.start_minute = start;
                task.end_minute = end;
                task.daily = self.todo_daily;
            }
        } else {
            self.settings
                .todo
                .add_task(title, self.todo_date, start, end, self.todo_daily);
        }
        self.settings.save();
        self.todo_input = None;
        self.todo_time_input.clear();
        self.todo_focus_time = false;
        true
    }
    fn switch_tab(&mut self, next: Tab) {
        if next == self.tab || !self.settings.page_enabled(next) {
            return;
        }
        self.custom_input = None;
        self.todo_input = None;
        self.todo_time_input.clear();
        self.todo_focus_time = false;
        self.todo_edit_mode = false;
        self.todo_trash_hover = None;
        self.todo_complete_anim = None;
        self.page_motion = if self.expanded
            && matches!(
                self.tab,
                Tab::Music | Tab::Timer | Tab::Shelf | Tab::Todo | Tab::Widget
            )
            && matches!(
                next,
                Tab::Music | Tab::Timer | Tab::Shelf | Tab::Todo | Tab::Widget
            ) {
            Some(PageMotion {
                outgoing: self.tab,
                started: Instant::now(),
                direction: page_direction(self.tab, next, &self.settings),
                speed: self.settings.appearance.motion_speed(),
            })
        } else {
            None
        };
        self.tab = next;
    }
    fn reconcile_hud(&mut self) {
        crate::platform::flyouts::set_enabled(
            self.settings.hud.volume,
            self.settings.hud.brightness,
        );
        if self.level.as_ref().is_some_and(|level| {
            !self.settings.hud.enabled(if level.brightness {
                HudKind::Brightness
            } else {
                HudKind::Volume
            })
        }) {
            self.level = None;
        }
        if self
            .info
            .as_ref()
            .is_some_and(|(text, _)| !self.settings.hud.allows_message(text))
        {
            self.info = None;
        }
        if !self.settings.hud.bluetooth {
            self.notice = None;
            self.device_queue.clear();
        }
    }
    fn reconcile_pages(&mut self) {
        if !self.settings.page_enabled(self.tab) {
            self.tab = self
                .settings
                .notch_tabs()
                .first()
                .copied()
                .unwrap_or(Tab::Music);
            self.page_motion = None;
            self.custom_input = None;
        }
        self.drag_active &= self.settings.shelf_enabled;
        self.hits.clear();
    }
    fn navigate(&mut self, direction: i32) {
        self.switch_tab(adjacent_tab(self.tab, direction, &self.settings));
        if let Some(motion) = &mut self.page_motion {
            motion.direction = direction.signum() as f32;
        }
    }
    fn notch_contains(&self, x: f32, y: f32) -> bool {
        crate::visual_effects::styled_notch_contains(
            self.width,
            self.height,
            x,
            y,
            self.floating_style(),
        )
    }
    fn floating_style(&self) -> bool {
        floating_in_context(
            &self.settings.appearance,
            self.browser_active,
            self.expanded || self.transition.is_some(),
        )
    }
    fn floating_top_offset(&self) -> i32 {
        if !self.floating_style() {
            return 0;
        }
        let full = self.settings.appearance.top_offset(self.scale);
        if !self.browser_active {
            return full;
        }
        let closed_height = if self.minimal { MINIMAL_HEIGHT } else { 32. };
        let progress = ((self.height - closed_height) / (135. - closed_height)).clamp(0., 1.);
        (full as f32 * progress).round() as i32
    }
    fn content_scale(&self) -> f32 {
        if self.floating_style()
            && self.expanded
            && self.level.is_none()
            && self.info.is_none()
            && self.notice.is_none()
            && !self.settings.timer.alert
        {
            FLOATING_CONTENT_SCALE
        } else {
            1.
        }
    }
    fn layout_point(&self, x: f32, y: f32) -> (f32, f32) {
        content_point((x, y), self.content_scale(), self.target().1 / 2.)
    }
    unsafe fn render_page(&mut self, tab: Tab, left: f32, w: f32) {
        if !self.settings.page_enabled(tab) {
            self.canvas.text(
                "No notch pages enabled",
                left + 42.,
                42.,
                w - 84.,
                25.,
                14.,
                true,
                WHITE,
                true,
            );
            self.canvas.text(
                "Open Settings below to choose your pages.",
                left + 34.,
                72.,
                w - 68.,
                22.,
                11.,
                false,
                DIM,
                true,
            );
            return;
        }
        match tab {
            Tab::Music => self.music(left, w, false),
            Tab::Lyrics => self.music(left, w, true),
            Tab::Timer => self.timer(left),
            Tab::Shelf => self.shelf(left),
            Tab::Todo => self.todo(left, w),
            Tab::Widget => self.widget_page(left),
            Tab::Calendar => self.calendar(left),
        }
    }
    unsafe fn page_body(&mut self, left: f32, w: f32) {
        if let Some(motion) = self.page_motion {
            let pose = motion.pose(Instant::now());
            let center = (left + w / 2., 72.);
            if pose.out_opacity > 0. {
                let hits = self.hits.len();
                let mouse = self.mouse;
                self.mouse = (-1., -1.);
                self.canvas
                    .begin_page(pose.out_opacity, pose.out_x, 0., 1., center.0, center.1);
                self.render_page(motion.outgoing, left, w);
                self.canvas.end_page();
                self.hits.truncate(hits);
                self.mouse = mouse;
            }
            let hits = self.hits.len();
            self.canvas
                .begin_page(pose.opacity, pose.x, pose.y, pose.scale, center.0, center.1);
            self.render_page(self.tab, left, w);
            self.canvas.end_page();
            for h in &mut self.hits[hits..] {
                h.x = center.0 + (h.x - center.0) * pose.scale + pose.x;
                h.y = center.1 + (h.y - center.1) * pose.scale + pose.y;
                h.w *= pose.scale;
                h.h *= pose.scale;
            }
        } else {
            self.render_page(self.tab, left, w);
        }
    }
    fn hovered(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.mouse.0 >= x && self.mouse.0 < x + w && self.mouse.1 >= y && self.mouse.1 < y + h
    }
    fn tab_index(&self) -> usize {
        self.settings
            .notch_tabs()
            .iter()
            .position(|&tab| tab == self.tab)
            .unwrap_or(0)
    }
    fn settle_status_effects(&mut self) {
        self.player_volume_shown = if self.player_volume.muted {
            0.
        } else {
            self.player_volume.percent.unwrap_or(0) as f32
        };
        use crate::visual_effects::Presence;
        self.idle_presence = Presence::settled(compact_is_idle(
            self.media.playing,
            self.settings.timer.phase,
        ));
        self.mascot_presence = Presence::settled(self.settings.mascot);
        self.wave_presence = Presence::settled(self.media.playing);
        self.timer_presence = Presence::settled(self.settings.timer.phase == Phase::Running);
    }
    unsafe fn capture_status_motion(&mut self, directory: &std::path::Path) {
        let media = self.media.clone();
        let timer = self.settings.timer.clone();
        let mascot = self.settings.mascot;
        let info = self.info.take();
        let notice = self.notice.take();
        let level = self.level.take();
        let geometry = (
            self.expanded,
            self.minimal,
            self.tab,
            self.width,
            self.height,
            self.target,
        );
        self.media.playing = false;
        self.settings.timer.phase = Phase::Idle;
        self.settings.timer.alert = false;
        self.settings.mascot = true;
        self.minimal = false;
        self.tab = Tab::Music;
        self.page_motion = None;
        self.transition = None;
        self.settle_status_effects();
        let mut report = Vec::new();
        for (name, playing, running, mascot, expanded) in [
            ("Idle-to-Music", true, false, true, false),
            ("Music-to-Timer", true, true, true, false),
            ("Timer-to-Idle", false, false, true, false),
            ("Mascot-Off", false, false, false, false),
            ("Mascot-On", false, false, true, false),
            ("Header-Wave", true, false, true, true),
            ("Header-Timer", true, true, true, true),
        ] {
            self.media.playing = playing;
            self.settings.timer.phase = if running { Phase::Running } else { Phase::Idle };
            self.settings.mascot = mascot;
            self.expanded = expanded;
            self.width = if expanded { 436. } else { 170. };
            self.height = if expanded { 135. } else { 32. };
            self.target = (self.width, self.height);
            let start = Instant::now();
            self.update_effects(start);
            for ms in [0, 70, 140, 280] {
                let target = start + Duration::from_millis(ms);
                if let Some(wait) = target.checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
                let now = Instant::now();
                self.update_effects(now);
                let path = directory.join(format!("Status-{name}-{ms:03}.png"));
                self.canvas.capture_next(&path);
                self.paint();
                self.canvas.save(&path);
                report.push(serde_json::json!({"scenario":name,"milliseconds":ms,"idle":self.idle_presence.value(now),"mascot":self.mascot_presence.value(now),"waveform":self.wave_presence.value(now),"pomodoro":self.timer_presence.value(now)}));
            }
        }
        let report =
            serde_json::json!({"samples":report,"render_error":self.canvas.render_error()});
        let _ = std::fs::write(
            directory.join("status-transitions.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        );
        self.media = media;
        self.settings.timer = timer;
        self.settings.mascot = mascot;
        self.info = info;
        self.notice = notice;
        self.level = level;
        (
            self.expanded,
            self.minimal,
            self.tab,
            self.width,
            self.height,
            self.target,
        ) = geometry;
        self.settle_status_effects();
    }
    unsafe fn capture_views(&mut self, directory: &std::path::Path) {
        let saved_mascot = self.settings.mascot;
        self.settings.mascot = true;
        let saved_timer = self.settings.timer.clone();
        self.settings.timer.alert = false;
        self.page_motion = None;
        self.nav_fades = Default::default();
        self.shelf_fade = Default::default();
        self.shelf_drop = None;
        self.mouse = (-1., -1.);
        let _ = std::fs::create_dir_all(directory);
        // Exercise native close messages while App is borrowed, as happens
        // during COM calls or a tray menu's nested message loop.
        use windows::Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            UI::WindowsAndMessaging::{GetWindow, SendMessageW, GW_OWNER},
        };
        let mut close_cases = Vec::new();
        for window in [
            HWND(self.hwnd as _),
            GetWindow(HWND(self.hwnd as _), GW_OWNER).unwrap_or_default(),
        ] {
            if window.0.is_null() {
                continue;
            }
            let mut window_pid = 0;
            GetWindowThreadProcessId(window.0 as _, &mut window_pid);
            if window_pid != GetCurrentProcessId() {
                continue;
            }
            for (message, command) in [(WM_CLOSE, 0), (WM_SYSCOMMAND, SC_CLOSE | 3)] {
                SendMessageW(window, message, WPARAM(command), LPARAM(0));
                let alive = IsWindow(self.hwnd) != 0 && IsWindow(window.0 as _) != 0;
                close_cases
                    .push(serde_json::json!({"message":message,"command":command,"alive":alive}));
                assert!(alive, "Native close requests must keep Kien running");
            }
        }
        let _ = std::fs::write(
            directory.join("close-behavior.json"),
            serde_json::json!({"cases":close_cases,"passed":true}).to_string(),
        );
        let isolation = crate::platform::player_audio::probe_isolation();
        let _ = std::fs::write(
            directory.join("player-volume-isolation.json"),
            serde_json::to_vec_pretty(&isolation).unwrap(),
        );
        let current_volume = serde_json::json!({"media_source":self.media.source,"control_source":self.player_volume.source,"key":self.player_volume.key,"scope":format!("{:?}",self.player_volume.scope),"percent":self.player_volume.percent,"muted":self.player_volume.muted});
        let _ = std::fs::write(
            directory.join("player-volume-routes.json"),
            crate::platform::player_audio::probe_routes(&self.media.source, &self.media.title)
                .to_string(),
        );
        let _ = std::fs::write(
            directory.join("player-volume-source.json"),
            serde_json::to_vec_pretty(&current_volume).unwrap(),
        );
        let game_probes = crate::platform::gaming::probe_windows(self.hwnd);
        let mut game_results = serde_json::Map::new();
        let mut paused = true;
        for (name, hidden) in &game_probes {
            self.set_game_hidden(*hidden);
            self.wake();
            self.frame();
            self.settle_status_effects();
            self.paint();
            let invisible = IsWindowVisible(self.hwnd) == 0;
            if *hidden {
                paused &= invisible && !self.animation && self.hits.is_empty();
            }
            game_results.insert(
                (*name).into(),
                serde_json::json!({"detected":hidden,"notch_hidden":invisible}),
            );
        }
        self.set_game_hidden(false);
        let restored = IsWindowVisible(self.hwnd) != 0;
        let valid = game_probes.len() == 5
            && game_probes
                .iter()
                .all(|(name, hidden)| *hidden == name.ends_with("_game"))
            && paused
            && restored;
        let report = serde_json::json!({"cases":game_results,"render_paused_while_hidden":paused,"restored":restored,"passed":valid});
        let _ = std::fs::write(
            directory.join("game-visibility.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        );
        assert!(valid, "Game visibility regression: {report}");
        if let Some(bytes) = &self.media.artwork {
            let _ = std::fs::write(directory.join("Media-Source-Artwork.png"), bytes.as_slice());
        }
        let _ = std::fs::write(directory.join("media-source.json"),serde_json::to_vec_pretty(&serde_json::json!({"key":self.media.key,"title":self.media.title,"artist":self.media.artist,"video":self.media.video,"artwork_bytes":self.media.artwork.as_ref().map(|b|b.len())})).unwrap());
        self.level = None;
        self.notice = None;
        self.info = None;
        self.expanded = true;
        let saved_update_status = self.update_status.take();
        let update_shape = self.target();
        let mut quiet = true;
        for message in [
            "Checking for updates...",
            "Kien is up to date.",
            "Unable to check for updates. Please try again.",
        ] {
            self.handle(Event::Update(message.into()));
            quiet &= self.info.is_none() && self.target() == update_shape;
        }
        let report = serde_json::json!({"no_update_notch":quiet,"unchanged_shape":[update_shape.0,update_shape.1],"tray_label":self.update_status.as_ref().map(|s|s.0.as_str())});
        let _ = std::fs::write(
            directory.join("update-status.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        );
        assert!(quiet, "Update status must not show or resize the notch");
        self.update_status = saved_update_status;
        for tab in [
            Tab::Music,
            Tab::Timer,
            Tab::Shelf,
            Tab::Calendar,
            Tab::Lyrics,
        ] {
            self.tab = tab;
            let (w, h) = self.target();
            self.width = w;
            self.height = h;
            self.canvas
                .capture_next(&directory.join(format!("{tab:?}.png")));
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&directory.join(format!("{tab:?}.png")));
            let control = self.hits.iter().find(|hit| match tab {
                Tab::Music | Tab::Lyrics => matches!(hit.action, Action::Toggle),
                Tab::Timer => matches!(hit.action, Action::TimerToggle),
                Tab::Shelf => matches!(hit.action, Action::Clear),
                _ => false,
            });
            if let Some(hit) = control {
                self.mouse = (hit.x + hit.w / 2., hit.y + hit.h / 2.);
                let path = directory.join(format!("{tab:?}-Hover.png"));
                self.canvas.capture_next(&path);
                self.settle_status_effects();
                self.paint();
                self.canvas.save(&path);
                self.mouse = (-1., -1.);
                self.shelf_fade = Default::default();
            }
        }
        if self.lines.len() > 1 {
            let saved_media = self.media.clone();
            let saved_scroll = self.lyric_scroll.take();
            self.media.playing = false;
            self.media.position = self.lines[1].at + 0.001;
            let target = self
                .lines
                .partition_point(|l| l.at <= self.media.position)
                .saturating_sub(1);
            for ms in [0, 100, 200, 340] {
                self.tab = Tab::Lyrics;
                self.expanded = true;
                self.width = 545.;
                self.height = 135.;
                self.lyric_scroll = Some(crate::visual_effects::LyricScroll {
                    from: target.saturating_sub(1) as f32,
                    to: target,
                    started: Instant::now() - Duration::from_millis(ms),
                });
                let path = directory.join(format!("Lyrics-Scroll-{ms:03}.png"));
                self.canvas.capture_next(&path);
                self.settle_status_effects();
                self.paint();
                self.canvas.save(&path);
                self.expanded = false;
                self.width = 436.;
                self.height = 28.;
                self.lyric_scroll = Some(crate::visual_effects::LyricScroll {
                    from: target.saturating_sub(1) as f32,
                    to: target,
                    started: Instant::now() - Duration::from_millis(ms),
                });
                let path = directory.join(format!("Lyrics-Compact-Scroll-{ms:03}.png"));
                self.canvas.capture_next(&path);
                self.settle_status_effects();
                self.paint();
                self.canvas.save(&path);
            }
            self.media = saved_media;
            self.lyric_scroll = saved_scroll;
        }
        // Deterministic long-line capture also verifies timed words across a wrap.
        let saved_media = self.media.clone();
        let saved_lines = std::mem::take(&mut self.lines);
        let saved_roman = self.roman;
        let saved_label = self.label.clone();
        let saved_scroll = self.lyric_scroll.take();
        self.lines = [
            "Older lyric outside the view",
            "Another hidden lyric",
            "Previous lyric",
            "Current lyric",
            "Next lyric",
            "Later lyric outside the view",
            "Last hidden lyric",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, text)| Line {
            at: i as f64 * 10.,
            text: text.into(),
            ..Default::default()
        })
        .collect();
        self.media.playing = false;
        self.media.position = 30.1;
        self.roman = false;
        self.expanded = true;
        self.tab = Tab::Lyrics;
        self.width = 545.;
        self.height = 135.;
        self.lyric_scroll = None;
        let path = directory.join("Lyrics-Three-Lines.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        for ms in [0, 60, 160, 340] {
            self.lyric_scroll = Some(crate::visual_effects::LyricScroll {
                from: 2.,
                to: 3,
                started: Instant::now() - Duration::from_millis(ms),
            });
            let path = directory.join(format!("Lyrics-Three-Lines-{ms:03}.png"));
            self.canvas.capture_next(&path);
            self.paint();
        }
        let sample = "Wo xiang ba zhe yi ju hen chang de ge ci wan zheng de fang zai liang hang li";
        let sample_words = sample
            .split_inclusive(' ')
            .enumerate()
            .map(|(i, text)| crate::lyrics::Word {
                at: 10. + i as f64 * 0.25,
                text: text.into(),
            })
            .collect();
        self.lines = vec![
            Line {
                at: 0.,
                text: "The previous lyric softly fades away as it moves beyond the upper edge"
                    .into(),
                ..Default::default()
            },
            Line {
                at: 10.,
                text: sample.into(),
                roman: sample.into(),
                roman_words: sample_words,
                ..Default::default()
            },
            Line {
                at: 30.,
                text: "The next lyric gradually comes into view beneath the current words".into(),
                ..Default::default()
            },
        ];
        self.roman = true;
        self.label = "A字".into();
        self.media.playing = false;
        self.expanded = true;
        self.tab = Tab::Lyrics;
        self.width = 545.;
        self.height = 135.;
        self.lyric_scroll = None;
        let font = self.wrapped_lyric_size(sample, 245., 16., 11.);
        for (name, position) in [("Start", 10.05), ("Middle", 13.), ("Complete", 29.)] {
            self.media.position = position;
            let path = directory.join(format!("Lyrics-Wrapped-{name}.png"));
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        let report = serde_json::json!({"rows":self.canvas.wrapped_line_count(sample,245.,font),"font_size":font,"word_timestamps":self.lines[1].roman_words.len(),"render_error":self.canvas.render_error()});
        let _ = std::fs::write(
            directory.join("lyrics-wrap.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        );
        // Video status must take precedence even if a stale lyric lookup
        // previously reported unavailable lyrics for this media session.
        self.lines.clear();
        self.media.video = true;
        let path = directory.join("Lyrics-Video-Unsupported.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        self.media = saved_media;
        self.lines = saved_lines;
        self.roman = saved_roman;
        self.label = saved_label;
        self.lyric_scroll = saved_scroll;
        self.expanded = true;
        self.tab = Tab::Music;
        self.width = 436.;
        self.height = 135.;
        self.mouse = ((617. - 436.) / 2. + 414., 70.);
        self.nav_fades[1].set(true, Instant::now() - Duration::from_secs(1));
        let path = directory.join("Music-Near-Right.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        self.mouse = ((617. - 436.) / 2. + 22., 62.);
        self.nav_fades[0].set(true, Instant::now() - Duration::from_secs(1));
        self.nav_fades[1].set(false, Instant::now() - Duration::from_secs(1));
        let path = directory.join("Music-Near-Left.png");
        self.canvas.capture_next(&path);
        self.paint();
        self.canvas.save(&path);
        self.nav_fades = Default::default();
        for tab in [Tab::Music, Tab::Timer, Tab::Shelf] {
            self.tab = tab;
            self.mouse = (617. / 2. + 54., 130.);
            self.height = 149.;
            self.bottom_nav_open = true;
            self.bottom_nav = crate::visual_effects::Presence::settled(true);
            self.bottom_nav_fades[3].set(true, Instant::now() - Duration::from_secs(1));
            let path = directory.join(format!("Bottom-Nav-{tab:?}.png"));
            self.canvas.capture_next(&path);
            self.paint();
            self.canvas.save(&path);
        }
        let _ = crate::settings_ui::capture(&self.settings, directory);
        self.tab = Tab::Music;
        self.height = 135.;
        self.bottom_nav_open = false;
        self.bottom_nav = crate::visual_effects::Presence::settled(false);
        self.bottom_nav_fades = Default::default();
        self.mouse = (-1., -1.);
        let actual_player_volume = self.player_volume.clone();
        let actual_source = self.media.source.clone();
        self.media.source = "Kien.AudioFixture".into();
        for (name, percent, muted) in [
            ("Player-Volume-Enabled", Some(65), false),
            ("Player-Volume-Muted", Some(65), true),
            ("Player-Volume-Unavailable", None, false),
        ] {
            self.player_volume = PlayerVolume {
                source: self.media.source.clone(),
                key: self.media.key.clone(),
                percent,
                muted,
                scope: if percent.is_some() {
                    PlayerVolumeScope::Player
                } else {
                    PlayerVolumeScope::Unavailable
                },
            };
            self.mouse = ((617. - 436.) / 2. + 380., 104.);
            let path = directory.join(format!("{name}.png"));
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        self.tab = Tab::Lyrics;
        self.width = 545.;
        self.player_volume.percent = Some(65);
        self.player_volume.muted = false;
        let path = directory.join("Player-Volume-Lyrics.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        self.tab = Tab::Music;
        self.width = 436.;
        self.player_volume = actual_player_volume;
        self.media.source = actual_source;
        self.mouse = (-1., -1.);
        self.settle_status_effects();
        self.paint();
        for name in ["Lyrics", "Play", "Seek"] {
            let hit = self.hits.iter().find(|h| match name {
                "Lyrics" => matches!(h.action, Action::Tab(Tab::Lyrics)),
                "Play" => matches!(h.action, Action::Toggle),
                _ => matches!(h.action, Action::Seek),
            });
            if let Some(hit) = hit {
                self.mouse = (hit.x + hit.w / 2., hit.y + hit.h / 2.);
                let path = directory.join(format!("Music-Hover-{name}.png"));
                self.canvas.capture_next(&path);
                self.settle_status_effects();
                self.paint();
                self.canvas.save(&path);
            }
        }
        self.mouse = (-1., -1.);
        self.tab = Tab::Shelf;
        let saved_shelf = self.settings.shelf.clone();
        if self.settings.shelf.is_empty() {
            self.settings.shelf.push(
                std::env::current_dir()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        self.drag_active = false;
        self.mouse = (617. / 2., 85.);
        self.update_effects(Instant::now() - Duration::from_secs(1));
        let path = directory.join("Shelf-Hover-No-Drag.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        let paging_saved_shelf = self.settings.shelf.clone();
        let saved_page = self.shelf_page;
        let paging_fixture_dir = directory.join("paging-fixtures");
        let _ = std::fs::create_dir_all(&paging_fixture_dir);
        self.settings.shelf = (1..=6)
            .map(|i| {
                let path = paging_fixture_dir.join(format!("File-{i}.txt"));
                let _ = std::fs::write(&path, "Shelf pagination capture fixture");
                path.to_string_lossy().into_owned()
            })
            .collect();
        for page in 0..2 {
            self.shelf_page = page;
            let path = directory.join(format!("Shelf-Files-Page-{}.png", page + 1));
            self.canvas.capture_next(&path);
            self.paint();
            self.canvas.save(&path);
        }
        self.settings.shelf = paging_saved_shelf.clone();
        self.shelf_page = saved_page;
        for (name, fraction, dropped) in [
            ("Shelf-Glow-Left", 0.2, false),
            ("Shelf-Glow-Right", 0.8, false),
            ("Shelf-Drop-Ripple", 0.5, true),
        ] {
            self.drag_active = !dropped;
            self.mouse = ((617. - 436.) / 2. + 436. * fraction, 85.);
            self.shelf_drop_fraction = fraction;
            self.shelf_drop = if dropped {
                Some(Instant::now() - Duration::from_millis(700))
            } else {
                None
            };
            self.update_effects(Instant::now() - Duration::from_secs(1));
            let path = directory.join(format!("{name}.png"));
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        self.shelf_drop = None;
        self.drag_active = false;
        self.shelf_fade = Default::default();
        self.mouse = (-1., -1.);
        let path = directory.join("Shelf-After-Drag.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        let fixtures = [
            directory.join("landscape-fixture.png"),
            directory.join("portrait-fixture.png"),
        ];
        if fixtures.iter().all(|p| p.exists()) {
            self.settings.shelf = fixtures
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            let path = directory.join("Shelf-Photo-Fit.png");
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        let clear_capture_playing = self.media.playing;
        self.media.playing = true;
        self.settle_status_effects();
        self.settings.shelf = vec![
            std::env::current_dir()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            "rust-prototype/src/ui.rs".into(),
            "rust-prototype/src/model.rs".into(),
            "rust-prototype/src/platform".into(),
            "rust-prototype/Cargo.toml".into(),
        ];
        self.shelf_page = 0;
        self.mouse = (-1., -1.);
        self.shelf_clear_hover = Default::default();
        for hovered in [false, true] {
            if hovered {
                let start = Instant::now() - Duration::from_millis(200);
                self.shelf_clear_hover.set(true, start);
            }
            let path = directory.join(if hovered {
                "Shelf-Clear-Hover.png"
            } else {
                "Shelf-Clear-Ready.png"
            });
            self.canvas.capture_next(&path);
            self.paint();
        }
        let clearing = std::mem::take(&mut self.settings.shelf);
        for ms in [0, 200, 400, 600, 760] {
            self.shelf_clear = Some(ShelfClear {
                items: clearing.clone(),
                clips: vec![],
                started: Instant::now() - Duration::from_millis(ms),
            });
            let path = directory.join(format!("Shelf-Clear-{ms:03}.png"));
            self.canvas.capture_next(&path);
            self.paint();
            assert!(
                !self.hits.iter().any(|h| matches!(
                    h.action,
                    Action::Clear | Action::Open(_) | Action::Remove(_)
                )),
                "Clearing items must not be interactive"
            );
        }
        self.shelf_clear = None;
        let path = directory.join("Shelf-Clear-Empty.png");
        self.canvas.capture_next(&path);
        self.paint();
        assert!(
            !self.hits.iter().any(|h| matches!(h.action, Action::Clear)),
            "Empty shelf must disable Clear all"
        );
        self.shelf_clear_hover = Default::default();
        self.settings.shelf = saved_shelf;
        let saved_clipboard = std::mem::take(&mut self.clipboard);
        let saved_view = self.shelf_view;
        let saved_view_motion = self.shelf_view_motion.take();
        self.shelf_view = ShelfView::Clipboard;
        self.clipboard_page = 0;
        for (name, snippets) in [
            ("Shelf-Clipboard-Empty", vec![]),
            (
                "Shelf-Clipboard-Filled",
                vec![
                    "Meeting moved to 3 PM, see you there",
                    "nusa.app/download",
                    "Order #48213 shipped",
                    "Kopi susu 2, roti bakar 1",
                ],
            ),
        ] {
            self.clipboard = snippets
                .into_iter()
                .map(|text| ClipboardEntry {
                    text: text.into(),
                    copied: Instant::now(),
                })
                .collect();
            let path = directory.join(format!("{name}.png"));
            self.canvas.capture_next(&path);
            self.paint();
        }
        self.settings.shelf = (1..=4)
            .map(|i| {
                paging_fixture_dir
                    .join(format!("File-{i}.txt"))
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        for (name, target, outgoing) in [
            (
                "Shelf-Switch-To-Clipboard",
                ShelfView::Clipboard,
                ShelfView::Files,
            ),
            (
                "Shelf-Switch-To-Files",
                ShelfView::Files,
                ShelfView::Clipboard,
            ),
        ] {
            self.shelf_view = target;
            self.shelf_view_motion = Some(ShelfViewMotion {
                outgoing,
                started: Instant::now() - Duration::from_millis(130),
            });
            let path = directory.join(format!("{name}.png"));
            self.canvas.capture_next(&path);
            self.paint();
        }
        self.shelf_view_motion = saved_view_motion;
        self.clipboard = saved_clipboard;
        self.shelf_view = saved_view;
        self.settings.shelf = paging_saved_shelf;
        self.media.playing = clear_capture_playing;
        self.settle_status_effects();
        self.tab = Tab::Timer;
        self.page_motion = None;
        for phase in [Phase::Running, Phase::Paused] {
            self.settings.timer.phase = phase;
            let path = directory.join(if phase == Phase::Running {
                "Timer-Running.png"
            } else {
                "Timer-Paused.png"
            });
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        for (name, kind, minutes, completed) in [
            ("Focus", TimerKind::Focus, 25, 0),
            ("Break", TimerKind::Break, 5, 1),
            ("Long-Break", TimerKind::Break, 15, 4),
        ] {
            self.settings.timer.select(kind, minutes);
            self.settings.timer.completed_focus_sessions = completed;
            self.paint();
            let idle_path = directory.join(format!("Timer-{name}-Idle.png"));
            self.canvas.capture_next(&idle_path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&idle_path);
            self.settings.timer.start();
            self.settings.timer.deadline_ms =
                Some(crate::model::now_ms() + minutes as i64 * 48_000);
            self.paint();
            let path = directory.join(format!("Timer-{name}-Running.png"));
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        let saved_round_motion = self.timer_round_motion.take();
        for (name, from, to) in [("Back", 2., 0.), ("Forward", 0., 2.)] {
            self.settings.timer.select_focus_round(to as u32 + 1);
            for ms in [0, 190, 380] {
                self.timer_round_motion = Some(TimerRoundMotion {
                    from_progress: from,
                    to_progress: to,
                    from_index: from,
                    to_index: to,
                    started: Instant::now() - Duration::from_millis(ms),
                    speed: 1.,
                });
                let path = directory.join(format!("Timer-Round-{name}-{ms:03}.png"));
                self.canvas.capture_next(&path);
                self.settle_status_effects();
                self.paint();
                self.canvas.save(&path);
            }
        }
        self.settings.timer.select_focus_round(4);
        self.timer_round_motion = None;
        self.select_timer_long_break();
        for ms in [0, 190, 380] {
            if let Some(motion) = &mut self.timer_round_motion {
                motion.started = Instant::now() - Duration::from_millis(ms);
            }
            let path = directory.join(format!("Timer-Round-Long-{ms:03}.png"));
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        self.timer_round_motion = saved_round_motion;
        let saved_input = self.custom_input.take();
        self.settings.timer.select(TimerKind::Break, 5);
        self.settings.timer.start();
        for (name, input) in [("Empty", ""), ("Typed", "17"), ("Invalid", "181")] {
            self.custom_input = Some(input.into());
            let path = directory.join(format!("Timer-Custom-{name}.png"));
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        self.custom_input = saved_input;
        self.settings.timer = saved_timer.clone();
        self.settings.timer.alert = false;
        self.expanded = false;
        self.minimal = false;
        self.width = 170.;
        self.height = 32.;
        self.canvas.capture_next(&directory.join("Compact.png"));
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&directory.join("Compact.png"));
        let playing = self.media.playing;
        let phase = self.settings.timer.phase;
        self.media.playing = false;
        self.settings.timer.phase = Phase::Paused;
        self.canvas.capture_next(&directory.join("Idle.png"));
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&directory.join("Idle.png"));
        let saved_start = self.start;
        self.start = Instant::now() - Duration::from_millis(5180);
        let path = directory.join("Idle-Blink.png");
        self.canvas.capture_next(&path);
        self.paint();
        self.canvas.save(&path);
        self.start = saved_start;
        self.settings.mascot = false;
        let path = directory.join("Idle-Mascot-Off.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        self.settings.mascot = true;
        self.eyes_sleep
            .set(true, Instant::now() - Duration::from_secs(1));
        let path = directory.join("Idle-Sleeping.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        self.eyes_sleep = Default::default();
        self.capture_mascot_moods(directory, "Idle");
        self.media.playing = playing;
        self.settings.timer.phase = phase;
        self.minimal = true;
        self.width = 72.;
        self.height = MINIMAL_HEIGHT;
        self.canvas.capture_next(&directory.join("Minimal.png"));
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&directory.join("Minimal.png"));
        self.settings.mascot = false;
        let path = directory.join("Minimal-Mascot-Off.png");
        let minimal_playing = self.media.playing;
        let minimal_phase = self.settings.timer.phase;
        self.media.playing = false;
        self.settings.timer.phase = Phase::Paused;
        assert_eq!(
            self.target(),
            (72., MINIMAL_HEIGHT),
            "Browser minimal size must not depend on Mascot"
        );
        (self.width, self.height) = self.target();
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        let _ = std::fs::write(directory.join("minimal-mascot-state.json"), serde_json::json!({"target":self.target(),"size":[self.width,self.height],"idle":self.idle_presence.value(Instant::now()),"expanded":self.expanded,"game_hidden":self.game_hidden}).to_string());
        self.paint();
        self.canvas.save(&path);
        self.settings.mascot = true;
        self.media.playing = minimal_playing;
        self.settings.timer.phase = minimal_phase;
        self.width = 72.;
        self.height = MINIMAL_HEIGHT;
        self.eyes_sleep
            .set(true, Instant::now() - Duration::from_secs(1));
        let path = directory.join("Minimal-Sleeping.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        self.eyes_sleep = Default::default();
        self.capture_mascot_moods(directory, "Minimal");
        let mut native_bounds = Rect::default();
        GetWindowRect(self.hwnd, &mut native_bounds);
        let below = windows::Win32::UI::WindowsAndMessaging::WindowFromPoint(
            windows::Win32::Foundation::POINT {
                x: (native_bounds.left + native_bounds.right) / 2,
                y: native_bounds.bottom + 5,
            },
        );
        let input_report = serde_json::json!({"logical_size":[self.width,self.height],"scale":self.scale,"native_size":[native_bounds.right-native_bounds.left,native_bounds.bottom-native_bounds.top],"below_notch_passes_through":below.0 as isize!=self.hwnd});
        let _ = std::fs::write(
            directory.join("browser-hit-test.json"),
            input_report.to_string(),
        );

        self.minimal = false;
        self.tab = Tab::Lyrics;
        self.width = 436.;
        self.height = 28.;
        let path = directory.join("Lyrics-Compact.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        self.expanded = true;
        self.tab = Tab::Timer;
        self.width = 436.;
        self.height = 135.;
        for milliseconds in [0, 90, 180, 350] {
            self.page_motion = Some(PageMotion {
                outgoing: Tab::Music,
                started: Instant::now() - Duration::from_millis(milliseconds),
                direction: 1.,
                speed: 1.,
            });
            let path = directory.join(format!("Transition-{milliseconds:03}.png"));
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        self.page_motion = None;
        self.expanded = false;
        self.settings.timer.alert = false;
        let saved_brightness = self.brightness;
        self.tab = Tab::Lyrics;
        self.minimal = false;
        for step in 0..120 {
            self.handle(Event::Brightness(if step % 2 == 0 { 25 } else { 85 }));
            self.frame();
            if step % 30 == 29 {
                let path = directory.join(format!("Brightness-Rapid-{step}.png"));
                self.canvas.capture_next(&path);
                self.settle_status_effects();
                self.paint();
                self.canvas.save(&path);
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        self.level = None;
        self.wake();
        for step in 0..26 {
            self.frame();
            std::thread::sleep(Duration::from_millis(16));
            if step == 25 {
                let path = directory.join("Brightness-Back-To-Lyrics.png");
                self.canvas.capture_next(&path);
                self.settle_status_effects();
                self.paint();
                self.canvas.save(&path);
            }
        }
        self.expanded = true;
        self.wake();
        for step in 0..26 {
            self.frame();
            std::thread::sleep(Duration::from_millis(16));
            if step == 25 {
                let path = directory.join("Brightness-Then-Hover.png");
                self.canvas.capture_next(&path);
                self.settle_status_effects();
                self.paint();
                self.canvas.save(&path);
            }
        }
        let report = serde_json::json!({"events":120,"hardware_brightness_writes":0,"width":self.width,"height":self.height,"target":self.target,"transition":self.transition.is_some(),"render_error":self.canvas.render_error()});
        let _ = std::fs::write(directory.join("brightness-stress.json"), report.to_string());
        self.brightness = saved_brightness;
        self.expanded = false;
        self.info = Some((
            "Power connected".into(),
            Instant::now() + Duration::from_secs(1),
        ));
        self.width = 310.;
        self.height = 58.;
        let path = directory.join("Event-Charging.png");
        self.canvas.capture_next(&path);
        self.settle_status_effects();
        self.paint();
        self.canvas.save(&path);
        self.info = None;
        for (name, kind, battery) in [
            ("Event-Bluetooth", DeviceKind::Headphones, Some(80)),
            ("Event-Phone", DeviceKind::Phone, None),
        ] {
            self.notice = Some((
                DeviceNotice {
                    name: if kind == DeviceKind::Phone {
                        "Rei’s iPhone"
                    } else {
                        "Rei’s AirPods Pro"
                    }
                    .into(),
                    kind,
                    battery,
                },
                Instant::now() + Duration::from_millis(3500),
            ));
            let path = directory.join(format!("{name}.png"));
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        self.notice = None;
        self.settings.timer.alert = true;
        self.width = 280.;
        for kind in [TimerKind::Focus, TimerKind::Break, TimerKind::Custom] {
            self.settings.timer.kind = kind.clone();
            let path = directory.join(format!("Event-Timer-{kind:?}.png"));
            self.canvas.capture_next(&path);
            self.settle_status_effects();
            self.paint();
            self.canvas.save(&path);
        }
        self.capture_status_motion(directory);
        self.settings.timer = saved_timer;
        self.settings.mascot = saved_mascot;
    }
    unsafe fn minimal_mode(&mut self) -> bool {
        let browser = self.browser.current(self.hwnd);
        self.browser_active = browser;
        minimal_notch(
            &self.settings,
            browser,
            self.media.playing,
            self.settings.timer.phase,
        )
    }
    unsafe fn resize(&mut self, dpi: f32) {
        let screen = GetSystemMetrics(0);
        let display = ((screen as f32 / dpi / 1536.).min(GetSystemMetrics(1) as f32 / dpi / 864.))
            .clamp(0.8, 1.35);
        let scale = self.settings.notch_scale(dpi, display);
        let width = (617. * scale).ceil() as i32;
        let height = (210. * scale).ceil() as i32;
        if let Ok(mut canvas) = Canvas::new(width, height, scale) {
            self.canvas.detach_gpu();
            if let Err(error) = canvas.attach_gpu(self.hwnd, scale) {
                let _ = std::fs::write(data_dir().join("render-error.txt"), error);
                SetWindowLongPtrW(self.hwnd, -20, 0x80000 | 0x8);
            } else {
                SetWindowLongPtrW(self.hwnd, -20, 0x200000 | 0x8);
            }
            self.canvas = canvas;
            self.scale = scale;
            self.x = (screen - width) / 2;
            // Present computes the tightly fitted HWND and reapplies its mask.
            // Do not expose an unpainted full-size rectangle between renderers.
            self.paint();
            self.wake();
        }
    }
    unsafe fn capture_appearance(&mut self, directory: &std::path::Path) {
        let saved = (
            self.settings.clone(),
            self.tab,
            self.expanded,
            self.minimal,
            self.game_hidden,
            self.browser_active,
        );
        let _ = std::fs::create_dir_all(directory);
        self.game_hidden = false;
        self.browser_active = false;
        self.info = None;
        self.level = None;
        self.notice = None;
        self.settings.timer.alert = false;
        self.settings.music_enabled = true;
        self.minimal = false;
        self.tab = Tab::Music;
        self.bottom_nav_open = false;
        self.page_motion = None;
        let mut cases = Vec::new();
        for style in [NotchStyle::Classic, NotchStyle::Floating] {
            for glass in [false, true] {
                for tint in [0u8, 40, 100] {
                    if !glass && tint != 40 {
                        continue;
                    }
                    for expanded in [false, true] {
                        self.settings.appearance.style = style;
                        self.settings.appearance.glass = glass;
                        self.settings.appearance.glass_tint = tint;
                        self.expanded = expanded;
                        self.target = self.target();
                        (self.width, self.height) = self.target;
                        self.transition = None;
                        let file = format!(
                            "Appearance-{style:?}-glass{glass}-tint{tint}-open{expanded}.png"
                        );
                        self.canvas.capture_next(&directory.join(&file));
                        self.paint();
                        let mut bounds = Rect::default();
                        GetWindowRect(self.hwnd, &mut bounds);
                        let expected = glass && expanded;
                        cases.push(serde_json::json!({"style":format!("{style:?}"),"glass":glass,"tint":tint,"open":expanded,"glass_active":self.canvas.glass_active(),"top":bounds.top,"frame":file,"passed":self.canvas.glass_active()==expected && bounds.top==self.settings.appearance.top_offset(self.scale) && self.canvas.render_error().is_none()}));
                    }
                }
            }
        }
        self.settings.appearance.style = NotchStyle::Floating;
        self.settings.appearance.glass = false;
        self.expanded = true;
        for tab in [Tab::Music, Tab::Timer, Tab::Shelf] {
            self.tab = tab;
            self.target = self.target();
            (self.width, self.height) = self.target;
            self.transition = None;
            let file = format!("Floating-{tab:?}-content.png");
            self.canvas.capture_next(&directory.join(&file));
            self.paint();
            cases.push(serde_json::json!({"case":format!("floating-{tab:?}-content"),"frame":file,"passed":self.canvas.render_error().is_none()}));
        }
        self.browser_active = true;
        self.settings.appearance.open_mode = OpenMode::Hover;
        self.minimal = true;
        for expanded in [false, true] {
            self.expanded = expanded;
            self.target = self.target();
            (self.width, self.height) = self.target;
            let file = format!("Browser-FloatingPreference-open{expanded}.png");
            self.canvas.capture_next(&directory.join(&file));
            self.paint();
            let mut bounds = Rect::default();
            GetWindowRect(self.hwnd, &mut bounds);
            let expected_top = if expanded {
                self.settings.appearance.top_offset(self.scale)
            } else {
                0
            };
            let expected_scale = if expanded { FLOATING_CONTENT_SCALE } else { 1. };
            cases.push(serde_json::json!({"case":"browser-closed-classic-open-floating","open":expanded,"frame":file,"passed":self.floating_style()==expanded && self.content_scale()==expected_scale && click_to_open(self.settings.appearance.open_mode,self.browser_active) && bounds.top==expected_top && self.canvas.render_error().is_none()}));
        }
        self.set_game_hidden(true);
        cases.push(serde_json::json!({"case":"game-hides-glass","passed":self.game_hidden}));
        self.settings = saved.0;
        self.tab = saved.1;
        self.expanded = saved.2;
        self.minimal = saved.3;
        self.game_hidden = saved.4;
        self.browser_active = saved.5;
        self.target = self.target();
        (self.width, self.height) = self.target;
        self.transition = None;
        self.paint();
        let _ = crate::settings_ui::capture(&self.settings, directory);
        let report = serde_json::json!({"passed":cases.iter().all(|case|case["passed"]==true),"cases":cases});
        let _ = std::fs::write(directory.join("appearance.json"), report.to_string());
    }
    unsafe fn capture_hud(&mut self, directory: &std::path::Path) {
        let saved_settings = self.settings.clone();
        let saved_state = (
            self.info.take(),
            self.level.take(),
            self.notice.take(),
            std::mem::take(&mut self.device_queue),
        );
        let saved_levels = (self.volume, self.muted, self.brightness);
        let saved_view = (self.expanded, self.minimal, self.game_hidden);
        self.expanded = false;
        self.game_hidden = false;
        self.settings.timer.alert = false;
        self.page_motion = None;
        let _ = std::fs::create_dir_all(directory);
        let mut cases = Vec::new();
        for kind in [
            HudKind::Volume,
            HudKind::Brightness,
            HudKind::CapsLock,
            HudKind::Battery,
            HudKind::Bluetooth,
        ] {
            for enabled in [true, false] {
                self.settings.hud = HudSettings::default();
                if !enabled {
                    self.settings.hud.toggle(kind);
                }
                self.info = None;
                self.level = None;
                self.notice = None;
                self.device_queue.clear();
                self.brightness = 50;
                self.reconcile_hud();
                let event = match kind {
                    HudKind::Volume => Event::Volume {
                        percent: 65,
                        muted: false,
                        changed: true,
                    },
                    HudKind::Brightness => Event::Brightness(70),
                    HudKind::Bluetooth => Event::Device(DeviceNotice {
                        name: "Test headset".into(),
                        battery: Some(80),
                        kind: DeviceKind::Headphones,
                    }),
                    HudKind::CapsLock => Event::Indicator {
                        kind,
                        text: "Caps Lock on".into(),
                    },
                    HudKind::Battery => Event::Indicator {
                        kind,
                        text: "Power connected".into(),
                    },
                };
                self.handle(event);
                let shown = self.level.is_some() || self.info.is_some() || self.notice.is_some();
                let popup_passed = shown == enabled;
                self.settings.hud.toggle(kind);
                if enabled {
                    self.reconcile_hud();
                }
                let dismiss_passed = !enabled
                    || self.level.is_none()
                        && self.info.is_none()
                        && self.notice.is_none()
                        && self.device_queue.is_empty();
                self.settings.hud.toggle(kind);
                cases.push(serde_json::json!({"kind":format!("{kind:?}"),"enabled":enabled,"shown":shown,"dismissed_when_disabled":dismiss_passed,"passed":popup_passed && dismiss_passed}));
            }
        }
        for enabled in [true, false] {
            self.settings.hud.caps_lock = true;
            self.level = None;
            self.notice = None;
            self.handle(Event::Indicator {
                kind: HudKind::CapsLock,
                text: format!("Caps Lock {}", if enabled { "on" } else { "off" }),
            });
            self.target = self.target();
            (self.width, self.height) = self.target;
            self.transition = None;
            self.canvas.capture_next(&directory.join(if enabled {
                "CapsLock-On.png"
            } else {
                "CapsLock-Off.png"
            }));
            self.paint();
            cases.push(serde_json::json!({"kind":if enabled {"CapsLock-On"} else {"CapsLock-Off"},"shape":self.target,"passed":self.target == (310.,40.) && self.canvas.render_error().is_none()}));
        }
        self.settings = saved_settings;
        self.info = saved_state.0;
        self.level = saved_state.1;
        self.notice = saved_state.2;
        self.device_queue = saved_state.3;
        (self.volume, self.muted, self.brightness) = saved_levels;
        (self.expanded, self.minimal, self.game_hidden) = saved_view;
        self.reconcile_hud();
        let _ = crate::settings_ui::capture(&self.settings, directory);
        let report = serde_json::json!({"passed":cases.iter().all(|case|case["passed"] == true),"cases":cases});
        let _ = std::fs::write(directory.join("hud-events.json"), report.to_string());
    }
    unsafe fn capture_size_changes(&mut self, directory: &std::path::Path) {
        let saved = (
            self.settings.clone(),
            self.tab,
            self.expanded,
            self.minimal,
            self.game_hidden,
        );
        let _ = std::fs::create_dir_all(directory);
        self.game_hidden = false;
        self.info = None;
        self.level = None;
        self.notice = None;
        self.settings.timer.alert = false;
        self.settings.music_enabled = true;
        self.page_motion = None;
        let mut cases = Vec::new();
        for (name, tab, expanded, minimal) in [
            ("closed", Tab::Music, false, false),
            ("music", Tab::Music, true, false),
            ("lyrics", Tab::Lyrics, true, false),
            ("minimal", Tab::Music, false, true),
        ] {
            self.tab = tab;
            self.expanded = expanded;
            self.minimal = minimal;
            self.bottom_nav_open = false;
            self.target = self.target();
            (self.width, self.height) = self.target;
            self.transition = None;
            for (step, percent) in [0, 100, 115, 130, 150, 115, 100, 0].into_iter().enumerate() {
                self.settings.notch_size_percent = percent;
                self.resize(GetDpiForSystem() as f32 / 96.);
                let path = directory.join(format!("Size-{name}-{step}-{percent}.png"));
                self.canvas.capture_next(&path);
                self.paint();
                cases.push(serde_json::json!({
                    "view":name,"percent":percent,"scale":self.scale,
                    "renderer":self.canvas.renderer(),"error":self.canvas.render_error(),
                    "canvas":[self.canvas.width,self.canvas.height],"shape":[self.width,self.height],
                    "frame":path.file_name().unwrap().to_string_lossy(),
                    "passed":self.canvas.renderer().starts_with("Direct2D") && self.canvas.render_error().is_none(),
                }));
            }
        }
        self.settings = saved.0;
        self.tab = saved.1;
        self.expanded = saved.2;
        self.minimal = saved.3;
        self.game_hidden = saved.4;
        self.resize(GetDpiForSystem() as f32 / 96.);
        let report = serde_json::json!({"passed":cases.iter().all(|case|case["passed"] == true),"cases":cases});
        let _ = std::fs::write(directory.join("size-changes.json"), report.to_string());
    }
    fn target(&self) -> (f32, f32) {
        if self.level.is_some() {
            (310., 32.)
        } else if self
            .info
            .as_ref()
            .is_some_and(|(text, _)| caps_lock_state(text).is_some())
        {
            (310., 40.)
        } else if self.info.is_some() {
            (310., 58.)
        } else if self.notice.is_some() {
            (310., 58.)
        } else if self.settings.timer.alert {
            (280., 58.)
        } else if self.expanded {
            (
                if self.tab == Tab::Lyrics { 545. } else { 436. },
                if self.tab != Tab::Lyrics && self.bottom_nav_open {
                    149.
                } else {
                    135.
                },
            )
        } else if self.tab == Tab::Lyrics && !self.minimal {
            (self.compact_lyric_width(), 28.)
        } else if self.minimal {
            (72., MINIMAL_HEIGHT)
        } else {
            (170., 32.)
        }
    }
    unsafe fn wake(&mut self) {
        if self.game_hidden {
            return;
        }
        self.update_target();
        self.frame_clock.set_slow(false);
        if !self.animation {
            self.last_frame = Instant::now();
            self.frame_clock.active(true);
            self.animation = true;
        }
    }
    fn update_target(&mut self) {
        let next = self.target();
        if next != self.target {
            let growing = next.1 >= self.height;
            self.transition = Some(Transition {
                from: (self.width, self.height),
                to: next,
                started: Instant::now(),
                duration: (if growing { 0.38 } else { 0.30 })
                    / self.settings.appearance.motion_speed(),
                growing,
            });
            self.target = next;
        }
    }
    fn media_button_disabled(&self, action: Action) -> bool {
        match action {
            Action::Tab(Tab::Lyrics) => !self.media.available,
            Action::Desktop => !self.media.supports_desktop_lyrics(),
            _ => false,
        }
    }
    unsafe fn button(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        action: Action,
        active: bool,
    ) {
        let hover =
            self.mouse.0 >= x && self.mouse.0 < x + w && self.mouse.1 >= y && self.mouse.1 < y + h;
        use crate::icons::Icon;
        let icon = match action {
            Action::Desktop => Some(Icon::Desktop),
            Action::Previous => Some(Icon::Previous),
            Action::Next => Some(Icon::Next),
            Action::Toggle => Some(if self.media.playing {
                Icon::Pause
            } else {
                Icon::Play
            }),
            Action::TimerToggle => Some(if s == "Ⅱ" { Icon::Pause } else { Icon::Play }),
            Action::Tab(Tab::Music | Tab::Lyrics) if s == "♬" => Some(Icon::Lyrics),
            Action::Reset => Some(Icon::Reset),
            Action::Navigate(n) => Some(if n < 0 {
                Icon::ArrowLeft
            } else {
                Icon::ArrowRight
            }),
            _ => None,
        };
        if let Some(icon) = icon {
            let disabled = self.media_button_disabled(action);
            let side = match icon {
                Icon::Lyrics => 16.,
                Icon::Reset => 14.4,
                Icon::ArrowLeft | Icon::ArrowRight => 11.2,
                _ => 16.,
            };
            let mode = match icon {
                Icon::Lyrics => Some((0, GREEN)),
                Icon::Desktop => Some((1, MUSIC_PINK)),
                _ => None,
            };
            if let Some((index, tint)) = mode {
                let intensity = self.music_mode_fades[index].value(Instant::now());
                if !disabled && intensity > 0. {
                    crate::icons::mode_glow(
                        &self.canvas,
                        icon,
                        x + (w - side) / 2.,
                        y + (h - side) / 2.,
                        side,
                        tint,
                        intensity,
                    );
                }
            } else if hover {
                crate::icons::glow(
                    &self.canvas,
                    icon,
                    x + (w - side) / 2.,
                    y + (h - side) / 2.,
                    side,
                );
            }
            crate::icons::draw(
                &self.canvas,
                icon,
                x + (w - side) / 2.,
                y + (h - side) / 2.,
                side,
                if disabled {
                    0x4dffffff
                } else if matches!(icon, Icon::Desktop) && self.settings.desktop_lyrics.enabled {
                    MUSIC_PINK
                } else if matches!(icon, Icon::Lyrics) && self.tab == Tab::Lyrics {
                    GREEN
                } else if matches!(action, Action::TimerToggle) {
                    RED
                } else if matches!(action, Action::Navigate(_)) && !hover {
                    DIM
                } else {
                    WHITE
                },
            );
            self.hits.push(Hit { x, y, w, h, action });
            return;
        }
        self.canvas.text(
            s,
            x,
            y,
            w,
            h,
            size,
            true,
            if active || hover { WHITE } else { DIM },
            true,
        );
        self.hits.push(Hit { x, y, w, h, action });
    }
    unsafe fn waveform(&self, x: f32, y: f32) {
        let t = self.start.elapsed().as_secs_f32();
        for i in 0..4 {
            let h = if self.media.playing {
                let duration = 0.380 + i as f32 * 0.080;
                let phase = ((t - i as f32 * 0.090).max(0.) / duration) % 2.;
                let a = if phase <= 1. { phase } else { 2. - phase };
                let low = 4. + (i % 3) as f32;
                let high = 12. + (i % 2) as f32 * 3.;
                low + (high - low) * a
            } else {
                [5., 10., 7., 12.][i]
            };
            self.canvas.rect(
                x + 1.25 + i as f32 * 4.3,
                y + (16. - h) / 2.,
                1.8,
                h,
                0.9,
                WHITE,
            );
        }
    }
    unsafe fn pomodoro_ring(&self, x: f32, y: f32) {
        let (from, to) = timer_palette(&self.settings.timer);
        let elapsed = self.start.elapsed().as_secs_f32();
        let (spread, intensity) = pomodoro_pulse(elapsed);
        for layer in 0..12 {
            let fraction = layer as f32 / 11.;
            let diameter = spread * (1. - 0.75 * fraction);
            let alpha = ((3. + 5. * fraction) * intensity).round() as u32;
            self.canvas.circle(
                x + (BATTERY_DIAMETER - diameter) / 2.,
                y + (BATTERY_DIAMETER - diameter) / 2.,
                diameter,
                alpha << 24 | 0x00ffffff,
            );
        }
        let phase = (elapsed / POMODORO_RING_PERIOD_SECS).fract();
        for i in 0..POMODORO_RING_SEGMENTS {
            self.canvas.arc(
                x,
                y,
                BATTERY_DIAMETER,
                -90. + i as f32 * 360. / POMODORO_RING_SEGMENTS as f32,
                360. / POMODORO_RING_SEGMENTS as f32 + 0.6,
                BATTERY_STROKE,
                crate::visual_effects::blend_color(
                    from,
                    to,
                    rotating_ring_mix(i, POMODORO_RING_SEGMENTS, phase),
                ),
            );
        }
    }
    unsafe fn cursor_gaze_target(&self) -> (f32, f32) {
        if !self.settings.mascot
            || self.expanded
            || self.game_hidden
            || (!self.minimal && self.tab == Tab::Lyrics)
        {
            return (0., 0.);
        }
        let mut point = Point::default();
        if GetCursorPos(&mut point) == 0 || ScreenToClient(self.hwnd, &mut point) == 0 {
            return (0., 0.);
        }
        let cursor = (
            self.canvas.pointer_x(point.x as f32 / self.scale),
            point.y as f32 / self.scale,
        );
        let idle = self.idle_presence.value(Instant::now()) >= 0.45;
        let (eye_center, radius, max_offset) =
            eye_tracking_layout(self.minimal, idle, self.width, self.height);
        crate::visual_effects::cursor_gaze(cursor, eye_center, radius, max_offset)
    }
    unsafe fn update_eye_gaze(&mut self, dt: f32) -> bool {
        let target = self.cursor_gaze_target();
        let blend = 1. - (-10.5 * dt.min(0.1)).exp();
        let difference = (target.0 - self.eye_gaze.0, target.1 - self.eye_gaze.1);
        self.eye_gaze.0 += difference.0 * blend;
        self.eye_gaze.1 += difference.1 * blend;
        if difference.0.abs() < 0.015 && difference.1.abs() < 0.015 {
            self.eye_gaze = target;
        }
        target.0.abs() > 0.001
            || target.1.abs() > 0.001
            || self.eye_gaze.0.abs() > 0.015
            || self.eye_gaze.1.abs() > 0.015
    }
    unsafe fn eyes(&self, center: f32, top: f32, eye_size: EyeSize) {
        let now = Instant::now();
        let opacity = self.mascot_presence.value(now);
        if opacity < 0.001 {
            return;
        }
        self.canvas.begin_page(
            opacity,
            0.,
            2. * (1. - opacity),
            0.94 + 0.06 * opacity,
            center,
            top + 4.,
        );
        let sleeping = self.eyes_sleep.value(now);
        let bored = self.eyes_bored.value(now);
        let happy = self
            .eyes_sleep
            .waking_progress(now)
            .map(crate::visual_effects::wake_happy)
            .unwrap_or(0.);
        let gaze_visibility = (1. - sleeping) * (1. - happy);
        let center = center + self.eye_gaze.0 * gaze_visibility;
        let blink_lid = crate::visual_effects::mascot_lid(self.start.elapsed().as_secs_f32(), 0.);
        let size = 24.;
        // The notch deliberately shows only Kien's animated eyes. Keep the
        // full mascot artwork for surfaces such as Settings/About, where it
        // has enough room and does not make the closed notch feel crowded.
        let eye_center_y = (match eye_size {
            EyeSize::Minimal => top + 3.,
            EyeSize::Indicator => top + BATTERY_DIAMETER / 2.,
            EyeSize::Normal => top + 7.6,
        }) + self.eye_gaze.1 * gaze_visibility;
        let (open_w, open_h, eye_offset) = match eye_size {
            EyeSize::Minimal => (size * 0.095, size * 0.18, size * 0.12),
            EyeSize::Indicator | EyeSize::Normal => (size * 0.24, size * 0.38, size * 0.28),
        };
        let drowsy = bored * (1. - sleeping);
        for offset in [-eye_offset, eye_offset] {
            let drowsy_lid = 0.55;
            let resting = (drowsy * drowsy_lid + sleeping).clamp(0., 1.);
            let lid = blink_lid + (1. - blink_lid) * resting;
            let closed_w = open_w
                * match eye_size {
                    EyeSize::Minimal => 1.28,
                    EyeSize::Indicator | EyeSize::Normal => 1.42,
                };
            let closed_h = match eye_size {
                EyeSize::Minimal => 0.8,
                EyeSize::Indicator | EyeSize::Normal => 1.5,
            };
            let w = open_w + (closed_w - open_w) * lid;
            let h = open_h + (closed_h - open_h) * lid;
            let base_color = if eye_size == EyeSize::Minimal {
                0xd9ffffff
            } else {
                0xfffff0d3
            };
            let base_alpha = (base_color >> 24) as f32;
            let normal_color =
                (((base_alpha * (1. - happy)).round() as u32) << 24) | (base_color & 0x00ffffff);
            self.canvas.rect(
                center + offset - w / 2.,
                eye_center_y
                    + drowsy
                        * match eye_size {
                            EyeSize::Minimal => 0.3,
                            EyeSize::Indicator | EyeSize::Normal => 0.8,
                        }
                    - h / 2.,
                w,
                h,
                h / 2.,
                normal_color,
            );
            if happy > 0.001 {
                let cx = center + offset;
                let hw = open_w
                    * if eye_size == EyeSize::Minimal {
                        0.72
                    } else {
                        0.65
                    };
                let top_y = eye_center_y - open_w * 0.52;
                let bot_y = eye_center_y + open_w * 0.28;
                let happy_color =
                    (((base_alpha * happy).round() as u32) << 24) | (base_color & 0x00ffffff);
                self.canvas.bezier(
                    [
                        (cx - hw, bot_y),
                        (cx - hw * 0.32, top_y),
                        (cx + hw * 0.32, top_y),
                        (cx + hw, bot_y),
                    ],
                    open_w * 0.36,
                    happy_color,
                );
            }
        }
        if happy > 0.001 && eye_size != EyeSize::Minimal {
            let progress = self.eyes_sleep.waking_progress(now).unwrap_or(0.);
            let w_scale = 0.92;
            let base_color = 0xfffff0d3u32;
            let wave_alpha = (((base_color >> 24) as f32 * happy).round() as u32) << 24;
            let wave_color = wave_alpha | (base_color & 0x00ffffff);
            let swing = (progress * std::f32::consts::TAU * 2.5).sin() * happy;
            let angle = swing * 0.36;
            let (sin_a, cos_a) = angle.sin_cos();
            let px = center + eye_offset + 16.5;
            let py = eye_center_y + 2. * w_scale;
            let rot = |ox: f32, oy: f32| -> (f32, f32) {
                (
                    px + (ox * cos_a - oy * sin_a) * w_scale,
                    py + (ox * sin_a + oy * cos_a) * w_scale,
                )
            };
            let palm = rot(0., 0.6);
            let palm_d = 7.8 * w_scale;
            self.canvas.circle(
                palm.0 - palm_d / 2.,
                palm.1 - palm_d / 2.,
                palm_d,
                wave_color,
            );
            for (ax, ay, bx, by, stroke) in [
                (-2.2, 0.5, -4.4, -0.9, 2.5),  // thumb
                (-1.8, -1.8, -2.6, -4.2, 2.3), // finger 1
                (0.2, -2.2, 0.3, -4.7, 2.3),   // finger 2
                (2.1, -1.6, 3.0, -3.9, 2.2),   // finger 3
            ] {
                let (x1, y1) = rot(ax, ay);
                let (x2, y2) = rot(bx, by);
                self.canvas
                    .line(x1, y1, x2, y2, stroke * w_scale, wave_color);
            }
        }
        if sleeping > 0.05 {
            let elapsed = self.start.elapsed().as_secs_f32();
            let z_scale = match eye_size {
                EyeSize::Minimal => 0.68,
                EyeSize::Indicator | EyeSize::Normal => 1.,
            };
            let base_x = center + eye_offset + if eye_size == EyeSize::Minimal { 4. } else { 7. };
            let base_y = eye_center_y
                + if eye_size == EyeSize::Minimal {
                    8.
                } else {
                    -4.
                };
            let z_box = 11. * z_scale;
            let z_font = 8. * z_scale;
            for i in 0..3 {
                let phase = (elapsed * 0.28 - i as f32 / 3.).rem_euclid(1.);
                let fade = (phase * std::f32::consts::PI).sin() * sleeping;
                let alpha = (fade
                    * if eye_size == EyeSize::Minimal {
                        175.
                    } else {
                        215.
                    })
                .round() as u32;
                let zx = base_x + phase * 11. * z_scale;
                let zy = base_y - phase * 9. * z_scale;
                let z_zoom = (6.2 + phase * 1.8) / 8.;
                self.canvas
                    .begin_page(1., 0., 0., z_zoom, zx + z_box / 2., zy + z_box / 2.);
                self.canvas.text(
                    "z",
                    zx,
                    zy,
                    z_box,
                    z_box,
                    z_font,
                    true,
                    (alpha << 24) | 0x00fff0d3,
                    true,
                );
                self.canvas.end_page();
            }
        }
        self.canvas.end_page();
    }
    unsafe fn capture_mascot_moods(&mut self, directory: &std::path::Path, prefix: &str) {
        let saved_idle = std::mem::take(&mut self.mouse_idle);
        let saved_bored = std::mem::take(&mut self.eyes_bored);
        let saved_sleep = std::mem::take(&mut self.eyes_sleep);
        let saved_start = self.start;
        self.start = Instant::now();
        for (name, seconds, sleeping) in [
            ("Bored", 75., false),
            ("Peek-Left", 120.5, true),
            ("Peek-Right", 150.5, true),
        ] {
            let now = Instant::now();
            self.mouse_idle = crate::visual_effects::MouseIdle::preview(seconds, now);
            self.eyes_bored = Default::default();
            self.eyes_bored.set(true, now - Duration::from_secs(1));
            self.eyes_sleep = Default::default();
            self.eyes_sleep.set(sleeping, now - Duration::from_secs(1));
            let path = directory.join(format!("{prefix}-{name}.png"));
            self.canvas.capture_next(&path);
            self.paint();
            self.canvas.save(&path);
        }
        self.mouse_idle = saved_idle;
        self.eyes_bored = saved_bored;
        self.eyes_sleep = saved_sleep;
        self.start = saved_start;
    }
    fn mascot_animating(&self, now: Instant) -> bool {
        self.settings.mascot
            && !self.game_hidden
            && (self.eyes_sleep.active(now)
                || self.eyes_bored.active(now)
                || self.eyes_sleep.value(now) >= 0.999
                || crate::visual_effects::mascot_animation_due(
                    self.start.elapsed().as_secs_f32(),
                    self.mouse_idle.seconds(now),
                    self.eyes_sleep.value(now) >= 0.999,
                ))
    }
    fn mascot_sleeping_only(&self, now: Instant) -> bool {
        self.settings.mascot
            && !self.game_hidden
            && self.eyes_sleep.value(now) >= 0.999
            && !self.eyes_sleep.active(now)
            && !self.eyes_bored.active(now)
    }
    unsafe fn status_indicator(&self, timer: bool, x: f32, y: f32, opacity: f32) {
        if opacity <= 0.001 {
            return;
        }
        self.canvas.begin_page(
            opacity,
            0.,
            -3. * (1. - opacity),
            0.88 + 0.12 * opacity,
            x + 8.,
            y + 8.,
        );
        if timer {
            self.pomodoro_ring(x, y);
        } else {
            self.waveform(x, y);
        }
        self.canvas.end_page();
    }
    unsafe fn battery(&self, x: f32, y: f32) {
        match leading_indicator(self.settings.mascot, self.settings.status_ring) {
            LeadingIndicator::Mascot => self.eyes(x + BATTERY_DIAMETER / 2., y, EyeSize::Indicator),
            LeadingIndicator::Battery => self.draw_status_ring(x, y),
            LeadingIndicator::Hidden => {}
        }
    }
    unsafe fn expanded_battery(&self, x: f32, y: f32) {
        if self.settings.status_ring {
            self.draw_status_ring(x, y);
        }
    }
    unsafe fn draw_status_ring(&self, x: f32, y: f32) {
        match self.settings.ring_mode.unwrap_or(RingMode::Auto) {
            RingMode::Auto => {
                let p = power();
                crate::icons::status_ring(&self.canvas, x, y, p.percent, p.ac == 1);
            }
            RingMode::Todo => {
                let now = Instant::now();
                let progress = self.todo_ring_motion.value(now);
                let pulse = self.todo_ring_motion.pulse(now);
                let base_color = 0xff37d67e;
                let color = match pulse {
                    Some((t, complete)) => {
                        let flash = (t * std::f32::consts::PI).sin();
                        let hi = if complete { 0xfffde047 } else { 0xff8ef7be };
                        crate::visual_effects::blend_color(base_color, hi, flash * 0.72)
                    }
                    None => base_color,
                };
                self.canvas.arc(x, y, 12., -90., 360., 2.6, 0xff243039);
                if progress > 0.001 {
                    self.canvas
                        .arc(x, y, 12., -90., 360. * progress, 2.6, color);
                }
                if let Some((t, complete)) = pulse {
                    let ease = 1. - (1. - t).powi(2);
                    let d = 12. + 7.5 * ease;
                    let alpha = (((1. - t).powi(2) * 165.).round() as u32) << 24;
                    let halo = alpha | if complete { 0x00fde047 } else { 0x005eeaa0 };
                    self.canvas
                        .arc(x + 6. - d / 2., y + 6. - d / 2., d, 0., 360., 1.3, halo);
                }
            }
            RingMode::Off => {}
        }
    }
    // Event-card coordinates and colors mirror MainWindow.xaml's unscaled EventCard.
    unsafe fn event_waves(&self, cx: f32, cy: f32, diameter: f32, elapsed: f32, timer: bool) {
        let duration = if timer { 1.8 } else { 1.4 };
        for i in 0..2 {
            let delay = 0.15 + i as f32 * duration / 2.;
            if elapsed < delay {
                continue;
            }
            let t = (elapsed - delay) % duration / duration;
            let scale = if timer {
                1. + 0.2 * (1. - (1. - t).powi(2))
            } else {
                0.78 + 0.57 * (1. - (1. - t).powi(2))
            };
            let peak = if timer { 0.3 } else { 0.5 };
            let middle = if timer { 0.1 } else { 0.2 };
            let opacity = if t < 0.12 {
                peak * t / 0.12
            } else if t < 0.55 {
                peak + (middle - peak) * (t - 0.12) / 0.43
            } else {
                middle * (1. - t) / 0.45
            };
            let d = diameter * scale;
            let color =
                ((opacity * 255.) as u32) << 24 | if timer { 0x00d95757 } else { 0x00ffffff };
            self.canvas
                .arc(cx - d / 2., cy - d / 2., d, 0., 360., 1., color);
        }
    }
    unsafe fn event_ring(&self, left: f32, percent: Option<u8>, elapsed: f32, charging: bool) {
        let x = left + 19.;
        let y = 16.;
        self.canvas.arc(
            x,
            y,
            24.,
            -90.,
            360.,
            4.,
            if charging { 0xff1b392a } else { 0xff173747 },
        );
        if let Some(p) = percent {
            let t = ((elapsed - 0.12) / 0.95).clamp(0., 1.);
            self.canvas.arc(
                x,
                y,
                24.,
                -90.,
                360. * p as f32 / 100. * (1. - (1. - t).powi(3)),
                4.,
                if charging {
                    if p <= 15 {
                        0xffffa144
                    } else {
                        GREEN
                    }
                } else {
                    0xff57c7ff
                },
            );
        }
        if charging {
            self.canvas.polygon(
                &[
                    (left + 32., 20.5),
                    (left + 26., 29.5),
                    (left + 30., 29.5),
                    (left + 29., 35.5),
                    (left + 36., 26.5),
                    (left + 32., 26.5),
                    (left + 33., 20.5),
                ],
                WHITE,
            );
        } else {
            // Exact WPF Bluetooth path, centered in the 28px battery ring.
            for (a, b, c, d) in [
                (4., 0., 8., 3.5),
                (8., 3.5, 0., 10.5),
                (4., 0., 4., 14.),
                (4., 14., 8., 10.5),
                (8., 10.5, 0., 3.5),
            ] {
                self.canvas.line(
                    left + 27. + a,
                    21. + b,
                    left + 27. + c,
                    21. + d,
                    1.25,
                    WHITE,
                );
            }
        }
    }
    unsafe fn power_card(&self, left: f32, connected: bool, elapsed: f32) {
        let p = power();
        let percent = (p.percent <= 100).then_some(p.percent);
        self.event_ring(left, percent, elapsed, true);
        self.canvas.text(
            if connected { "Charging" } else { "On battery" },
            left + 54.,
            12.,
            187.,
            20.,
            14.,
            true,
            WHITE,
            false,
        );
        self.canvas.text(
            if connected {
                "Charger connected"
            } else {
                "Charger disconnected"
            },
            left + 54.,
            32.,
            187.,
            14.,
            10.,
            false,
            DIM,
            false,
        );
        if let Some(p) = percent {
            let t = ((elapsed - 0.12) / 0.95).clamp(0., 1.);
            let shown = (p as f32 * (1. - (1. - t).powi(3))).round() as u8;
            self.canvas.text(
                &format!("{shown}%"),
                left + 241.,
                4.,
                52.,
                49.,
                18.,
                false,
                WHITE,
                true,
            );
        }
    }
    unsafe fn bluetooth_card(&self, left: f32, notice: &DeviceNotice, elapsed: f32) {
        self.event_ring(left, notice.battery, elapsed, false);
        self.canvas.text(
            &notice.name,
            left + 54.,
            12.,
            187.,
            20.,
            14.,
            true,
            WHITE,
            false,
        );
        let sub = notice
            .battery
            .map(|p| format!("Connected · {p}%"))
            .unwrap_or("Connected".into());
        self.canvas
            .text(&sub, left + 54., 32., 187., 14., 10., false, DIM, false);
        self.event_waves(left + 276., 28.5, 32., elapsed, false);
        let glyph = match notice.kind {
            DeviceKind::Phone => "\u{e8ea}",
            DeviceKind::Computer => "\u{e7f4}",
            DeviceKind::Headphones => "\u{e7f6}",
            DeviceKind::Speaker => "\u{e7f5}",
            _ => "\u{e702}",
        };
        self.canvas
            .text(glyph, left + 259., 11.5, 34., 34., 15., false, WHITE, true);
    }
    unsafe fn timer_completion_card(&mut self, left: f32) {
        let (title, subtitle, action) = match self.settings.timer.kind {
            TimerKind::Focus => ("Break Time!", "Take a break, 5 min".to_string(), "Break"),
            TimerKind::Break => ("Focus Time!", "Back to work, 25 min".to_string(), "Focus"),
            TimerKind::Custom => (
                "Timer complete",
                format!("Go again · {} min", self.settings.timer.minutes),
                "Restart",
            ),
        };
        let elapsed = self
            .completion_started
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f32();
        self.event_waves(left + 30., 29., 36., elapsed, true);
        // Same 24px stopwatch path as the C# completion Viewbox, including its gentle tilt.
        let t = ((elapsed - 0.25).max(0.) % 1.6) * 1000.;
        let keys = [
            (0., 0.),
            (90., 5.),
            (180., -5.),
            (270., 3.),
            (360., 0.),
            (1600., 0.),
        ];
        let mut angle = 0_f32;
        for k in keys.windows(2) {
            if t >= k[0].0 && t < k[1].0 {
                let q = (t - k[0].0) / (k[1].0 - k[0].0);
                angle = k[0].1 + (k[1].1 - k[0].1) * (1. - (q * std::f32::consts::PI).cos()) / 2.;
            }
        }
        let a = angle.to_radians();
        let k = 22. / 24.;
        let point = |x: f32, y: f32| {
            let x = (x - 12.) * k;
            let y = (y - 12.) * k;
            (
                left + 30. + x * a.cos() - y * a.sin(),
                29. + x * a.sin() + y * a.cos(),
            )
        };
        let (cx, cy) = point(12., 13.5);
        self.canvas
            .arc(cx - 8. * k, cy - 8. * k, 16. * k, 0., 360., 1.7 * k, WHITE);
        for (x, y, x2, y2) in [
            (9., 2.5, 15., 2.5),
            (12., 2.5, 12., 5.5),
            (18., 5.5, 20., 3.5),
            (12., 8.5, 12., 13.5),
            (12., 13.5, 15., 15.5),
        ] {
            let (a, b) = point(x, y);
            let (c, d) = point(x2, y2);
            self.canvas.line(a, b, c, d, 1.7 * k, WHITE);
        }
        self.canvas
            .text(title, left + 56., 12., 112., 20., 14., true, WHITE, false);
        self.canvas.text(
            &subtitle,
            left + 56.,
            34.,
            112.,
            14.,
            10.,
            false,
            DIM,
            false,
        );
        let x = left + 170.;
        self.canvas.rect(
            x,
            16.,
            26.,
            26.,
            13.,
            crate::visual_effects::blend_color(
                0xff3b171c,
                0xff632630,
                self.completion_fades[0].value(Instant::now()),
            ),
        );
        for (a, b, c, d) in [(0., 0., 8., 8.), (8., 0., 0., 8.)] {
            self.canvas
                .line(x + 9. + a, 25. + b, x + 9. + c, 25. + d, 1.8, 0xffff5b70);
        }
        self.hits.push(Hit {
            x,
            y: 16.,
            w: 26.,
            h: 26.,
            action: Action::Dismiss,
        });
        let x = left + 204.;
        self.canvas.rect(
            x,
            14.,
            62.,
            30.,
            15.,
            crate::visual_effects::blend_color(
                0xff123921,
                0xff205c37,
                self.completion_fades[1].value(Instant::now()),
            ),
        );
        self.canvas
            .text(action, x, 14., 62., 30., 13., true, 0xff57e892, true);
        self.hits.push(Hit {
            x,
            y: 14.,
            w: 62.,
            h: 30.,
            action: Action::TimerNext,
        });
    }
    unsafe fn paint(&mut self) {
        if self.game_hidden {
            return;
        }
        self.update_lyric_scroll(Instant::now());
        if !self.settings.timer.alert {
            self.completion_started = None;
        }
        self.canvas.clear();
        self.hits.clear();
        let left = (617. - self.width) / 2.;
        let w = self.width;
        let h = self.height;
        let corner = crate::visual_effects::notch_corner(h);
        let glass = self.canvas.prepare_glass(
            self.settings.appearance.glass
                && h > 32.1
                && self.level.is_none()
                && self.info.is_none()
                && self.notice.is_none()
                && !self.settings.timer.alert,
        );
        let open = ((h - 32.) / 103.).clamp(0., 1.);
        let alpha = if glass {
            let tint = self.settings.appearance.glass_tint.min(100) as f32;
            (255. - open * (85. - tint * 0.65)).round() as u8
        } else {
            255
        };
        self.canvas.notch(
            left,
            w,
            h,
            self.tab == Tab::Lyrics
                && !self.minimal
                && self.media.available
                && self.level.is_none()
                && self.notice.is_none()
                && self.info.is_none()
                && !self.settings.timer.alert,
            corner,
            self.floating_style(),
            alpha,
        );
        let opacity = if self.expanded
            && self.level.is_none()
            && self.notice.is_none()
            && self.info.is_none()
            && !self.settings.timer.alert
        {
            ((h - 32.) / 103.).clamp(0., 1.)
        } else {
            1.
        };
        self.canvas.begin_content(opacity);
        let content_scale = self.content_scale();
        self.canvas
            .begin_content_scale(content_scale, 308.5, self.target().1 / 2.);
        // Keep typography/layout at its final size while the surrounding shape
        // animates, matching WPF's fixed PanelLayers and avoiding text reflow.
        let w = self.target().0;
        let left = (617. - w) / 2.;
        if self.expanded
            && self.tab == Tab::Shelf
            && self.level.is_none()
            && self.notice.is_none()
            && self.info.is_none()
            && !self.settings.timer.alert
        {
            let drop_time = self.shelf_drop.map(|t| t.elapsed().as_secs_f32() * 0.7);
            let fraction = if drop_time.is_some() {
                self.shelf_drop_fraction
            } else {
                ((self.mouse.0 - left) / w).clamp(0., 1.)
            };
            self.canvas.shelf_light(
                left,
                w,
                135.,
                self.shelf_fade.value(Instant::now()),
                fraction,
                drop_time,
            );
        }
        if let Some(level) = &self.level {
            let shown = level.shown;
            if !level.brightness && self.hovered(left + 10., 3., 40., 27.) {
                crate::icons::glow(
                    &self.canvas,
                    if self.muted {
                        crate::icons::Icon::Muted
                    } else {
                        crate::icons::Icon::Speaker
                    },
                    left + 24.,
                    8.,
                    16.,
                );
            }
            crate::icons::draw(
                &self.canvas,
                if level.brightness {
                    crate::icons::Icon::Sun
                } else if self.muted {
                    crate::icons::Icon::Muted
                } else {
                    crate::icons::Icon::Speaker
                },
                left + 24.,
                8.,
                16.,
                WHITE,
            );
            if self.hovered(left + 60., 4., 180., 25.) {
                self.canvas.glow_rect(left + 60., 15., 180., 3., 1.5);
            }
            self.canvas.rect(left + 60., 15., 180., 3., 1.5, 0xff343438);
            self.canvas
                .rect(left + 60., 15., 180. * shown / 100., 3., 1.5, WHITE);
            self.canvas.text(
                &format!("{}%", shown.round() as i32),
                left + 250.,
                2.,
                48.,
                27.,
                12.,
                false,
                WHITE,
                true,
            );
            self.hits.push(Hit {
                x: left + 60.,
                y: 4.,
                w: 180.,
                h: 25.,
                action: Action::Level,
            });
            self.hits.push(Hit {
                x: left + 10.,
                y: 3.,
                w: 40.,
                h: 27.,
                action: Action::Mute,
            });
        } else if let Some((info, until)) = &self.info {
            if let Some(enabled) = caps_lock_state(info) {
                crate::icons::draw(
                    &self.canvas,
                    if enabled {
                        crate::icons::Icon::CapsLock
                    } else {
                        crate::icons::Icon::CapsLockOff
                    },
                    left + 16.,
                    11.,
                    18.,
                    WHITE,
                );
                self.canvas.text(
                    "Caps Lock",
                    left + 50.,
                    4.,
                    w - 120.,
                    32.,
                    12.,
                    false,
                    WHITE,
                    false,
                );
                self.canvas.text(
                    if enabled { "On" } else { "Off" },
                    left + w - 54.,
                    4.,
                    38.,
                    32.,
                    12.,
                    false,
                    if enabled { 0xff00ef35 } else { DIM },
                    true,
                );
            } else if info == "Power connected" || info == "Power disconnected" {
                self.power_card(
                    left,
                    info == "Power connected",
                    (3. - until
                        .saturating_duration_since(Instant::now())
                        .as_secs_f32())
                    .max(0.),
                );
            } else {
                self.canvas
                    .text(info, left + 20., 8., w - 40., 43., 13., false, WHITE, true);
            }
        } else if let Some((notice, until)) = &self.notice {
            self.bluetooth_card(
                left,
                notice,
                (4.5 - until
                    .saturating_duration_since(Instant::now())
                    .as_secs_f32())
                .max(0.),
            );
        } else if self.settings.timer.alert {
            self.timer_completion_card(left);
        } else if !self.expanded {
            let closed_opacity = 1. - ((h - 32.) / 103.).clamp(0., 1.);
            self.canvas.begin_page(closed_opacity, 0., 0., 1., 0., 0.);
            if self.tab == Tab::Lyrics && !self.minimal {
                self.compact_lyrics(left, w);
            } else if self.minimal {
                self.eyes(left + w / 2., (h / 2. - 3.).max(0.), EyeSize::Minimal);
            } else {
                let now = Instant::now();
                let idle = self.idle_presence.value(now);
                let eyes = crate::visual_effects::smooth((idle - 0.45) / 0.55);
                if eyes > 0.001 {
                    self.canvas
                        .begin_page(eyes, 0., -2. * (1. - eyes), 1., 0., 0.);
                    self.eyes(left + w / 2., (h - 8.) / 2., EyeSize::Normal);
                    self.canvas.end_page();
                }
                let status = crate::visual_effects::smooth((0.55 - idle) / 0.55);
                self.canvas
                    .begin_page(status, 0., 3. * (1. - status), 1., 0., 0.);
                self.battery(left + 15., 10.);
                self.canvas.text(
                    &chrono::Local::now().format("%H:%M").to_string(),
                    left + 43.,
                    1.,
                    86.,
                    30.,
                    13.,
                    true,
                    WHITE,
                    true,
                );
                let timer = self.timer_presence.value(now);
                self.status_indicator(true, left + w - 29., 10., timer);
                self.status_indicator(
                    false,
                    left + w - 30.,
                    8.,
                    self.wave_presence.value(now) * (1. - timer),
                );
                self.canvas.end_page();
            }
            self.canvas.end_page();
        } else {
            if self.tab == Tab::Lyrics {
                self.music(left, w, true);
            } else {
                let title = match self.tab {
                    Tab::Music => "",
                    Tab::Timer => "Pomodoro",
                    Tab::Shelf => "Shelf",
                    Tab::Todo => "Todo",
                    Tab::Widget => "Widgets",
                    Tab::Calendar => "Calendar",
                    _ => "",
                };
                // Music artwork reaches into this left header slot. Let it fade
                // before showing the incoming section title; common header stays fixed.
                let title_alpha = self
                    .page_motion
                    .map(|m| {
                        ((m.started.elapsed().as_secs_f32() * m.speed - 0.175) / 0.12).clamp(0., 1.)
                    })
                    .unwrap_or(1.);
                let title_inset = if self.floating_style() { 24. } else { 14. };
                self.canvas.text(
                    title,
                    left + title_inset,
                    2.,
                    90. - (title_inset - 14.),
                    24.,
                    12.,
                    true,
                    ((title_alpha * 255.).round() as u32) << 24 | 0x00ffffff,
                    false,
                );
                if self.tab == Tab::Shelf {
                    self.shelf_clear_button(left, title_alpha);
                    self.shelf_view_picker(left, w);
                }
                self.expanded_battery(left + HEADER_BATTERY_X, 8.);
                let date = chrono::Local::now()
                    .format("%a %d %b %Y  %H:%M")
                    .to_string();
                self.canvas.text(
                    &date,
                    left + HEADER_CLOCK_X,
                    1.,
                    196.,
                    25.,
                    12.,
                    false,
                    WHITE,
                    false,
                );
                let now = Instant::now();
                let clock_width = self.canvas.measure_text(&date, 12., false);
                self.status_indicator(
                    true,
                    left + header_water_x(clock_width),
                    7.5,
                    self.timer_presence.value(now),
                );
                if self.tab != Tab::Shelf {
                    self.status_indicator(
                        false,
                        left + w - 42.4,
                        6.,
                        self.wave_presence.value(now),
                    );
                }
                self.page_body(left, w);
                self.navigation_button(-1, left, w);
                self.navigation_button(1, left, w);
                let nav = self.bottom_nav.value(Instant::now());
                self.canvas.begin_page(1. - nav, 0., -2. * nav, 1., 0., 0.);
                let tabs = self.settings.notch_tabs();
                let span = 16. + tabs.len().saturating_sub(1) as f32 * 7.2;
                for (i, tab) in tabs.into_iter().enumerate() {
                    let x = left + w / 2. - span / 2.
                        + i as f32 * 7.2
                        + if i > self.tab_index() { 12.8 } else { 0. };
                    let active = self.tab == tab;
                    let dots_y = 119.;
                    if self.hovered(x - 3., dots_y, if active { 20. } else { 7.2 }, 14.) {
                        self.canvas.glow_rect(
                            x,
                            dots_y + 6.,
                            if active { 16. } else { 3.2 },
                            if active { 4.8 } else { 3.2 },
                            2.,
                        );
                    }
                    self.canvas.rect(
                        x,
                        dots_y + 6.,
                        if active { 16. } else { 3.2 },
                        if active { 4.8 } else { 3.2 },
                        2.,
                        if active { WHITE } else { 0xff65656d },
                    );
                    if nav < 0.35 {
                        self.hits.push(Hit {
                            x: x - 3.,
                            y: dots_y,
                            w: if active { 20. } else { 7.2 },
                            h: 14.,
                            action: Action::Tab(tab),
                        });
                    }
                }
                self.canvas.end_page();
                self.bottom_navigation(left, w, nav);
            }
        }
        self.canvas.end_content_scale(content_scale);
        self.canvas.end_content();
        self.canvas.present(
            self.hwnd,
            self.x,
            self.floating_top_offset(),
            self.width,
            self.height,
            self.scale,
        );
    }
    unsafe fn lyric_font_size(
        &self,
        text: &str,
        width: f32,
        max: f32,
        min: f32,
        bold: bool,
    ) -> f32 {
        // Bound native font-format cache growth while sizes animate every frame.
        let max = (max * 4.).floor() / 4.;
        let min = (min * 4.).floor() / 4.;
        let measured = self.canvas.measure_text(text, max, bold);
        if measured > width {
            ((max * width / measured * 4.).floor() / 4.).clamp(min, max)
        } else {
            max
        }
    }
    unsafe fn wrapped_lyric_size(&self, text: &str, width: f32, max: f32, min: f32) -> f32 {
        let min = (min * 4.).floor() / 4.;
        let mut size = self.lyric_font_size(text, width * 2., max, min, true);
        while size > min && self.canvas.wrapped_line_count(text, width, size) > 2 {
            size = (size - 0.25).max(min);
        }
        size
    }
    fn update_lyric_scroll(&mut self, now: Instant) {
        if self.lines.is_empty() {
            self.lyric_scroll = None;
            return;
        }
        let current = self
            .lines
            .partition_point(|l| l.at <= self.media.current_position())
            .saturating_sub(1);
        if self.lyric_scroll.as_ref().is_some_and(|s| s.to == current) {
            return;
        }
        let from = self
            .lyric_scroll
            .as_ref()
            .map(|s| s.position(now))
            .filter(|v| (*v - current as f32).abs() <= 2.)
            .unwrap_or(current as f32);
        self.lyric_scroll = Some(crate::visual_effects::LyricScroll {
            from,
            to: current,
            started: now,
        });
    }
    fn compact_lyric_text(&self) -> String {
        let pos = self.media.current_position();
        let active = self.lines.partition_point(|l| l.at <= pos);
        if active > 0 {
            if let Some(l) = self.lines.get(active - 1) {
                let line = if self.roman && !l.roman.is_empty() {
                    &l.roman
                } else {
                    &l.text
                };
                if !line.is_empty() {
                    return line.clone();
                }
            }
        }
        let fallback = match (self.media.artist.trim(), self.media.title.trim()) {
            ("", title) => title.to_owned(),
            (artist, "") => artist.to_owned(),
            (artist, title) => format!("{artist} - {title}"),
        };
        if fallback.is_empty() {
            self.lyric_status.clone()
        } else {
            fallback
        }
    }
    fn compact_lyric_width(&self) -> f32 {
        let text = self.compact_lyric_text();
        let measured = unsafe { self.canvas.measure_text(&text, 11.5, true) };
        (measured + 84.).round().clamp(220., 545.)
    }
    unsafe fn compact_lyrics(&mut self, left: f32, w: f32) {
        let text = self.compact_lyric_text();
        if self.media.artwork.is_some() {
            self.canvas.art_rounded(
                &self.media.key,
                self.media.artwork.as_ref(),
                left + 13.,
                4.5,
                19.,
                6.,
            );
        } else {
            crate::icons::draw(
                &self.canvas,
                crate::icons::Icon::MusicNote,
                left + 13.,
                6.,
                16.,
                DIM,
            );
        }
        let size = self.lyric_font_size(&text, w - 76., 11.5, 10., true);
        let motion = self.lyric_scroll.as_ref();
        let progress = motion
            .filter(|m| (m.from - m.to as f32).abs() > 0.01)
            .map(|m| m.progress(Instant::now()))
            .unwrap_or(1.);
        if let Some(old) = motion
            .filter(|_| progress < 1.)
            .and_then(|m| self.lines.get(m.from.round() as usize))
        {
            let old = if self.roman && !old.roman.is_empty() {
                &old.roman
            } else {
                &old.text
            };
            self.canvas
                .begin_page(1. - progress, 0., -14. * progress, 1., 0., 0.);
            self.canvas.text(
                old,
                left + 38.,
                0.,
                w - 76.,
                28.,
                self.lyric_font_size(old, w - 76., 11.5, 10., true),
                true,
                WHITE,
                true,
            );
            self.canvas.end_page();
        }
        self.canvas
            .begin_page(progress, 0., 14. * (1. - progress), 1., 0., 0.);
        self.canvas
            .text(&text, left + 38., 0., w - 76., 28., size, true, WHITE, true);
        self.canvas.end_page();
    }
    unsafe fn set_player_volume(&mut self, percent: i32) {
        if self.player_volume.percent.is_none() || self.media.source.is_empty() {
            return;
        }
        let percent = percent.clamp(0, 100);
        if self.player_volume.percent == Some(percent) && self.player_volume.muted == (percent == 0)
        {
            return;
        }
        self.player_volume.percent = Some(percent);
        self.player_volume_shown = percent as f32;
        self.player_volume.muted = percent == 0;
        let _ = self.runtime.player_audio.send(PlayerAudioCommand::Set {
            key: self.media.key.clone(),
            percent,
            scope: self.player_volume.scope,
        });
        self.wake();
    }
    unsafe fn set_player_volume_at(&mut self, hit: Hit, x: f32) {
        self.set_player_volume(player_percent_at(hit, x));
    }
    unsafe fn player_volume_control(&mut self, left: f32, w: f32) {
        let (bar_x, bar_y, bar_w, row_y, row_h) = (left + w - 96., 104., 72., 93., 24.);
        let icon_x = bar_x - 20.;
        let enabled = self.player_volume.percent.is_some();
        let percent = self.player_volume_shown;
        let hot = enabled
            && (self.hovered(bar_x - 4., row_y, bar_w + 8., row_h)
                || self.player_volume_drag.is_some());
        let color = if !enabled {
            0xff4d4d56
        } else if hot {
            WHITE
        } else {
            0xffb8b8c3
        };
        crate::icons::draw(
            &self.canvas,
            if self.player_volume.muted || percent <= 0.1 {
                crate::icons::Icon::Muted
            } else {
                crate::icons::Icon::Speaker
            },
            icon_x,
            bar_y - 6.,
            12.,
            color,
        );
        self.canvas
            .rect(bar_x, bar_y - 1.2, bar_w, 2.4, 1.2, 0xff3b3b43);
        let filled = bar_w * percent / 100.;
        if enabled {
            self.canvas
                .rect(bar_x, bar_y - 1.2, filled, 2.4, 1.2, color);
            if hot {
                self.canvas
                    .circle(bar_x + filled - 2.4, bar_y - 2.4, 4.8, WHITE);
            }
            self.hits.push(Hit {
                x: bar_x - 4.,
                y: row_y,
                w: bar_w + 8.,
                h: row_h,
                action: Action::PlayerVolume,
            });
            self.hits.push(Hit {
                x: icon_x - 4.,
                y: row_y,
                w: 20.,
                h: row_h,
                action: Action::PlayerMute,
            });
        }
    }
    unsafe fn music(&mut self, left: f32, w: f32, lyrics: bool) {
        if !lyrics {
            self.player_volume_control(left, w);
        }
        // WPF uses a centered 513x153 panel at 0.8 scale, and an unscaled lyrics page.
        let content_w = if lyrics { 235. } else { 384.8 };
        let x = left + if lyrics { 24. } else { 32. };
        let y = if lyrics { 20. } else { 8.7 };
        let art_size: f32 = if lyrics { 60. } else { 62.4 };
        let text_x = x + if lyrics { 74. } else { 80. };
        let text_y = if lyrics { 27. } else { 30. };
        if lyrics {
            self.canvas.art_rounded(
                &self.media.key,
                self.media.artwork.as_ref(),
                x,
                y,
                art_size,
                13.,
            );
        } else {
            self.canvas
                .art(&self.media.key, self.media.artwork.as_ref(), x, y, art_size);
        }
        self.canvas.text(
            &self.media.title,
            text_x,
            text_y,
            content_w - (text_x - x) - if lyrics { 0. } else { 27.2 },
            21.,
            if lyrics { 14. } else { 14.4 },
            true,
            WHITE,
            false,
        );
        self.canvas.text(
            &self.media.artist,
            text_x,
            text_y + 23.,
            content_w - (text_x - x) - if lyrics { 0. } else { 27.2 },
            16.,
            if lyrics { 11. } else { 11.2 },
            false,
            DIM,
            false,
        );
        let barx = x + if lyrics { 54. } else { 60.8 };
        let bary = if lyrics { 88. } else { 80.7 };
        let barw = if lyrics { 123. } else { 250.4 };
        let pos = self.media.current_position();
        if self.hovered(barx, bary - 7., barw, 17.) {
            self.canvas
                .glow_rect(barx, bary, barw, if lyrics { 4. } else { 3.2 }, 1.6);
        }
        self.canvas.text(
            &duration(pos),
            x,
            bary - 10.,
            42.,
            20.,
            11.,
            false,
            WHITE,
            false,
        );
        self.canvas.text(
            &duration(self.media.duration),
            x + content_w - 40.,
            bary - 10.,
            40.,
            20.,
            11.,
            false,
            WHITE,
            true,
        );
        self.canvas.rect(
            barx,
            bary,
            barw,
            if lyrics { 4. } else { 3.2 },
            1.6,
            if lyrics { 0xff607084 } else { 0xff3b3b3d },
        );
        self.canvas.rect(
            barx,
            bary,
            if self.media.duration > 0. {
                barw * (pos / self.media.duration).clamp(0., 1.) as f32
            } else {
                0.
            },
            if lyrics { 4. } else { 3.2 },
            1.6,
            WHITE,
        );
        self.hits.push(Hit {
            x: barx,
            y: bary - 7.,
            w: barw,
            h: 17.,
            action: Action::Seek,
        });
        let controls_y = if lyrics { 99. } else { 93. };
        // Align the glyph's first stroke with the cover and elapsed time.
        // The 24-unit target includes 4 units of padding and 1 inside the icon.
        let lyrics_x = x - 5.;
        let control_size = 24.;
        self.button(
            "♬",
            lyrics_x,
            controls_y,
            control_size,
            control_size,
            21.,
            Action::Tab(if lyrics { Tab::Music } else { Tab::Lyrics }),
            true,
        );
        if !lyrics {
            self.button(
                "",
                lyrics_x + control_size,
                controls_y,
                control_size,
                control_size,
                16.,
                Action::Desktop,
                true,
            );
        }
        let mid = left + if lyrics { 139.5 } else { 218. };
        self.button(
            "◀◀",
            mid - if lyrics { 69. } else { 66. },
            controls_y,
            36.,
            24.,
            13.,
            Action::Previous,
            true,
        );
        self.button(
            if self.media.playing { "Ⅱ" } else { "▶" },
            mid - 18.,
            controls_y,
            36.,
            24.,
            21.,
            Action::Toggle,
            true,
        );
        self.button(
            "▶▶",
            mid + if lyrics { 33. } else { 30. },
            controls_y,
            36.,
            24.,
            13.,
            Action::Next,
            true,
        );
        if lyrics {
            if self.lines.iter().any(|l| !l.roman.is_empty()) {
                let label = self.label.clone();
                let bx = x + content_w - 40.;
                let original = label.chars().skip(1).collect::<String>();
                let aw = self.canvas.measure_text("A", 12., true);
                let ow = self.canvas.measure_text(&original, 12., true);
                let ax = bx + (40. - aw - ow - 1.5) / 2.;
                let ox = ax + aw + 1.5;
                let (glow, gx, gw) = if self.roman {
                    (original.as_str(), ox, ow)
                } else {
                    ("A", ax, aw)
                };
                self.canvas.text(
                    glow,
                    gx - 0.5,
                    controls_y - 0.5,
                    gw + 1.,
                    25.,
                    12.,
                    true,
                    0x55ffffff,
                    true,
                );
                self.canvas.text(
                    "A",
                    ax,
                    controls_y,
                    aw,
                    24.,
                    12.,
                    true,
                    if self.roman { 0xff646470 } else { WHITE },
                    true,
                );
                self.canvas.text(
                    &original,
                    ox,
                    controls_y,
                    ow,
                    24.,
                    12.,
                    true,
                    if self.roman { WHITE } else { 0xff646470 },
                    true,
                );
                self.hits.push(Hit {
                    x: bx,
                    y: controls_y,
                    w: 40.,
                    h: 24.,
                    action: Action::Roman,
                });
            }
            let lx = left + 274.;
            self.canvas
                .line(left + 259., 29., left + 259., 117., 1., 0x73657082);
            let current = self
                .lines
                .partition_point(|l| l.at <= pos)
                .saturating_sub(1);
            if self.lines.is_empty() {
                self.canvas.text(
                    if self.media.video {
                        "Subtitles are not supported"
                    } else {
                        &self.lyric_status
                    },
                    lx,
                    44.,
                    w - 300.,
                    65.,
                    14.,
                    false,
                    DIM,
                    true,
                );
            } else if matches!(
                self.settings.lyric_mode,
                LyricMode::BigWords | LyricMode::Lens
            ) {
                let width = w - 300.;
                let lens = self.settings.lyric_mode == LyricMode::Lens;
                self.canvas.word_lyrics(
                    &self.lines,
                    self.roman,
                    pos,
                    self.media.playing,
                    lens,
                    lx,
                    65.5,
                    width,
                );
            } else {
                let visual = self
                    .lyric_scroll
                    .as_ref()
                    .map(|m| m.position(Instant::now()))
                    .unwrap_or(current as f32);
                let base = visual.floor().max(0.) as usize;
                let start = base.saturating_sub(1);
                let end = (base + 3).min(self.lines.len());
                let heights: Vec<f32> = (start..end)
                    .map(|i| {
                        let l = &self.lines[i];
                        let text = if self.roman && !l.roman.is_empty() {
                            &l.roman
                        } else {
                            &l.text
                        };
                        let context_size = self.wrapped_lyric_size(text, w - 300., 12., 10.);
                        let active_size = self.wrapped_lyric_size(text, w - 300., 16., 11.);
                        let context_height =
                            if self.canvas.wrapped_line_count(text, w - 300., context_size) > 1 {
                                32.
                            } else {
                                20.
                            };
                        let active_height =
                            if self.canvas.wrapped_line_count(text, w - 300., active_size) > 1 {
                                44.
                            } else {
                                24.
                            };
                        let emphasis = (1. - (i as f32 - visual).abs()).clamp(0., 1.);
                        context_height + (active_height - context_height) * emphasis
                    })
                    .collect();
                let mut centers = vec![0.; heights.len()];
                for i in 1..heights.len() {
                    centers[i] = centers[i - 1] + (heights[i - 1] + heights[i]) / 2. + 4.;
                }
                let local = base - start;
                let pitch = if local + 1 < heights.len() {
                    (heights[local] + heights[local + 1]) / 2. + 4.
                } else {
                    0.
                };
                let origin = centers[local] + visual.fract() * pitch;
                self.canvas.begin_lyrics(lx, 8., w - 300., 115.);
                // Switch the three-entry window halfway through the scroll.
                // The outgoing top line is fully faded before the next enters,
                // so a fourth lyric never appears during the transition.
                for i in lyric_visible_range(visual, self.lines.len()) {
                    let l = &self.lines[i];
                    let distance = (i as f32 - visual).abs();
                    let edge = ((1.5 - distance) * 2.).clamp(0., 1.);
                    let emphasis = (1. - distance).clamp(0., 1.);
                    let (text, words) = l.display(self.roman);
                    let size = self.wrapped_lyric_size(
                        text,
                        w - 300.,
                        12. + 4. * emphasis,
                        10. + emphasis,
                    );
                    let height = heights[i as usize - start];
                    let y = 65.5 + centers[i as usize - start] - origin - height / 2.;
                    self.canvas
                        .begin_page((0.65 + 0.35 * emphasis) * edge, 0., 0., 1., 0., 0.);
                    self.canvas.lyric_text(
                        text,
                        if i as usize == current && self.settings.lyric_mode == LyricMode::Lines {
                            words
                        } else {
                            &[]
                        },
                        pos,
                        lx,
                        y,
                        w - 300.,
                        height,
                        size,
                        if pos >= l.at || i as usize != current {
                            WHITE
                        } else {
                            DIM
                        },
                    );
                    self.canvas.end_page();
                }
                self.canvas.end_lyrics();
            }
        }
    }
    unsafe fn timer(&mut self, left: f32) {
        let timer = self.settings.timer.clone();
        let ratio = (1. - timer.remaining() / (timer.minutes as f64 * 60.)).clamp(0., 1.) as f32;
        let long_break = timer.kind == TimerKind::Break
            && timer.completed_focus_sessions > 0
            && timer.completed_focus_sessions.is_multiple_of(4);
        let completed = if long_break
            && timer.completed_focus_sessions > 0
            && timer.completed_focus_sessions.is_multiple_of(4)
        {
            4
        } else {
            timer.completed_focus_sessions % 4
        };
        let settled_index = if timer.kind == TimerKind::Break {
            completed.saturating_sub(1).min(3) as f32
        } else {
            completed.min(3) as f32
        };
        let settled_progress = if long_break {
            3.5
        } else if timer.kind == TimerKind::Break {
            (completed as f32 - 0.5).max(0.)
        } else {
            completed as f32
        };
        let (visual_progress, visual_index) = self
            .timer_round_motion
            .map(|motion| {
                let (progress, index, _) = motion.value(Instant::now());
                (progress, index)
            })
            .unwrap_or((settled_progress, settled_index));
        let round = if timer.kind == TimerKind::Break {
            completed.max(1)
        } else {
            completed + 1
        };
        let kind = if timer.kind == TimerKind::Break {
            if long_break {
                "Long break"
            } else {
                "Short break"
            }
        } else {
            "Focus"
        };
        let (accent, accent_end) = timer_palette(&timer);
        let muted = 0xff77777f;
        let state = match timer.phase {
            Phase::Running => "Running",
            Phase::Paused => "Paused",
            Phase::Completed => "Done",
            Phase::Idle => "Ready",
        };
        self.canvas.text(
            &format!("{kind} · {round} of 4"),
            left + 46.,
            31.,
            148.,
            16.,
            10.,
            false,
            muted,
            false,
        );
        let editing = self.custom_input.as_ref();
        let empty = editing.is_some_and(|s| s.is_empty());
        let invalid = editing.is_some_and(|s| {
            !s.is_empty() && !s.parse::<u32>().is_ok_and(|n| (1..=180).contains(&n))
        });
        let display = match editing {
            Some(s) if s.is_empty() => format!("{}", timer.minutes),
            Some(s) => s.to_string(),
            None => timer.display(),
        };
        self.canvas.text(
            &display,
            left + 46.,
            48.,
            145.,
            43.,
            31.,
            true,
            if empty { DIM } else { WHITE },
            false,
        );
        if let Some(input) = editing {
            let caret = left + 46. + self.canvas.measure_text(input, 31., true);
            self.canvas
                .line(caret + 1., 55., caret + 1., 82., 1.2, WHITE);
        }
        self.hits.push(Hit {
            x: left + 46.,
            y: 48.,
            w: 145.,
            h: 43.,
            action: Action::Custom,
        });
        let finish_clock = if let Some(input) = editing {
            format!(
                "{} min",
                if input.is_empty() {
                    timer.minutes.to_string()
                } else {
                    input.to_string()
                }
            )
        } else {
            chrono::DateTime::<chrono::Utc>::from_timestamp_millis(
                timer.finish_at_ms(crate::model::now_ms()),
            )
            .map(|utc| {
                utc.with_timezone(&chrono::Local)
                    .format("%H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "--:--".into())
        };
        self.canvas.text(
            &finish_clock,
            left + 46.,
            91.,
            52.,
            13.,
            10.5,
            true,
            WHITE,
            false,
        );
        self.canvas.text(
            if invalid {
                "Invalid"
            } else if editing.is_some() {
                "Editing"
            } else {
                state
            },
            left + 101.,
            91.,
            64.,
            13.,
            10.,
            true,
            if invalid { RED } else { accent },
            false,
        );
        if editing.is_some() {
            self.canvas.text(
                if invalid {
                    "1–180 min"
                } else {
                    "Enter to set · Esc"
                },
                left + 46.,
                106.,
                142.,
                12.,
                9.,
                false,
                if invalid { RED } else { muted },
                false,
            );
        }
        if editing.is_none() {
            self.canvas.rect(left + 46., 106., 130., 4., 2., 0xff303034);
            if ratio > 0.001 {
                self.canvas.gradient_rect(
                    left + 46.,
                    106.,
                    130. * ratio,
                    4.,
                    2.,
                    accent,
                    accent_end,
                );
            }
        }
        self.canvas
            .line(left + 200., 35., left + 200., 110., 1., 0xff303036);

        self.canvas.text(
            "This round",
            left + 214.,
            31.,
            82.,
            17.,
            10.,
            false,
            muted,
            false,
        );
        let running = timer.phase == Phase::Running;
        let start_x = left + 299.;
        let start_hover = self.hovered(start_x, 31., 65., 24.);
        if running {
            self.canvas.rect(
                start_x,
                31.,
                65.,
                24.,
                12.,
                if start_hover { 0xff35353a } else { 0xff242427 },
            );
        } else {
            self.canvas.gradient_rect(
                start_x,
                31.,
                65.,
                24.,
                12.,
                if start_hover {
                    crate::visual_effects::blend_color(accent, WHITE, 0.12)
                } else {
                    accent
                },
                accent_end,
            );
        }
        self.canvas.text(
            if running {
                "Pause"
            } else if timer.phase == Phase::Paused {
                "Resume"
            } else {
                "Start"
            },
            start_x,
            31.,
            65.,
            24.,
            11.,
            true,
            WHITE,
            true,
        );
        self.hits.push(Hit {
            x: start_x,
            y: 31.,
            w: 65.,
            h: 24.,
            action: Action::TimerToggle,
        });
        self.button("↶", left + 372., 32., 23., 23., 16., Action::Reset, false);

        let focus_colors = (0xffa75aff, 0xfff27ac5);
        let break_colors = (0xff7ecbff, 0xff78e5bc);
        let long_colors = (0xffffb878, 0xffffe3e6);
        let mut marker = None;
        for i in 0..4 {
            let x = left + 214. + i as f32 * 43.5;
            let current_focus = timer.kind != TimerKind::Break && i as u32 == completed;
            self.canvas.rect(x, 70., 29., 5., 2.5, 0xff29292c);
            let completed_fill = focus_bar_fill(visual_progress, i);
            if completed_fill > 0.001 {
                self.canvas.gradient_rect(
                    x,
                    70.,
                    29. * completed_fill,
                    5.,
                    2.5,
                    focus_colors.0,
                    focus_colors.1,
                );
            } else if current_focus && ratio > 0.001 {
                self.canvas.gradient_rect(
                    x,
                    70.,
                    29. * ratio,
                    5.,
                    2.5,
                    focus_colors.0,
                    focus_colors.1,
                );
            }
            if current_focus && running {
                marker = Some((x + 29. * ratio, focus_colors.0));
            }
            self.canvas.text(
                ["1", "2", "3", "4"][i],
                x - 2.,
                85.,
                33.,
                16.,
                9.,
                false,
                if timer.kind == TimerKind::Break {
                    muted
                } else {
                    crate::visual_effects::blend_color(
                        muted,
                        WHITE,
                        (1. - (i as f32 - visual_index).abs()).clamp(0., 1.),
                    )
                },
                true,
            );
            self.hits.push(Hit {
                x: x - 2.,
                y: 68.,
                w: 31.,
                h: 35.,
                action: Action::FocusRound(i as u8 + 1),
            });
            if i < 3 {
                let bx = x + 33.;
                let current_break = timer.kind == TimerKind::Break
                    && !long_break
                    && i as u32 == completed.saturating_sub(1).min(2);
                self.canvas.rect(bx, 70., 6., 5., 2.5, 0xff29292c);
                let break_fill = break_bar_fill(visual_progress, i);
                if break_fill > 0.001 {
                    self.canvas.gradient_rect(
                        bx,
                        70.,
                        6. * break_fill,
                        5.,
                        2.5,
                        break_colors.0,
                        break_colors.1,
                    );
                } else if current_break && ratio > 0.001 {
                    self.canvas.gradient_rect(
                        bx,
                        70.,
                        6. * ratio,
                        5.,
                        2.5,
                        break_colors.0,
                        break_colors.1,
                    );
                }
                if current_break && running {
                    marker = Some((bx + 6. * ratio, break_colors.0));
                }
                self.hits.push(Hit {
                    x: x + 29.,
                    y: 62.,
                    w: 12.5,
                    h: 41.,
                    action: Action::BreakRound(i as u8 + 1),
                });
            }
        }
        let long_x = left + 377.5;
        self.canvas.rect(long_x, 70., 18., 5., 2.5, 0xff29292c);
        if long_break && ratio > 0.001 {
            self.canvas.gradient_rect(
                long_x,
                70.,
                18. * ratio,
                5.,
                2.5,
                long_colors.0,
                long_colors.1,
            );
        }
        if long_break && running {
            marker = Some((long_x + 18. * ratio, long_colors.0));
        }
        self.canvas.text(
            "Long",
            long_x - 8.,
            85.,
            34.,
            16.,
            9.,
            false,
            if long_break { WHITE } else { muted },
            true,
        );
        self.hits.push(Hit {
            x: long_x - 8.,
            y: 68.,
            w: 34.,
            h: 35.,
            action: Action::LongBreak,
        });
        if let Some((x, color)) = marker {
            self.canvas.circle(x - 2.5, 70., 5., color);
        }
        let total_minutes = match timer.kind {
            TimerKind::Break if long_break => {
                4 * timer.focus_minutes + 3 * timer.short_break_minutes + timer.minutes
            }
            TimerKind::Break => {
                4 * timer.focus_minutes + 3 * timer.minutes + timer.long_break_minutes
            }
            TimerKind::Focus | TimerKind::Custom => {
                4 * timer.minutes + 3 * timer.short_break_minutes + timer.long_break_minutes
            }
        };
        let summary = match (total_minutes / 60, total_minutes % 60) {
            (0, m) => format!("{m} min · 4 sessions"),
            (h, 0) => format!("{h} h · 4 sessions"),
            (h, m) => format!("{h} h {m} min · 4 sessions"),
        };
        self.canvas.text(
            &summary,
            left + 214.,
            102.,
            180.,
            13.,
            9.,
            false,
            muted,
            false,
        );
    }
    unsafe fn shelf_view_picker(&mut self, left: f32, w: f32) {
        let x = left + w - 81.;
        self.canvas.rect(x, 3., 65., 23., 11.5, 0xff1b1b1e);
        let target = if self.shelf_view == ShelfView::Files {
            0.
        } else {
            1.
        };
        let marker = if let Some(motion) = self.shelf_view_motion {
            let from = if motion.outgoing == ShelfView::Files {
                0.
            } else {
                1.
            };
            let t = (motion.started.elapsed().as_secs_f32() / SHELF_VIEW_SECONDS).clamp(0., 1.);
            from + (target - from) * crate::visual_effects::smooth(t)
        } else {
            target
        };
        self.canvas
            .rect(x + 2. + marker * 31., 5., 29., 19., 9.5, 0xffffbd22);
        for (i, view) in [ShelfView::Files, ShelfView::Clipboard]
            .into_iter()
            .enumerate()
        {
            let sx = x + 2. + i as f32 * 31.;
            let color = crate::visual_effects::blend_color(
                0xff292113,
                0xffaaaaae,
                (marker - i as f32).abs(),
            );
            let inset = crate::visual_effects::blend_color(
                0xffffbd22,
                0xff1b1b1e,
                (marker - i as f32).abs(),
            );
            if view == ShelfView::Files {
                for (x1, y1, x2, y2) in [
                    (sx + 8.5, 19.5, sx + 8.5, 10.5),
                    (sx + 8.5, 10.5, sx + 13.3, 10.5),
                    (sx + 13.3, 10.5, sx + 15.2, 13.2),
                    (sx + 15.2, 13.2, sx + 20.5, 13.2),
                    (sx + 20.5, 13.2, sx + 20.5, 19.5),
                    (sx + 20.5, 19.5, sx + 8.5, 19.5),
                ] {
                    self.canvas.line(x1, y1, x2, y2, 1.35, color);
                }
            } else {
                self.canvas.rect(sx + 9.2, 9., 10.6, 11.3, 1.8, color);
                self.canvas.rect(sx + 10.5, 10.5, 8., 8.5, 0.9, inset);
                self.canvas.rect(sx + 12.1, 7.6, 4.8, 3., 0.7, color);
            }
            self.hits.push(Hit {
                x: sx,
                y: 4.,
                w: 29.,
                h: 21.,
                action: Action::ShelfView(view),
            });
        }
    }
    fn shelf_clear_x(&self, left: f32) -> f32 {
        left + if self.floating_style() { 77. } else { 72. }
    }
    unsafe fn shelf_clear_button(&mut self, left: f32, opacity: f32) {
        let count = if self.shelf_view == ShelfView::Clipboard {
            self.clipboard.len()
        } else {
            self.settings.shelf.len()
        };
        let enabled = count > 0
            && self.shelf_clear.is_none()
            && self.shelf_view_motion.is_none()
            && !self.drag_active;
        let x = self.shelf_clear_x(left);
        let now = Instant::now();
        let hover = self.shelf_clear_hover.value(now);
        let intake = self
            .shelf_clear
            .as_ref()
            .map(|c| (c.started.elapsed().as_secs_f32() / SHELF_CLEAR_SECONDS).clamp(0., 1.));
        let scale = 1.
            - intake
                .map(|t| (t * std::f32::consts::PI).sin() * 0.06)
                .unwrap_or(0.);
        self.canvas.begin_page(opacity, 0., 0., scale, x + 25., 14.);
        let color = if enabled {
            crate::visual_effects::blend_color(0xffff99b8, 0xffb85373, hover)
        } else if intake.is_some() {
            0xffff99b8
        } else {
            0xff654751
        };
        self.canvas
            .text("Clear all", x, 3., 50., 22., 10., false, color, false);
        self.canvas.end_page();
        if enabled && opacity > 0.5 {
            self.hits.push(Hit {
                x,
                y: 3.,
                w: 50.,
                h: 22.,
                action: Action::Clear,
            });
        }
    }
    unsafe fn shelf_clear_animation(&mut self, left: f32) {
        let Some(clear) = &self.shelf_clear else {
            return;
        };
        let elapsed = clear.started.elapsed().as_secs_f32();
        let items = clear.items.clone();
        let clips = clear.clips.clone();
        // Only the visible page has on-screen origins; all shelf entries are
        // removed together. Snapshotting keeps later drops independent.
        for (i, path) in items.iter().enumerate() {
            let t = ((elapsed - i as f32 * 0.035) / 0.60).clamp(0., 1.);
            if t >= 1. {
                continue;
            }
            let pull = t * t;
            let x = left + 54.4 + i as f32 * 65.6;
            let cx = x + 30.;
            let cy = 74.;
            let destination = self.shelf_clear_x(left) + 25.;
            let dx = (destination - cx) * pull;
            let dy = (14. - cy) * pull + (t * std::f32::consts::PI).sin() * (8. + i as f32 * 1.5);
            self.canvas.begin_page(
                1. - t.powi(4),
                dx,
                dy,
                (1. - t).powf(1.2).max(0.015),
                cx,
                cy,
            );
            self.shelf_item(path, x, None);
            self.canvas.end_page();
        }
        for (i, entry) in clips.iter().enumerate() {
            let t = ((elapsed - i as f32 * 0.035) / 0.60).clamp(0., 1.);
            if t >= 1. {
                continue;
            }
            let x = left + 54. + i as f32 * 82.;
            let cx = x + 37.;
            let cy = 74.;
            let pull = t * t;
            self.canvas.begin_page(
                1. - t.powi(4),
                (self.shelf_clear_x(left) + 25. - cx) * pull,
                (14. - cy) * pull,
                (1. - t).powf(1.2).max(0.015),
                cx,
                cy,
            );
            self.clipboard_item(entry, x, None);
            self.canvas.end_page();
        }
        if (self.shelf_view == ShelfView::Files && self.settings.shelf.is_empty())
            || (self.shelf_view == ShelfView::Clipboard && self.clipboard.is_empty())
        {
            let fade = ((elapsed - 0.59) / 0.19).clamp(0., 1.);
            if fade > 0. {
                self.canvas.begin_page(
                    crate::visual_effects::smooth(fade),
                    0.,
                    3. * (1. - fade),
                    1.,
                    0.,
                    0.,
                );
                if self.shelf_view == ShelfView::Clipboard {
                    self.clipboard_prompt(left);
                } else {
                    self.shelf_prompt(left, false);
                }
                self.canvas.end_page();
            }
        }
    }
    unsafe fn shelf(&mut self, left: f32) {
        if self.shelf_clear.is_some() {
            if self.shelf_view == ShelfView::Clipboard {
                self.clipboard_items(left);
            } else if !self.settings.shelf.is_empty() {
                self.shelf_items(left);
            }
            self.shelf_clear_animation(left);
            return;
        }
        if let Some(motion) = self.shelf_view_motion {
            let t = (motion.started.elapsed().as_secs_f32() / SHELF_VIEW_SECONDS).clamp(0., 1.);
            if t < 1. {
                let out = 1. - crate::visual_effects::smooth((t / 0.55).clamp(0., 1.));
                let incoming = crate::visual_effects::smooth(((t - 0.25) / 0.75).clamp(0., 1.));
                let direction = if self.shelf_view == ShelfView::Clipboard {
                    1.
                } else {
                    -1.
                };
                let saved_mouse = self.mouse;
                let hits = self.hits.len();
                self.mouse = (-1., -1.);
                self.canvas
                    .begin_page(out, -direction * 15. * (1. - out), 0., 1., 0., 0.);
                self.shelf_view_body(motion.outgoing, left);
                self.canvas.end_page();
                self.hits.truncate(hits);
                self.canvas
                    .begin_page(incoming, direction * 15. * (1. - incoming), 0., 1., 0., 0.);
                self.shelf_view_body(self.shelf_view, left);
                self.canvas.end_page();
                self.hits.truncate(hits);
                self.mouse = saved_mouse;
                return;
            }
            self.shelf_view_motion = None;
        }
        self.shelf_view_body(self.shelf_view, left);
    }
    unsafe fn shelf_view_body(&mut self, view: ShelfView, left: f32) {
        if view == ShelfView::Clipboard {
            self.clipboard_items(left);
            return;
        }
        if self.settings.shelf.is_empty() {
            self.shelf_prompt(left, self.drag_active);
            return;
        }
        let overlay = self.shelf_fade.value(Instant::now());
        let hits = self.hits.len();
        let mouse = self.mouse;
        if overlay > 0.001 {
            self.mouse = (-1., -1.);
            self.canvas
                .begin_page(1. - 0.75 * overlay, 0., 0., 1., 0., 0.);
        }
        self.shelf_items(left);
        if overlay > 0.001 {
            self.canvas.end_page();
            self.hits.truncate(hits);
            self.mouse = mouse;
            self.canvas.begin_page(
                overlay,
                0.,
                3. * (1. - overlay),
                0.98 + 0.02 * overlay,
                left + 218.,
                72.,
            );
            let (x, y, w, h, r) = SHELF_DROP_ZONE;
            self.canvas.rect(left + x, y, w, h, r, 0x14000000);
            self.shelf_prompt(left, true);
            self.canvas.end_page();
        }
    }
    unsafe fn clipboard_prompt(&self, left: f32) {
        self.canvas.text(
            "Copied text appears here",
            left + 58.,
            55.,
            320.,
            27.,
            14.,
            false,
            WHITE,
            true,
        );
        self.canvas.text(
            "Copy text in any app · click a card to copy it again",
            left + 48.,
            82.,
            340.,
            19.,
            10.,
            false,
            DIM,
            true,
        );
    }
    unsafe fn clipboard_items(&mut self, left: f32) {
        if self.clipboard.is_empty() {
            self.clipboard_prompt(left);
            return;
        }
        self.clipboard_page = self.clipboard_page.min((self.clipboard.len() - 1) / 4);
        for i in 0..4 {
            let index = self.clipboard_page * 4 + i;
            let Some(entry) = self.clipboard.get(index).cloned() else {
                break;
            };
            self.clipboard_item(&entry, left + 54. + i as f32 * 82., Some(index));
        }
        self.canvas.text(
            &format!("{} items · click to copy", self.clipboard.len()),
            left + 54.,
            111.,
            154.,
            14.,
            8.5,
            false,
            0x99b5b5be,
            false,
        );
    }
    unsafe fn clipboard_item(&mut self, entry: &ClipboardEntry, x: f32, index: Option<usize>) {
        let hover = index.is_some() && self.hovered(x, 34., 76., 78.);
        if hover {
            self.canvas.rect(x, 33., 76., 77., 11., 0xff7770c8);
        }
        self.canvas.rect(
            x + if hover { 1.4 } else { 0. },
            33. + if hover { 1.4 } else { 0. },
            76. - if hover { 2.8 } else { 0. },
            77. - if hover { 2.8 } else { 0. },
            10.,
            if hover { 0xff282831 } else { 0xff1c1c20 },
        );
        self.canvas.text(
            &entry.text,
            x + 7.,
            37.,
            62.,
            57.,
            10.5,
            false,
            WHITE,
            false,
        );
        let age = entry.copied.elapsed().as_secs();
        let label = if age < 60 {
            "Just now".to_string()
        } else if age < 3600 {
            format!("{} min ago", age / 60)
        } else if age < 86400 {
            format!("{} h ago", age / 3600)
        } else {
            format!("{} d ago", age / 86400)
        };
        self.canvas
            .text(&label, x + 7., 92., 62., 15., 9., false, DIM, false);
        if let Some(index) = index {
            self.hits.push(Hit {
                x,
                y: 33.,
                w: 76.,
                h: 77.,
                action: Action::CopyClipboard(index),
            });
        }
    }
    unsafe fn shelf_prompt(&self, left: f32, dragging: bool) {
        let (x, y, w, h, r) = SHELF_DROP_ZONE;
        self.canvas.dashed_rect(
            left + x,
            y,
            w,
            h,
            r,
            if dragging { 0xffa3a5ae } else { 0xff626268 },
        );
        crate::icons::draw(
            &self.canvas,
            crate::icons::Icon::Drop,
            left + 205.2,
            40.,
            25.6,
            0xffa3a8b3,
        );
        self.canvas.text(
            "Drop files here",
            left + 75.,
            70.,
            285.,
            22.,
            14.4,
            false,
            WHITE,
            true,
        );
        self.canvas.text(
            if dragging {
                "Release to add to Shelf"
            } else {
                "Drag out anytime · click to open"
            },
            left + 75.,
            93.,
            285.,
            16.,
            9.,
            false,
            DIM,
            true,
        );
    }
    unsafe fn shelf_items(&mut self, left: f32) {
        let count = self.settings.shelf.len();
        if count == 0 {
            return;
        }
        self.shelf_page = self.shelf_page.min((count - 1) / 5);
        for i in 0..5 {
            let index = self.shelf_page * 5 + i;
            let Some(path) = self.settings.shelf.get(index).cloned() else {
                break;
            };
            let x = left + 54.4 + i as f32 * 65.6;
            self.shelf_item(&path, x, Some(index));
        }
    }
    unsafe fn shelf_item(&mut self, path: &str, x: f32, index: Option<usize>) {
        let selected = index.is_some()
            && self
                .shelf_selected
                .iter()
                .any(|p| p.eq_ignore_ascii_case(path));
        let hovered = index.is_some()
            && self.mouse.0 >= x
            && self.mouse.0 < x + 63.6
            && self.mouse.1 > 30.
            && self.mouse.1 < 113.;
        if selected {
            self.canvas.rect(x + 0.5, 30., 62.6, 83., 10.5, 0xff3b82f6);
            self.canvas.rect(x + 1.7, 31.2, 60.2, 80.6, 9.3, 0xff16243d);
        } else if hovered {
            self.canvas.rect(x + 0.5, 30., 62.6, 83., 10.5, 0x16ffffff);
        }
        let is_dir = std::path::Path::new(path).is_dir();
        if is_dir {
            self.canvas.rect(x + 6.5, 37., 23., 11., 3., 0xffe8a91b);
            self.canvas.rect(x + 6.5, 45., 50., 34., 4., 0xffffcc48);
        } else if !self.canvas.shelf_icon(path, x + 5.3, 32., 53.) {
            self.canvas.rect(x + 14., 35., 35., 45., 4., 0xffe5e5ed);
            self.canvas.text(
                &std::path::Path::new(path)
                    .extension()
                    .map(|s| s.to_string_lossy().to_uppercase())
                    .unwrap_or("FILE".into()),
                x + 15.,
                49.,
                33.,
                20.,
                8.5,
                true,
                0xff4b4b55,
                true,
            );
        }
        let name = std::path::Path::new(path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        self.canvas
            .text(&name, x + 4.5, 84., 54.6, 15., 9.8, true, WHITE, true);
        self.canvas.text(
            if is_dir { "Folder" } else { "File" },
            x + 4.5,
            98.,
            54.6,
            12.,
            8.5,
            false,
            DIM,
            true,
        );
        if let Some(index) = index {
            self.hits.push(Hit {
                x,
                y: 30.,
                w: 63.6,
                h: 83.,
                action: Action::Open(index),
            });
            if selected || hovered || !self.shelf_selected.is_empty() {
                let bx = x + 4.;
                let by = 33.5;
                if selected {
                    self.canvas.circle(bx, by, 12., 0xff3b82f6);
                    self.canvas
                        .line(bx + 3.1, by + 6.2, bx + 5.1, by + 8.3, 1.45, WHITE);
                    self.canvas
                        .line(bx + 5.1, by + 8.3, bx + 9.0, by + 3.8, 1.45, WHITE);
                } else {
                    self.canvas.circle(bx, by, 12., 0x99121318);
                    self.canvas
                        .arc(bx + 0.6, by + 0.6, 10.8, 0., 360., 1.1, 0xccb5b5be);
                }
                self.hits.push(Hit {
                    x: bx - 3.,
                    y: by - 3.,
                    w: 18.,
                    h: 18.,
                    action: Action::ShelfSelect(index),
                });
            }
            if hovered {
                self.button(
                    "×",
                    x + 45.,
                    30.,
                    18.,
                    18.,
                    14.,
                    Action::Remove(index),
                    false,
                );
            }
        }
    }
    fn todo_deadline_color(task: &TodoTask) -> u32 {
        use chrono::Timelike;
        let Some(deadline) = task.end_minute.or(task.start_minute) else {
            return 0xffb2b4b8;
        };
        let now_dt = chrono::Local::now();
        let today = now_dt.date_naive();
        let day_diff = if task.daily {
            0
        } else {
            (task.date - today).num_days() as i32
        };
        let now_min = (now_dt.hour() * 60 + now_dt.minute()) as i32;
        let rem = day_diff * 1440 + deadline as i32 - now_min;
        let (warn, urgent) = match (task.start_minute, task.end_minute) {
            (Some(start), Some(end)) if end > start => {
                let span = (end - start) as f32;
                ((span * 0.5).max(60.) as i32, (span * 0.2).max(15.) as i32)
            }
            _ => (60, 15),
        };
        if rem <= urgent {
            RED
        } else if rem <= warn {
            0xffffa144
        } else {
            0xff37d67e
        }
    }
    fn visible_todo_tasks(&self) -> Vec<TodoTask> {
        let now = chrono::Local::now().date_naive();
        let animating_id = self
            .todo_complete_anim
            .and_then(|(id, started)| (started.elapsed().as_secs_f32() < 0.36).then_some(id));
        let mut tasks: Vec<TodoTask> = self
            .settings
            .todo
            .tasks
            .iter()
            .filter(|task| Todo::is_active_task(task, now))
            .cloned()
            .collect();
        tasks.sort_by_key(|task| {
            let done_last = task.completed_at.is_some() && animating_id != Some(task.id);
            let deadline = task.end_minute.or(task.start_minute);
            let no_time_last = deadline.is_none();
            let day = if task.daily { now } else { task.date };
            (done_last, no_time_last, day, deadline.unwrap_or(u16::MAX))
        });
        tasks
    }
    unsafe fn todo(&mut self, left: f32, _w: f32) {
        let visible = self.visible_todo_tasks();
        if visible.is_empty() {
            self.todo_edit_mode = false;
        }
        let done = visible
            .iter()
            .filter(|task| task.completed_at.is_some())
            .count();
        let count_text = format!("{done}/{}", visible.len());
        let count_w = self.canvas.measure_text(&count_text, 34., true);
        self.canvas.text(
            &count_text,
            left + 36.,
            33.,
            count_w + 6.,
            46.,
            34.,
            true,
            WHITE,
            false,
        );
        let info_x = left + 36. + count_w + 10.;
        let bar_w = 78.;
        self.canvas.text(
            "Task Done",
            info_x,
            44.,
            bar_w,
            16.,
            10.5,
            false,
            0xff37d67e,
            false,
        );
        let bar_y = 64.;
        let total = visible.len();
        if total == 0 {
            self.canvas.rect(info_x, bar_y, bar_w, 5., 2.5, 0xff29292c);
        } else {
            let gap = if total > 1 { 3. } else { 0. };
            let seg_w = ((bar_w - gap * (total - 1) as f32) / total as f32).max(2.);
            for i in 0..total {
                let sx = info_x + i as f32 * (seg_w + gap);
                if i < done {
                    self.canvas
                        .gradient_rect(sx, bar_y, seg_w, 5., 2.5, 0xff169c57, 0xff5ce69a);
                } else {
                    self.canvas.rect(sx, bar_y, seg_w, 5., 2.5, 0xff29292c);
                }
            }
        }
        let button_y = 88.;
        let add_x = left + 34.;
        let add_text_w = self.canvas.measure_text("Add Task", 9., true);
        let add_w = add_text_w + 32.;
        let add_from = 0xff169c57;
        let add_to = 0xff5ce69a;
        self.canvas.gradient_rect(
            add_x,
            button_y,
            add_w,
            24.,
            12.,
            if self.hovered(add_x, button_y, add_w, 24.) {
                crate::visual_effects::blend_color(add_from, WHITE, 0.12)
            } else {
                add_from
            },
            add_to,
        );
        crate::icons::draw(
            &self.canvas,
            crate::icons::Icon::PlusCircle,
            add_x + 9.,
            button_y + 6.5,
            11.,
            WHITE,
        );
        self.canvas.text(
            "Add Task",
            add_x + 23.,
            button_y,
            add_text_w + 2.,
            24.,
            9.,
            true,
            WHITE,
            false,
        );
        self.hits.push(Hit {
            x: add_x,
            y: button_y,
            w: add_w,
            h: 24.,
            action: Action::TodoAdd,
        });
        let edit_x = add_x + add_w + 6.;
        let edit_text_w = self.canvas.measure_text("Edit Task", 9., false);
        let edit_w = edit_text_w + 32.;
        let has_tasks = !visible.is_empty();
        self.canvas.rect(
            edit_x,
            button_y,
            edit_w,
            24.,
            12.,
            if !has_tasks {
                0xff18191c
            } else if self.todo_edit_mode || self.hovered(edit_x, button_y, edit_w, 24.) {
                0xff35363a
            } else {
                0xff202124
            },
        );
        let edit_color = if has_tasks { WHITE } else { 0xff5c5f66 };
        crate::icons::draw(
            &self.canvas,
            crate::icons::Icon::Pencil,
            edit_x + 9.,
            button_y + 6.5,
            11.,
            edit_color,
        );
        self.canvas.text(
            "Edit Task",
            edit_x + 23.,
            button_y,
            edit_text_w + 2.,
            24.,
            9.,
            false,
            edit_color,
            false,
        );
        if has_tasks {
            self.hits.push(Hit {
                x: edit_x,
                y: button_y,
                w: edit_w,
                h: 24.,
                action: Action::TodoEdit,
            });
        }
        let card_x = left + 202.;
        let card_w = 199.;
        let card_y = 34.;
        let card_h = 78.;
        self.canvas
            .rect(card_x, card_y, card_w, card_h, 16., 0xff151618);
        if let Some(input) = self.todo_input.clone() {
            let rx = card_x + 6.;
            let rw = card_w - 12.;

            // Title pill
            let ry1 = card_y + 4.;
            if !self.todo_focus_time {
                self.canvas.rect(rx, ry1, rw, 23., 11.5, 0xffd0d2d6);
                self.canvas
                    .rect(rx + 1., ry1 + 1., rw - 2., 21., 10.5, 0xff0f1012);
            } else {
                self.canvas.rect(rx, ry1, rw, 23., 11.5, 0xff1e2024);
            }
            self.canvas.circle(rx + 8., ry1 + 7.5, 8., GREEN);
            if !self.todo_focus_time {
                if input.is_empty() {
                    self.canvas
                        .line(rx + 21., ry1 + 4.5, rx + 21., ry1 + 18.5, 1.3, WHITE);
                    self.canvas.text(
                        "Task title",
                        rx + 23.,
                        ry1 + 2.,
                        rw - 31.,
                        19.,
                        10.,
                        false,
                        DIM,
                        false,
                    );
                } else {
                    self.canvas.text(
                        &format!("{input}|"),
                        rx + 21.,
                        ry1 + 2.,
                        rw - 29.,
                        19.,
                        10.,
                        false,
                        WHITE,
                        false,
                    );
                }
            } else if input.is_empty() {
                self.canvas.text(
                    "Task title",
                    rx + 21.,
                    ry1 + 2.,
                    rw - 29.,
                    19.,
                    10.,
                    false,
                    DIM,
                    false,
                );
            } else {
                self.canvas.text(
                    &input,
                    rx + 21.,
                    ry1 + 2.,
                    rw - 29.,
                    19.,
                    10.,
                    false,
                    WHITE,
                    false,
                );
            }
            self.hits.push(Hit {
                x: rx,
                y: ry1,
                w: rw,
                h: 23.,
                action: Action::TodoFocusTitle,
            });

            // Time + Daily pill
            let ry2 = card_y + 29.;
            if self.todo_focus_time {
                self.canvas.rect(rx, ry2, rw, 22., 11., 0xffd0d2d6);
                self.canvas
                    .rect(rx + 1., ry2 + 1., rw - 2., 20., 10., 0xff0f1012);
            } else {
                self.canvas.rect(rx, ry2, rw, 22., 11., 0xff1e2024);
            }
            self.canvas
                .arc(rx + 6., ry2 + 5., 12., 0., 360., 1.2, WHITE);
            self.canvas
                .line(rx + 12., ry2 + 7.5, rx + 12., ry2 + 11., 1.2, WHITE);
            self.canvas
                .line(rx + 12., ry2 + 11., rx + 14.5, ry2 + 12.5, 1.2, WHITE);
            let masked = format_time_mask(&self.todo_time_input);
            if self.todo_time_input.is_empty() && self.todo_focus_time {
                self.canvas
                    .line(rx + 22., ry2 + 4.5, rx + 22., ry2 + 17.5, 1.2, WHITE);
            }
            self.canvas.text(
                &masked,
                rx + 24.,
                ry2 + 2.,
                rw - 74.,
                18.,
                9.5,
                false,
                if self.todo_time_input.is_empty() {
                    DIM
                } else {
                    WHITE
                },
                false,
            );
            self.hits.push(Hit {
                x: rx,
                y: ry2,
                w: rw - 48.,
                h: 22.,
                action: Action::TodoFocusTime,
            });
            let dx = rx + rw - 46.;
            let dy = ry2 + 3.;
            self.canvas.rect(
                dx,
                dy,
                42.,
                16.,
                8.,
                if self.todo_daily {
                    0xff32343a
                } else {
                    0xff25262b
                },
            );
            self.canvas.text(
                if self.todo_daily { "Daily" } else { "Once" },
                dx,
                dy,
                42.,
                16.,
                8.5,
                true,
                if self.todo_daily { WHITE } else { DIM },
                true,
            );
            self.hits.push(Hit {
                x: dx,
                y: dy,
                w: 42.,
                h: 16.,
                action: Action::TodoToggleDaily,
            });

            // Cancel & Save buttons
            let by = card_y + 54.;
            let btn_w = (rw - 8.) / 2.;
            self.canvas.rect(
                rx,
                by,
                btn_w,
                20.,
                10.,
                if self.hovered(rx, by, btn_w, 20.) {
                    0xff32343a
                } else {
                    0xff242529
                },
            );
            self.canvas
                .text("Cancel", rx, by, btn_w, 20., 9.5, false, WHITE, true);
            self.hits.push(Hit {
                x: rx,
                y: by,
                w: btn_w,
                h: 20.,
                action: Action::TodoCancel,
            });
            let sx = rx + btn_w + 8.;
            self.canvas.rect(
                sx,
                by,
                btn_w,
                20.,
                10.,
                if self.hovered(sx, by, btn_w, 20.) {
                    0xff3ce490
                } else {
                    GREEN
                },
            );
            self.canvas
                .text("Save", sx, by, btn_w, 20., 9.5, true, 0xff07180e, true);
            self.hits.push(Hit {
                x: sx,
                y: by,
                w: btn_w,
                h: 20.,
                action: Action::TodoSave,
            });
        } else if visible.is_empty() {
            self.canvas.text(
                "No tasks for this period",
                card_x + 15.,
                card_y + 18.,
                card_w - 30.,
                42.,
                11.,
                false,
                DIM,
                true,
            );
        } else {
            let rows = 3;
            let start = self.todo_scroll.min(visible.len().saturating_sub(rows));
            for (row, task) in visible.iter().skip(start).take(rows).enumerate() {
                let y = card_y + 6. + row as f32 * 23.;
                if task.completed_at.is_some() {
                    self.canvas
                        .rect(card_x + 6., y - 1., card_w - 12., 22., 10., 0xff12351f);
                }
                self.canvas.arc(
                    card_x + 12.,
                    y + 3.,
                    14.,
                    0.,
                    360.,
                    1.6,
                    if task.completed_at.is_some() {
                        GREEN
                    } else {
                        Self::todo_deadline_color(task)
                    },
                );
                if task.completed_at.is_some() {
                    self.canvas
                        .text("✓", card_x + 12., y + 0.5, 14., 16., 10., true, GREEN, true);
                }
                let title_x = card_x + 34.;
                let title_y = if task.start_minute.is_some() {
                    y - 2.
                } else {
                    y + 2.
                };
                self.canvas.text(
                    &task.title,
                    title_x,
                    title_y,
                    card_w - 50.,
                    16.,
                    10.5,
                    false,
                    WHITE,
                    false,
                );
                if task.completed_at.is_some() {
                    let progress = match self.todo_complete_anim {
                        Some((id, started)) if id == task.id => {
                            let t = (started.elapsed().as_secs_f32() / 0.26).clamp(0., 1.);
                            1. - (1. - t).powi(3)
                        }
                        _ => 1.,
                    };
                    let full_end = (title_x + self.canvas.measure_text(&task.title, 10.5, false))
                        .min(card_x + card_w - 18.);
                    if progress > 0.01 {
                        let strike_y = title_y + 8.;
                        self.canvas.line(
                            title_x,
                            strike_y,
                            title_x + (full_end - title_x) * progress,
                            strike_y,
                            1.2,
                            DIM,
                        );
                    }
                }
                if let Some(start) = task.start_minute {
                    let time = task
                        .end_minute
                        .map(|end| format!("{}–{}", todo_time(start), todo_time(end)))
                        .unwrap_or_else(|| todo_time(start));
                    self.canvas.text(
                        &time,
                        title_x,
                        y + 11.,
                        card_w - 50.,
                        12.,
                        8.,
                        false,
                        DIM,
                        false,
                    );
                }
                self.hits.push(Hit {
                    x: card_x + 7.,
                    y: y - 1.,
                    w: card_w - 28.,
                    h: 22.,
                    action: if self.todo_edit_mode {
                        Action::TodoEditTask(task.id)
                    } else {
                        Action::TodoToggle(task.id)
                    },
                });
                if self.todo_edit_mode {
                    let (dx, dy) = match self.todo_trash_hover {
                        Some((id, started)) if id == task.id => {
                            let t = started.elapsed().as_secs_f32();
                            ((t * 28.).sin() * 1.4, (t * 56.).cos() * 0.45)
                        }
                        _ => (0., 0.),
                    };
                    crate::icons::draw(
                        &self.canvas,
                        crate::icons::Icon::Trash,
                        card_x + card_w - 22. + dx,
                        y + 3. + dy,
                        13.,
                        RED,
                    );
                    self.hits.push(Hit {
                        x: card_x + card_w - 27.,
                        y: y - 1.,
                        w: 24.,
                        h: 22.,
                        action: Action::TodoDelete(task.id),
                    });
                }
            }
        }
    }
    unsafe fn calendar(&mut self, left: f32) {
        use chrono::Datelike;
        let now = chrono::Local::now();
        self.canvas.text(
            &now.format("%B %Y").to_string(),
            left + 22.4,
            55.,
            136.,
            22.,
            14.4,
            true,
            WHITE,
            false,
        );
        self.canvas.text(
            &now.format("%A, %d %b • %H:%M").to_string(),
            left + 22.4,
            80.,
            136.,
            15.,
            8.,
            false,
            DIM,
            false,
        );
        for offset in -1..=4 {
            let date = now.date_naive() + chrono::Duration::days(offset);
            let today = offset == 0;
            let x = left + 188. + (offset + 1) as f32 * 37.6;
            self.canvas.rect(
                x,
                45.,
                34.4,
                49.6,
                8.8,
                if today { GREEN } else { 0xff222226 },
            );
            self.canvas.text(
                &date.format("%a").to_string().to_uppercase(),
                x,
                51.,
                34.4,
                13.,
                8.,
                false,
                if today { 0xff000000 } else { DIM },
                true,
            );
            self.canvas.text(
                &date.day().to_string(),
                x,
                66.,
                34.4,
                22.,
                13.6,
                true,
                if today { 0xff000000 } else { WHITE },
                true,
            );
        }
    }
    unsafe fn widget_page(&self, left: f32) {
        self.draw_widget_slot(self.settings.widget.left, left + 26., 33., 188., 80.);
        self.draw_widget_slot(self.settings.widget.right, left + 222., 33., 188., 80.);
    }
    unsafe fn draw_widget_slot(&self, kind: WidgetKind, x: f32, y: f32, w: f32, h: f32) {
        let px = x + 12.;
        let pw = w - 24.;
        match kind {
            WidgetKind::Weather => {
                use chrono::Timelike;
                let now = chrono::Local::now();
                let hour = now.hour();
                let night = !(5..19).contains(&hour);
                let cond = if self.weather.condition.is_empty() {
                    "Updating…"
                } else {
                    self.weather.condition.as_str()
                };
                let bottom_glow = match cond {
                    "Snow" => {
                        if night {
                            0xff16294a
                        } else {
                            0xff234b78
                        }
                    }
                    "Storm" => {
                        if night {
                            0xff0f1833
                        } else {
                            0xff1a294d
                        }
                    }
                    "Rain" | "Showers" => {
                        if night {
                            0xff102042
                        } else {
                            0xff1c3666
                        }
                    }
                    "Cloudy" | "Fog" => match hour {
                        5..=9 => 0xff1c4478,
                        10..=15 => 0xff1b5294,
                        16..=18 => 0xff3a355e,
                        _ => 0xff102247,
                    },
                    _ => match hour {
                        5..=9 => 0xff28558a,
                        10..=15 => 0xff1d5ea8,
                        16..=18 => 0xff5c3322,
                        _ => 0xff0d1d42,
                    },
                };
                self.canvas
                    .gradient_rect(x, y, w, h, 14., 0xff090b0f, bottom_glow);
                let right_edge = x + w - 12.;
                let city = if self.weather.city.is_empty() {
                    "Locating…"
                } else {
                    self.weather.city.as_str()
                };
                self.canvas
                    .text(city, px, y + 8., pw - 40., 15., 11.5, true, WHITE, false);
                self.canvas.text(
                    cond,
                    px,
                    y + 23.,
                    pw - 40.,
                    13.,
                    9.5,
                    false,
                    0xffcbd5e1,
                    false,
                );
                crate::icons::weather_icon(
                    &self.canvas,
                    cond,
                    night,
                    right_edge - 34.,
                    y + 6.,
                    34.,
                );
                let temp = self
                    .weather
                    .temp_c
                    .map(|t| format!("{t}°"))
                    .unwrap_or_else(|| "--°".into());
                self.canvas
                    .text(&temp, px, y + 40., 84., 32., 27., true, WHITE, false);
                let aqi = self
                    .weather
                    .aqi
                    .map(|a| format!("AQI {a}"))
                    .unwrap_or_else(|| "AQI --".into());
                let aqi_color = match self.weather.aqi {
                    Some(a) if a <= 50 => 0xff4ade80,
                    Some(a) if a <= 100 => 0xfffbbf24,
                    Some(_) => 0xfff87171,
                    None => DIM,
                };
                let uv = self
                    .weather
                    .uv
                    .map(|u| format!("UV {:.0}", u.round()))
                    .unwrap_or_else(|| "UV --".into());
                let uv_color = match self.weather.uv {
                    Some(u) if u < 3. => 0xff4ade80,
                    Some(u) if u < 6. => 0xfffacc15,
                    Some(_) => 0xfffb923c,
                    None => DIM,
                };
                let col_w = self
                    .canvas
                    .measure_text(&aqi, 8.5, false)
                    .max(self.canvas.measure_text(&uv, 8.5, false))
                    .clamp(38., 66.);
                let text_x = right_edge - col_w;
                let dot_x = text_x - 8.;
                self.canvas.circle(dot_x, y + 49.5, 4.5, aqi_color);
                self.canvas.text(
                    &aqi,
                    text_x,
                    y + 46.,
                    col_w + 2.,
                    12.,
                    8.5,
                    false,
                    0xffe2e8f0,
                    false,
                );
                self.canvas.circle(dot_x, y + 62.5, 4.5, uv_color);
                self.canvas.text(
                    &uv,
                    text_x,
                    y + 59.,
                    col_w + 2.,
                    12.,
                    8.5,
                    false,
                    0xffe2e8f0,
                    false,
                );
            }
            WidgetKind::Calendar => {
                use chrono::Datelike;
                let today = chrono::Local::now().date_naive();
                let monday =
                    today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64);
                self.canvas
                    .text("THIS WEEK", px, y + 7., pw, 12., 8.5, false, DIM, false);
                let col_w = pw / 7.;
                let letters = ["M", "T", "W", "T", "F", "S", "S"];
                for (i, letter) in letters.iter().enumerate() {
                    let d = monday + chrono::Duration::days(i as i64);
                    let cx = px + i as f32 * col_w;
                    let is_today = d == today;
                    self.canvas
                        .text(letter, cx, y + 24., col_w, 13., 9., false, DIM, true);
                    if is_today {
                        let circle_d = 21.;
                        self.canvas.circle(
                            cx + (col_w - circle_d) / 2.,
                            y + 41.,
                            circle_d,
                            0xff2b7de9,
                        );
                    }
                    self.canvas.text(
                        &d.day().to_string(),
                        cx,
                        y + 41.,
                        col_w,
                        21.,
                        10.5,
                        is_today,
                        WHITE,
                        true,
                    );
                }
            }
            WidgetKind::Battery => {
                let p = power();
                let pct = if p.percent <= 100 { p.percent } else { 0 };
                let charging = p.ac == 1;
                self.canvas
                    .text("BATTERY", px, y + 7., pw, 12., 8.5, false, DIM, false);
                crate::icons::battery_ring(&self.canvas, px + 4., y + 26., 42., pct, charging);
                let tx = px + 58.;
                let tw = (pw - 58.).max(40.);
                self.canvas.text(
                    &format!("{pct}%"),
                    tx,
                    y + 22.,
                    tw,
                    24.,
                    19.,
                    true,
                    WHITE,
                    false,
                );
                self.canvas.text(
                    if charging { "Charging" } else { "On battery" },
                    tx,
                    y + 45.,
                    tw,
                    14.,
                    9.5,
                    false,
                    if charging { 0xff25d37e } else { DIM },
                    false,
                );
                self.canvas.text(
                    if charging {
                        "Plugged in"
                    } else {
                        "Battery power"
                    },
                    tx,
                    y + 58.,
                    tw,
                    12.,
                    8.5,
                    false,
                    DIM,
                    false,
                );
            }
            WidgetKind::Moon => {
                let moon = crate::model::current_moon();
                self.canvas
                    .text("MOON", px, y + 7., pw, 12., 8.5, false, DIM, false);
                crate::icons::moon_phase(&self.canvas, px + 4., y + 26., 42., moon.phase);
                let tx = px + 58.;
                let tw = (pw - 58.).max(40.);
                self.canvas
                    .text(moon.name, tx, y + 23., tw, 18., 12., true, WHITE, false);
                self.canvas.text(
                    &format!("{}% lit", moon.lit_percent),
                    tx,
                    y + 44.,
                    tw,
                    13.,
                    9.5,
                    false,
                    0xff9ad0ff,
                    false,
                );
                let sub = if moon.days_to_full == 0 {
                    "Full moon tonight".into()
                } else {
                    format!("Full moon in {}d", moon.days_to_full)
                };
                self.canvas
                    .text(&sub, tx, y + 58., tw, 12., 8.5, false, DIM, false);
            }
            WidgetKind::WorldClock => {
                self.canvas
                    .text("WORLD CLOCK", px, y + 7., pw, 12., 8.5, false, DIM, false);
                let local_offset = chrono::Local::now().offset().local_minus_utc() / 60;
                let utc_now = chrono::Utc::now();
                for (row, (zone, dot_color)) in [
                    (self.settings.widget.world_clock, 0xffffbd22),
                    (self.settings.widget.world_clock_second, 0xff7ecbff),
                ]
                .into_iter()
                .enumerate()
                {
                    let ry = y + 23. + row as f32 * 27.;
                    let diff_min = zone.offset_minutes() - local_offset;
                    let diff_label = if diff_min == 0 {
                        "Local".into()
                    } else {
                        let sign = if diff_min > 0 { "+" } else { "-" };
                        let abs = diff_min.abs();
                        if abs % 60 == 0 {
                            format!("{sign}{} h", abs / 60)
                        } else {
                            format!("{sign}{}h{}m", abs / 60, abs % 60)
                        }
                    };
                    self.canvas.circle(px, ry + 5., 5., dot_color);
                    self.canvas.text(
                        zone.label(),
                        px + 9.,
                        ry,
                        pw - 64.,
                        13.,
                        10.,
                        false,
                        WHITE,
                        false,
                    );
                    self.canvas.text(
                        &diff_label,
                        px + 9.,
                        ry + 12.,
                        pw - 64.,
                        11.,
                        8.5,
                        false,
                        DIM,
                        false,
                    );
                    self.canvas.text(
                        &zone.format_time(utc_now),
                        px + pw - 54.,
                        ry + 2.,
                        54.,
                        20.,
                        15.,
                        true,
                        WHITE,
                        true,
                    );
                }
            }
            WidgetKind::Countdown => {
                self.canvas
                    .text("COUNTDOWN", px, y + 7., pw, 12., 8.5, false, DIM, false);
                if let Some(date) = self.holiday.date {
                    let today = chrono::Local::now().date_naive();
                    let days = (date - today).num_days().max(0);
                    let count = format!("{days}");
                    self.canvas
                        .text(&count, px, y + 22., 52., 28., 23., true, WHITE, false);
                    self.canvas.text(
                        if days == 1 { "day" } else { "days" },
                        px + 54.,
                        y + 22.,
                        pw - 54.,
                        14.,
                        10.,
                        true,
                        WHITE,
                        false,
                    );
                    self.canvas.text(
                        &format!("to {}", self.holiday.name),
                        px + 54.,
                        y + 36.,
                        pw - 54.,
                        13.,
                        8.5,
                        false,
                        DIM,
                        false,
                    );
                    self.canvas.text(
                        &date.format("%a, %d %b %Y").to_string(),
                        px,
                        y + 56.,
                        pw,
                        13.,
                        8.5,
                        false,
                        DIM,
                        false,
                    );
                } else {
                    self.canvas.text(
                        "Checking holidays…",
                        px,
                        y + 34.,
                        pw,
                        18.,
                        10.,
                        false,
                        DIM,
                        false,
                    );
                }
            }
        }
    }
    unsafe fn handle(&mut self, event: Event) {
        if self.benchmark_step.is_some()
            && matches!(
                &event,
                Event::Media(_)
                    | Event::PlayerVolume(_)
                    | Event::Device(_)
                    | Event::Volume { .. }
                    | Event::Brightness(_)
            )
        {
            return;
        }
        match event {
            Event::PlayerVolume(state) => {
                if state.key != self.media.key || state.source != self.media.source {
                    return;
                }
                if self.player_volume_drag.is_some() {
                    if state.scope == self.player_volume.scope {
                        return;
                    }
                    self.player_volume_drag = None;
                    ReleaseCapture();
                }
                if self.player_volume.percent.is_none() {
                    self.player_volume_shown = if state.muted {
                        0.
                    } else {
                        state.percent.unwrap_or(0) as f32
                    };
                }
                self.player_volume = state;
            }
            Event::Media(m) => {
                if m.key != self.media.key || m.source != self.media.source {
                    {
                        self.player_volume = PlayerVolume::default();
                        self.player_volume_shown = 0.;
                        if self.player_volume_drag.take().is_some() {
                            ReleaseCapture();
                        }
                    }
                    let _ = self.runtime.player_audio.send(PlayerAudioCommand::Target {
                        source: m.source.clone(),
                        title: m.title.clone(),
                        key: m.key.clone(),
                    });
                }
                let new = m.key != self.media.key || m.video != self.media.video;
                if new {
                    self.lyric_scroll = None;
                    self.lines.clear();
                    self.lyric_status = LOOKING_UP.into();
                    if m.available {
                        self.lookup.start(m.clone(), self.sender.clone());
                    } else {
                        self.lookup.cancel();
                    }
                }
                self.media = m;
                if !self.media.available && self.tab == Tab::Lyrics {
                    self.switch_tab(Tab::Music);
                }
                self.sync_desktop();
            }
            Event::Lyrics {
                key,
                lines,
                label,
                status,
            } => {
                if key == self.media.key {
                    self.lyric_scroll = None;
                    self.lines = lines;
                    crate::lyrics::prepare_words(&mut self.lines, self.media.duration);
                    self.label = label;
                    self.lyric_status = status;
                    self.sync_desktop();
                }
            }
            Event::Volume {
                percent,
                muted,
                changed,
            } => {
                let previous = if self.muted { 0 } else { self.volume };
                crate::platform::flyouts::AUDIO_READY.store(true, Ordering::Relaxed);
                self.volume = percent;
                self.muted = muted;
                if changed && self.settings.hud.volume {
                    let target = if muted { 0 } else { percent };
                    if let Some(l) = self.level.as_mut().filter(|l| !l.brightness) {
                        l.percent = target;
                        l.until = Instant::now() + Duration::from_secs(2);
                    } else {
                        self.level = Some(Level {
                            brightness: false,
                            percent: target,
                            shown: previous as f32,
                            until: Instant::now() + Duration::from_secs(2),
                        });
                    }
                }
            }
            Event::Brightness(p) => {
                crate::platform::flyouts::BRIGHTNESS_READY.store(true, Ordering::Relaxed);
                let first = self.brightness < 0;
                let previous = self.brightness;
                self.brightness = p;
                if !first && self.settings.hud.brightness {
                    if let Some(level) = self.level.as_mut().filter(|l| l.brightness) {
                        level.percent = p.clamp(0, 100);
                        level.until = Instant::now() + Duration::from_secs(2);
                    } else {
                        self.level = Some(Level {
                            brightness: true,
                            percent: p.clamp(0, 100),
                            shown: previous.clamp(0, 100) as f32,
                            until: Instant::now() + Duration::from_secs(2),
                        });
                    }
                }
            }
            Event::Device(n) if self.settings.hud.bluetooth => {
                self.level = None;
                if self.notice.is_some() {
                    self.device_queue.push_back(n);
                } else {
                    self.notice = Some((n, Instant::now() + Duration::from_millis(4500)));
                }
            }
            Event::Device(_) => {}
            Event::Indicator { kind, text } => {
                if self.settings.hud.enabled(kind)
                    && !(kind == HudKind::CapsLock && self.todo_input.is_some())
                {
                    self.level = None;
                    self.info = Some((text, Instant::now() + Duration::from_secs(3)));
                }
            }
            Event::Files(files) if self.settings.shelf_enabled => {
                KillTimer(self.hwnd, TIMER_COLLAPSE);
                self.settings.add_files(files);
                self.shelf_view = ShelfView::Files;
                self.shelf_view_motion = None;
                self.drag_active = false;
                self.shelf_drop = Some(Instant::now());
                self.switch_tab(Tab::Shelf);
                self.expanded = true;
            }
            Event::Drag { x, y } if self.settings.shelf_enabled => {
                KillTimer(self.hwnd, TIMER_COLLAPSE);
                self.shelf_drop = None;
                let mut p = Point { x, y };
                ScreenToClient(self.hwnd, &mut p);
                self.drag_active = true;
                self.shelf_view = ShelfView::Files;
                self.shelf_view_motion = None;
                self.switch_tab(Tab::Shelf);
                self.expanded = true;
                self.mouse = self.layout_point(
                    self.canvas.pointer_x(p.x as f32 / self.scale),
                    p.y as f32 / self.scale,
                );
                self.shelf_drop_fraction =
                    ((self.mouse.0 - (617. - 436.) / 2.) / 436.).clamp(0., 1.);
            }
            Event::Files(_) | Event::Drag { .. } => {}
            Event::DragLeave => {
                self.drag_active = false;
                self.mouse = (-1., -1.);
                SetTimer(self.hwnd, TIMER_COLLAPSE, 700, null());
            }
            Event::ApplyUpdate => {
                self.settings.save();
                match self.runtime.updater.prepare_restart() {
                    Ok(true) => {
                        DestroyWindow(self.hwnd);
                    }
                    _ => {
                        self.update_status = Some((
                            "Update failed - Try again".into(),
                            Instant::now() + Duration::from_secs(15),
                        ));
                        crate::settings_ui::set_update_status(
                            self.settings_window,
                            Some("Update failed - Try again."),
                        );
                    }
                }
            }
            Event::Update(s) => {
                let seconds = if s.starts_with("Checking") || s.starts_with("Downloading") {
                    300
                } else {
                    15
                };
                crate::settings_ui::set_update_status(self.settings_window, Some(&s));
                self.update_status = Some((
                    if s.starts_with("Downloading") {
                        s
                    } else {
                        update_menu_label(&s).into()
                    },
                    Instant::now() + Duration::from_secs(seconds),
                ));
                return;
            }
            Event::Info(s) => {
                self.info = Some((s, Instant::now() + Duration::from_secs(8)));
            }
            Event::WidgetWeather(weather) => {
                self.weather = weather;
            }
            Event::WidgetHoliday(holiday) => {
                self.holiday = holiday;
            }
        }
        self.wake();
    }
    unsafe fn activate(&mut self, action: Action, x: f32) {
        if matches!(action, Action::Settings) {
            self.open_preferences();
            return;
        }
        // Consume disabled clicks before click-to-open mode can close the notch.
        if self.media_button_disabled(action) {
            return;
        }
        if !matches!(action, Action::Custom | Action::TimerToggle) {
            self.custom_input = None;
        }
        match action {
            Action::Settings => unreachable!(),
            Action::Desktop => {
                self.expanded = false;
                self.hover_seen = None;
                self.mouse = (-1., -1.);
                KillTimer(self.hwnd, TIMER_COLLAPSE);
                self.preference_command(crate::settings_ui::Command::DesktopEnabled, 0);
                return;
            }
            Action::PlayerVolume => {
                if let Some(hit) = self
                    .hits
                    .iter()
                    .find(|h| matches!(h.action, Action::PlayerVolume))
                    .copied()
                {
                    self.set_player_volume_at(hit, x);
                }
                return;
            }
            Action::PlayerMute => {
                if let Some(percent) = self.player_volume.percent {
                    let muted = !self.player_volume.muted && percent > 0;
                    self.player_volume.muted = muted;
                    let _ = self.runtime.player_audio.send(PlayerAudioCommand::Mute {
                        key: self.media.key.clone(),
                        muted,
                        scope: self.player_volume.scope,
                    });
                    self.wake();
                }
                return;
            }
            Action::Tab(tab) => {
                self.switch_tab(tab);
                self.expanded = true;
            }
            Action::Navigate(direction) => {
                self.navigate(direction);
                self.expanded = true;
            }
            Action::Previous => {
                let _ = self.runtime.media.send(MediaCommand::Previous);
            }
            Action::Toggle => {
                let _ = self.runtime.media.send(MediaCommand::Toggle);
            }
            Action::Next => {
                let _ = self.runtime.media.send(MediaCommand::Next);
            }
            Action::Roman => {
                self.roman = !self.roman;
                self.settings.romanized_lyrics = self.roman;
            }
            Action::Seek => {
                if let Some(h) = self.hits.iter().find(|h| matches!(h.action, Action::Seek)) {
                    let _ = self.runtime.media.send(MediaCommand::Seek(
                        ((x - h.x) / h.w).clamp(0., 1.) as f64 * self.media.duration,
                    ));
                }
            }
            Action::TimerToggle => {
                if let Some(input) = self.custom_input.as_deref().filter(|s| !s.is_empty()) {
                    if self.settings.timer.set_custom_duration(input) {
                        self.custom_input = None;
                        self.settings.timer.start();
                    }
                } else {
                    self.custom_input = None;
                    self.settings.timer.toggle();
                }
            }
            Action::Reset => self.settings.timer.reset(),
            Action::FocusRound(round) => self.select_timer_round(round as u32, false),
            Action::BreakRound(round) => self.select_timer_round(round as u32, true),
            Action::LongBreak => self.select_timer_long_break(),
            Action::Custom => {
                self.custom_input.get_or_insert_with(String::new);
                KillTimer(self.hwnd, TIMER_COLLAPSE);
                SetForegroundWindow(self.hwnd);
                SetFocus(self.hwnd);
            }
            Action::ShelfView(view) => {
                if view != self.shelf_view {
                    self.shelf_view_motion = Some(ShelfViewMotion {
                        outgoing: self.shelf_view,
                        started: Instant::now(),
                    });
                    self.shelf_view = view;
                    self.shelf_clear = None;
                    self.shelf_clear_hover = Default::default();
                }
            }
            Action::CopyClipboard(i) => {
                if let Some(entry) = self.clipboard.get(i) {
                    let _ = crate::platform::clipboard::write_text(self.hwnd, &entry.text);
                }
            }
            Action::Clear => {
                let empty = if self.shelf_view == ShelfView::Clipboard {
                    self.clipboard.is_empty()
                } else {
                    self.settings.shelf.is_empty()
                };
                if empty || self.shelf_clear.is_some() || self.drag_active {
                    return;
                }
                self.shelf_clear = Some(ShelfClear {
                    items: if self.shelf_view == ShelfView::Files {
                        self.settings
                            .shelf
                            .iter()
                            .skip(self.shelf_page * 5)
                            .take(5)
                            .cloned()
                            .collect()
                    } else {
                        vec![]
                    },
                    clips: if self.shelf_view == ShelfView::Clipboard {
                        self.clipboard
                            .iter()
                            .skip(self.clipboard_page * 4)
                            .take(4)
                            .cloned()
                            .collect()
                    } else {
                        vec![]
                    },
                    started: Instant::now(),
                });
                if self.shelf_view == ShelfView::Clipboard {
                    self.clipboard.clear();
                    self.clipboard_page = 0;
                } else {
                    self.settings.shelf.clear();
                    self.shelf_selected.clear();
                    self.shelf_anchor = None;
                    self.shelf_page = 0;
                }
                self.shelf_drop = None;
                self.shelf_fade = Default::default();
                KillTimer(self.hwnd, TIMER_COLLAPSE);
            }
            Action::ShelfSelect(i) => {
                let shift = (GetAsyncKeyState(0x10) as u16 & 0x8000) != 0;
                if shift && !self.settings.shelf.is_empty() {
                    let max_idx = self.settings.shelf.len() - 1;
                    let anchor = self.shelf_anchor.unwrap_or(i).min(max_idx);
                    let target = i.min(max_idx);
                    let (start, end) = if anchor <= target {
                        (anchor, target)
                    } else {
                        (target, anchor)
                    };
                    self.shelf_selected = self.settings.shelf[start..=end].to_vec();
                } else if let Some(path) = self.settings.shelf.get(i).cloned() {
                    if !remove_dragged_shelf_path(&mut self.shelf_selected, &path) {
                        self.shelf_selected.push(path);
                    }
                    self.shelf_anchor = Some(i);
                }
            }
            Action::Open(i) => {
                let Some(path) = self.settings.shelf.get(i).cloned() else {
                    return;
                };
                let ctrl = (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0;
                let shift = (GetAsyncKeyState(0x10) as u16 & 0x8000) != 0;
                if shift {
                    let anchor = self
                        .shelf_anchor
                        .unwrap_or(i)
                        .min(self.settings.shelf.len().saturating_sub(1));
                    let (start, end) = if anchor <= i {
                        (anchor, i)
                    } else {
                        (i, anchor)
                    };
                    self.shelf_selected = self.settings.shelf[start..=end].to_vec();
                } else if ctrl {
                    if !remove_dragged_shelf_path(&mut self.shelf_selected, &path) {
                        self.shelf_selected.push(path);
                    }
                    self.shelf_anchor = Some(i);
                } else {
                    open_file(&path);
                }
            }
            Action::Remove(i) => {
                if i < self.settings.shelf.len() {
                    let removed = self.settings.shelf.remove(i);
                    remove_dragged_shelf_path(&mut self.shelf_selected, &removed);
                }
            }
            Action::Dismiss => self.settings.timer.alert = false,
            Action::TimerNext => self.settings.timer.next(),
            Action::TodoAdd => {
                self.todo_edit_mode = false;
                self.todo_trash_hover = None;
                self.todo_input = Some(String::new());
                self.todo_time_input.clear();
                self.todo_focus_time = false;
                self.todo_daily = true;
                self.todo_edit_id = None;
                KillTimer(self.hwnd, TIMER_COLLAPSE);
                SetForegroundWindow(self.hwnd);
                SetFocus(self.hwnd);
            }
            Action::TodoEdit => {
                self.todo_edit_mode = !self.todo_edit_mode;
            }
            Action::TodoEditTask(id) => {
                if let Some(task) = self.settings.todo.tasks.iter().find(|task| task.id == id) {
                    self.todo_input = Some(task.title.clone());
                    self.todo_time_input = match (task.start_minute, task.end_minute) {
                        (Some(start), Some(end)) => format!(
                            "{:02}{:02}{:02}{:02}",
                            start / 60,
                            start % 60,
                            end / 60,
                            end % 60
                        ),
                        (Some(start), None) => format!("{:02}{:02}", start / 60, start % 60),
                        _ => String::new(),
                    };
                    self.todo_focus_time = false;
                    self.todo_daily = task.daily;
                    self.todo_edit_id = Some(id);
                    KillTimer(self.hwnd, TIMER_COLLAPSE);
                    SetForegroundWindow(self.hwnd);
                    SetFocus(self.hwnd);
                }
            }
            Action::TodoToggle(id) => {
                self.settings.todo.toggle(id);
                let completed = self
                    .settings
                    .todo
                    .tasks
                    .iter()
                    .find(|task| task.id == id)
                    .is_some_and(|task| task.completed_at.is_some());
                if completed {
                    self.todo_complete_anim = Some((id, Instant::now()));
                } else if self.todo_complete_anim.is_some_and(|(cur, _)| cur == id) {
                    self.todo_complete_anim = None;
                }
            }
            Action::TodoDelete(id) => {
                if self.todo_complete_anim.is_some_and(|(cur, _)| cur == id) {
                    self.todo_complete_anim = None;
                }
                self.settings.todo.delete(id);
            }
            Action::TodoFocusTitle => {
                self.todo_focus_time = false;
                SetFocus(self.hwnd);
            }
            Action::TodoFocusTime => {
                self.todo_focus_time = true;
                SetFocus(self.hwnd);
            }
            Action::TodoToggleDaily => self.todo_daily = !self.todo_daily,
            Action::TodoCancel => {
                self.todo_input = None;
                self.todo_time_input.clear();
                self.todo_focus_time = false;
                self.todo_edit_id = None;
            }
            Action::TodoSave => {
                self.save_todo_input();
            }
            Action::Mute => {
                if self.level.as_ref().map(|l| !l.brightness).unwrap_or(false) {
                    let _ = self.runtime.audio.send(AudioCommand::Mute);
                }
            }
            Action::Level => {
                let left = (617. - self.width) / 2.;
                let p = (((x - left - 60.) / 180.).clamp(0., 1.) * 100.).round() as i32;
                if self.level.as_ref().map(|l| l.brightness).unwrap_or(false) {
                    let _ = self.runtime.brightness.send(p);
                } else {
                    let _ = self.runtime.audio.send(AudioCommand::Set(p));
                }
            }
        }
        self.settings.save();
        self.wake();
    }
    unsafe fn set_game_hidden(&mut self, hidden: bool) {
        if hidden == self.game_hidden {
            return;
        }
        self.game_hidden = hidden;
        self.expanded = false;
        self.custom_input = None;
        self.mouse = (-1., -1.);
        self.hits.clear();
        self.page_motion = None;
        self.nav_fades = Default::default();
        self.navigation_scroll = Default::default();
        KillTimer(self.hwnd, TIMER_COLLAPSE);
        if hidden {
            if self.player_volume_drag.take().is_some() {
                ReleaseCapture();
            }
            self.frame_clock.active(false);
            self.animation = false;
            ShowWindow(self.hwnd, 0);
        } else {
            self.minimal = self.minimal_mode();
            self.target = self.target();
            (self.width, self.height) = self.target;
            self.transition = None;
            self.paint();
            ShowWindow(self.hwnd, 4);
            self.wake();
        }
    }
    unsafe fn sync_desktop(&mut self) {
        let floating = self.floating_style();
        let notch = crate::gpu::desktop::GlowNotch {
            center: self.x as f32 + 308.5 * self.scale,
            half_width: self.width * 0.5 * self.scale,
            bottom: self.floating_top_offset() as f32 + self.height * self.scale,
            radius: crate::visual_effects::notch_corner(self.height).min(self.width * 0.5)
                * self.scale,
            shoulder: if floating {
                0.
            } else {
                crate::visual_effects::notch_shoulder(self.height) * self.scale
            },
        };
        self.desktop.sync(
            self.hwnd,
            self.settings.desktop_lyrics,
            &self.media,
            &self.lines,
            self.roman,
            self.game_hidden,
            notch,
        );
        self.frame_clock.desktop(self.desktop.needs_frame);
    }
    unsafe fn tick(&mut self) {
        use chrono::Timelike;
        let now_dt = chrono::Local::now();
        let today = now_dt.date_naive();
        if self.settings.todo.completed_day != today {
            self.settings.todo.clean();
            self.settings.save();
        }
        self.todo_notified.retain(|&(_, d)| d == today);
        let now_minute = (now_dt.hour() * 60 + now_dt.minute()) as u16;
        let mut todo_reminder = None;
        for task in &self.settings.todo.tasks {
            if task.completed_at.is_none()
                && (task.date == today || task.daily)
                && task.start_minute == Some(now_minute)
                && !self
                    .todo_notified
                    .iter()
                    .any(|&(id, d)| id == task.id && d == today)
            {
                self.todo_notified.push((task.id, today));
                todo_reminder = Some(task.title.clone());
                break;
            }
        }
        let hidden = self.game_detector.foreground(self.hwnd);
        self.set_game_hidden(hidden);
        if self.diagnostics && self.last_report.elapsed() > Duration::from_secs(5) {
            self.last_report = Instant::now();
            let report = serde_json::json!({"audio_ready":crate::platform::flyouts::AUDIO_READY.load(Ordering::Relaxed),"brightness":self.brightness,"desktop_pinned":self.pinned,"minimal":self.minimal,"expanded":self.expanded,"shape":[self.width,self.height],"foreground":process_name(GetForegroundWindow()),"game_hidden":self.game_hidden,"media_available":self.media.available,"media_playing":self.media.playing,"player_volume":self.player_volume.percent,"player_muted":self.player_volume.muted,"player_volume_scope":format!("{:?}",self.player_volume.scope),"lyrics_lines":self.lines.len(),"uptime_seconds":self.start.elapsed().as_secs(),"shelf_items":self.settings.shelf.len(),"renderer":self.canvas.renderer(),"render_error":self.canvas.render_error()});
            let _ = std::fs::create_dir_all(data_dir());
            let _ = std::fs::write(data_dir().join("diagnostics.json"), report.to_string());
        }
        let mut repaint = false;
        if let Some(title) = todo_reminder {
            self.info = Some((
                format!("Todo · {title}"),
                Instant::now() + Duration::from_secs(5),
            ));
            if self.settings.reminder_sounds {
                play_notification_sound();
            }
            repaint = true;
        }
        let now = Instant::now();
        let mut pointer = Point::default();
        if self.settings.mascot && GetCursorPos(&mut pointer) != 0 {
            let sleeping = self.mouse_idle.sleeping((pointer.x, pointer.y), now);
            self.eyes_sleep.set(sleeping, now);
            self.eyes_bored.set(self.mouse_idle.bored(now), now);
            repaint |= self.mascot_animating(now);
            let gaze = self.cursor_gaze_target();
            repaint |= gaze.0.abs() > 0.001
                || gaze.1.abs() > 0.001
                || self.eye_gaze.0.abs() > 0.015
                || self.eye_gaze.1.abs() > 0.015;
        }
        if self
            .info
            .as_ref()
            .map(|(_, t)| Instant::now() > *t)
            .unwrap_or(false)
        {
            self.info = None;
            repaint = true;
        }
        if self.settings.timer.tick() {
            if self.settings.reminder_sounds {
                play_notification_sound();
            }
            self.custom_input = None;
            self.settings.save();
            repaint = true;
        }
        if self
            .notice
            .as_ref()
            .map(|(_, t)| Instant::now() > *t)
            .unwrap_or(false)
        {
            self.notice = self
                .device_queue
                .pop_front()
                .map(|n| (n, Instant::now() + Duration::from_millis(4500)));
            repaint = true;
        }
        if self
            .level
            .as_ref()
            .map(|l| Instant::now() > l.until)
            .unwrap_or(false)
        {
            self.level = None;
            repaint = true;
        }
        let was_browser = self.browser_active;
        let minimal = self.minimal_mode();
        repaint |= self.browser_active != was_browser;
        if self.browser_active && !was_browser && self.expanded && !self.drag_active {
            self.expanded = false;
            self.page_motion = None;
            repaint = true;
        }
        if minimal != self.minimal {
            if minimal && !self.drag_active {
                self.expanded = false;
                self.page_motion = None;
            }
            self.minimal = minimal;
            repaint = true;
        }
        let p = power();
        let key = format!(
            "{}|{}|{}|{}|{}",
            chrono::Local::now().format("%H:%M"),
            self.settings.timer.display(),
            self.mascot_animating(now),
            p.percent,
            p.ac
        );
        if key != self.clock_key {
            self.clock_key = key;
            repaint = true;
        }
        if p.ac != self.ac {
            self.ac = p.ac;
            if self.settings.hud.battery {
                self.info = Some((
                    if p.ac == 1 {
                        "Power connected"
                    } else {
                        "Power disconnected"
                    }
                    .into(),
                    Instant::now() + Duration::from_secs(3),
                ));
                repaint = true;
            }
        }
        if !self.pinned && self.pin_attempts < 10 {
            self.pin_attempts += 1;
            self.pinned = crate::platform::shell::pin(self.hwnd);
        }
        if !self.shelf_selected.is_empty()
            && self.todo_input.is_none()
            && self.custom_input.is_none()
            && (GetAsyncKeyState(0x1B) as u16 & 0x8000) != 0
        {
            self.shelf_selected.clear();
            self.shelf_anchor = None;
            repaint = true;
        }
        if self.tab == Tab::Lyrics
            && !self.minimal
            && !self.expanded
            && self.target() != self.target
        {
            repaint = true;
        }
        if repaint {
            self.wake();
        }
    }
    unsafe fn benchmark(&mut self) {
        let Some(step) = self.benchmark_step else {
            return;
        };
        if step == 2 {
            self.frame_times.clear();
            self.draw_times.clear();
        }
        if step >= 14 {
            let mut intervals = self.frame_times.clone();
            intervals.sort_by(f64::total_cmp);
            let mut draws = self.draw_times.clone();
            draws.sort_by(f64::total_cmp);
            let percentile = |v: &[f64], p: f64| {
                if v.is_empty() {
                    0.
                } else {
                    v[((v.len() - 1) as f64 * p).round() as usize]
                }
            };
            let median = percentile(&intervals, 0.5);
            let report = serde_json::json!({"renderer":self.canvas.renderer(),"render_error":self.canvas.render_error(),"frames":intervals.len(),"interval_median_ms":median,"interval_p95_ms":percentile(&intervals,0.95),"interval_p99_ms":percentile(&intervals,0.99),"interval_max_ms":intervals.last(),"intervals_over_1_5x_median":intervals.iter().filter(|v|**v>median*1.5).count(),"draw_p50_ms":percentile(&draws,0.5),"draw_p95_ms":percentile(&draws,0.95),"draw_p99_ms":percentile(&draws,0.99),"scope":"12 seconds after warmup; animated waveform, primary page transitions, Shelf gradient/ripple, proximity arrows, lyrics, expansion/collapse, visual volume flyout; no hardware volume writes"});
            let _ = std::fs::write(data_dir().join("frame-benchmark.json"), report.to_string());
            DestroyWindow(self.hwnd);
            return;
        }
        self.media = Media {
            title: "Kien Rust preview".into(),
            artist: "Local rendering benchmark".into(),
            available: true,
            playing: true,
            duration: 240.,
            position: 60.,
            key: "benchmark".into(),
            ..Media::default()
        };
        self.level = None;
        self.notice = None;
        self.info = None;
        self.minimal = false;
        self.expanded = true;
        self.mouse = (-1., -1.);
        match step % 7 {
            0 => {
                self.expanded = false;
            }
            1 => {
                self.switch_tab(Tab::Music);
                self.mouse = (505., 70.);
            }
            2 => {
                self.switch_tab(Tab::Timer);
                self.mouse = (112.5, 70.);
            }
            3 => {
                self.switch_tab(Tab::Shelf);
                self.mouse = (220., 85.);
                self.shelf_drop = Some(Instant::now());
                self.shelf_drop_fraction = 0.3;
            }
            4 => self.switch_tab(Tab::Music),
            5 => self.switch_tab(Tab::Lyrics),
            _ => {
                self.level = Some(Level {
                    brightness: false,
                    percent: 0,
                    shown: 85.,
                    until: Instant::now() + Duration::from_secs(2),
                })
            }
        }
        self.benchmark_step = Some(step + 1);
        self.wake();
    }
    unsafe fn frame(&mut self) {
        if !self.animation {
            return;
        }
        let now = Instant::now();
        self.reconcile_hover(now);
        self.update_lyric_scroll(now);
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        if self.diagnostics && self.frame_times.len() < 18000 {
            self.frame_times.push(dt as f64 * 1000.);
        }
        // Match duration at every refresh rate instead of applying a fixed step per frame.
        let level_blend = 1. - (-8.72 * dt.min(0.1)).exp();
        self.update_target();
        let mut moving = (self.tab == Tab::Lyrics
            && !self.minimal
            && self.lyric_scroll.as_ref().is_some_and(|m| m.active(now)))
            || self.update_effects(now)
            || self.notice.is_some()
            || self.settings.timer.alert
            || self
                .info
                .as_ref()
                .is_some_and(|(s, _)| s.starts_with("Power "));
        moving |= self.update_eye_gaze(dt);
        let volume_target = if self.player_volume.muted {
            0.
        } else {
            self.player_volume.percent.unwrap_or(0) as f32
        };
        let volume_diff = volume_target - self.player_volume_shown;
        if volume_diff.abs() > 0.1 {
            self.player_volume_shown += volume_diff * (1. - (-32. * dt.min(0.1)).exp());
            moving = true;
        } else {
            self.player_volume_shown = volume_target;
        }
        if self
            .page_motion
            .map(|m| m.pose(now).active)
            .unwrap_or(false)
        {
            moving = true;
        } else {
            self.page_motion = None;
        }
        let follow_notch = self.transition.is_some()
            && self.settings.desktop_lyrics.enabled
            && self.settings.desktop_lyrics.glow;
        if let Some(transition) = &self.transition {
            let (value, active) = transition.value(now);
            self.width = value.0;
            self.height = value.1;
            moving |= active;
            if !active {
                self.transition = None;
            }
        }
        if let Some(l) = &mut self.level {
            let diff = l.percent as f32 - l.shown;
            if diff.abs() > 0.15 {
                l.shown += diff * level_blend;
                moving = true;
            } else {
                l.shown = l.percent as f32;
            }
        }
        // The compact equalizer has no interactive motion. Keep transitions and
        // expanded lyrics on the compositor clock, independent of desktop rendering.
        let compact = !self.expanded
            && !moving
            && self.media.playing
            && self.tab != Tab::Lyrics
            && self.level.is_none()
            && self.notice.is_none()
            && !self.mascot_animating(now);
        if !compact
            || self
                .compact_frame
                .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(30))
        {
            self.paint();
            self.compact_frame = compact.then_some(now);
        }
        if follow_notch && !self.desktop.needs_frame {
            self.sync_desktop();
        }
        if self.diagnostics && self.draw_times.len() < 18000 {
            self.draw_times.push(now.elapsed().as_secs_f64() * 1000.);
        }
        let blink = self.mascot_animating(now);
        let media_animating = self.media.playing
            && (!self.minimal || self.expanded)
            && self.level.is_none()
            && self.notice.is_none();
        let timer_animating = self.settings.timer.phase == Phase::Running
            && (!self.minimal || self.expanded)
            && self.level.is_none()
            && self.notice.is_none();
        if self.game_hidden || (!moving && !media_animating && !timer_animating && !blink) {
            self.frame_clock.active(false);
            self.animation = false;
        } else {
            self.frame_clock.set_slow(
                !moving && !media_animating && !timer_animating && self.mascot_sleeping_only(now),
            );
        }
    }
    unsafe fn menu(&mut self) {
        const MF_CHECKED: u32 = 8;
        const MF_POPUP: u32 = 0x10;
        const MF_SEPARATOR: u32 = 0x800;
        let menu = CreatePopupMenu();
        let size_menu = CreatePopupMenu();
        for (id, label, percent) in [
            (15, "Auto", 0u16),
            (16, "100%", 100),
            (17, "115%", 115),
            (18, "130%", 130),
            (19, "150%", 150),
        ] {
            let flags = if self.settings.notch_size_percent == percent {
                MF_CHECKED
            } else {
                0
            };
            AppendMenuW(size_menu, flags, id, wide(label).as_ptr());
        }
        AppendMenuW(menu, 0, 1, wide("Settings...").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            menu,
            if self.settings.startup { MF_CHECKED } else { 0 },
            6,
            wide("Start with Windows").as_ptr(),
        );
        AppendMenuW(
            menu,
            if self.settings.mascot { MF_CHECKED } else { 0 },
            9,
            wide("Kien Mascot").as_ptr(),
        );
        AppendMenuW(
            menu,
            if self.settings.minimal_idle {
                MF_CHECKED
            } else {
                0
            },
            5,
            wide("Minimal notch").as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_POPUP,
            size_menu as usize,
            wide("Notch size").as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, 0, 2, wide("About Kien").as_ptr());
        AppendMenuW(menu, 0, 8, wide("Exit").as_ptr());
        let mut p = Point::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(self.hwnd);
        let id = TrackPopupMenu(menu, 0x100 | 2, p.x, p.y, 0, self.hwnd, null());
        DestroyMenu(menu);
        match id {
            1 => self.open_preferences(),
            2 => {
                match crate::settings_ui::open_about(
                    self.hwnd,
                    self.settings_window,
                    &self.settings,
                ) {
                    Ok(hwnd) => self.settings_window = hwnd,
                    Err(error) => error_dialog(&error),
                }
                self.expanded = false;
                self.bottom_nav_open = false;
                self.bottom_nav.set(false, Instant::now());
                self.wake();
            }
            9 => {
                self.settings.mascot = !self.settings.mascot;
                self.eyes_sleep = Default::default();
                self.eyes_bored = Default::default();
                self.mouse_idle = Default::default();
                self.settings.save();
                crate::settings_ui::sync(self.settings_window, &self.settings);
                self.wake();
            }
            5 => {
                self.settings.minimal_idle = !self.settings.minimal_idle;
                self.settings.save();
                crate::settings_ui::sync(self.settings_window, &self.settings);
                self.wake();
            }
            6 => {
                let value = !self.settings.startup;
                match crate::platform::shell::startup(value) {
                    Ok(()) => {
                        self.settings.startup = value;
                        self.settings.save();
                        crate::settings_ui::sync(self.settings_window, &self.settings);
                    }
                    Err(e) => error_dialog(&e.to_string()),
                }
            }
            15..=19 => {
                self.settings.notch_size_percent = match id {
                    16 => 100,
                    17 => 115,
                    18 => 130,
                    19 => 150,
                    _ => 0,
                };
                self.resize(GetDpiForSystem() as f32 / 96.);
                self.settings.save();
                crate::settings_ui::sync(self.settings_window, &self.settings);
                self.wake();
            }
            8 => {
                DestroyWindow(self.hwnd);
            }
            _ => {}
        }
    }
}
fn play_notification_sound() {
    use windows::Win32::Media::Audio::{
        PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT, SND_NOSTOP,
    };
    unsafe {
        let _ = PlaySoundW(
            windows::core::w!("SystemNotification"),
            windows::Win32::Foundation::HMODULE::default(),
            SND_ALIAS | SND_ASYNC | SND_NODEFAULT | SND_NOSTOP,
        );
    }
}
fn duration(seconds: f64) -> String {
    let s = seconds.max(0.) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
unsafe extern "system" fn foreground(_: Handle, _: u32, _: Hwnd, _: i32, _: i32, _: u32, _: u32) {
    PostMessageW(WINDOW.load(Ordering::Relaxed), WM_FOCUS_EVENT, 0, 0);
}
unsafe fn make_tray_icon(hwnd: Hwnd) -> NotifyIcon {
    let instance = GetModuleHandleW(null());
    let mut tray = NotifyIcon::default();
    tray.size = std::mem::size_of::<NotifyIcon>() as u32;
    tray.hwnd = hwnd;
    tray.id = 1;
    tray.flags = 1 | 2 | 4;
    tray.callback = WM_TRAY;
    tray.icon = LoadIconW(instance, 1 as _);
    let tip = wide(app_name());
    tray.tip[..tip.len()].copy_from_slice(&tip);
    tray
}
unsafe extern "system" fn proc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
    // Alt+F4 / window-close requests never quit this tray app. Handle these
    // before borrowing App so nested messages cannot fall through to Windows'
    // default close behavior, including on the hidden owner window.
    // Tray Exit and verified updater restarts call DestroyWindow directly.
    if msg == WM_CLOSE || (msg == WM_SYSCOMMAND && w & 0xfff0 == SC_CLOSE) {
        return 0;
    }
    // COM/menu calls can pump nested messages while App is borrowed. A skipped
    // frame must release its queue slot so the next refresh can try again.
    if msg == crate::frame_clock::WM_FRAME {
        crate::frame_clock::acknowledge();
    }
    if msg == WM_DESTROY {
        crate::platform::clipboard::stop(hwnd);
        PostQuitMessage(0);
        return 0;
    }
    if msg == WM_SHELF_DRAG {
        let paths = Box::from_raw(l as *mut Vec<String>);
        if crate::platform::drop::drag(&paths, hwnd) {
            let raw = Box::into_raw(paths);
            if PostMessageW(hwnd, WM_SHELF_DRAG_DONE, 0, raw as isize) == 0 {
                drop(Box::from_raw(raw));
            }
        }
        return 0;
    }
    if msg == WM_SHELF_DRAG_DONE {
        let pointer = GetWindowLongPtrW(hwnd, -21) as *mut std::cell::RefCell<App>;
        if pointer.is_null() {
            drop(Box::from_raw(l as *mut Vec<String>));
        } else if let Ok(mut app) = (*pointer).try_borrow_mut() {
            let paths = Box::from_raw(l as *mut Vec<String>);
            remove_dragged_shelf_paths(&mut app.shelf_selected, &paths);
            if remove_dragged_shelf_paths(&mut app.settings.shelf, &paths) {
                app.settings.save();
                app.wake();
            }
        } else if PostMessageW(hwnd, WM_SHELF_DRAG_DONE, 0, l) == 0 {
            drop(Box::from_raw(l as *mut Vec<String>));
        }
        return 0;
    }
    let pointer = GetWindowLongPtrW(hwnd, -21) as *mut std::cell::RefCell<App>;
    if pointer.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    let Ok(mut guard) = (*pointer).try_borrow_mut() else {
        return DefWindowProcW(hwnd, msg, w, l);
    };
    let app = &mut *guard;
    if msg == app.explorer_message {
        let tray = make_tray_icon(hwnd);
        Shell_NotifyIconW(0, &tray);
        app.pin_attempts = 0;
        app.pinned = false;
        app.tick();
        return 0;
    }
    match msg {
        crate::desktop_lyrics::PLAYER_MESSAGE => {
            use crate::desktop_lyrics::PlayerAction;
            match app.desktop.command(w, l, &app.media) {
                Some(PlayerAction::Media(command)) => {
                    let _ = app.runtime.media.send(command);
                }
                Some(PlayerAction::Exit) if app.settings.desktop_lyrics.enabled => {
                    app.preference_command(crate::settings_ui::Command::DesktopEnabled, 0);
                }
                _ => app.sync_desktop(),
            }
            0
        }
        crate::settings_ui::WM_SETTINGS => {
            if let Some(command) = crate::settings_ui::Command::parse(w) {
                app.preference_command(command, l);
            }
            0
        }
        crate::frame_clock::WM_FRAME => {
            let desktop = app.desktop.needs_frame;
            app.frame();
            if desktop {
                app.sync_desktop();
            }
            0
        }
        0x7e => {
            app.resize(GetDpiForSystem() as f32 / 96.);
            0
        }
        0x2e0 => {
            app.resize((w as u16) as f32 / 96.);
            0
        }
        0x21 => 3,
        0x102 => {
            if app.todo_input.is_some() {
                match w as u32 {
                    13 => {
                        app.save_todo_input();
                    }
                    27 => {
                        app.todo_input = None;
                        app.todo_time_input.clear();
                        app.todo_focus_time = false;
                        app.todo_edit_id = None;
                    }
                    9 => {
                        app.todo_focus_time = !app.todo_focus_time;
                    }
                    8 => {
                        if app.todo_focus_time {
                            app.todo_time_input.pop();
                        } else if let Some(input) = &mut app.todo_input {
                            input.pop();
                        }
                    }
                    value if value >= 32 => {
                        if let Some(ch) = char::from_u32(value) {
                            if app.todo_focus_time {
                                if valid_time_digit(&app.todo_time_input, ch) {
                                    app.todo_time_input.push(ch);
                                }
                            } else if let Some(input) = &mut app.todo_input {
                                if input.chars().count() < 96 {
                                    input.push(ch);
                                }
                            }
                        }
                    }
                    _ => {}
                }
                if app.todo_input.is_none() && app.mouse.0 < 0. {
                    SetTimer(hwnd, TIMER_COLLAPSE, 700, null());
                }
                app.wake();
                return 0;
            }
            if let Some(input) = &mut app.custom_input {
                match w as u32 {
                    13 => {
                        if input.is_empty() {
                            app.custom_input = None;
                        } else if app.settings.timer.set_custom_duration(input) {
                            app.custom_input = None;
                            app.settings.save();
                        }
                    }
                    27 => app.custom_input = None,
                    8 => {
                        input.pop();
                    }
                    48..=57 => {
                        if input.len() < 3 {
                            input.push(char::from_u32(w as u32).unwrap());
                        }
                    }
                    _ => {}
                }
                app.wake();
                if app.custom_input.is_none() && app.mouse.0 < 0. {
                    SetTimer(hwnd, TIMER_COLLAPSE, 700, null());
                }
            } else if w as u32 == 27 && !app.shelf_selected.is_empty() {
                app.shelf_selected.clear();
                app.shelf_anchor = None;
                app.wake();
            } else if w as u32 == 1
                && app.expanded
                && app.tab == Tab::Shelf
                && app.shelf_view == ShelfView::Files
                && !app.settings.shelf.is_empty()
            {
                app.shelf_selected = app.settings.shelf.clone();
                app.wake();
            }
            0
        }
        0x8 => {
            if app.custom_input.take().is_some() {
                app.wake();
                if app.mouse.0 < 0. {
                    SetTimer(hwnd, TIMER_COLLAPSE, 700, null());
                }
            }
            0
        }
        WM_UI_EVENT => {
            while let Ok(e) = app.rx.try_recv() {
                app.handle(e);
            }
            0
        }
        crate::platform::clipboard::WM_CLIPBOARDUPDATE => {
            if let Some(text) = crate::platform::clipboard::read_text() {
                record_clipboard(
                    &mut app.clipboard,
                    text,
                    Instant::now(),
                    app.settings.clipboard_text_limit,
                );
                app.clipboard_page = 0;
                if app.tab == Tab::Shelf && app.shelf_view == ShelfView::Clipboard {
                    app.wake();
                }
            }
            0
        }
        WM_FOCUS_EVENT => {
            SetTimer(hwnd, 4, 80, null());
            0
        }
        WM_TIMER => {
            match w {
                TIMER_CLOCK => {
                    app.reconcile_hover(Instant::now());
                    app.tick();
                    app.sync_desktop();
                }
                TIMER_ANIMATION => app.frame(),
                TIMER_COLLAPSE => {
                    KillTimer(hwnd, w);
                    if let Some(point) = app.pointer_over_notch() {
                        app.mouse = point;
                        app.track_pointer_leave();
                    } else if app.shelf_clear.is_some() {
                        SetTimer(hwnd, TIMER_COLLAPSE, 150, null());
                    } else if app.custom_input.is_none() && app.todo_input.is_none() {
                        app.expanded = false;
                        app.wake();
                    }
                }
                4 => {
                    KillTimer(hwnd, 4);
                    app.tick();
                }
                5 => {
                    KillTimer(hwnd, 5);
                    if let Some(directory) = app.capture_dir.take() {
                        app.capture_views(&directory);
                    }
                    DestroyWindow(hwnd);
                }
                6 => app.benchmark(),
                _ => {}
            }
            0
        }
        WM_MOUSEMOVE => {
            let was_browser = app.browser_active;
            app.browser_active = app.browser.current(hwnd);
            if app.browser_active != was_browser {
                app.wake();
            }
            if app.browser_active && !was_browser && app.expanded && !app.drag_active {
                app.expanded = false;
                app.page_motion = None;
                app.wake();
            }
            let (x, y) = app.layout_point(
                app.canvas.pointer_x((l as i16) as f32 / app.scale),
                ((l >> 16) as i16) as f32 / app.scale,
            );
            app.mouse = (x, y);
            app.hover_seen = Some(Instant::now());
            if let Some(hit) = app.player_volume_drag {
                KillTimer(hwnd, TIMER_COLLAPSE);
                app.set_player_volume_at(hit, x);
                return 0;
            }
            if let Some((sx, sy)) = app.last_pointer {
                if (x - sx).abs() + (y - sy).abs() > 7. && app.tab == Tab::Shelf {
                    if let Some(Action::Open(i)) = app
                        .hits
                        .iter()
                        .rev()
                        .find(|h| h.contains(sx, sy))
                        .map(|h| h.action)
                    {
                        let paths = shelf_drag_paths(&app.settings.shelf, &app.shelf_selected, i);
                        if !paths.is_empty() {
                            let paths = Box::new(paths);
                            app.last_pointer = None;
                            ReleaseCapture();
                            let raw = Box::into_raw(paths);
                            if PostMessageW(hwnd, WM_SHELF_DRAG, 0, raw as isize) == 0 {
                                drop(Box::from_raw(raw));
                            }
                            return 0;
                        }
                    }
                }
            }
            KillTimer(hwnd, TIMER_COLLAPSE);
            let mut track = TrackMouse {
                size: std::mem::size_of::<TrackMouse>() as u32,
                flags: 2,
                hwnd,
                hover_time: 0,
            };
            TrackMouseEvent(&mut track);
            if !app.expanded
                && !app
                    .transition
                    .as_ref()
                    .is_some_and(|motion| !motion.growing)
                && !click_to_open(app.settings.appearance.open_mode, app.browser_active)
                && app.level.is_none()
                && app.notice.is_none()
                && app.info.is_none()
                && !app.settings.timer.alert
            {
                app.expanded = true;
                app.wake();
            } else if app.expanded || app.settings.timer.alert {
                app.wake();
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(point) = app.pointer_over_notch() {
                app.mouse = point;
                app.track_pointer_leave();
                KillTimer(hwnd, TIMER_COLLAPSE);
                app.wake();
                return 0;
            }
            app.mouse = (-1., -1.);
            app.navigation_scroll = Default::default();
            if app.player_volume_drag.is_none() && app.todo_input.is_none() {
                SetTimer(hwnd, TIMER_COLLAPSE, HOVER_GRACE_MS, null());
            }
            app.wake();
            0
        }
        0x215 => {
            if app.player_volume_drag.take().is_some() {
                let _ = app.runtime.player_audio.send(PlayerAudioCommand::Refresh {
                    key: app.media.key.clone(),
                });
            }
            app.last_pointer = None;
            app.settings_press = None;
            app.wake();
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = app.layout_point(
                app.canvas.pointer_x((l as i16) as f32 / app.scale),
                ((l >> 16) as i16) as f32 / app.scale,
            );
            // Remember the visible gear even if the dock moves between down and up.
            app.settings_press = app
                .hits
                .iter()
                .rev()
                .find(|h| h.contains(x, y))
                .filter(|h| matches!(h.action, Action::Settings))
                .map(|_| (x, y));
            if let Some(hit) = app
                .hits
                .iter()
                .rev()
                .find(|h| h.contains(x, y))
                .filter(|h| matches!(h.action, Action::PlayerVolume))
                .copied()
            {
                app.player_volume_drag = Some(hit);
                app.last_pointer = None;
                KillTimer(hwnd, TIMER_COLLAPSE);
                SetCapture(hwnd);
                app.set_player_volume_at(hit, x);
                return 0;
            }
            app.last_pointer = Some((x, y));
            SetCapture(hwnd);
            0
        }
        WM_LBUTTONUP => {
            let gear = app.settings_press.take();
            ReleaseCapture();
            let physical_x = app.canvas.pointer_x((l as i16) as f32 / app.scale);
            let physical_y = ((l >> 16) as i16) as f32 / app.scale;
            let (x, y) = app.layout_point(physical_x, physical_y);
            if let Some(hit) = app.player_volume_drag.take() {
                app.last_pointer = None;
                app.set_player_volume_at(hit, x);
                let _ = app.runtime.player_audio.send(PlayerAudioCommand::Refresh {
                    key: app.media.key.clone(),
                });
                if !app.notch_contains(physical_x, physical_y) {
                    SetTimer(hwnd, TIMER_COLLAPSE, 700, null());
                }
                return 0;
            }
            if app.expanded
                && gear.is_some_and(|(a, b)| (x - a).abs() <= 12. && (y - b).abs() <= 12.)
            {
                app.last_pointer = None;
                app.open_preferences();
                return 0;
            }
            if let Some((sx, sy)) = app.last_pointer.take() {
                if (x - sx).abs() > 40. && (y - sy).abs() < 40. {
                    app.swipe_at(if x < sx { 1 } else { -1 }, (sx, sy));
                    app.wake();
                    return 0;
                }
            }
            if app.level.is_some() || app.settings.timer.alert {
                if let Some(action) = app
                    .hits
                    .iter()
                    .rev()
                    .find(|h| h.contains(x, y))
                    .map(|h| h.action)
                {
                    app.activate(action, x);
                }
            } else if !app.expanded {
                app.expanded = true;
                app.level = None;
                app.notice = None;
                app.wake();
            } else if let Some(action) = app
                .hits
                .iter()
                .rev()
                .find(|h| h.contains(x, y))
                .map(|h| h.action)
            {
                app.activate(action, x);
            } else if app.tab == Tab::Shelf
                && app.shelf_view == ShelfView::Files
                && !app.shelf_selected.is_empty()
            {
                app.shelf_selected.clear();
                app.shelf_anchor = None;
                app.wake();
            } else if click_to_open(app.settings.appearance.open_mode, app.browser_active) {
                app.expanded = false;
                app.wake();
            }
            0
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let was_browser = app.browser_active;
            app.browser_active = app.browser.current(hwnd);
            if app.browser_active != was_browser {
                app.wake();
            }
            let delta = ((w >> 16) as i16) as i32;
            let Some(point) = app.pointer_over_notch() else {
                return 0;
            };
            if app.tab == Tab::Todo && app.expanded && msg == WM_MOUSEWHEEL {
                let (card_x, card_w, card_y, card_h) =
                    ((617. - app.width) / 2. + 202., 199., 34., 78.);
                if point.0 >= card_x
                    && point.0 < card_x + card_w
                    && point.1 >= card_y
                    && point.1 < card_y + card_h
                {
                    app.todo_scroll = app
                        .todo_scroll
                        .saturating_add_signed(if delta < 0 { 1 } else { -1 })
                        .min(app.settings.todo.tasks.len().saturating_sub(3));
                    app.wake();
                    return 0;
                }
            }
            if delta != 0
                && (app.expanded
                    || !click_to_open(app.settings.appearance.open_mode, app.browser_active))
                && matches!(
                    app.tab,
                    Tab::Music | Tab::Timer | Tab::Shelf | Tab::Todo | Tab::Widget
                )
                && app.level.is_none()
                && app.notice.is_none()
                && app.info.is_none()
                && !app.settings.timer.alert
                && app.custom_input.is_none()
                && app.player_volume_drag.is_none()
                && app.shelf_clear.is_none()
            {
                let opening = !app.expanded;
                app.expanded = true;
                let point = if opening {
                    app.layout_point(point.0, point.1)
                } else {
                    point
                };
                app.mouse = point;
                KillTimer(hwnd, TIMER_COLLAPSE);
                app.track_pointer_leave();
                if let Some(direction) =
                    app.navigation_scroll
                        .feed(delta, msg == WM_MOUSEHWHEEL, Instant::now())
                {
                    app.swipe_at(direction, point);
                    app.wake();
                } else if opening {
                    app.wake();
                }
            }
            0
        }
        WM_RBUTTONUP | 0x7b => 0,
        WM_TRAY => {
            if l as u32 == WM_RBUTTONUP {
                app.menu();
            } else if l as u32 == WM_LBUTTONUP {
                app.expanded = !app.expanded;
                app.wake();
            }
            0
        }
        WM_NCHITTEST => {
            let mut p = Point {
                x: (l as i16) as i32,
                y: ((l >> 16) as i16) as i32,
            };
            ScreenToClient(hwnd, &mut p);
            let x = app.canvas.pointer_x(p.x as f32 / app.scale);
            let y = p.y as f32 / app.scale;
            if app.notch_contains(x, y) {
                1
            } else {
                -1
            }
        }
        WM_DROPFILES => {
            let files = files_from_drop(w as isize);
            DragFinish(w as isize);
            if app.settings.shelf_enabled {
                app.settings.add_files(files);
                app.switch_tab(Tab::Shelf);
                app.expanded = true;
                app.wake();
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
pub fn run() -> Result<(), String> {
    unsafe {
        OleInitialize(null());
        SetProcessDpiAwarenessContext(-4);
        #[cfg(not(feature = "production"))]
        if std::env::args().any(|a| a == "--capture-desktop-lyrics") {
            let result = crate::desktop_lyrics::capture();
            OleUninitialize();
            return result;
        }
        let mutex = CreateMutexW(null(), 0, wide(mutex_name()).as_ptr());
        if GetLastError() == 183 {
            if mutex != 0 {
                CloseHandle(mutex);
            }
            return Ok(());
        }
        let instance = GetModuleHandleW(null());
        let class = wide("KienRustPrototypeWindow");
        let wc = WndClass {
            style: 8,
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
        let demo_timer =
            !cfg!(feature = "production") && std::env::args().any(|arg| arg == "--demo-timer");
        let mut settings = Settings::load();
        if demo_timer {
            settings.timer.select(TimerKind::Focus, 25);
        }
        let dpi = GetDpiForSystem() as f32 / 96.;
        let screen = GetSystemMetrics(0);
        let display = ((screen as f32 / dpi / 1536.).min(GetSystemMetrics(1) as f32 / dpi / 864.))
            .clamp(0.8, 1.35);
        let scale = settings.notch_scale(dpi, display);
        let width = (617. * scale).ceil() as i32;
        let height = (210. * scale).ceil() as i32;
        let x = (screen - width) / 2;
        let owner = CreateWindowExW(
            0x80,
            class.as_ptr(),
            wide("Kien Rust owner").as_ptr(),
            0x80000000,
            0,
            0,
            0,
            0,
            0,
            0,
            instance,
            null(),
        );
        // Opt-in local QA: expose the overlay as a selectable app window.
        // Normal and production launches keep the owned, taskbar-free window.
        let inspect_ui =
            !cfg!(feature = "production") && std::env::args().any(|a| a == "--inspect-ui");
        let hwnd = CreateWindowExW(
            0x200000 | 0x8 | if inspect_ui { 0x40000 } else { 0 },
            class.as_ptr(),
            wide(app_name()).as_ptr(),
            0x80000000,
            x,
            0,
            width,
            height,
            if inspect_ui { 0 } else { owner },
            0,
            instance,
            null(),
        );
        if hwnd == 0 {
            return Err(format!("Native window creation failed: {}", GetLastError()));
        }
        let no = 1i32;
        DwmSetWindowAttribute(hwnd, 3, &no as *const _ as _, 4);
        let mut canvas = Canvas::new(width, height, scale)?;
        if let Err(error) = canvas.attach_gpu(hwnd, scale) {
            let _ = std::fs::create_dir_all(data_dir());
            let _ = std::fs::write(data_dir().join("render-error.txt"), error);
            SetWindowLongPtrW(hwnd, -20, 0x80000 | 0x8);
        }
        let (tx, rx) = mpsc::channel();
        let sender = UiSender {
            tx,
            window: Arc::new(AtomicIsize::new(hwnd)),
        };
        let runtime = Runtime::start(
            sender.clone(),
            settings.auto_update,
            settings.widget_enabled,
        );
        let roman = settings.romanized_lyrics;
        let idle_presence =
            crate::visual_effects::Presence::settled(compact_is_idle(false, settings.timer.phase));
        let mascot_presence = crate::visual_effects::Presence::settled(settings.mascot);
        let timer_presence =
            crate::visual_effects::Presence::settled(settings.timer.phase == Phase::Running);
        let todo_ring_motion = TodoRingMotion::settled(settings.todo.ring_progress());
        let app = Box::new(App {
            hwnd,
            canvas,
            scale,
            x,
            settings,
            media: Media::default(),
            desktop: Default::default(),
            runtime,
            rx,
            sender,
            lookup: Lookup::new(),
            lines: vec![],
            roman,
            label: String::new(),
            lyric_status: "Play music to view lyrics".into(),
            lyric_scroll: None,
            tab: if demo_timer { Tab::Timer } else { Tab::Music },
            expanded: demo_timer,
            browser: Browser::new(),
            browser_active: false,
            game_detector: Default::default(),
            game_hidden: false,
            minimal: false,
            width: 170.,
            height: 32.,
            target: (170., 32.),
            transition: None,
            page_motion: None,
            nav_fades: Default::default(),
            bottom_nav: crate::visual_effects::Presence::settled(false),
            bottom_nav_fades: Default::default(),
            music_mode_fades: Default::default(),
            bottom_nav_open: false,
            settings_window: 0,
            navigation_scroll: Default::default(),
            completion_fades: Default::default(),
            shelf_fade: Default::default(),
            shelf_drop: None,
            shelf_drop_fraction: 0.5,
            shelf_clear: None,
            shelf_clear_hover: Default::default(),
            drag_active: false,
            hover_seen: None,
            hits: vec![],
            mouse: (-1., -1.),
            last_pointer: None,
            settings_press: None,
            mouse_idle: Default::default(),
            eyes_sleep: Default::default(),
            eyes_bored: Default::default(),
            eye_gaze: (0., 0.),
            idle_presence,
            mascot_presence,
            wave_presence: crate::visual_effects::Presence::settled(false),
            timer_presence,
            timer_round_motion: None,
            shelf_page: 0,
            shelf_selected: vec![],
            shelf_anchor: None,
            shelf_view: ShelfView::Files,
            shelf_view_motion: None,
            clipboard: vec![],
            clipboard_page: 0,
            level: None,
            volume: 0,
            muted: false,
            player_volume: PlayerVolume::default(),
            player_volume_shown: 0.,
            player_volume_drag: None,
            brightness: -1,
            notice: None,
            device_queue: Default::default(),
            info: None,
            update_status: None,
            start: Instant::now(),
            completion_started: None,
            clock_key: String::new(),
            pin_attempts: 0,
            pinned: false,
            ac: power().ac,
            animation: false,
            frame_clock: crate::frame_clock::FrameClock::new(hwnd),
            last_frame: Instant::now(),
            compact_frame: None,
            frame_times: vec![],
            draw_times: vec![],
            custom_input: None,
            todo_input: None,
            todo_time_input: String::new(),
            todo_focus_time: false,
            todo_daily: true,
            todo_edit_id: None,
            todo_edit_mode: false,
            todo_trash_hover: None,
            todo_complete_anim: None,
            todo_ring_motion,
            todo_notified: vec![],
            todo_date: chrono::Local::now().date_naive(),
            todo_scroll: 0,
            weather: WeatherData::default(),
            holiday: HolidayData::default(),
            diagnostics: std::env::args().any(|a| a == "--diagnostics" || a == "--benchmark"),
            last_report: Instant::now() - Duration::from_secs(60),
            explorer_message: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            capture_dir: None,
            benchmark_step: None,
            benchmark_saved_timer: None,
        });
        let app_cell = Box::new(std::cell::RefCell::new(*app));
        let mut app = app_cell.borrow_mut();
        let _hooks =
            crate::platform::flyouts::Hooks::new(app.runtime.audio.clone(), app.sender.clone());
        SetWindowLongPtrW(
            hwnd,
            -21,
            &*app_cell as *const std::cell::RefCell<App> as isize,
        );
        WINDOW.store(hwnd, Ordering::Release);
        crate::platform::clipboard::listen(hwnd);
        let _drop_target = crate::platform::drop::register(hwnd, app.sender.clone()).ok();
        let tray = make_tray_icon(hwnd);
        Shell_NotifyIconW(0, &tray);
        let hook = SetWinEventHook(3, 3, 0, Some(foreground), 0, 0, 2);
        SetTimer(hwnd, TIMER_CLOCK, 250, null());
        app.reconcile_pages();
        app.reconcile_hud();
        ShowWindow(hwnd, 4);
        app.tick();
        app.wake();
        let args: Vec<_> = std::env::args().collect();
        if !cfg!(feature = "production") {
            if let Some(i) = args.iter().position(|a| a == "--capture-appearance") {
                let directory = args
                    .get(i + 1)
                    .map(std::path::PathBuf::from)
                    .unwrap_or("captures-appearance".into());
                app.capture_appearance(&directory);
                DestroyWindow(hwnd);
            }
            if let Some(i) = args.iter().position(|a| a == "--capture-hud") {
                let directory = args
                    .get(i + 1)
                    .map(std::path::PathBuf::from)
                    .unwrap_or("captures-hud".into());
                app.capture_hud(&directory);
                DestroyWindow(hwnd);
            }
            if let Some(i) = args.iter().position(|a| a == "--capture-sizes") {
                let directory = args
                    .get(i + 1)
                    .map(std::path::PathBuf::from)
                    .unwrap_or("captures-sizes".into());
                app.capture_size_changes(&directory);
                DestroyWindow(hwnd);
            }
        }
        if args.iter().any(|a| a == "--settings") {
            app.open_preferences();
        }
        if !args
            .iter()
            .any(|a| a.starts_with("--capture") || a == "--benchmark")
        {
            let startup_enabled = app.settings.startup;
            std::thread::spawn(move || {
                if let Err(error) = crate::platform::shell::startup(startup_enabled) {
                    let _ = std::fs::write(data_dir().join("startup-error.txt"), error.to_string());
                }
            });
            app.settings.save();
        }

        if args.iter().any(|a| a == "--benchmark") {
            app.benchmark_saved_timer = Some(app.settings.timer.clone());
            app.settings.timer = Timer::default();
            app.benchmark_step = Some(0);
            app.benchmark();
            SetTimer(hwnd, 6, 1000, null());
        }
        if let Some(i) = args.iter().position(|a| a == "--capture-live") {
            app.capture_dir = Some(
                args.get(i + 1)
                    .map(std::path::PathBuf::from)
                    .unwrap_or("captures".into()),
            );
            SetTimer(hwnd, 5, 3000, null());
        }
        if args.iter().any(|a| a == "--open") {
            app.expanded = true;
            app.wake();
        }
        if !cfg!(feature = "production") {
            if let Some(i) = args.iter().position(|a| a == "--capture-todo") {
                let directory = args
                    .get(i + 1)
                    .map(std::path::PathBuf::from)
                    .unwrap_or("captures-todo".into());
                let _ = std::fs::create_dir_all(&directory);
                let saved = app.settings.clone();
                let today = chrono::Local::now().date_naive();
                app.settings.todo = Todo::default();
                app.settings.status_ring = true;
                app.settings.ring_mode = Some(RingMode::Todo);
                app.settings
                    .todo
                    .add("Plan the sprint".into(), today, Some(540), Some(600));
                app.settings
                    .todo
                    .add("Team call".into(), today, Some(810), Some(840));
                app.settings
                    .todo
                    .add("Water the plants".into(), today, None, None);
                app.settings.todo.toggle(1);
                app.todo_ring_motion = TodoRingMotion::settled(app.settings.todo.ring_progress());
                app.tab = Tab::Todo;
                app.expanded = true;
                app.todo_date = today;
                (app.width, app.height) = app.target();
                app.canvas.capture_next(&directory.join("Todo.png"));
                app.paint();
                app.canvas.save(&directory.join("Todo.png"));
                app.settings = saved;
                DestroyWindow(hwnd);
            }
        }
        if !cfg!(feature = "production") && args.iter().any(|a| a == "--capture-lyrics") {
            let directory = std::env::current_dir().unwrap().join("captures-lyrics");
            std::fs::create_dir_all(&directory).unwrap();
            app.game_hidden = false;
            app.expanded = true;
            app.tab = Tab::Lyrics;
            app.width = 545.;
            app.height = 135.;
            app.media.title = "After the Rain".into();
            app.media.artist = "Kien".into();
            app.media.duration = 180.;
            app.media.position = 12.3;
            app.media.playing = false;
            app.media.available = true;
            app.lines = [
                ("The city wakes", 5.),
                ("We follow silver clouds", 10.),
                ("Across the morning sky", 14.),
            ]
            .into_iter()
            .map(|(text, at)| Line {
                text: text.into(),
                at,
                ..Default::default()
            })
            .collect();
            crate::lyrics::prepare_words(&mut app.lines, 180.);
            let saved = app.settings.lyric_mode;
            for mode in [
                LyricMode::Static,
                LyricMode::Lines,
                LyricMode::BigWords,
                LyricMode::Lens,
            ] {
                app.settings.lyric_mode = mode;
                app.media.position = 12.3;
                let path = directory.join(format!("{mode:?}.png"));
                app.canvas.capture_next(&path);
                app.paint();
                assert!(!app
                    .hits
                    .iter()
                    .any(|hit| matches!(hit.action, Action::Desktop)));
                app.canvas.save(&path);
                if matches!(mode, LyricMode::Lens | LyricMode::BigWords) {
                    for (label, time) in [("Slide", 12.015), ("Next", 14.4)] {
                        app.media.position = time;
                        let path = directory.join(format!("{mode:?}-{label}.png"));
                        app.canvas.capture_next(&path);
                        app.paint();
                        app.canvas.save(&path);
                    }
                }
            }
            app.settings.lyric_mode = saved;
            app.tab = Tab::Music;
            app.width = 436.;
            app.mouse = ((617. - app.width) / 2. + 63., 105.);
            let saved_desktop = app.settings.desktop_lyrics.enabled;
            let saved_video = app.media.video;
            let hover = app.mouse;
            for (label, video, enabled, hovered) in [
                ("Off", false, false, false),
                ("On", false, true, false),
                ("Audio", false, false, true),
                ("OnHover", false, true, true),
                ("Video", true, true, true),
            ] {
                app.media.video = video;
                app.settings.desktop_lyrics.enabled = enabled;
                app.mouse = if hovered { hover } else { (-1., -1.) };
                app.update_effects(Instant::now() - Duration::from_millis(200));
                let path = directory.join(format!("Desktop-{label}.png"));
                app.canvas.capture_next(&path);
                app.paint();
                assert!(app
                    .hits
                    .iter()
                    .any(|hit| matches!(hit.action, Action::Desktop)));
                app.canvas.save(&path);
                if video {
                    assert!(app
                        .hits
                        .iter()
                        .any(|hit| matches!(hit.action, Action::Desktop)
                            && hit.contains(app.mouse.0, app.mouse.1)));
                    let enabled = app.settings.desktop_lyrics.enabled;
                    app.activate(Action::Desktop, 0.);
                    assert!(app.expanded && app.settings.desktop_lyrics.enabled == enabled);
                }
            }
            app.media.video = false;
            app.mouse = (hover.0 - 24., hover.1);
            app.update_effects(Instant::now() - Duration::from_millis(200));
            let path = directory.join("Lyrics-Hover.png");
            app.canvas.capture_next(&path);
            app.paint();
            app.canvas.save(&path);
            app.media.available = false;
            // Keep the cursor over Lyrics as the session disappears.
            assert!(app
                .hits
                .iter()
                .any(|hit| matches!(hit.action, Action::Tab(Tab::Lyrics))
                    && hit.contains(app.mouse.0, app.mouse.1)));
            app.activate(Action::Tab(Tab::Lyrics), 0.);
            assert!(app.expanded && app.tab == Tab::Music);
            app.update_effects(Instant::now() - Duration::from_millis(200));
            let path = directory.join("Desktop-Idle.png");
            app.canvas.capture_next(&path);
            app.paint();
            app.canvas.save(&path);
            assert_eq!(app.music_mode_fades[0].value(Instant::now()), 0.);
            app.media.available = true;
            app.activate(Action::Tab(Tab::Lyrics), 0.);
            assert!(app.tab == Tab::Lyrics);
            app.media.video = saved_video;
            app.settings.desktop_lyrics.enabled = saved_desktop;
            DestroyWindow(hwnd);
        }
        if let Some(i) = args.iter().position(|a| a == "--capture") {
            let directory = args
                .get(i + 1)
                .map(std::path::PathBuf::from)
                .unwrap_or("captures".into());
            let _ = std::fs::create_dir_all(&directory);
            app.expanded = true;
            for tab in [
                Tab::Music,
                Tab::Timer,
                Tab::Shelf,
                Tab::Todo,
                Tab::Calendar,
                Tab::Lyrics,
            ] {
                app.tab = tab;
                let (w, h) = app.target();
                app.width = w;
                app.height = h;
                app.canvas
                    .capture_next(&directory.join(format!("{tab:?}.png")));
                app.paint();
                app.canvas.save(&directory.join(format!("{tab:?}.png")));
            }
            DestroyWindow(hwnd);
        }
        drop(app);
        let mut message = Msg::default();
        while GetMessageW(&mut message, 0, 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        if hook != 0 {
            UnhookWinEvent(hook);
        }
        let _ = windows::Win32::System::Ole::RevokeDragDrop(windows::Win32::Foundation::HWND(
            hwnd as _,
        ));
        Shell_NotifyIconW(2, &tray);
        SetWindowLongPtrW(hwnd, -21, 0);
        {
            let mut app = app_cell.borrow_mut();
            if let Some(timer) = app.benchmark_saved_timer.take() {
                app.settings.timer = timer;
            }
            app.settings.save();
        }
        drop(app_cell);
        if owner != 0 {
            DestroyWindow(owner);
        }
        if mutex != 0 {
            CloseHandle(mutex);
        }
        OleUninitialize();
        Ok(())
    }
}
#[cfg(test)]
mod animation_tests {
    #[test]
    fn playback_hover_recovers_from_missed_leave_and_resets_on_return() {
        let start = std::time::Instant::now();
        let mut seen = start;
        let at = |ms| start + std::time::Duration::from_millis(ms);
        for ms in (0..700).step_by(16) {
            assert!(!super::hover_expired(&mut seen, at(ms), false));
        }
        assert!(!super::hover_expired(&mut seen, at(699), true));
        assert!(!super::hover_expired(&mut seen, at(1100), false));
        assert!(super::hover_expired(&mut seen, at(1399), false));
    }

    use super::*;

    #[test]
    fn task_editor_accepts_optional_time_ranges_and_rejects_invalid_times() {
        assert_eq!(
            todo_input_parts("Plan sprint | 09:00-10:00"),
            Some(("Plan sprint".into(), Some(540), Some(600)))
        );
        assert_eq!(
            todo_input_parts("Water the plants"),
            Some(("Water the plants".into(), None, None))
        );
        assert_eq!(
            todo_input_parts("Team call | 13:30"),
            Some(("Team call".into(), Some(810), None))
        );
        assert_eq!(todo_input_parts("Team call | 25:00"), None);
        assert_eq!(todo_input_parts("Team call | 14:00-13:00"), None);
    }

    #[test]
    fn mascot_has_priority_over_the_optional_battery_indicator() {
        assert_eq!(leading_indicator(true, true), LeadingIndicator::Mascot);
        assert_eq!(leading_indicator(true, false), LeadingIndicator::Mascot);
        assert_eq!(leading_indicator(false, true), LeadingIndicator::Battery);
        assert_eq!(leading_indicator(false, false), LeadingIndicator::Hidden);
    }

    #[test]
    fn cursor_tracking_moves_to_the_indicator_during_playback() {
        let (idle, idle_radius, _) = eye_tracking_layout(false, true, 170., 32.);
        let (playing, playing_radius, _) = eye_tracking_layout(false, false, 170., 32.);
        assert_eq!(idle, (308.5, 19.6));
        assert_eq!(playing, (244.5, 16.));
        assert_eq!(idle_radius, 190.);
        assert_eq!(playing_radius, 190.);
    }

    #[test]
    fn clipboard_history_deduplicates_and_bounds_entries() {
        let mut entries = vec![];
        let now = Instant::now();
        record_clipboard(&mut entries, "   ".into(), now, 4);
        assert!(entries.is_empty());
        for i in 0..25 {
            record_clipboard(&mut entries, format!("text {i}"), now, 4);
        }
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].text, "text 24");
        record_clipboard(&mut entries, "text 22".into(), now, 4);
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].text, "text 22");
    }

    #[test]
    fn completed_drag_removes_only_the_matching_shelf_reference() {
        let mut items = vec!["C:\\One.txt".into(), "C:\\Two.txt".into()];
        assert!(remove_dragged_shelf_path(&mut items, "c:\\one.TXT"));
        assert_eq!(items, vec!["C:\\Two.txt"]);
        assert!(!remove_dragged_shelf_path(&mut items, "C:\\Other.txt"));
    }

    #[test]
    fn browser_requires_click_but_opens_with_selected_style() {
        use super::*;
        let mut appearance = AppearanceSettings {
            style: NotchStyle::Floating,
            ..AppearanceSettings::default()
        };
        assert!(click_to_open(OpenMode::Hover, true));
        assert!(click_to_open(OpenMode::Click, true));
        assert!(!click_to_open(OpenMode::Hover, false));
        assert!(click_to_open(OpenMode::Click, false));
        assert!(floating_in_context(&appearance, false, false));
        assert!(!floating_in_context(&appearance, true, false));
        assert!(floating_in_context(&appearance, true, true));
        appearance.style = NotchStyle::Classic;
        assert!(!floating_in_context(&appearance, false, true));
        assert!(!floating_in_context(&appearance, true, true));
    }
    #[test]
    fn floating_content_and_input_share_the_same_scale() {
        use super::{content_point, FLOATING_CONTENT_SCALE};
        let center = (308.5, 67.5);
        for (x, y) in [(125., 42.), (245., 81.), (467., 102.), (308.5, 125.)] {
            let visible = (
                center.0 + (x - center.0) * FLOATING_CONTENT_SCALE,
                center.1 + (y - center.1) * FLOATING_CONTENT_SCALE,
            );
            let mapped = content_point(visible, FLOATING_CONTENT_SCALE, center.1);
            assert!((mapped.0 - x).abs() < 0.001);
            assert!((mapped.1 - y).abs() < 0.001);
        }
    }
    #[test]
    fn gear_accepts_first_click_during_reveal() {
        use super::{dock_hit, Action};
        assert!(dock_hit(380., None, 0.).is_none());
        for t in [0.1, 0.35, 0.55, 1.] {
            let gear = dock_hit(380., None, t).unwrap();
            assert!(matches!(gear.action, Action::Settings));
            assert!(gear.contains(395., 130. + 5. * (1. - t)));
            assert!(!gear.contains(372., 130.));
        }
    }
    #[test]
    fn bottom_nav_starts_at_dots_then_keeps_settings_reachable_during_expansion() {
        use super::bottom_nav_hover;
        assert!(bottom_nav_hover(true, (308.5, 125.), 135., 0.));
        assert!(!bottom_nav_hover(true, (380.5, 125.), 135., 0.));
        assert!(bottom_nav_hover(true, (362.5, 130.), 149., 0.2));
        assert!(!bottom_nav_hover(true, (308.5, 100.), 159., 1.));
        assert!(!bottom_nav_hover(false, (308.5, 125.), 135., 1.));
    }
    #[test]
    fn lyrics_show_previous_current_next_and_never_a_fourth_entry() {
        use super::lyric_visible_range;
        assert_eq!(lyric_visible_range(3., 7), 2..5);
        assert_eq!(lyric_visible_range(0., 7), 0..2);
        assert_eq!(lyric_visible_range(6., 7), 5..7);
        assert_eq!(lyric_visible_range(0., 1), 0..1);
        assert_eq!(lyric_visible_range(0., 0), 0..0);
        for step in 0..=600 {
            let position = step as f32 / 100.;
            let range = lyric_visible_range(position, 7);
            assert!(range.len() <= 3);
            assert!(range.end <= 7);
        }
    }
    #[test]
    fn player_volume_drag_uses_track_endpoints_and_clamps_outside() {
        use super::*;
        let hit = Hit {
            x: 10.,
            y: 0.,
            w: 80.,
            h: 24.,
            action: Action::PlayerVolume,
        };
        assert_eq!(player_percent_at(hit, -100.), 0);
        assert_eq!(player_percent_at(hit, 14.), 0);
        assert_eq!(player_percent_at(hit, 50.), 50);
        assert_eq!(player_percent_at(hit, 86.), 100);
        assert_eq!(player_percent_at(hit, 1000.), 100);
    }
    #[test]
    fn scroll_navigates_once_per_gesture_and_accepts_precision_deltas() {
        let now = Instant::now();
        let mut wheel = WheelNavigation::default();
        for i in 0..119 {
            assert_eq!(wheel.feed(-1, false, now + Duration::from_millis(i)), None);
        }
        assert_eq!(
            wheel.feed(-1, false, now + Duration::from_millis(119)),
            Some(1)
        );
        for i in 120..400 {
            assert_eq!(wheel.feed(-10, false, now + Duration::from_millis(i)), None);
        }
        assert_eq!(
            wheel.feed(120, false, now + Duration::from_millis(1240)),
            Some(-1)
        );
        assert_eq!(
            wheel.feed(120, true, now + Duration::from_millis(1500)),
            Some(1)
        );
        assert_eq!(
            wheel.feed(-120, true, now + Duration::from_millis(1760)),
            Some(-1)
        );
        assert_eq!(wheel.feed(0, true, now + Duration::from_millis(2020)), None);
    }
    #[test]
    fn continuous_momentum_cannot_hold_navigation_locked_without_mouse_movement() {
        let now = Instant::now();
        let mut wheel = WheelNavigation::default();
        let mut fired = Vec::new();
        for i in 0..2000 {
            if let Some(direction) = wheel.feed(-1, false, now + Duration::from_millis(i)) {
                assert_eq!(direction, 1);
                fired.push(i);
            }
        }
        assert!(fired.len() >= 3);
        assert!(fired.windows(2).all(|times| times[1] - times[0] >= 450));
        assert_eq!(
            wheel.feed(120, false, now + Duration::from_millis(2500)),
            Some(-1)
        );
    }
    #[test]
    fn shelf_dropzone_routes_only_overflow_files_inside_its_rounded_bounds() {
        let left = 90.5;
        let middle = (left + 218., 72.);
        for count in [0, 1, 5] {
            assert!(!swipe_pages_shelf(Tab::Shelf, count, left, middle));
        }
        for count in [6, 10, 11, 100] {
            assert!(swipe_pages_shelf(Tab::Shelf, count, left, middle));
        }
        for point in [
            (left + 22., 62.),
            (left + 414., 62.),
            (left + 218., 18.),
            (left + 218., 120.),
            (left + 48., 32.7),
        ] {
            assert!(!swipe_pages_shelf(Tab::Shelf, 6, left, point));
        }
        assert!(!swipe_pages_shelf(Tab::Music, 6, left, middle));
        assert!(!swipe_pages_shelf(Tab::Timer, 6, left, middle));
    }
    #[test]
    fn shelf_file_pages_clamp_without_wrapping_into_notch_navigation() {
        assert_eq!(shelf_page_after(0, 6, 1), 1);
        assert_eq!(shelf_page_after(1, 6, 1), 1);
        assert_eq!(shelf_page_after(0, 6, -1), 0);
        assert_eq!(shelf_page_after(1, 6, -1), 0);
        assert_eq!(shelf_page_after(1, 11, 1), 2);
        assert_eq!(shelf_page_after(2, 11, 1), 2);
        assert_eq!(shelf_page_after(2, 5, 1), 0);
        assert_eq!(shelf_page_after(0, 0, 1), 0);
    }
    #[test]
    fn diagonal_swipes_do_not_cancel_the_dominant_axis_or_skip_pages() {
        let now = Instant::now();
        let mut wheel = WheelNavigation::default();
        for i in 0..5 {
            assert_eq!(
                wheel.feed(20, true, now + Duration::from_millis(i * 20)),
                None
            );
            assert_eq!(
                wheel.feed(2, false, now + Duration::from_millis(i * 20 + 1)),
                None
            );
        }
        assert_eq!(
            wheel.feed(20, true, now + Duration::from_millis(100)),
            Some(1)
        );
        assert_eq!(
            wheel.feed(120, false, now + Duration::from_millis(101)),
            None
        );
        let mut tab = Tab::Music;
        tab = adjacent_tab(tab, 1, &Settings::default());
        assert_eq!(tab, Tab::Timer);
        assert_eq!(adjacent_tab(Tab::Shelf, 1, &Settings::default()), Tab::Todo);
    }
    #[test]
    fn navigation_reveals_only_the_available_nearby_edge() {
        let left = 90.5;
        let w = 436.;
        assert_eq!(
            nearby_arrows(Tab::Music, true, (left + 22., 62.), left, w),
            [true, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Shelf, true, (left + w - 22., 62.), left, w),
            [false, true]
        );
        assert_eq!(
            nearby_arrows(Tab::Music, true, (left + 5., 70.), left, w),
            [false, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Music, true, (left + w - 22., 70.), left, w),
            [false, true]
        );
        assert_eq!(
            nearby_arrows(Tab::Timer, true, (left + 22., 70.), left, w),
            [true, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Timer, true, (left + 5., 70.), left, w),
            [false, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Timer, true, (left + 40., 70.), left, w),
            [false, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Timer, true, (left + w - 5., 70.), left, w),
            [false, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Timer, true, (left + 22., 95.), left, w),
            [false, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Timer, true, (left + w / 2., 70.), left, w),
            [false, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Shelf, true, (left + w - 5., 70.), left, w),
            [false, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Timer, true, (left + 5., 10.), left, w),
            [false, false]
        );
        assert_eq!(
            nearby_arrows(Tab::Timer, false, (left + 5., 70.), left, w),
            [false, false]
        );
    }
    #[test]
    fn navigation_wraps_both_ends_with_the_correct_slide_direction() {
        for (from, next, previous) in [
            (Tab::Music, Tab::Timer, Tab::Todo),
            (Tab::Timer, Tab::Shelf, Tab::Music),
            (Tab::Shelf, Tab::Todo, Tab::Timer),
            (Tab::Todo, Tab::Music, Tab::Shelf),
        ] {
            assert_eq!(adjacent_tab(from, 1, &Settings::default()), next);
            assert_eq!(adjacent_tab(from, -1, &Settings::default()), previous);
            assert_eq!(page_direction(from, next, &Settings::default()), 1.);
            assert_eq!(page_direction(from, previous, &Settings::default()), -1.);
        }
    }
    #[test]
    fn reordered_pages_drive_swipe_and_bottom_navigation() {
        let mut settings = Settings::default();
        settings.move_page(3, 0);
        assert_eq!(adjacent_tab(Tab::Shelf, 1, &settings), Tab::Music);
        assert_eq!(adjacent_tab(Tab::Shelf, -1, &settings), Tab::Todo);
        assert_eq!(page_direction(Tab::Shelf, Tab::Music, &settings), 1.);
        assert_eq!(
            bottom_nav_items(&settings)
                .iter()
                .filter_map(|(_, tab)| *tab)
                .collect::<Vec<_>>(),
            settings.notch_tabs()
        );
    }
    #[test]
    fn page_toggles_filter_navigation_and_keep_settings_accessible_in_all_combinations() {
        for mask in 0..8 {
            let settings = Settings {
                music_enabled: mask & 1 != 0,
                pomodoro_enabled: mask & 2 != 0,
                shelf_enabled: mask & 4 != 0,
                todo_enabled: false,
                widget_enabled: false,
                ..Settings::default()
            };
            let tabs = settings.notch_tabs();
            let nav = bottom_nav_items(&settings);
            assert_eq!(nav.last(), Some(&(5, None)));
            assert_eq!(nav.len(), tabs.len() + 1);
            assert_eq!(
                nav.iter().filter_map(|(_, tab)| *tab).collect::<Vec<_>>(),
                tabs
            );
            assert_eq!(settings.page_enabled(Tab::Lyrics), settings.music_enabled);
            for &tab in &tabs {
                let next = adjacent_tab(tab, 1, &settings);
                assert!(tabs.contains(&next));
                assert_eq!(adjacent_tab(next, -1, &settings), tab);
                let mut current = tab;
                for _ in 0..tabs.len() {
                    current = adjacent_tab(current, 1, &settings);
                }
                assert_eq!(current, tab);
            }
            if tabs.is_empty() {
                assert_eq!(adjacent_tab(Tab::Music, -1, &settings), Tab::Music);
                assert_eq!(nav, vec![(5, None)]);
            } else if !settings.music_enabled {
                assert!(tabs.contains(&adjacent_tab(Tab::Lyrics, 1, &settings)));
            }
        }
    }
    #[test]
    fn page_icons_can_hide_without_losing_settings_or_swipe_navigation() {
        let mut settings = Settings::default();
        settings.appearance.page_icons = false;
        assert_eq!(bottom_nav_items(&settings), vec![(5, None)]);
        assert_eq!(adjacent_tab(Tab::Music, 1, &settings), Tab::Timer);
        assert_eq!(settings.notch_tabs().len(), 4);
    }
    #[test]
    fn minimal_idle_stays_independent_of_the_browser_preference_and_active_media() {
        let mut settings = Settings::default();
        assert!(!minimal_notch(&settings, false, false, Phase::Idle));
        assert!(minimal_notch(&settings, true, true, Phase::Running));
        settings.minimal_view = false;
        settings.minimal_idle = true;
        assert!(minimal_notch(&settings, false, false, Phase::Idle));
        assert!(minimal_notch(&settings, false, false, Phase::Paused));
        assert!(!minimal_notch(&settings, false, true, Phase::Idle));
        assert!(!minimal_notch(&settings, true, false, Phase::Running));
    }
    #[test]
    fn idle_eyes_require_no_playback_and_no_running_timer() {
        for phase in [Phase::Idle, Phase::Paused, Phase::Completed] {
            assert!(compact_is_idle(false, phase));
            assert!(!compact_is_idle(true, phase));
        }
        assert!(!compact_is_idle(false, Phase::Running));
    }
    #[test]
    fn page_motion_has_timed_fade_and_reversible_slide() {
        let started = Instant::now();
        let m = PageMotion {
            outgoing: Tab::Music,
            started,
            direction: 1.,
            speed: 1.,
        };
        let initial = m.pose(started);
        assert_eq!(initial.opacity, 0.);
        assert_eq!(initial.out_opacity, 1.);
        assert_eq!(initial.x, 12.);
        let middle = m.pose(started + Duration::from_millis(180));
        assert_eq!(middle.out_opacity, 0.);
        assert!(middle.opacity > 0.9 && middle.active);
        let end = m.pose(started + Duration::from_millis(351));
        assert_eq!(end.opacity, 1.);
        assert_eq!(end.x, 0.);
        assert_eq!(end.y, 0.);
        assert_eq!(end.scale, 1.);
        assert!(!end.active);
        let backwards = PageMotion {
            direction: -1.,
            ..m
        };
        assert_eq!(backwards.pose(started).x, -12.);
        let fast = PageMotion { speed: 1.6, ..m };
        assert!(!fast.pose(started + Duration::from_millis(220)).active);
        assert!(m.pose(started + Duration::from_millis(220)).active);
    }
    #[test]
    fn focus_round_motion_moves_forward_back_and_retargets_without_a_jump() {
        let start = Instant::now();
        let forward = TimerRoundMotion {
            from_progress: 0.,
            to_progress: 2.,
            from_index: 0.,
            to_index: 2.,
            started: start,
            speed: 1.,
        };
        assert_eq!(forward.value(start), (0., 0., true));
        let mid = start + Duration::from_millis(190);
        let (progress, index, active) = forward.value(mid);
        assert!(active && progress > 0. && progress < 2.);
        assert_eq!(progress, index);
        assert_eq!(
            forward.value(start + Duration::from_millis(380)),
            (2., 2., false)
        );
        let backward = TimerRoundMotion {
            from_progress: progress,
            to_progress: 0.,
            from_index: index,
            to_index: 0.,
            started: mid,
            speed: 1.,
        };
        assert_eq!(backward.value(mid), (progress, index, true));
        let (receding, _, _) = backward.value(mid + Duration::from_millis(190));
        assert!(receding < progress && receding > 0.);
        assert_eq!(
            backward.value(mid + Duration::from_millis(380)),
            (0., 0., false)
        );
    }
    #[test]
    fn todo_ring_motion_animates_to_next_stage_and_retargets_smoothly() {
        let start = Instant::now();
        let mut motion = TodoRingMotion::settled(0.2);
        assert!(!motion.active(start));
        assert_eq!(motion.value(start), 0.2);
        motion.set(0.4, start, false);
        assert!(motion.active(start));
        assert!(motion.pulse(start).is_some());
        let mid = start + Duration::from_millis(180);
        let mid_val = motion.value(mid);
        assert!(mid_val > 0.2 && mid_val < 0.4);
        motion.set(0.6, mid, false);
        assert!((motion.value(mid) - mid_val).abs() < 0.001);
        let done = mid + Duration::from_millis(600);
        assert!((motion.value(done) - 0.6).abs() < 0.001);
        assert!(!motion.active(done));
        motion.set(0.4, done, true);
        assert!(motion.pulse(done).is_none());
        let back = done + Duration::from_millis(100);
        assert!(motion.value(back) < 0.6 && motion.value(back) > 0.4);
        assert!((motion.value(done + Duration::from_millis(300)) - 0.4).abs() < 0.001);
    }
    #[test]
    fn focus_four_fills_break_three_and_long_break_fills_focus_four() {
        assert_eq!(focus_bar_fill(3., 2), 1.);
        assert_eq!(break_bar_fill(3., 2), 1.);
        assert_eq!(focus_bar_fill(3., 3), 0.);
        assert_eq!(focus_bar_fill(3.5, 3), 1.);
        assert_eq!(focus_bar_fill(3.25, 3), 0.5);
        assert_eq!(break_bar_fill(3.5, 2), 1.);
        assert_eq!(break_bar_fill(2.5, 2), 0.);
        assert_eq!(377.5 - (214. + 3. * 43.5 + 29.), 4.);
    }
    #[test]
    fn pomodoro_ring_gradient_rotates_without_changing_its_fill() {
        let first = rotating_ring_mix(0, POMODORO_RING_SEGMENTS, 0.);
        let quarter_turn =
            rotating_ring_mix(POMODORO_RING_SEGMENTS / 4, POMODORO_RING_SEGMENTS, 0.25);
        assert!((first - quarter_turn).abs() < 0.0001);
        assert!(first < 0.01);
        assert!(rotating_ring_mix(0, POMODORO_RING_SEGMENTS, 0.5) > 0.99);
    }
    #[test]
    fn pomodoro_pulse_spreads_without_becoming_opaque() {
        let (small, dim) = pomodoro_pulse(0.);
        let (large, bright) = pomodoro_pulse(1.5);
        assert!(large > small);
        assert!(large <= BATTERY_DIAMETER);
        assert!(bright > dim && bright <= 1.);
        assert_eq!(pomodoro_pulse(3.), (small, dim));
    }
    #[test]
    fn interrupting_expansion_preserves_visible_geometry() {
        let started = Instant::now();
        let opening = Transition {
            from: (170., 32.),
            to: (436., 135.),
            started,
            duration: 0.38,
            growing: true,
        };
        let interrupted = started + Duration::from_millis(120);
        let visible = opening.value(interrupted).0;
        let closing = Transition {
            from: visible,
            to: (170., 32.),
            started: interrupted,
            duration: 0.30,
            growing: false,
        };
        assert_eq!(closing.value(interrupted).0, visible);
        assert_eq!(
            closing.value(interrupted + Duration::from_millis(310)),
            ((170., 32.), false)
        );
    }
    #[test]
    fn duration_does_not_depend_on_refresh_rate() {
        let started = Instant::now();
        let opening = Transition {
            from: (170., 32.),
            to: (436., 135.),
            started,
            duration: 0.38,
            growing: true,
        };
        for hz in [60., 120., 144.] {
            let mut finished = None;
            for frame in 0..100 {
                let time = frame as f64 / hz;
                let (geometry, active) = opening.value(started + Duration::from_secs_f64(time));
                if !active {
                    assert_eq!(geometry, (436., 135.));
                    finished = Some(time);
                    break;
                }
            }
            let elapsed = finished.unwrap();
            assert!(elapsed >= 0.38 && elapsed <= 0.38 + 1. / hz + 0.0001);
        }
    }
    #[test]
    fn shelf_multi_select_drags_and_removes_all_selected_items() {
        let mut shelf = vec![
            "C:\\a.txt".to_string(),
            "C:\\b.txt".to_string(),
            "C:\\c.txt".to_string(),
        ];
        let selected = vec!["c:\\c.txt".to_string(), "C:\\a.txt".to_string()];
        // Dragging a selected item drags all selected items in Shelf order.
        let dragged = shelf_drag_paths(&shelf, &selected, 2);
        assert_eq!(dragged, vec!["C:\\a.txt", "C:\\c.txt"]);
        // Dragging an unselected item drags only that single item.
        assert_eq!(shelf_drag_paths(&shelf, &selected, 1), vec!["C:\\b.txt"]);
        assert!(remove_dragged_shelf_paths(&mut shelf, &dragged));
        assert_eq!(shelf, vec!["C:\\b.txt"]);
    }
}

const LOOKING_UP: &str = "Finding synced lyrics…";
