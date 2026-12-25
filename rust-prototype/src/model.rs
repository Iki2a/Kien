use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Instant};

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}
pub fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(
        if cfg!(feature = "production") {
            "KienNative"
        } else {
            "KienRustPrototype"
        },
    )
}
pub fn app_name() -> &'static str {
    if cfg!(feature = "production") {
        "Kien"
    } else {
        "Kien Rust prototype"
    }
}
pub fn mutex_name() -> &'static str {
    if cfg!(feature = "production") {
        "Local\\NotchLiteV2-8CB67E3A"
    } else {
        "Local\\KienRustPrototype"
    }
}
pub fn legacy_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("NotchLiteV2")
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Running,
    Paused,
    Completed,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub enum TimerKind {
    #[default]
    Focus,
    Break,
    Custom,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Timer {
    pub phase: Phase,
    pub kind: TimerKind,
    pub minutes: u32,
    pub focus_minutes: u32,
    pub short_break_minutes: u32,
    pub long_break_minutes: u32,
    pub remaining_seconds: f64,
    pub deadline_ms: Option<i64>,
    pub alert: bool,
    pub completed_focus_sessions: u32,
}
impl Default for Timer {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            kind: TimerKind::Focus,
            minutes: 25,
            focus_minutes: 25,
            short_break_minutes: 5,
            long_break_minutes: 15,
            remaining_seconds: 1500.,
            deadline_ms: None,
            alert: false,
            completed_focus_sessions: 0,
        }
    }
}
impl Timer {
    pub fn remaining_at(&self, now: i64) -> f64 {
        if self.phase == Phase::Running {
            self.deadline_ms
                .map(|d| ((d - now) as f64 / 1000.).max(0.))
                .unwrap_or(self.remaining_seconds)
        } else {
            self.remaining_seconds.max(0.)
        }
    }
    pub fn remaining(&self) -> f64 {
        self.remaining_at(now_ms())
    }
    pub fn finish_at_ms(&self, now: i64) -> i64 {
        if self.phase == Phase::Running {
            if let Some(deadline) = self.deadline_ms {
                return deadline;
            }
        }
        now.saturating_add((self.remaining_at(now) * 1000.).ceil() as i64)
    }
    pub fn tick(&mut self) -> bool {
        if self.phase == Phase::Running && self.remaining() <= 0. {
            if self.kind == TimerKind::Focus {
                self.completed_focus_sessions = self.completed_focus_sessions.saturating_add(1);
            }
            self.phase = Phase::Completed;
            self.remaining_seconds = 0.;
            self.deadline_ms = None;
            self.alert = true;
            true
        } else {
            false
        }
    }
    pub fn select(&mut self, kind: TimerKind, minutes: u32) {
        self.kind = kind;
        self.minutes = minutes.clamp(1, 180);
        self.reset();
    }
    pub fn select_focus_round(&mut self, round: u32) -> bool {
        if !(1..=4).contains(&round) {
            return false;
        }
        self.completed_focus_sessions = round - 1;
        self.select(TimerKind::Focus, self.focus_minutes);
        true
    }
    pub fn select_break_round(&mut self, round: u32) -> bool {
        if !(1..=3).contains(&round) {
            return false;
        }
        self.completed_focus_sessions = round;
        self.select(TimerKind::Break, self.short_break_minutes);
        true
    }
    pub fn set_custom_duration(&mut self, input: &str) -> bool {
        let Ok(minutes) = input.parse::<u32>() else {
            return false;
        };
        if !(1..=180).contains(&minutes) {
            return false;
        }
        self.select(TimerKind::Custom, minutes);
        true
    }
    pub fn start(&mut self) {
        self.remaining_seconds = self.minutes as f64 * 60.;
        self.deadline_ms = Some(now_ms() + (self.remaining_seconds * 1000.) as i64);
        self.phase = Phase::Running;
        self.alert = false;
    }
    pub fn toggle(&mut self) {
        match self.phase {
            Phase::Running => {
                self.remaining_seconds = self.remaining();
                self.deadline_ms = None;
                self.phase = Phase::Paused;
            }
            Phase::Paused => {
                self.deadline_ms = Some(now_ms() + (self.remaining_seconds * 1000.) as i64);
                self.phase = Phase::Running;
            }
            _ => self.start(),
        }
    }
    pub fn reset(&mut self) {
        self.phase = Phase::Idle;
        self.remaining_seconds = self.minutes as f64 * 60.;
        self.deadline_ms = None;
        self.alert = false;
    }
    pub fn next(&mut self) {
        if self.kind == TimerKind::Custom {
            self.start();
            return;
        }
        let kind = if self.kind == TimerKind::Focus {
            TimerKind::Break
        } else {
            TimerKind::Focus
        };
        let minutes = if kind == TimerKind::Break {
            if self.completed_focus_sessions > 0 && self.completed_focus_sessions.is_multiple_of(4)
            {
                self.long_break_minutes
            } else {
                self.short_break_minutes
            }
        } else {
            self.focus_minutes
        };
        self.select(kind, minutes);
        self.start();
    }
    pub fn display(&self) -> String {
        let s = self.remaining().ceil() as u64;
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TodoTask {
    pub id: u64,
    pub title: String,
    pub date: chrono::NaiveDate,
    pub start_minute: Option<u16>,
    pub end_minute: Option<u16>,
    pub completed_at: Option<chrono::NaiveDate>,
    pub daily: bool,
}
impl Default for TodoTask {
    fn default() -> Self {
        Self {
            id: 0,
            title: String::new(),
            date: chrono::Local::now().date_naive(),
            start_minute: None,
            end_minute: None,
            completed_at: None,
            daily: false,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Todo {
    pub tasks: Vec<TodoTask>,
    pub daily_goal: u32,
    pub next_id: u64,
    pub completed_day: chrono::NaiveDate,
    pub completed_count: u32,
}
impl Default for Todo {
    fn default() -> Self {
        Self {
            tasks: Vec::new(),
            daily_goal: 3,
            next_id: 1,
            completed_day: chrono::Local::now().date_naive(),
            completed_count: 0,
        }
    }
}
impl Todo {
    pub fn clean(&mut self) {
        let today = chrono::Local::now().date_naive();
        if self.completed_day != today {
            self.completed_day = today;
            self.completed_count = 0;
            for task in &mut self.tasks {
                if task.daily {
                    task.completed_at = None;
                    task.date = today;
                }
            }
        }
        self.daily_goal = self.daily_goal.clamp(1, 99);
        self.tasks.retain(|task| !task.title.trim().is_empty());
        self.next_id = self.next_id.max(
            self.tasks
                .iter()
                .map(|task| task.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        );
    }
    pub fn add(
        &mut self,
        title: String,
        date: chrono::NaiveDate,
        start_minute: Option<u16>,
        end_minute: Option<u16>,
    ) {
        self.add_task(title, date, start_minute, end_minute, false);
    }
    pub fn add_task(
        &mut self,
        title: String,
        date: chrono::NaiveDate,
        start_minute: Option<u16>,
        end_minute: Option<u16>,
        daily: bool,
    ) {
        if title.trim().is_empty() {
            return;
        }
        self.clean();
        self.tasks.push(TodoTask {
            id: self.next_id,
            title: title.trim().to_owned(),
            date,
            start_minute,
            end_minute,
            completed_at: None,
            daily,
        });
        self.next_id = self.next_id.saturating_add(1);
    }
    pub fn completed_today(&self) -> usize {
        if self.completed_day == chrono::Local::now().date_naive() {
            self.completed_count as usize
        } else {
            0
        }
    }
    pub fn is_active_task(task: &TodoTask, today: chrono::NaiveDate) -> bool {
        use chrono::Datelike;
        let week_start =
            today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64);
        (task.date >= week_start && task.date < week_start + chrono::Duration::days(7))
            || (task.completed_at.is_none() && task.date < week_start)
    }
    pub fn ring_counts(&self) -> (usize, usize) {
        let today = chrono::Local::now().date_naive();
        let mut done = 0usize;
        let mut total = 0usize;
        for task in &self.tasks {
            if Self::is_active_task(task, today) {
                total += 1;
                if task.completed_at.is_some() {
                    done += 1;
                }
            }
        }
        (done, total)
    }
    pub fn ring_progress(&self) -> f32 {
        let (done, total) = self.ring_counts();
        if total == 0 {
            0.
        } else {
            (done as f32 / total as f32).clamp(0., 1.)
        }
    }
    pub fn toggle(&mut self, id: u64) {
        self.clean();
        if let Some(task) = self.tasks.iter_mut().find(|task| task.id == id) {
            if task.completed_at.is_some() {
                if task.completed_at == Some(self.completed_day) {
                    self.completed_count = self.completed_count.saturating_sub(1);
                }
                task.completed_at = None;
            } else {
                task.completed_at = Some(self.completed_day);
                self.completed_count = self.completed_count.saturating_add(1);
            }
        }
    }
    pub fn delete(&mut self, id: u64) {
        self.clean();
        if let Some(index) = self.tasks.iter().position(|task| task.id == id) {
            if self.tasks[index].completed_at == Some(self.completed_day) {
                self.completed_count = self.completed_count.saturating_sub(1);
            }
            self.tasks.remove(index);
        }
    }
    pub fn clear_completed(&mut self) {
        self.tasks.retain(|task| task.completed_at.is_none());
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum DesktopStyle {
    #[default]
    #[serde(alias = "Terminal")]
    Lines,
    BigWords,
    Lens,
    Stars,
    Rush,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopLyrics {
    pub glow: bool,
    pub reduce_star_motion: bool,
    // Session only. Ignore saved opt-ins from earlier builds as well.
    #[serde(skip)]
    pub enabled: bool,
    pub style: DesktopStyle,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum LyricMode {
    #[default]
    Static,
    Lines,
    BigWords,
    Lens,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub timer: Timer,
    pub shelf: Vec<String>,
    pub clipboard_text_limit: usize,
    pub minimal_view: bool,
    pub minimal_idle: bool,
    pub notch_size_percent: u16,
    pub reminder_sounds: bool,
    pub hud: HudSettings,
    pub appearance: AppearanceSettings,
    pub mascot: bool,
    pub status_ring: bool,
    #[serde(default, deserialize_with = "deserialize_ring_mode")]
    pub ring_mode: Option<RingMode>,
    pub music_enabled: bool,
    pub pomodoro_enabled: bool,
    pub shelf_enabled: bool,
    pub todo_enabled: bool,
    pub widget_enabled: bool,
    pub todo: Todo,
    pub widget: WidgetSettings,
    #[serde(deserialize_with = "deserialize_page_order")]
    pub page_order: Vec<Tab>,
    pub startup: bool,
    pub auto_update: bool,
    #[serde(default)]
    pub startup_defaults_v2: bool,
    #[serde(default)]
    pub widget_order_v1: bool,
    pub romanized_lyrics: bool,
    pub lyric_mode: LyricMode,
    pub desktop_lyrics: DesktopLyrics,
}
fn deserialize_page_order<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Tab>, D::Error> {
    let values = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(values
        .into_iter()
        .filter_map(|value| match value.as_str()? {
            "Music" => Some(Tab::Music),
            "Timer" => Some(Tab::Timer),
            "Shelf" => Some(Tab::Shelf),
            "Todo" => Some(Tab::Todo),
            "Widget" => Some(Tab::Widget),
            _ => None,
        })
        .collect())
}
fn deserialize_ring_mode<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<RingMode>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("Auto") | Some("Water") => Some(RingMode::Auto),
        Some("Todo") => Some(RingMode::Todo),
        Some("Off") => Some(RingMode::Off),
        _ => None,
    })
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            timer: Timer::default(),
            shelf: vec![],
            clipboard_text_limit: 4,
            minimal_view: true,
            minimal_idle: false,
            notch_size_percent: 0,
            reminder_sounds: true,
            hud: HudSettings::default(),
            appearance: AppearanceSettings::default(),
            mascot: true,
            status_ring: true,
            ring_mode: Some(RingMode::Auto),
            music_enabled: true,
            pomodoro_enabled: true,
            shelf_enabled: true,
            todo_enabled: true,
            widget_enabled: false,
            todo: Todo::default(),
            widget: WidgetSettings::default(),
            page_order: vec![Tab::Music, Tab::Widget, Tab::Timer, Tab::Shelf, Tab::Todo],
            startup: true,
            auto_update: true,
            startup_defaults_v2: true,
            widget_order_v1: true,
            romanized_lyrics: false,
            lyric_mode: LyricMode::default(),
            desktop_lyrics: DesktopLyrics::default(),
        }
    }
}
impl Settings {
    pub fn notch_scale(&self, dpi: f32, automatic: f32) -> f32 {
        dpi * match self.notch_size_percent {
            100 | 115 | 130 | 150 => self.notch_size_percent as f32 / 100.,
            _ => automatic,
        }
    }
    pub fn page_enabled(&self, tab: Tab) -> bool {
        match tab {
            Tab::Music | Tab::Lyrics => self.music_enabled,
            Tab::Timer => self.pomodoro_enabled,
            Tab::Shelf => self.shelf_enabled,
            Tab::Todo => self.todo_enabled,
            Tab::Widget => self.widget_enabled,
            Tab::Calendar => false,
        }
    }
    pub fn notch_tabs(&self) -> Vec<Tab> {
        self.page_order
            .iter()
            .copied()
            .filter(|&tab| self.page_enabled(tab))
            .collect()
    }
    pub fn move_page(&mut self, from: usize, to: usize) {
        if from >= self.page_order.len() || to >= self.page_order.len() || from == to {
            return;
        }
        if from < to {
            self.page_order[from..=to].rotate_left(1);
        } else {
            self.page_order[to..=from].rotate_right(1);
        }
    }
    pub fn load() -> Self {
        let path = data_dir().join("state.json");
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(mut state) = serde_json::from_slice::<Self>(&bytes) {
                let mut migrated = false;
                if !state.startup_defaults_v2 {
                    state.startup = true;
                    state.startup_defaults_v2 = true;
                    migrated = true;
                }
                if !state.widget_order_v1 {
                    state.widget_order_v1 = true;
                    state.page_order.retain(|&t| t != Tab::Widget);
                    let pos = state
                        .page_order
                        .iter()
                        .position(|&t| t == Tab::Timer)
                        .unwrap_or(1.min(state.page_order.len()));
                    state.page_order.insert(pos, Tab::Widget);
                    migrated = true;
                }
                state.clean();
                if migrated {
                    state.save();
                }
                return state;
            }
        }
        let mut state = std::fs::read(legacy_dir().join("state.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .map(|v| Self::from_legacy(&v))
            .unwrap_or_default();
        state.clean();
        state
    }
    fn from_legacy(v: &serde_json::Value) -> Self {
        let mut state = Self::default();
        state.shelf = v["ShelfFiles"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| p.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        state.minimal_view = v["MinimalViewEnabled"].as_bool().unwrap_or(true);
        state.startup = v["AutoStart"].as_bool().unwrap_or(true);
        if let Some(t) = v.get("Timer") {
            state.timer.minutes = t["SelectedMinutes"].as_u64().unwrap_or(25).clamp(1, 180) as u32;
            state.timer.remaining_seconds = t["RemainingSeconds"]
                .as_f64()
                .unwrap_or(state.timer.minutes as f64 * 60.);
            state.timer.phase = match t["Phase"].as_u64() {
                Some(1) => Phase::Running,
                Some(2) => Phase::Paused,
                Some(3) => Phase::Completed,
                _ => Phase::Idle,
            };
            state.timer.kind = match t["Kind"].as_u64() {
                Some(1) => TimerKind::Break,
                Some(2) => TimerKind::Custom,
                _ => TimerKind::Focus,
            };
            state.timer.deadline_ms = t["DeadlineUtc"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.timestamp_millis());
            state.timer.alert = t["AlertPending"].as_bool().unwrap_or(false);
        }
        state
    }
    fn clean(&mut self) {
        let mut order = Vec::new();
        for tab in self.page_order.iter().copied().chain([
            Tab::Music,
            Tab::Widget,
            Tab::Timer,
            Tab::Shelf,
            Tab::Todo,
        ]) {
            if matches!(
                tab,
                Tab::Music | Tab::Timer | Tab::Shelf | Tab::Todo | Tab::Widget
            ) && !order.contains(&tab)
            {
                order.push(tab);
            }
        }
        self.page_order = order;
        if self.ring_mode.is_none() {
            self.ring_mode = Some(if self.status_ring {
                RingMode::Auto
            } else {
                RingMode::Off
            });
        }
        self.status_ring = self.ring_mode != Some(RingMode::Off);
        self.timer.focus_minutes = self.timer.focus_minutes.clamp(1, 180);
        self.timer.short_break_minutes = self.timer.short_break_minutes.clamp(1, 60);
        self.timer.long_break_minutes = self.timer.long_break_minutes.clamp(1, 120);
        self.todo.clean();
        self.appearance.glass_tint = self.appearance.glass_tint.min(100);
        if !matches!(self.notch_size_percent, 0 | 100 | 115 | 130 | 150) {
            self.notch_size_percent = 0;
        }
        self.shelf.retain(|p| std::path::Path::new(p).exists());
        self.clipboard_text_limit = self.clipboard_text_limit.clamp(4, 99);
        self.timer.minutes = self.timer.minutes.clamp(1, 180);
        self.timer.tick();
    }
    pub fn save(&self) {
        let dir = data_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(bytes) = serde_json::to_vec_pretty(self) {
            let path = dir.join("state.tmp");
            if std::fs::write(&path, bytes).is_ok() {
                let _ = std::fs::rename(path, dir.join("state.json"));
            }
        }
    }
    pub fn add_files(&mut self, files: Vec<String>) {
        for p in files {
            if std::path::Path::new(&p).exists()
                && !self.shelf.iter().any(|v| v.eq_ignore_ascii_case(&p))
            {
                self.shelf.push(p)
            }
        }
        self.save();
    }
}

#[derive(Clone, Debug)]
pub struct Media {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub available: bool,
    pub video: bool,
    pub duration: f64,
    pub position: f64,
    pub observed: Instant,
    pub artwork: Option<std::sync::Arc<Vec<u8>>>,
    pub key: String,
}
impl Default for Media {
    fn default() -> Self {
        Self {
            title: "No active media".into(),
            source: String::new(),
            artist: "Play music in Spotify or another player".into(),
            album: String::new(),
            playing: false,
            available: false,
            video: false,
            duration: 0.,
            position: 0.,
            observed: Instant::now(),
            artwork: None,
            key: String::new(),
        }
    }
}
impl Media {
    pub fn supports_desktop_lyrics(&self) -> bool {
        self.available && !self.video
    }

    pub fn current_position(&self) -> f64 {
        (self.position
            + if self.playing {
                self.observed.elapsed().as_secs_f64()
            } else {
                0.
            })
        .max(0.)
        .min(if self.duration > 0. {
            self.duration
        } else {
            f64::MAX
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Generic,
    Phone,
    Computer,
    Headphones,
    Speaker,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudKind {
    Volume,
    Brightness,
    CapsLock,
    Battery,
    Bluetooth,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NotchStyle {
    #[default]
    Classic,
    Floating,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OpenMode {
    #[default]
    Hover,
    Click,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub style: NotchStyle,
    pub glass: bool,
    pub glass_tint: u8,
    pub open_mode: OpenMode,
    pub page_icons: bool,
    pub fast_motion: bool,
}
impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            style: NotchStyle::Classic,
            glass: false,
            glass_tint: 40,
            open_mode: OpenMode::Hover,
            page_icons: true,
            fast_motion: false,
        }
    }
}
impl AppearanceSettings {
    pub fn floating(&self) -> bool {
        self.style == NotchStyle::Floating
    }
    pub fn top_offset(&self, scale: f32) -> i32 {
        if self.floating() {
            (8. * scale).round() as i32
        } else {
            0
        }
    }
    pub fn motion_speed(&self) -> f32 {
        if self.fast_motion {
            1.6
        } else {
            1.
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudSettings {
    pub volume: bool,
    pub brightness: bool,
    pub caps_lock: bool,
    pub battery: bool,
    pub bluetooth: bool,
}
impl Default for HudSettings {
    fn default() -> Self {
        Self {
            volume: true,
            brightness: true,
            caps_lock: true,
            battery: true,
            bluetooth: true,
        }
    }
}
impl HudSettings {
    pub fn enabled(&self, kind: HudKind) -> bool {
        match kind {
            HudKind::Volume => self.volume,
            HudKind::Brightness => self.brightness,
            HudKind::CapsLock => self.caps_lock,
            HudKind::Battery => self.battery,
            HudKind::Bluetooth => self.bluetooth,
        }
    }
    pub fn toggle(&mut self, kind: HudKind) {
        let value = match kind {
            HudKind::Volume => &mut self.volume,
            HudKind::Brightness => &mut self.brightness,
            HudKind::CapsLock => &mut self.caps_lock,
            HudKind::Battery => &mut self.battery,
            HudKind::Bluetooth => &mut self.bluetooth,
        };
        *value = !*value;
    }
    pub fn allows_message(&self, text: &str) -> bool {
        if text.starts_with("Caps Lock ") {
            self.caps_lock
        } else if text.starts_with("Power ") {
            self.battery
        } else {
            true
        }
    }
}
#[derive(Clone, Debug)]
pub struct DeviceNotice {
    pub name: String,
    pub battery: Option<u8>,
    pub kind: DeviceKind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WidgetKind {
    #[default]
    Weather,
    Calendar,
    Battery,
    #[serde(alias = "System")]
    Moon,
    WorldClock,
    Countdown,
}
impl WidgetKind {
    pub const ALL: [Self; 6] = [
        Self::Weather,
        Self::Calendar,
        Self::Battery,
        Self::Moon,
        Self::WorldClock,
        Self::Countdown,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Weather => "Weather",
            Self::Calendar => "This week",
            Self::Battery => "Battery",
            Self::Moon => "Moon",
            Self::WorldClock => "World clock",
            Self::Countdown => "Countdown",
        }
    }
    pub fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WorldClockZone {
    Utc,
    London,
    Paris,
    Dubai,
    Jakarta,
    Singapore,
    #[default]
    Tokyo,
    Seoul,
    Sydney,
    NewYork,
    LosAngeles,
}
impl WorldClockZone {
    pub const ALL: [Self; 11] = [
        Self::Utc,
        Self::London,
        Self::Paris,
        Self::Dubai,
        Self::Jakarta,
        Self::Singapore,
        Self::Tokyo,
        Self::Seoul,
        Self::Sydney,
        Self::NewYork,
        Self::LosAngeles,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Utc => "UTC",
            Self::London => "London",
            Self::Paris => "Paris",
            Self::Dubai => "Dubai",
            Self::Jakarta => "Jakarta",
            Self::Singapore => "Singapore",
            Self::Tokyo => "Tokyo",
            Self::Seoul => "Seoul",
            Self::Sydney => "Sydney",
            Self::NewYork => "New York",
            Self::LosAngeles => "Los Angeles",
        }
    }
    pub fn offset_minutes(self) -> i32 {
        match self {
            Self::Utc => 0,
            Self::London => 0,
            Self::Paris => 60,
            Self::Dubai => 4 * 60,
            Self::Jakarta => 7 * 60,
            Self::Singapore => 8 * 60,
            Self::Tokyo => 9 * 60,
            Self::Seoul => 9 * 60,
            Self::Sydney => 10 * 60,
            Self::NewYork => -5 * 60,
            Self::LosAngeles => -8 * 60,
        }
    }
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|&k| k == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
    pub fn prev(self) -> Self {
        let i = Self::ALL.iter().position(|&k| k == self).unwrap_or(0);
        Self::ALL[(i + Self::ALL.len() - 1) % Self::ALL.len()]
    }
    pub fn format_time(self, utc: chrono::DateTime<chrono::Utc>) -> String {
        (utc + chrono::Duration::minutes(self.offset_minutes() as i64))
            .format("%H:%M")
            .to_string()
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetSettings {
    pub left: WidgetKind,
    pub right: WidgetKind,
    pub world_clock: WorldClockZone,
    pub world_clock_second: WorldClockZone,
}
impl Default for WidgetSettings {
    fn default() -> Self {
        Self {
            left: WidgetKind::Weather,
            right: WidgetKind::Moon,
            world_clock: WorldClockZone::Tokyo,
            world_clock_second: WorldClockZone::London,
        }
    }
}
#[derive(Clone, Debug)]
pub struct MoonInfo {
    pub phase: f32,
    pub lit_percent: u8,
    pub name: &'static str,
    pub days_to_full: u32,
}
pub fn current_moon() -> MoonInfo {
    const SYNODIC_MONTH: f64 = 29.53058867;
    const EPOCH_NEW_MOON: f64 = 947_182_440.0; // 2000-01-06 18:14 UTC
    let now_secs = chrono::Utc::now().timestamp() as f64;
    let phase = ((now_secs - EPOCH_NEW_MOON) / 86_400.0 / SYNODIC_MONTH).rem_euclid(1.0);
    let lit_percent = (((1.0 - (phase * std::f64::consts::TAU).cos()) * 0.5) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u8;
    let idx = ((phase * 8.0 + 0.5).floor() as usize) % 8;
    let name = [
        "New Moon",
        "Waxing Crescent",
        "First Quarter",
        "Waxing Gibbous",
        "Full Moon",
        "Waning Gibbous",
        "Last Quarter",
        "Waning Crescent",
    ][idx];
    let to_full = if phase <= 0.5 {
        0.5 - phase
    } else {
        1.5 - phase
    };
    let days_to_full = (to_full * SYNODIC_MONTH).round() as u32;
    MoonInfo {
        phase: phase as f32,
        lit_percent,
        name,
        days_to_full,
    }
}
#[derive(Clone, Debug, Default)]
pub struct WeatherData {
    pub city: String,
    pub temp_c: Option<i32>,
    pub condition: String,
    pub aqi: Option<i32>,
    pub uv: Option<f32>,
}
#[derive(Clone, Debug, Default)]
pub struct HolidayData {
    pub name: String,
    pub date: Option<chrono::NaiveDate>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tab {
    Music,
    Lyrics,
    Timer,
    Shelf,
    Todo,
    Widget,
    Calendar,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RingMode {
    Auto,
    Todo,
    Off,
}
#[derive(Clone, Copy, Debug)]
pub enum MediaCommand {
    Previous,
    Toggle,
    Next,
    Seek(f64),
}
#[derive(Clone, Copy, Debug)]
pub enum AudioCommand {
    Step(i32),
    Mute,
    Set(i32),
}
#[derive(Clone, Debug)]
pub enum PlayerAudioCommand {
    Target {
        source: String,
        title: String,
        key: String,
    },
    Set {
        key: String,
        percent: i32,
        scope: PlayerVolumeScope,
    },
    Mute {
        key: String,
        muted: bool,
        scope: PlayerVolumeScope,
    },
    Refresh {
        key: String,
    },
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlayerVolumeScope {
    Player,
    Application,
    #[default]
    Unavailable,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerVolume {
    pub source: String,
    pub key: String,
    pub percent: Option<i32>,
    pub muted: bool,
    pub scope: PlayerVolumeScope,
}
#[derive(Clone, Debug)]
pub enum Event {
    Indicator {
        kind: HudKind,
        text: String,
    },
    PlayerVolume(PlayerVolume),
    Media(Media),
    Lyrics {
        key: String,
        lines: Vec<crate::lyrics::Line>,
        label: String,
        status: String,
    },
    Device(DeviceNotice),
    Volume {
        percent: i32,
        muted: bool,
        changed: bool,
    },
    Brightness(i32),
    Info(String),
    Update(String),
    ApplyUpdate,
    Files(Vec<String>),
    Drag {
        x: i32,
        y: i32,
    },
    DragLeave,
    WidgetWeather(WeatherData),
    WidgetHoliday(HolidayData),
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_lyrics_follow_media_kind_even_when_paused() {
        let mut media = Media::default();
        assert!(!media.supports_desktop_lyrics());
        media.available = true;
        assert!(media.supports_desktop_lyrics());
        media.playing = true;
        media.video = true;
        assert!(!media.supports_desktop_lyrics());
        media.video = false;
        assert!(media.supports_desktop_lyrics());
    }
    #[test]
    fn old_three_page_order_appends_new_pages_without_reordering_existing_pages() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"page_order":["Shelf","Music","Timer"],"status_ring":false}"#)
                .unwrap();
        settings.clean();
        assert_eq!(
            settings.page_order,
            [Tab::Shelf, Tab::Music, Tab::Timer, Tab::Widget, Tab::Todo]
        );
        assert_eq!(settings.ring_mode, Some(RingMode::Off));
    }
    #[test]
    fn clearing_completed_tasks_keeps_todays_count_and_unfinished_tasks() {
        let mut todo = Todo::default();
        let today = chrono::Local::now().date_naive();
        todo.add("Plan sprint".into(), today, Some(9 * 60), Some(10 * 60));
        todo.add("Call team".into(), today, None, None);
        todo.toggle(1);
        assert_eq!(todo.completed_today(), 1);
        todo.clear_completed();
        assert_eq!(todo.completed_today(), 1);
        assert_eq!(todo.tasks.len(), 1);
        assert_eq!(todo.tasks[0].title, "Call team");
    }
    #[test]
    fn todo_ring_progress_tracks_total_active_tasks_beyond_three() {
        let mut todo = Todo::default();
        let today = chrono::Local::now().date_naive();
        assert_eq!(todo.ring_counts(), (0, 0));
        assert_eq!(todo.ring_progress(), 0.);
        for i in 1..=5 {
            todo.add(format!("Task {i}"), today, None, None);
        }
        assert_eq!(todo.ring_counts(), (0, 5));
        assert_eq!(todo.ring_progress(), 0.);
        todo.toggle(1);
        todo.toggle(2);
        todo.toggle(3);
        assert_eq!(todo.ring_counts(), (3, 5));
        assert!((todo.ring_progress() - 0.6).abs() < 0.001);
        todo.toggle(4);
        todo.toggle(5);
        assert_eq!(todo.ring_counts(), (5, 5));
        assert_eq!(todo.ring_progress(), 1.);
    }
    #[test]
    fn clipboard_limit_defaults_to_four_without_limiting_shelf_files() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.clipboard_text_limit, 4);
        assert!(settings.shelf.is_empty());
    }
    #[test]
    fn mascot_defaults_on_for_existing_settings_and_remembers_disabled_state() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(settings.mascot);
        settings.mascot = false;
        let saved = serde_json::to_vec(&settings).unwrap();
        let restored: Settings = serde_json::from_slice(&saved).unwrap();
        assert!(!restored.mascot);
        assert!(restored.minimal_view);
    }
    #[test]
    fn status_ring_defaults_on_for_existing_users_and_persists_when_disabled() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(settings.status_ring);
        settings.status_ring = false;
        let saved = serde_json::to_vec(&settings).unwrap();
        let restored: Settings = serde_json::from_slice(&saved).unwrap();
        assert!(!restored.status_ring);
        assert!(restored.mascot);
    }
    #[test]
    fn page_visibility_loads_old_preferences_and_preserves_data_when_disabled() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(
            settings.notch_tabs(),
            vec![Tab::Music, Tab::Timer, Tab::Shelf, Tab::Todo]
        );
        settings.shelf = vec!["retained-file.png".into()];
        settings.music_enabled = false;
        settings.pomodoro_enabled = false;
        settings.shelf_enabled = false;
        settings.todo_enabled = false;
        let saved = serde_json::to_vec(&settings).unwrap();
        let restored: Settings = serde_json::from_slice(&saved).unwrap();
        assert!(restored.notch_tabs().is_empty());
        assert_eq!(restored.shelf, settings.shelf);
        assert_eq!(restored.timer.minutes, settings.timer.minutes);
    }
    #[test]
    fn page_order_moves_and_persists_with_disabled_pages() {
        let mut settings = Settings::default();
        settings.move_page(3, 0);
        assert_eq!(
            settings.notch_tabs(),
            vec![Tab::Shelf, Tab::Music, Tab::Timer, Tab::Todo]
        );
        settings.music_enabled = false;
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(
            restored.page_order,
            [Tab::Shelf, Tab::Music, Tab::Widget, Tab::Timer, Tab::Todo]
        );
        assert_eq!(
            restored.notch_tabs(),
            vec![Tab::Shelf, Tab::Timer, Tab::Todo]
        );
        settings.move_page(0, 3);
        assert_eq!(
            settings.page_order,
            [Tab::Music, Tab::Widget, Tab::Timer, Tab::Shelf, Tab::Todo]
        );
    }
    #[test]
    fn general_preferences_migrate_and_preserve_explicit_values() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.notch_size_percent, 0);
        assert!(!settings.minimal_idle);
        assert!(settings.reminder_sounds);
        settings.notch_size_percent = 130;
        settings.minimal_idle = true;
        settings.reminder_sounds = false;
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(restored.notch_size_percent, 130);
        assert!(restored.minimal_idle);
        assert!(!restored.reminder_sounds);
        assert_eq!(restored.notch_scale(1.25, 0.8), 1.625);
    }
    #[test]
    fn automatic_updates_default_on_and_remain_disabled_when_saved() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(settings.auto_update);
        settings.auto_update = false;
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(!restored.auto_update);
    }
    #[test]
    fn appearance_preferences_migrate_and_roundtrip_without_changing_browser_mode() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.appearance, AppearanceSettings::default());
        settings.appearance = AppearanceSettings {
            style: NotchStyle::Floating,
            glass: true,
            glass_tint: 65,
            open_mode: OpenMode::Click,
            page_icons: false,
            fast_motion: true,
        };
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(restored.appearance, settings.appearance);
        assert!(restored.minimal_view);
        assert_eq!(restored.appearance.top_offset(1.25), 10);
        assert_eq!(AppearanceSettings::default().top_offset(1.5), 0);
        assert!(restored.appearance.motion_speed() > AppearanceSettings::default().motion_speed());
    }
    #[test]
    fn hud_switches_migrate_independently_and_remember_disabled_choices() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        let kinds = [
            HudKind::Volume,
            HudKind::Brightness,
            HudKind::CapsLock,
            HudKind::Battery,
            HudKind::Bluetooth,
        ];
        for kind in kinds {
            assert!(settings.hud.enabled(kind));
        }
        for (index, kind) in kinds.into_iter().enumerate() {
            let mut isolated = HudSettings::default();
            isolated.toggle(kind);
            for candidate in kinds {
                assert_eq!(isolated.enabled(candidate), candidate != kind);
            }
            if index % 2 == 0 {
                settings.hud.toggle(kind);
            }
        }
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(restored.hud, settings.hud);
        let partial: Settings = serde_json::from_str(r#"{"hud":{"battery":false}}"#).unwrap();
        assert!(!partial.hud.battery);
        assert!(partial.hud.volume && partial.hud.brightness && partial.hud.bluetooth);
        assert!(!partial.hud.allows_message("Power connected"));
        assert!(partial.hud.allows_message("Caps Lock on"));
        assert!(partial.hud.allows_message("A separate app message"));
        let previous: Settings = serde_json::from_str(
            r#"{"hud":{"input_language":false,"wifi":false,"caps_lock":false}}"#,
        )
        .unwrap();
        assert!(!previous.hud.caps_lock);
        assert!(previous.hud.volume && previous.hud.bluetooth);
        let saved = serde_json::to_string(&previous).unwrap();
        assert!(!saved.contains("input_language") && !saved.contains("wifi"));
    }
    #[test]
    fn size_choices_use_dpi_and_auto_falls_back_safely() {
        let mut settings = Settings::default();
        assert_eq!(settings.notch_scale(1.25, 0.8), 1.);
        for percent in [100, 115, 130, 150] {
            settings.notch_size_percent = percent;
            assert!((settings.notch_scale(1.5, 0.8) - 1.5 * percent as f32 / 100.).abs() < 0.00001);
        }
        settings.notch_size_percent = 999;
        assert_eq!(settings.notch_scale(1.25, 0.8), 1.);
    }
    #[test]
    fn desktop_lyrics_are_opt_in_and_independent() {
        let mut s: Settings = serde_json::from_str("{}").unwrap();
        assert!(!s.desktop_lyrics.enabled);
        for (old, bg) in [("Code", "Album"), ("Mix", "Black"), ("Console", "White")] {
            let raw = serde_json::json!({"enabled":true,"style":"Terminal","terminal":old,"background":bg});
            let saved: DesktopLyrics = serde_json::from_value(raw).unwrap();
            assert!(!saved.enabled);
            assert!(!saved.glow);
            assert_eq!(saved.style, DesktopStyle::Lines);
            assert!(serde_json::to_value(saved)
                .unwrap()
                .get("background")
                .is_none());
            assert!(serde_json::to_value(saved)
                .unwrap()
                .get("terminal")
                .is_none());
        }
        s.desktop_lyrics = DesktopLyrics {
            glow: true,
            enabled: true,
            style: DesktopStyle::Stars,
            reduce_star_motion: true,
        };
        let restored: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert!(serde_json::to_value(&s).unwrap()["desktop_lyrics"]
            .get("enabled")
            .is_none());
        assert_eq!(
            restored.desktop_lyrics,
            DesktopLyrics {
                enabled: false,
                ..s.desktop_lyrics
            }
        );
        assert_eq!(restored.lyric_mode, LyricMode::Static);
    }
    #[test]
    fn romanization_preference_persists_and_old_settings_still_load() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(!settings.romanized_lyrics);
        assert_eq!(settings.lyric_mode, LyricMode::Static);
        settings.lyric_mode = LyricMode::Lens;
        settings.romanized_lyrics = true;
        let saved = serde_json::to_vec(&settings).unwrap();
        let restored: Settings = serde_json::from_slice(&saved).unwrap();
        assert!(restored.romanized_lyrics);
        assert_eq!(restored.lyric_mode, LyricMode::Lens);
    }
    #[test]
    fn paused_timer_stays_fixed() {
        let mut t = Timer::default();
        t.start();
        t.toggle();
        assert_eq!(t.phase, Phase::Paused);
        assert_eq!(t.remaining_at(0), t.remaining_at(i64::MAX));
    }
    #[test]
    fn completion_and_reset() {
        let mut t = Timer::default();
        t.start();
        t.deadline_ms = Some(0);
        assert!(t.tick());
        assert!(t.alert);
        t.reset();
        assert!(!t.alert);
        assert_eq!(t.display(), "25:00");
    }
    #[test]
    fn presets_advance() {
        let mut t = Timer::default();
        t.next();
        assert_eq!(t.kind, TimerKind::Break);
        assert_eq!(t.minutes, 5);
        assert_eq!(t.phase, Phase::Running);
    }
    #[test]
    fn fourth_focus_session_leads_to_long_break() {
        let mut t = Timer::default();
        for session in 1..=4 {
            t.start();
            t.deadline_ms = Some(0);
            assert!(t.tick());
            assert_eq!(t.completed_focus_sessions, session);
            t.next();
            assert_eq!(t.kind, TimerKind::Break);
            assert_eq!(t.minutes, if session == 4 { 15 } else { 5 });
            if session < 4 {
                t.next();
                assert_eq!(t.kind, TimerKind::Focus);
            }
        }
        let old: Timer = serde_json::from_str("{}").unwrap();
        assert_eq!(old.completed_focus_sessions, 0);
    }
    #[test]
    fn selecting_focus_round_changes_session_and_resets_the_timer() {
        let mut t = Timer::default();
        assert!(t.select_focus_round(3));
        assert_eq!(t.completed_focus_sessions, 2);
        t.start();
        assert!(t.select_focus_round(1));
        assert_eq!(t.completed_focus_sessions, 0);
        assert_eq!(t.kind, TimerKind::Focus);
        assert_eq!(t.phase, Phase::Idle);
        assert_eq!(t.display(), "25:00");
        assert!(t.select_focus_round(4));
        assert_eq!(t.completed_focus_sessions, 3);
        assert!(!t.select_focus_round(5));
        assert_eq!(t.completed_focus_sessions, 3);
    }
    #[test]
    fn selecting_break_round_uses_the_matching_gap_and_resets_the_timer() {
        let mut t = Timer::default();
        assert!(t.select_break_round(2));
        assert_eq!(t.completed_focus_sessions, 2);
        assert_eq!(t.kind, TimerKind::Break);
        assert_eq!(t.display(), "05:00");
        t.start();
        assert!(t.select_break_round(1));
        assert_eq!(t.phase, Phase::Idle);
        assert_eq!(t.completed_focus_sessions, 1);
        t.next();
        assert_eq!(t.kind, TimerKind::Focus);
        assert_eq!(t.completed_focus_sessions, 1);
        assert!(!t.select_break_round(4));
    }
    #[test]
    fn finish_clock_uses_the_deadline_and_projects_paused_time() {
        use chrono::TimeZone;
        let zone = chrono::FixedOffset::east_opt(7 * 3600).unwrap();
        let start = zone
            .with_ymd_and_hms(2026, 11, 6, 0, 35, 0)
            .single()
            .unwrap();
        let mut t = Timer::default();
        let finish = chrono::Utc
            .timestamp_millis_opt(t.finish_at_ms(start.timestamp_millis()))
            .single()
            .unwrap()
            .with_timezone(&zone);
        assert_eq!(finish.format("%H:%M").to_string(), "01:00");
        t.phase = Phase::Running;
        t.deadline_ms = Some(start.timestamp_millis() + 25 * 60_000);
        assert_eq!(
            t.finish_at_ms(start.timestamp_millis() + 10_000),
            t.deadline_ms.unwrap()
        );
        t.phase = Phase::Paused;
        t.deadline_ms = None;
        t.remaining_seconds = 600.;
        assert_eq!(
            t.finish_at_ms(start.timestamp_millis()),
            start.timestamp_millis() + 600_000
        );
    }
    #[test]
    fn completed_custom_timer_restarts_the_selected_duration() {
        let mut t = Timer::default();
        t.select(TimerKind::Custom, 17);
        t.start();
        t.deadline_ms = Some(0);
        assert!(t.tick());
        t.next();
        assert_eq!(t.kind, TimerKind::Custom);
        assert_eq!(t.minutes, 17);
        assert_eq!(t.phase, Phase::Running);
        assert!(!t.alert);
        assert!(t.remaining() > 1019.);
    }
    #[test]
    fn invalid_custom_input_preserves_the_running_timer() {
        let mut t = Timer::default();
        t.select(TimerKind::Break, 5);
        t.start();
        let before = serde_json::to_value(&t).unwrap();
        for input in ["", "0", "181", "999", "abc"] {
            assert!(!t.set_custom_duration(input));
            assert_eq!(serde_json::to_value(&t).unwrap(), before);
        }
    }
    #[test]
    fn confirmed_custom_duration_resets_then_starts_the_new_duration() {
        for minutes in [1, 17, 180] {
            let mut t = Timer::default();
            t.start();
            assert!(t.set_custom_duration(&minutes.to_string()));
            assert_eq!(t.kind, TimerKind::Custom);
            assert_eq!(t.phase, Phase::Idle);
            assert_eq!(t.remaining_seconds, minutes as f64 * 60.);
            assert_eq!(t.deadline_ms, None);
            t.toggle();
            assert_eq!(t.phase, Phase::Running);
            assert!(t.remaining() > minutes as f64 * 60. - 1.);
        }
    }
}

#[cfg(test)]
mod migration_tests {
    use super::*;
    #[test]
    fn imports_wpf_preferences_shelf_and_paused_custom_timer() {
        let old = serde_json::json!({"AutoStart":false,"MinimalViewEnabled":false,"ShelfFiles":["C:\\example.txt"],"Timer":{"SelectedMinutes":12,"RemainingSeconds":123.5,"Phase":2,"Kind":2,"AlertPending":false}});
        let state = Settings::from_legacy(&old);
        assert!(!state.startup);
        assert!(!state.minimal_view);
        assert_eq!(state.shelf, vec!["C:\\example.txt"]);
        assert_eq!(state.timer.phase, Phase::Paused);
        assert_eq!(state.timer.kind, TimerKind::Custom);
        assert_eq!(state.timer.remaining_seconds, 123.5);
        assert_eq!(state.timer.minutes, 12);
        assert!(state.startup_defaults_v2);
    }
    #[test]
    fn new_installs_default_to_minimal_and_startup() {
        let state = Settings::from_legacy(&serde_json::json!({}));
        assert!(state.startup && state.minimal_view);
    }
}
