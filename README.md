# Kien

**A lightweight, native floating notch for Windows.**

Built in Rust with Direct2D, DirectWrite, Direct3D 11, and DirectComposition — no WebView, Electron, or .NET runtime required. UI inspired by [Nusa](https://rama2555.github.io/nusa/) and lyric animations by [Spicy Lyrics](https://github.com/Spikerko/spicy-lyrics/), implemented independently from scratch for Windows.

Licensed under the [GNU General Public License v3.0](LICENSE).

---

## Features

- **Music & Synced Lyrics:** Live metadata, album art, seek bar, playback controls, and per-player volume via Windows SMTC. Fetches synchronized lyrics from LRCLIB and AMLL with smooth scrolling, word-level timing highlights, local `.lrc`/`.ttml` support, and offline romanization for Japanese (IPADIC), Korean, and Mandarin (Pinyin).
- **Widgets (2-slot customizable):** Pick any two widgets from **Weather** (temperature, condition, AQI, UV), **This Week** calendar strip, **Battery** ring, **Moon Phase** (local astronomical calculation), **World Clock** (2 configurable cities), and **Countdown** (next weekday public holiday). Disabled by default; enable in **Settings → Widgets**.
- **Pomodoro Timer:** Focus (25m), Break (5m), or custom 1–180 minute sessions with live compact pill progress and completion cards.
- **File Shelf:** Drag files or folders onto the notch to hold references temporarily without moving originals. Supports multi-page scrolling, single-click to open, multi-select (`Ctrl+Click`, `Shift+Click`, `Ctrl+A`, `Esc`, or select checkboxes), and multi-file drag back out to any app.
- **Todo List:** Quick tasks with optional deadlines, automatic urgency color indicators (green / orange / red), deadline priority sorting, and daily progress tracking.
- **Status Cards & Awareness:** Charging ring & Bluetooth connection cards, idle Kien mascot with blinking/sleeping animations, compact browser mode, and automatic hiding when a game is in the foreground.
- **Native Settings Window:** Acrylic dark glass preferences window for appearance (Classic / Floating, Glass tint), page order, widget slots, notifications, and startup options.

---

## Installation (Windows 10/11 64-bit)

### Installer
Download `Kien-Setup.exe` from the [Releases](https://github.com/Iki2a/Kien/releases) page.

### PowerShell
```powershell
irm https://raw.githubusercontent.com/Iki2a/Kien/main/distribution/install.ps1 | iex
```

To choose a custom install folder:
```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Iki2a/Kien/main/distribution/install.ps1))) -InstallDirectory 'D:\Apps\Kien'
```

Kien runs in the background with a system tray icon. Production settings and state are stored in `%LOCALAPPDATA%\KienNative\state.json`.

---

## Local Lyrics

Place `.lrc` or `.ttml` files in `%LOCALAPPDATA%\KienNative\Lyrics` using the exact track title reported by Windows (e.g., `Example Song.lrc` or `Example Song.ttml`). Local files take priority over online lookups, and `.ttml` takes priority over `.lrc`.

---

## Building from Source

### Prerequisites
- Windows 10/11 (64-bit)
- [Rust](https://rustup.rs/) (`stable-msvc` toolchain)
- *(Optional, for building the Velopack installer)* [.NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0)

### Build & Run (Rust app)
```powershell
# 1. Restore the offline Japanese IPADIC dictionary (only needed once)
./scripts/Restore-IpaDic.ps1

# 2. Run tests
./rust-prototype/build.ps1 -Test

# 3. Build release binary (standalone preview)
./rust-prototype/build.ps1

# 4. Run
.\rust-prototype\target\release\kien-rust.exe
```

You can also use `cargo` directly after running `./scripts/Restore-IpaDic.ps1`:
```powershell
cargo test --manifest-path rust-prototype/Cargo.toml
cargo run --release --manifest-path rust-prototype/Cargo.toml
```

For building the production installer (`Releases/Kien-Setup.exe`), see [RELEASING.md](RELEASING.md).

---

## Privacy & Third-Party Services

Kien collects **no telemetry or analytics**. Network requests are made directly from your machine only for the following features:

- **Lyrics:** Sends the currently playing track title and artist to [LRCLIB](https://lrclib.net/) and [AMLL](https://api.amll.dev/) when looking up synced lyrics.
- **Widgets (opt-in, off by default):** When Widgets are enabled, Kien queries [ipwho.is](https://ipwho.is/) (fallback: [ipapi.co](https://ipapi.co/)) using your public IP to determine approximate city/coordinates, [Open-Meteo](https://open-meteo.com/) for weather/AQI/UV, and [Nager.Date](https://date.nager.at/) for public holidays.
  - *Note for forks/redistributors:* Open-Meteo's free API is licensed for **non-commercial use** (weather data licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)).
- **Updates:** Installed builds check GitHub Releases on `Iki2a/Kien` for updates (configurable in Settings). Local/portable builds never check for updates.

---

## Contributing

Contributions, bug reports, and pull requests are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before submitting a PR.

## License

Copyright (C) 2026 Iki2a

This program is free software: you can redistribute it and/or modify it under the terms of the **GNU General Public License as published by the Free Software Foundation, version 3** (`GPL-3.0-only`). See [LICENSE](LICENSE) and [ThirdParty/NOTICE.txt](ThirdParty/NOTICE.txt) for details.
