use crate::model::{
    AudioCommand, Event, HolidayData, MediaCommand, PlayerAudioCommand, WeatherData,
};
use std::sync::{
    atomic::{AtomicBool, AtomicIsize, Ordering},
    mpsc, Arc,
};

#[derive(Clone)]
pub struct UiSender {
    pub tx: mpsc::Sender<Event>,
    pub window: Arc<AtomicIsize>,
}
impl UiSender {
    pub fn send(&self, event: Event) {
        if self.tx.send(event).is_ok() {
            let hwnd = self.window.load(Ordering::Relaxed);
            if hwnd != 0 {
                unsafe {
                    crate::native::PostMessageW(hwnd, crate::native::WM_UI_EVENT, 0, 0);
                }
            }
        }
    }
}
pub struct Runtime {
    pub stop: Arc<AtomicBool>,
    pub widget_enabled: Arc<AtomicBool>,
    pub media: mpsc::Sender<MediaCommand>,
    pub audio: mpsc::Sender<AudioCommand>,
    pub player_audio: mpsc::Sender<PlayerAudioCommand>,
    pub brightness: mpsc::Sender<i32>,
    pub updater: Arc<crate::updater::Updater>,
}
impl Runtime {
    pub fn start(ui: UiSender, auto_update: bool, widget_enabled: bool) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let widget_enabled = Arc::new(AtomicBool::new(widget_enabled));
        let (media, mrx) = mpsc::channel();
        let (audio, arx) = mpsc::channel();
        let (player_audio, prx) = mpsc::channel();
        let (brightness, brx) = mpsc::channel();
        let updater = crate::updater::Updater::start(ui.clone(), auto_update);
        crate::platform::start_media(ui.clone(), stop.clone(), mrx);
        crate::platform::start_audio(ui.clone(), stop.clone(), arx);
        crate::platform::player_audio::start(ui.clone(), stop.clone(), prx);
        crate::platform::start_brightness(ui.clone(), stop.clone(), brx);
        crate::platform::start_bluetooth(ui.clone(), stop.clone());
        start_widget_feeds(ui, stop.clone(), widget_enabled.clone());
        Self {
            stop,
            widget_enabled,
            media,
            audio,
            player_audio,
            brightness,
            updater,
        }
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.updater.stop();
    }
}
fn weather_condition(code: i64) -> &'static str {
    match code {
        0 => "Clear",
        1..=3 => "Cloudy",
        45 | 48 => "Fog",
        51..=67 => "Rain",
        71..=77 | 85 | 86 => "Snow",
        80..=82 => "Showers",
        95..=99 => "Storm",
        _ => "Fair",
    }
}
fn start_widget_feeds(ui: UiSender, stop: Arc<AtomicBool>, enabled: Arc<AtomicBool>) {
    use chrono::{Datelike, Weekday};
    std::thread::spawn(move || {
        let mut failures: u32 = 0;
        while !stop.load(Ordering::Acquire) {
            if !enabled.load(Ordering::Acquire) {
                std::thread::sleep(std::time::Duration::from_secs(1));
                continue;
            }
            let mut have_weather = false;
            let mut holiday_checked = false;
            let mut country = unsafe { crate::native::user_country_code() };
            let geo = crate::net::json("https://ipwho.is/")
                .ok()
                .filter(|g| g["latitude"].as_f64().is_some())
                .or_else(|| {
                    crate::net::json("https://ipapi.co/json/")
                        .ok()
                        .filter(|g| g["latitude"].as_f64().is_some())
                });
            if let Some(geo) = geo {
                if let Some(code) = geo["country_code"].as_str().filter(|s| s.len() == 2) {
                    country = code.to_owned();
                }
                if let (Some(lat), Some(lon)) =
                    (geo["latitude"].as_f64(), geo["longitude"].as_f64())
                {
                    let city = geo["city"].as_str().unwrap_or("Local").to_owned();
                    let forecast_url = format!(
                        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,weather_code"
                    );
                    let aq_url = format!(
                        "https://air-quality-api.open-meteo.com/v1/air-quality?latitude={lat}&longitude={lon}&current=us_aqi,uv_index"
                    );
                    let (w_res, aq_res) = std::thread::scope(|s| {
                        let fw = s.spawn(|| crate::net::json(&forecast_url));
                        let faq = s.spawn(|| crate::net::json(&aq_url));
                        (
                            fw.join().ok().and_then(Result::ok),
                            faq.join().ok().and_then(Result::ok),
                        )
                    });
                    let mut weather = WeatherData {
                        city,
                        ..Default::default()
                    };
                    if let Some(w) = w_res {
                        weather.temp_c = w["current"]["temperature_2m"]
                            .as_f64()
                            .map(|t| t.round() as i32);
                        weather.condition = w["current"]["weather_code"]
                            .as_i64()
                            .map(weather_condition)
                            .unwrap_or("Clear")
                            .into();
                    }
                    if let Some(aq) = aq_res {
                        weather.aqi = aq["current"]["us_aqi"].as_f64().map(|v| v.round() as i32);
                        weather.uv = aq["current"]["uv_index"].as_f64().map(|v| v as f32);
                    }
                    have_weather = weather.temp_c.is_some();
                    ui.send(Event::WidgetWeather(weather));
                }
            }
            if let Ok(holidays) = crate::net::json(&format!(
                "https://date.nager.at/api/v3/NextPublicHolidays/{country}"
            )) {
                holiday_checked = true;
                let today = chrono::Local::now().date_naive();
                if let Some(list) = holidays.as_array() {
                    for item in list {
                        let Some(date_str) = item["date"].as_str() else {
                            continue;
                        };
                        let Ok(date) = chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                        else {
                            continue;
                        };
                        if date >= today && !matches!(date.weekday(), Weekday::Sat | Weekday::Sun) {
                            let name = item["localName"]
                                .as_str()
                                .or_else(|| item["name"].as_str())
                                .unwrap_or("Holiday")
                                .to_owned();
                            ui.send(Event::WidgetHoliday(HolidayData {
                                name,
                                date: Some(date),
                            }));
                            break;
                        }
                    }
                }
            }
            let wait_secs = if have_weather && holiday_checked {
                failures = 0;
                1800
            } else {
                failures = failures.saturating_add(1);
                match failures {
                    1 => 15,
                    2 => 60,
                    3 => 300,
                    _ => 1800,
                }
            };
            for _ in 0..wait_secs {
                if stop.load(Ordering::Acquire) || !enabled.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
    });
}
