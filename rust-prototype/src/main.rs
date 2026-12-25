#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod desktop_lyrics;
mod frame_clock;
mod gpu;
mod icons;
mod lyrics;
mod model;
mod native;
mod net;
mod platform;
mod render;
mod romanize;
mod runtime;
mod settings_ui;
mod ui;
mod updater;
mod visual_effects;
mod word_motion;

fn main() {
    velopack::VelopackApp::build()
        .on_before_uninstall_fast_callback(|_| {
            if cfg!(feature = "production") {
                let _ = platform::shell::startup(false);
            }
        })
        .run();
    if std::env::args().any(|a| a == "--probe-brightness") {
        platform::probe_brightness();
        return;
    }
    if let Err(error) = ui::run() {
        let _ = std::fs::create_dir_all(model::data_dir());
        let _ = std::fs::write(model::data_dir().join("last-error.txt"), &error);
        unsafe {
            native::error_dialog(&error);
        }
    }
}
