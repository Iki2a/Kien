//! An opt-in DirectComposition surface above Explorer's desktop icons.
mod artwork;
mod hd_cover;
mod lines;
mod player;
pub use player::{PlayerAction, Preview, PLAYER_MESSAGE};
mod rush;
mod stars;
mod words;
use crate::gpu::desktop::{GlowNotch, Pass};
use crate::{
    gpu::Gpu,
    lyrics::Line,
    model::{DesktopLyrics, DesktopStyle as Style, Media},
    native::*,
};
use std::{
    ptr::null,
    sync::Arc,
    time::{Duration, Instant},
};

const SIDE_BLUR: usize = 0xd358;
#[link(name = "user32")]
extern "system" {
    fn GetWindow(hwnd: Hwnd, cmd: u32) -> Hwnd;
    fn GetParent(hwnd: Hwnd) -> Hwnd;
}

unsafe fn child(parent: Hwnd, after: Hwnd, name: &str) -> Hwnd {
    FindWindowExW(parent, after, wide(name).as_ptr(), null())
}

// Explorer hosts the icon view under Progman or WorkerW. A sibling of
// SysListView32 stays in the desktop band, below apps and the notch.
unsafe fn host() -> Option<Hwnd> {
    let shell = child(0, 0, "Progman");
    if shell == 0 {
        return None;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(shell, &mut pid);
    let mut root = shell;
    loop {
        let view = child(root, 0, "SHELLDLL_DefView");
        if view != 0 {
            let mut owner = 0;
            GetWindowThreadProcessId(view, &mut owner);
            if owner == pid && child(view, 0, "SysListView32") != 0 {
                return Some(view);
            }
        }
        root = child(0, if root == shell { 0 } else { root }, "WorkerW");
        if root == 0 {
            return None;
        }
    }
}

#[derive(Default)]
struct DesktopFade {
    progress: f32,
    last: Option<Instant>,
}
impl DesktopFade {
    fn step(&mut self, visible: bool, now: Instant) -> (f32, bool) {
        let dt = self
            .last
            .replace(now)
            .map_or(0., |prev| now.saturating_duration_since(prev).as_secs_f32());
        // A slow artwork upload must not consume the whole entrance.
        let delta = if visible {
            dt.min(0.04) / 0.48
        } else {
            -dt / 0.28
        };
        self.progress = (self.progress + delta).clamp(0., 1.);
        (
            crate::visual_effects::smooth(self.progress),
            if visible {
                self.progress < 1.
            } else {
                self.progress > 0.
            },
        )
    }
}

struct Surface {
    presence: DesktopFade,
    opacity: f32,
    hwnd: Hwnd,
    parent: Hwnd,
    gpu: Gpu,
    size: (i32, i32),
    scale: f32,
    renderer: Renderer,
}
#[derive(Default)]
struct Renderer {
    previous: Option<PreviousAlbum>,
    glow_area: Option<[f32; 4]>,
    notch: Option<GlowNotch>,
    glow_time: Option<f64>,
    album_time: f64,
    preview_time: Option<f64>,
    pulse: f32,
    palette: Option<AlbumPalette>,
    art: Option<Arc<Vec<u8>>>,
    reveal: f32,
    split: f32,
    hover: [f32; 6],
}
const OLD: usize = 16;
const ART_KEYS: [usize; 4] = [player::COVER, player::BLUR, player::PALETTE, SIDE_BLUR];
struct PreviousAlbum {
    art: Media,
    palette: AlbumPalette,
    started: Instant,
    mix: f32,
    reveal: f32,
    split: f32,
}

impl Renderer {
    fn change_album(&mut self, g: &Gpu, now: Instant) {
        // For rapid skips keep the more visible image as the outgoing cover.
        if self.previous.as_ref().is_some_and(|old| old.mix < 0.5) {
            return;
        }
        for key in ART_KEYS {
            g.move_image(key, key + OLD);
        }
        self.previous = Some(PreviousAlbum {
            art: Media {
                artwork: self.art.clone(),
                ..Default::default()
            },
            palette: self.palette.unwrap_or_default(),
            started: now,
            mix: 0.,
            reveal: self.reveal,
            split: self.split,
        });
    }
    fn advance_album(&mut self, g: &Gpu, now: Instant) -> bool {
        let Some(old) = self.previous.as_mut() else {
            return false;
        };
        old.mix = crate::visual_effects::smooth(
            now.saturating_duration_since(old.started).as_secs_f32() / 0.85,
        );
        if old.mix >= 1. {
            self.previous = None;
            for key in ART_KEYS {
                g.remove_image(key + OLD);
            }
        }
        true
    }
}

fn glow_bounds(size: (i32, i32), scale: f32, work: [i32; 4], auto_hide: bool) -> [f32; 4] {
    let (w, h) = size;
    let [l, t, r, b] = work;
    if auto_hide || l < 0 || t < 0 || r > w || b > h || r <= l || b <= t {
        [0., 0., w as f32 / scale, h as f32 / scale]
    } else {
        [l, t, r - l, b - t].map(|v| v as f32 / scale)
    }
}
unsafe fn desktop_glow_area(size: (i32, i32), scale: f32) -> [f32; 4] {
    use windows::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
        UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA},
    };
    let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut bar = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    let auto_hide = SHAppBarMessage(ABM_GETSTATE, &mut bar) as u32 & ABS_AUTOHIDE != 0;
    if !GetMonitorInfoW(monitor, &mut info).as_bool() {
        return glow_bounds(size, scale, [0; 4], true);
    }
    let (m, r) = (info.rcMonitor, info.rcWork);
    glow_bounds(
        size,
        scale,
        [
            r.left - m.left,
            r.top - m.top,
            r.right - m.left,
            r.bottom - m.top,
        ],
        auto_hide,
    )
}

impl Surface {
    unsafe fn open(parent: Hwnd, size: (i32, i32)) -> Option<Self> {
        let (w, h) = size;
        if w <= 0 || h <= 0 {
            return None;
        }
        let instance = GetModuleHandleW(null());
        let name = wide("Kien.DesktopLyrics");
        RegisterClassW(&WndClass {
            style: 0,
            proc: Some(player::procedure),
            cls_extra: 0,
            wnd_extra: player::EXTRA,
            instance,
            icon: 0,
            cursor: LoadCursorW(0, 32649 as *const u16),
            background: 0,
            menu: null(),
            class: name.as_ptr(),
        });
        // A child is always confined to the desktop view. The parentless window
        // is reserved for hidden test captures and is never shown.
        let style = if parent == 0 { 0x80000000 } else { 0x46000000 };
        let hwnd = CreateWindowExW(
            0x08200080,
            name.as_ptr(),
            null(),
            style,
            0,
            0,
            w,
            h,
            parent,
            0,
            instance,
            null(),
        );
        if hwnd == 0 {
            return None;
        }
        let scale = (w as f32 / 1440.).min(h as f32 / 900.);
        let standard = || Gpu::new(hwnd, w as u32, h as u32, scale);
        let surface = if parent == 0 {
            standard()
        } else {
            let panel = player::panel_size(w as f32 / scale, h as f32 / scale);
            Gpu::new_player(hwnd, w as u32, h as u32, scale, panel).or_else(|_| standard())
        };
        let Ok(mut gpu) = surface else {
            DestroyWindow(hwnd);
            return None;
        };
        gpu.desktop_font = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default())
            .join("Fonts/SegUIVar.ttf")
            .is_file();
        Some(Self {
            presence: DesktopFade::default(),
            opacity: 1.,
            hwnd,
            parent,
            gpu,
            size,
            scale,
            renderer: Renderer::default(),
        })
    }
    unsafe fn fade(&mut self, visible: bool, now: Instant) -> bool {
        let (opacity, active) = self.presence.step(visible, now);
        if self.opacity != opacity {
            if self.gpu.desktop_opacity(opacity).is_err() {
                return false;
            }
            self.opacity = opacity;
        }
        active
    }
    unsafe fn alive(&self) -> bool {
        let mut pid = 0;
        GetWindowThreadProcessId(self.hwnd, &mut pid);
        pid == GetCurrentProcessId()
            && GetParent(self.hwnd) == self.parent
            && self.gpu.failure().is_none()
    }
    unsafe fn place(&self, show: bool) -> bool {
        let mut pt = Point::default();
        if self.parent == 0 || ScreenToClient(self.parent, &mut pt) == 0 {
            return false;
        }
        let icons = child(self.parent, 0, "SysListView32");
        if icons == 0 {
            return false;
        }
        // Re-read the order in case Explorer rearranged its children.
        let above = GetWindow(icons, 3); // GW_HWNDPREV
        let mut flags = 0x0010; // SWP_NOACTIVATE
        if show {
            flags |= 0x0040;
        }
        if above == self.hwnd {
            flags |= 0x0004;
        }
        SetWindowPos(
            self.hwnd,
            above,
            pt.x,
            pt.y,
            self.size.0,
            self.size.1,
            flags,
        ) != 0
    }

    unsafe fn paint(
        &mut self,
        settings: DesktopLyrics,
        media: &Media,
        lines: &[Line],
        roman: bool,
        pos: f64,
    ) {
        let g = &self.gpu;
        let w = self.size.0 as f32 / self.scale;
        let h = self.size.1 as f32 / self.scale;
        g.clear();
        self.renderer
            .draw(g, w, h, settings, media, lines, roman, pos, false);
        g.present();
    }
}
const SIDE_LOOP: f64 = 12.;

// Orbit and breathe inside an oversized, cached blur. The extra margin
// keeps the texture edges outside the visible background throughout the loop.
fn side_loop_frame(extent: f32, time: f64) -> (f32, f32, f32) {
    let phase = (time.rem_euclid(SIDE_LOOP) / SIDE_LOOP) as f32 * std::f32::consts::TAU;
    let extra = extent * (0.36 + 0.08 * (phase * 2.).sin());
    let x = -extra * (0.5 + 0.43 * phase.cos());
    let y = -extra * (0.5 + 0.43 * phase.sin());
    (x, y, extent + extra)
}

fn side_bounds(w: f32, h: f32) -> (f32, f32, f32, f32) {
    if w >= h * 1.15 {
        (w * 0.45, h * 0.075, w * 0.53, h * 0.82)
    } else {
        (w * 0.045, h * 0.55, w * 0.91, h * 0.37)
    }
}

impl Renderer {
    unsafe fn paint_style(
        view: &Scene<'_>,
        settings: DesktopLyrics,
        media: &Media,
        side: bool,
        flight: Option<&rush::Flight>,
    ) {
        match settings.style {
            Style::BigWords | Style::Lens => {
                view.words(settings.style == Style::Lens, media.playing)
            }
            Style::Lines if side => view.side_lines(),
            Style::Lines => view.lines(),
            Style::Stars => view.stars(settings),
            Style::Rush => {
                if let Some(path) = flight {
                    view.rush(media.playing, path);
                }
            }
        }
    }
    unsafe fn draw(
        &mut self,
        g: &Gpu,
        w: f32,
        h: f32,
        settings: DesktopLyrics,
        media: &Media,
        lines: &[Line],
        roman: bool,
        pos: f64,
        demo: bool,
    ) {
        let ink = 0xffffffff;
        g.rect(0., 0., w, h, 0., 0xff000000);
        let changed = match (&self.art, &media.artwork) {
            (Some(old), Some(new)) => !Arc::ptr_eq(old, new),
            (None, None) => false,
            _ => true,
        };
        if changed {
            g.remove_image(player::COVER);
            g.remove_image(player::BLUR);
            g.remove_image(player::PALETTE);
            g.remove_image(SIDE_BLUR);
            self.art = media.artwork.clone();
            self.palette = None;
        }
        let t = self.reveal;
        let album_background = media.artwork.is_some() || demo;
        let palette = if settings.glow || album_background {
            *self.palette.get_or_insert_with(|| {
                player::pixels(media, demo, 64)
                    .map(|(_, _, pixels)| album_palette(&pixels))
                    .unwrap_or_default()
            })
        } else {
            AlbumPalette::default()
        };
        let split = self.split;
        let view = Scene {
            g,
            lines,
            roman,
            pos,
            ink,
            x: w / 2.,
            y: h / 2.,
        };
        let flight =
            (settings.style == Style::Rush && (t > 0. || split > 0.)).then(|| view.flight());
        let old = self.previous.as_ref();
        let paint_album =
            |offset: f32, media: &Media, palette: AlbumPalette, t: f32, split: f32, key: usize| {
                if media.artwork.is_none() && !demo {
                    g.rect(offset, 0., w, h, 0., 0xff000000);
                    return;
                }
                // Keep the palette behind transparent artwork and the Side crossfade.
                let span = w.max(h);
                g.image(
                    player::PALETTE + key,
                    || Some(album_gradient(palette)),
                    (w - span) * 0.5 + offset,
                    (h - span) * 0.5,
                    span,
                    false,
                    0.,
                );
                let side_mix = if w >= h * 1.15 { split * (1. - t) } else { 0. };
                let opacity = 1. - side_mix;
                if opacity > 0. {
                    let size = span * 1.12;
                    g.image_opacity(
                        player::BLUR + key,
                        || {
                            let (width, height, mut pixels) = player::pixels(media, demo, 512)?;
                            blur(&mut pixels, width as usize, height as usize);
                            Some((width, height, pixels))
                        },
                        (w - size) * 0.5 + offset,
                        (h - size) * 0.5,
                        size,
                        false,
                        0.,
                        opacity,
                    );
                }
                // Share one cached rotating blur and loop clock across both layouts.
                let overlay = |extent: f32, left: f32, amount: f32| {
                    if amount <= 0. {
                        return;
                    }
                    let (dx, dy, size) =
                        side_loop_frame(extent, if demo { pos } else { self.album_time });
                    g.image_opacity(
                        SIDE_BLUR + key,
                        || {
                            let (width, height, mut pixels) = player::pixels(media, demo, 112)?;
                            side_backdrop(&mut pixels, width as usize, height as usize, palette);
                            Some((
                                height,
                                width,
                                rotate_clockwise(&pixels, width as usize, height as usize),
                            ))
                        },
                        left + offset
                            + if settings.style == Style::Rush {
                                (extent - size) * 0.5
                            } else {
                                dx
                            },
                        (h - extent) * 0.5 + dy,
                        size,
                        false,
                        0.,
                        amount,
                    );
                };
                overlay(span, (w - span) * 0.5, 0.52 * opacity);
                if t > 0. && opacity > 0. {
                    let time = if demo {
                        self.preview_time.unwrap_or(pos)
                    } else {
                        self.album_time
                    };
                    g.cache_image(player::COVER + key, || player::cover(media, demo));
                    let _ = g.album_lens(player::COVER + key, offset, w, h, time, t * opacity);
                }
                if side_mix > 0. {
                    let sleeve = player::side_size(w, h);
                    let extent = if sleeve < h {
                        w
                    } else {
                        (w - 0.6 * sleeve).max(h)
                    };
                    overlay(extent, w - extent, side_mix);
                }
                g.rect(
                    offset,
                    0.,
                    w,
                    h,
                    0.,
                    alpha(0xff000000, 0.35 + 0.16 * t + 0.035 * side_mix),
                );
            };
        let wallpaper = |offset: f32| {
            if let Some(prev) = old {
                paint_album(
                    offset,
                    &prev.art,
                    prev.palette,
                    prev.reveal,
                    prev.split,
                    OLD,
                );
                g.begin_page(prev.mix, 0., 0., 1., 0., 0.);
            }
            paint_album(offset, media, palette, t, split, if demo { 2 } else { 0 });
            if old.is_some() {
                g.end_page();
            }
        };
        let album_background = album_background || old.is_some();
        if album_background {
            wallpaper(0.);
        }
        let lyrics = (t * 3.8).min(1.);
        if lyrics > 0. && !lines.is_empty() {
            if t < 1. {
                g.begin_page(
                    lyrics,
                    0.,
                    (1. - lyrics) * 36.,
                    0.96 + 0.04 * lyrics,
                    w / 2.,
                    h / 2.,
                );
            }
            Self::paint_style(&view, settings, media, false, flight.as_ref());
            if t < 1. {
                g.end_page();
            }
        }
        player::draw(
            g,
            media,
            w,
            h,
            pos,
            t,
            ink,
            demo,
            !lines.is_empty(),
            self.split,
            self.hover,
            old,
            album_background.then_some(wallpaper),
            || {
                if settings.glow {
                    let mut colors = palette.glow();
                    if let Some(prev) = old {
                        let start = prev.palette.glow();
                        for i in 0..2 {
                            colors[i] =
                                crate::visual_effects::blend_color(start[i], colors[i], prev.mix);
                        }
                    }
                    g.desktop_glow(
                        self.glow_area.unwrap_or([0., 0., w, h]),
                        self.notch,
                        self.glow_time.unwrap_or(pos),
                        colors,
                        if demo { preview_pulse(pos) } else { self.pulse },
                    );
                }
            },
        );
        if self.split > 0. && t < 1. && !lines.is_empty() {
            let amount = self.split * (1. - t);
            let (left, top, width, height) = side_bounds(w, h);
            // Clip the composited effects too, including lens displacement and camera motion.
            g.clip(left, top, width, height);
            g.begin_page(amount, left + (1. - amount) * width * 0.06, top, 1., 0., 0.);
            let local = Scene {
                x: width * 0.5,
                y: height * 0.5,
                ..view
            };
            Self::paint_style(&local, settings, media, true, flight.as_ref());
            g.end_page();
            g.unclip();
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            self.gpu.detach();
            let mut pid = 0;
            GetWindowThreadProcessId(self.hwnd, &mut pid);
            if pid == GetCurrentProcessId() && GetParent(self.hwnd) == self.parent {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

// Contrast bass attacks against a moving low-band level, then ease out after
// the transient. The lockout prevents one sustained hit from retriggering.
#[derive(Default)]
struct Beat {
    floor: f32,
    last: f32,
    cooldown: f32,
    target: f32,
    start: f32,
    attack_left: f32,
    release_time: f32,
    pulse: f32,
}
impl Beat {
    const ATTACK: f32 = 0.060;
    const RETURN: f32 = 0.063;

    fn update(&mut self, peak: f32, dt: f32, clock: &mut f64) -> f32 {
        self.cooldown -= dt;
        let onset = (peak - self.floor).min(peak - self.last * 0.93);
        if peak > 0.006 && onset > 0.002 + self.floor * 0.10 && self.cooldown <= 0. {
            self.start = self.pulse;
            self.target = self.start;
            self.attack_left = Self::ATTACK;
            self.cooldown = 0.17;
        }
        // Measure the whole leading edge, not just its first quiet sample.
        // Soft saturation leaves room for louder kicks even after silence.
        let attack = dt.min(self.attack_left);
        if attack > 0. {
            let excess = (peak - self.floor).max(0.);
            let strength = excess / (excess + 0.12 + self.floor * 0.45);
            self.target = self.target.max(self.start + (1. - self.start) * strength);
            self.attack_left -= attack;
            if self.attack_left < 1e-6 {
                self.attack_left = 0.;
            }
            let t = crate::visual_effects::smooth(1. - self.attack_left / Self::ATTACK);
            self.pulse = self.start + (self.target - self.start) * t;
        }
        // Both the recoil and the orbit leave the turning point at zero
        // velocity. Integrate the speed ramp so frame rate does not change travel.
        if attack > 0. {
            self.release_time = 0.;
        } else if self.target > 0. {
            let t = self.release_time;
            self.release_time += dt;
            let travel = |s: f32| s + Self::RETURN * (-s / Self::RETURN).exp();
            let forward = travel(self.release_time) - travel(t);
            *clock = (*clock + forward as f64) % crate::gpu::desktop::GLOW_LAP as f64;
            let u = self.release_time / Self::RETURN;
            self.pulse = self.target * (1. + u) * (-u).exp();
            if u > 12. {
                self.target = 0.;
                self.pulse = 0.;
            }
        } else {
            *clock = (*clock + dt as f64) % crate::gpu::desktop::GLOW_LAP as f64;
        }
        self.last = peak;
        self.floor += (peak - self.floor) * (1. - (-dt / 0.26).exp());
        self.pulse
    }
}
fn preview_pulse(pos: f64) -> f32 {
    let t = (pos.rem_euclid(0.5)) as f32;
    if t < Beat::ATTACK {
        0.7 * crate::visual_effects::smooth(t / Beat::ATTACK)
    } else {
        let u = (t - Beat::ATTACK) / Beat::RETURN;
        0.7 * (1. + u) * (-u).exp()
    }
}

#[derive(Default)]
pub struct Desktop {
    meter: Option<crate::platform::player_audio::GlowMeter>,
    beat: Beat,
    hd: hd_cover::Lookup,
    surface: Option<Surface>,
    reveal: player::Reveal,
    side: player::Reveal,
    hover: player::Hover,
    current_track: Option<String>,
    pub(crate) needs_frame: bool,
    glow_check: Option<Instant>,
    last_frame: Option<Instant>,
    retry: Option<Instant>,
    reorder: Option<Instant>,
    last: Option<(DesktopLyrics, bool, f64, String)>,
    settled: bool,
    state: Option<(bool, usize, f64, f32, f32)>,
}
impl Desktop {
    pub unsafe fn sync(
        &mut self,
        owner: Hwnd,
        settings: DesktopLyrics,
        media: &Media,
        lines: &[Line],
        roman: bool,
        hidden: bool,
        notch_px: GlowNotch,
    ) {
        if !settings.enabled && self.surface.is_none() && self.current_track.is_none() {
            self.needs_frame = false;
            return;
        }
        let visible = settings.enabled && !hidden && media.supports_desktop_lyrics();
        let now = Instant::now();
        if !visible || !settings.glow || !media.playing {
            self.meter = None;
            self.beat = Beat::default();
        }
        // Media sessions can briefly disappear between tracks. Keep the user's
        // choice independent of the window lifetime and the render cache.
        if !settings.enabled {
            self.reveal = Default::default();
            self.side = Default::default();
            self.current_track = None;
            self.hd = Default::default();
        } else if visible && self.current_track.as_deref() != Some(media.key.as_str()) {
            self.current_track = Some(media.key.clone());
            self.reveal.next_track(now);
        }
        let ready = lines.first().is_some_and(|l| {
            !self.reveal.automatic()
                || media.current_position() + 0.085
                    >= l.display(roman).1.first().map_or(l.at, |w| w.at)
        });
        let t = if visible {
            self.reveal.update(now, ready)
        } else {
            0.
        };
        let split = self.side.update(now, visible && !lines.is_empty());
        let moving = self.reveal.moving() || self.side.moving();
        let (hover, hovering) = if let Some(s) = &self.surface {
            self.hover
                .sample(s.hwnd, now, moving || !visible || t == 1.)
        } else {
            self.hover = Default::default();
            ([0.; 6], false)
        };
        let hd = if visible { self.hd.poll(media) } else { None };
        let album_motion = media.playing && (media.artwork.is_some() || hd.is_some());
        let animate = visible
            && (album_motion
                || hovering
                || moving
                || (media.playing && (settings.glow || t == 1. || split > 0.)));
        // Keep the last frame during an explicit exit, but release input
        // immediately. Game hiding and media loss still tear down instantly.
        if !settings.enabled && !hidden && media.supports_desktop_lyrics() {
            if let Some(s) = self.surface.as_mut().filter(|s| s.alive()) {
                player::configure(s.hwnd, owner, true, false, false, false);
                if s.fade(false, now) {
                    self.needs_frame = true;
                    return;
                }
            }
        }
        if !visible {
            self.needs_frame = false;
            self.last_frame = None;
            self.surface = None;
            self.last = None;
            self.retry = None;
            return;
        }
        let size = (GetSystemMetrics(0), GetSystemMetrics(1));
        if self
            .surface
            .as_ref()
            .is_some_and(|s| !s.alive() || s.size != size)
        {
            self.surface = None;
            self.last = None;
        }
        if self.surface.is_none() {
            self.needs_frame = false;
            if self.retry.is_some_and(|t| now < t) {
                return;
            }
            self.retry = Some(now + Duration::from_secs(4));
            self.surface = host().and_then(|p| Surface::open(p, size));
            self.reorder = None;
        }
        let Some(s) = self.surface.as_mut() else {
            return;
        };
        let mut area_changed = false;
        if settings.glow
            && (s.renderer.glow_area.is_none()
                || self.glow_check.is_none_or(|deadline| now >= deadline))
        {
            let bounds = desktop_glow_area(s.size, s.scale);
            area_changed = s.renderer.glow_area != Some(bounds);
            s.renderer.glow_area = Some(bounds);
            self.glow_check = Some(now + Duration::from_secs(1));
        }
        if settings.glow {
            let [left, top, width, _] = s.renderer.glow_area.unwrap();
            let bottom = notch_px.bottom / s.scale - top;
            let center = notch_px.center / s.scale - left;
            let notch = (bottom > 0. && center > 0. && center < width).then_some(GlowNotch {
                center,
                bottom,
                half_width: notch_px.half_width / s.scale,
                radius: (notch_px.radius / s.scale).min(bottom),
                shoulder: (notch_px.shoulder / s.scale - top).max(0.),
            });
            area_changed |= s.renderer.notch != notch;
            s.renderer.notch = notch;
        }
        // Keep the moving light continuous across seeks and track boundaries.
        let elapsed = self
            .last_frame
            .replace(now)
            .map_or(0., |last| now.duration_since(last).as_secs_f64());
        if album_motion {
            s.renderer.album_time += elapsed.min(0.05);
        }
        let clock = s.renderer.glow_time.get_or_insert(0.);
        if settings.glow && media.playing {
            let dt = elapsed.min(0.10);
            if dt > 0. {
                let level = self
                    .meter
                    .get_or_insert_with(Default::default)
                    .sample(media);
                s.renderer.pulse = self.beat.update(level, dt as f32, clock);
            }
        }
        let pos = media.current_position();
        player::configure(
            s.hwnd,
            owner,
            moving,
            t == 1.,
            split == 1.,
            !lines.is_empty(),
        );
        let still = !moving
            && (!media.playing
                || (!settings.glow && t == 1. && settled(settings.style, lines, roman, pos)));
        // Avoid restarting a track fade halfway through when the catalog
        // replies. The clock will pick up the HD upgrade after it settles.
        let defer_hd = hd.is_some()
            && s.renderer.previous.is_some()
            && self.last.as_ref().is_some_and(|last| last.3 == media.key);
        let displayed = if defer_hd {
            s.renderer.art.clone()
        } else {
            hd.cloned()
        };
        let artwork = displayed.as_ref().or(media.artwork.as_ref());
        let same_art = match (&s.renderer.art, artwork) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same_art && self.last.is_some() {
            s.renderer.change_album(&s.gpu, now);
        }
        let fading = s.renderer.advance_album(&s.gpu, now);
        s.renderer.split = split;
        s.renderer.reveal = t;
        let state = (media.playing, lines.len(), media.duration, t, split);
        let unchanged = !fading
            && !album_motion
            && !(settings.glow && media.playing)
            && !area_changed
            && s.renderer.hover == hover
            && self.state == Some(state)
            && self.last.as_ref().is_some_and(|(old, r, t, key)| {
                *old == settings
                    && *r == roman
                    && *key == media.key
                    && same_art
                    && (*t == pos
                        || (media.playing
                            && self.settled
                            && still
                            && (0.0..0.1).contains(&(pos - *t))))
            });
        if !unchanged {
            s.renderer.hover = hover;
            if let Some(cover) = displayed {
                let mut upgraded = media.clone();
                upgraded.artwork = Some(cover);
                s.paint(settings, &upgraded, lines, roman, pos);
            } else {
                s.paint(settings, media, lines, roman, pos);
            }
        }
        // Start transparent after the first present, before showing the HWND.
        let transitioning = s.fade(true, Instant::now());
        self.needs_frame = animate || fading || transitioning;
        self.state = Some(state);
        self.settled = still && media.playing;
        if let Some(last) = self.last.as_mut().filter(|last| last.3 == media.key) {
            last.0 = settings;
            last.1 = roman;
            last.2 = pos;
        } else {
            self.last = Some((settings, roman, pos, media.key.clone()));
        }
        if self.reorder.is_none_or(|t| now >= t) {
            if !s.place(true) {
                self.surface = None;
                self.last = None;
            }
            self.reorder = Some(now + Duration::from_secs(3));
        }
    }
}

// Keep the previous swap-chain frame while no cue, preview or fade is moving.
fn settled(style: Style, lines: &[Line], roman: bool, pos: f64) -> bool {
    if matches!(style, Style::Lines | Style::Rush) {
        return false;
    }
    let now = pos + 0.045;
    let n = lines.partition_point(|l| l.at <= now);
    for line in &lines[n.saturating_sub(2)..(n + 2).min(lines.len())] {
        let cues = line.display(roman).1;
        if let (Some(first), Some(last)) = (cues.first(), cues.last()) {
            if (0.0..0.40).contains(&(now - first.at + 1.2))
                || (0.0..0.72).contains(&(now - last.at - 0.4))
                || (0.0..0.65).contains(&(now - last.at - 3.))
                || cues.iter().any(|w| {
                    (0.0..if style == Style::Stars { 1.7 } else { 0.48 }).contains(&(now - w.at))
                })
            {
                return false;
            }
        }
    }
    true
}

#[derive(Clone, Copy, Default)]
struct AlbumPalette {
    base: [f32; 3],
    accent: [f32; 3],
}

impl AlbumPalette {
    fn glow(self) -> [u32; 2] {
        let chroma =
            |c: [f32; 3]| c.into_iter().fold(0., f32::max) - c.into_iter().fold(255., f32::min);
        // For black or white sleeves with a colored motif, pick up the motif.
        let main = if chroma(self.base) < 14. && chroma(self.accent) > 24. {
            self.accent
        } else {
            self.base
        };
        let tone = |color: [f32; 3], peak: f32, tint: f32| {
            let max = color.into_iter().fold(0., f32::max);
            let [b, g, r] = color.map(|v| {
                let value = if max < 8. || chroma(color) < 8. {
                    1.
                } else {
                    v / max
                };
                (peak * (value * (1. - tint) + tint)).round() as u32
            });
            (r << 16) | (g << 8) | b
        };
        let accent = if chroma(self.accent) < 12. {
            main
        } else {
            self.accent
        };
        [tone(main, 255., 0.04), tone(accent, 255., 0.10)]
    }
}

// Quantize BGRA samples before counting so grain and JPEG noise do not
// split a single album color into hundreds of nearly identical candidates.
fn album_palette(sample: &[u8]) -> AlbumPalette {
    let mut bins = [[0u32; 4]; 512];
    for p in sample.chunks_exact(4).filter(|p| p[3] >= 128) {
        let index =
            (p[0] as usize >> 5) | ((p[1] as usize >> 5) << 3) | ((p[2] as usize >> 5) << 6);
        let bin = &mut bins[index];
        for c in 0..3 {
            bin[c] += p[c] as u32;
        }
        bin[3] += 1;
    }
    let mean = |bin: &[u32; 4]| [0, 1, 2].map(|c| bin[c] as f32 / bin[3].max(1) as f32);
    let main = bins.iter().max_by_key(|b| b[3]).unwrap();
    let base = mean(main);
    let accent = mean(
        bins.iter()
            .filter(|b| b[3] * 40 >= main[3])
            .max_by_key(|b| {
                let color = mean(b);
                let contrast: f32 = (0..3).map(|c| (color[c] - base[c]).powi(2)).sum();
                // Favor recurring chromatic tones over white lettering and specular highlights.
                let [bgr_min, _, bgr_max] = {
                    let mut sorted = color;
                    sorted.sort_by(f32::total_cmp);
                    sorted
                };
                let chroma = (bgr_max - bgr_min) / (bgr_max + 12.);
                let weight = 0.12 + chroma * 2.0;
                (contrast.sqrt() * weight * b[3] as f32) as u32
            })
            .unwrap(),
    );
    AlbumPalette { base, accent }
}
// Build the moving texture once per sleeve. Small bright details (e.g.
// gold type on navy) otherwise disappear into the mean during the blur.
fn side_backdrop(pixels: &mut [u8], w: usize, h: usize, palette: AlbumPalette) {
    let mut weight = 0.;
    let mut accent = [0.; 3];
    for p in pixels.chunks_exact(4).filter(|p| p[3] >= 128) {
        let [b, g, r] = [0, 1, 2].map(|c| p[c] as f32);
        let chroma = b.max(g).max(r) - b.min(g).min(r);
        let contrast = (0..3)
            .map(|c| (p[c] as f32 - palette.base[c]).abs())
            .fold(0., f32::max);
        let score = (contrast / 255.).powi(2) * (0.08 + chroma / 100.).powi(2);
        weight += score;
        for c in 0..3 {
            accent[c] += score * p[c] as f32;
        }
    }
    if weight > 0.0004 * (w * h) as f32 {
        accent = accent.map(|v| v / weight);
    } else {
        accent = palette.accent;
    }
    blur(pixels, w, h);
    let lift = |c: [f32; 3], min: f32| {
        let peak = c.into_iter().fold(1., f32::max);
        c.map(|v| v * (min / peak).clamp(1., 2.2))
    };
    let accent = lift(accent, 190.);
    let base = lift(palette.base, 110.);
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        let u = (i % w) as f32 / w as f32;
        let v = (i / w) as f32 / h as f32;
        // Broad pools rotate with the artwork and drift through the lyric panel.
        let pool = |x: f32, y: f32, r: f32| (-((u - x).powi(2) + (v - y).powi(2)) / r).exp();
        let warm = 0.72 * pool(0.32, 0.32, 0.035) + 0.58 * pool(0.75, 0.61, 0.025);
        let cool = 0.48 * pool(0.53, 0.52, 0.046);
        let color = [0, 1, 2].map(|c| {
            let detail = (p[c] as f32 * 1.22 + 0.14 * (p[c] as f32 - palette.base[c])).max(0.);
            detail * (1. - warm - cool) + accent[c] * warm + base[c] * cool
        });
        // Limit luminance under white lyrics even for very pale covers.
        let luma = 0.0722 * color[0] + 0.7152 * color[1] + 0.2126 * color[2];
        let gain = (170. / luma.max(1.)).min(1.);
        for c in 0..3 {
            p[c] = (color[c] * gain).round() as u8;
        }
        p[3] = 255;
    }
}

fn album_gradient(AlbumPalette { base, accent }: AlbumPalette) -> (u32, u32, Vec<u8>) {
    const N: usize = 128;
    let mut pixels = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
            let mix = 0.80 * (-4. * ((u - 0.53).powi(2) + (v - 0.36).powi(2))).exp();
            let shade = 1. - 0.6 * v * v - 0.28 * u * u;
            for c in 0..3 {
                pixels.push(((base[c] * (1. - mix) + accent[c] * mix) * shade).round() as u8);
            }
            pixels.push(255);
        }
    }
    (N as u32, N as u32, pixels)
}

fn rotate_clockwise(data: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut rotated = vec![0; data.len()];
    for (i, pixel) in data.chunks_exact(4).enumerate() {
        let dest = ((i % w) * h + (h - 1 - i / w)) * 4;
        rotated[dest..dest + 4].copy_from_slice(pixel);
    }
    rotated
}

// Three box passes on a small cover approximate a Gaussian, once per artwork.
fn blur(data: &mut [u8], w: usize, h: usize) {
    let mut temp = data.to_vec();
    for _ in 0..3 {
        for vertical in [false, true] {
            for y in 0..h {
                for x in 0..w {
                    let mut sum = [0u32; 4];
                    for delta in -5isize..=5 {
                        let u = if vertical {
                            x
                        } else {
                            x.saturating_add_signed(delta).min(w - 1)
                        };
                        let v = if vertical {
                            y.saturating_add_signed(delta).min(h - 1)
                        } else {
                            y
                        };
                        for c in 0..4 {
                            sum[c] += data[(v * w + u) * 4 + c] as u32;
                        }
                    }
                    for c in 0..4 {
                        temp[(y * w + x) * 4 + c] = (sum[c] / 11) as u8;
                    }
                }
            }
            data.copy_from_slice(&temp);
        }
    }
}

fn alpha(ink: u32, a: f32) -> u32 {
    (ink & 0xffffff) | (((a.clamp(0., 1.) * 255.) as u32) << 24)
}

struct Scene<'a> {
    g: &'a Gpu,
    lines: &'a [Line],
    roman: bool,
    pos: f64,
    ink: u32,
    x: f32,
    y: f32,
}
fn ease(t: f64) -> f32 {
    1. - (1. - t.clamp(0., 1.) as f32).powi(3)
}
fn glide(age: f64) -> f32 {
    if age >= 0.6 {
        return 1.;
    }
    let t = 12. * age.max(0.) as f32;
    1. - (1. + t) * (-t).exp()
}

impl Scene<'_> {
    fn cues(&self, i: usize) -> &[crate::lyrics::Word] {
        self.lines[i].display(self.roman).1
    }
    fn start(&self, i: usize) -> f64 {
        self.cues(i).first().map_or(self.lines[i].at, |w| w.at)
    }
    fn end(&self, i: usize) -> f64 {
        self.cues(i).last().map_or(self.lines[i].at, |w| w.at)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cold_start_and_delayed_frames_cannot_skip_desktop_fade() {
        let mut fade = super::DesktopFade::default();
        let now = std::time::Instant::now();
        let at = |ms| now + std::time::Duration::from_millis(ms);
        assert_eq!(fade.step(true, at(900)), (0., true));
        let (dim, active) = fade.step(true, at(1650));
        assert!(active && dim > 0. && dim < 0.03);
        let mut prev = dim;
        for i in 1..=30 {
            let (opacity, _) = fade.step(true, at(1650 + 16 * i));
            assert!(opacity >= prev && opacity - prev < 0.06);
            prev = opacity;
        }
        assert_eq!(prev, 1.);
        assert_eq!(fade.step(false, at(2130)), (1., true));
        assert_eq!(fade.step(false, at(2410)), (0., false));
    }

    use super::*;
    #[test]
    #[cfg(not(feature = "production"))]
    fn desktop_motion_captures() {
        let mut song = crate::lyrics::lrc("[00:02.00]one two");
        crate::lyrics::prepare_words(&mut song, 5.);
        assert!(!settled(Style::Lens, &song, false, 0.85));
        assert!(!settled(Style::Stars, &song, false, 2.05));
        assert!(settled(Style::BigWords, &song, false, 2.8));
        if std::env::var_os("KIEN_CAPTURE_DESKTOP_TEST").is_some() {
            unsafe {
                OleInitialize(null());
                let result = capture();
                OleUninitialize();
                result.unwrap();
            }
        }
    }
    #[test]
    fn glow_responds_to_attacks_and_relaxes_on_sustained_levels() {
        let mut beat = Beat::default();
        let mut clock = 0.;
        for _ in 0..90 {
            beat.update(0.12, 1. / 60., &mut clock);
        }
        let base = beat.pulse;
        let first = beat.update(0.84, 1. / 60., &mut clock);
        let rise = beat.update(0.84, 1. / 60., &mut clock);
        assert!(base < 0.01 && first > base && rise > first);
        for _ in 0..80 {
            beat.update(0.84, 1. / 60., &mut clock);
        }
        assert!(beat.pulse < 0.01);
        for _ in 0..40 {
            beat.update(0., 1. / 60., &mut clock);
        }
        assert!(beat.update(0.6, 1. / 60., &mut clock) > 0.12);
        assert!(beat.update(0.6, 1. / 60., &mut clock) > 0.4);
    }
    #[test]
    fn glow_recoil_scales_with_bass_and_resumes_forward_travel() {
        for fps in [30., 60., 120.] {
            let mut previous = 0.;
            for peak in [0.012, 0.045, 0.14, 0.48] {
                let mut beat = Beat::default();
                let mut clock = 0.;
                let dt = 1. / fps;
                for _ in 0..(fps * Beat::ATTACK).ceil() as usize {
                    beat.update(peak, dt, &mut clock);
                }
                let distance = crate::gpu::desktop::glow_front(clock as f32, beat.pulse);
                assert!(distance > previous && distance < crate::gpu::desktop::GLOW_RECOIL);
                previous = distance;
                beat.update(0., dt, &mut clock);
                assert!(crate::gpu::desktop::glow_front(clock as f32, beat.pulse) < distance);
            }
        }
    }
    #[test]
    fn side_loop_keeps_small_gold_accents_visible_on_navy() {
        let mut pixels = [59u8, 37, 21, 255].repeat(112 * 112);
        for p in pixels.chunks_exact_mut(4).step_by(22) {
            p.copy_from_slice(&[81, 149, 185, 255]);
        }
        let palette = album_palette(&pixels);
        side_backdrop(&mut pixels, 112, 112, palette);
        let frame = rotate_clockwise(&pixels, 112, 112);
        let sample = |time: f64| {
            let (x, y, size) = side_loop_frame(1., time);
            let index = (((0.265 - y) / size * 112.) as usize * 112
                + ((0.62 - x) / size * 112.) as usize)
                * 4;
            frame[index + 2] as i32 - frame[index] as i32
        };
        assert!(sample(0.) > 25);
        assert!(sample(6.) < 0);
        assert!(frame.chunks_exact(4).all(|p| p[3] == 255));
    }
    #[test]
    fn side_loop_is_seamless_and_covers_the_panel() {
        let extent = 1280.;
        assert_eq!(
            side_loop_frame(extent, 0.),
            side_loop_frame(extent, SIDE_LOOP)
        );
        assert_ne!(
            side_loop_frame(extent, 0.),
            side_loop_frame(extent, SIDE_LOOP / 2.)
        );
        for i in 0..720 {
            let (x, y, size) = side_loop_frame(extent, i as f64 / 60.);
            assert!(x <= 0. && y <= 0. && x + size >= extent && y + size >= extent);
        }
    }
    #[test]
    fn neon_accelerates_out_of_the_turn() {
        let mut beat = Beat::default();
        let mut clock = 0.;
        let mut frame = |peak| {
            let pulse = beat.update(peak, 1. / 60., &mut clock);
            crate::gpu::desktop::glow_front(clock as f32, pulse)
        };
        for _ in 0..3 {
            frame(0.5);
        }
        let peak = frame(0.5);
        let first = frame(0.);
        let second = frame(0.);
        assert!(peak > 0.035 && peak > first && first > second);
        assert!(peak - first < first - second);
    }
    #[test]
    fn glow_follows_work_area_unless_taskbar_hides() {
        let bounds = |work, hidden| glow_bounds((1920, 1080), 1.25, work, hidden);
        assert_eq!(bounds([0, 0, 1920, 1020], false), [0., 0., 1536., 816.]);
        assert_eq!(bounds([0, 0, 1920, 1020], true), [0., 0., 1536., 864.]);
        assert_eq!(bounds([60, 0, 1920, 1080], false), [48., 0., 1488., 864.]);
        assert_eq!(bounds([0, 60, 1920, 1080], false), [0., 48., 1536., 816.]);
        assert_eq!(bounds([0, 0, 1860, 1080], false), [0., 0., 1488., 864.]);
    }
    #[test]
    fn glow_tracks_cover_hue_and_keeps_gray_covers_neutral() {
        {
            for (pixel, dominant) in [
                ([5, 35, 170, 255], 0),
                ([12, 170, 30, 255], 1),
                ([190, 70, 10, 255], 2),
            ] {
                let mut sample = pixel.repeat(80);
                sample.extend([255, 255, 255, 255].repeat(10));
                for rgb in album_palette(&sample).glow() {
                    let [_, r, g, b] = rgb.to_be_bytes();
                    let channels = [r, g, b];
                    assert_eq!(channels[dominant], *channels.iter().max().unwrap());
                    assert!(r != b || g != b);
                }
            }
            for sample in [vec![], vec![0, 0, 0, 255], vec![180, 180, 180, 255]] {
                for rgb in album_palette(&sample).glow() {
                    let [_, r, g, b] = rgb.to_be_bytes();
                    assert!(r == g && g == b && r > 0);
                }
            }
        }
    }
    #[test]
    fn album_gradient_uses_dominant_color() {
        let mut sample = [20, 25, 210, 255].repeat(64);
        sample.extend([255, 0, 0, 0].repeat(100));
        let (_, _, pixels) = album_gradient(album_palette(&sample));
        assert!(pixels.chunks_exact(4).all(|p| p[2] > p[0] && p[3] == 255));
    }
    #[test]
    fn side_viewport_reserves_cover_controls_and_screen_edges() {
        for (w, h) in [
            (1920., 1080.),
            (3440., 1440.),
            (1280., 1024.),
            (900., 1600.),
        ] {
            let (x, y, width, height) = side_bounds(w, h);
            assert!(x > 0. && y > 0. && x + width < w && y + height < h);
            if w >= h * 1.15 {
                assert!(x > w * 0.445);
            } else {
                assert!(y > h * 0.54);
            }
        }
    }
    #[test]
    fn side_backdrop_turns_clockwise_without_flipping_channels() {
        let pixels: Vec<u8> = (0..6).flat_map(|i| [i, 1, 2, 255]).collect();
        let expected: Vec<u8> = [4, 2, 0, 5, 3, 1]
            .into_iter()
            .flat_map(|i| [i, 1, 2, 255])
            .collect();
        assert_eq!(rotate_clockwise(&pixels, 2, 3), expected);
    }
    #[test]
    fn blur_preserves_uniform_colors_and_softens_edges() {
        let mut pixels = [60; 8 * 4];
        blur(&mut pixels, 8, 1);
        assert_eq!(pixels, [60; 32]);
        pixels[0] = 255;
        blur(&mut pixels, 8, 1);
        assert!(pixels[0] < 255 && pixels[4] > 60);
    }
}

#[cfg(not(feature = "production"))]
pub unsafe fn capture() -> Result<(), String> {
    let root = std::path::Path::new("target/desktop-lyrics");
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let _graphics = crate::render::Canvas::new(8, 8, 1.)?;
    let profile = std::env::var_os("KIEN_PROFILE_LENS").is_some();
    let _notch = if profile {
        Some(Surface::open(0, (772, 263)).ok_or("Notch unavailable")?)
    } else {
        None
    };
    let size = if profile { (1920, 1080) } else { (960, 540) };
    let mut scene = Surface::open(0, size).ok_or("Desktop GPU capture failed")?;
    let media = Media {
        title: "After the Rain".into(),
        artist: "Kien".into(),
        playing: true,
        artwork: std::fs::read("../Assets/Brand/kien-icon.png")
            .ok()
            .map(Arc::new),
        ..Default::default()
    };
    let mut lines=crate::lyrics::lrc("[00:00.00]The city wakes\n[00:03.00]We follow silver clouds\n[00:06.00]Across the morning sky\n[00:09.00]The rain fades away\n[00:12.00]A new day begins");
    crate::lyrics::prepare_words(&mut lines, 15.);
    scene.renderer.reveal = 1.;
    if profile {
        // Deterministic full-resolution load, no playback or network required.
        let mode = std::env::var("KIEN_PROFILE_LENS").unwrap_or_default();
        let settings = DesktopLyrics {
            enabled: true,
            glow: !mode.contains("off"),
            style: if mode.contains("rush") {
                Style::Rush
            } else if mode.contains("lines") {
                Style::Lines
            } else {
                Style::Lens
            },
            ..Default::default()
        };
        scene.renderer.glow_area = Some([0., 0., 1600., 850.]);
        scene.renderer.notch = Some(GlowNotch {
            center: 800.,
            half_width: 85.,
            bottom: 32.,
            radius: 15.,
            shoulder: 12.,
        });
        let mut times = Vec::new();
        let start = Instant::now();
        if mode.contains("idle") {
            std::thread::sleep(Duration::from_secs(4));
            return Ok(());
        }
        if mode.contains("player") {
            scene.renderer.reveal = 0.;
        }
        let mut media = media;
        if mode.contains("blank") {
            media.artwork = None;
        }
        for i in 0..480 {
            let t = i as f64 / 60.;
            scene.renderer.glow_time = Some(t);
            scene.renderer.album_time = t;
            scene.renderer.pulse = preview_pulse(t);
            let now = Instant::now();
            scene.paint(settings, &media, &lines, false, t);
            if let Some(e) = scene.gpu.failure() {
                return Err(e);
            }
            if i >= 60 {
                times.push(now.elapsed().as_micros());
            }
            std::thread::sleep(
                Duration::from_secs_f64((i + 1) as f64 / 60.).saturating_sub(start.elapsed()),
            );
        }
        times.sort();
        eprintln!(
            "Desktop profile {mode} frame submission us: median={} p95={} over16ms={}",
            times[210],
            times[399],
            times.iter().filter(|&&t| t > 16667).count()
        );
        return Ok(());
    }
    for style in [
        Style::Lines,
        Style::BigWords,
        Style::Lens,
        Style::Stars,
        Style::Rush,
    ] {
        if std::env::var_os("KIEN_DESKTOP_FRAMES").is_some() {
            let frames = root.join("motion");
            std::fs::create_dir_all(&frames).map_err(|e| e.to_string())?;
            for j in 0..120 {
                let time = 5.1 + j as f64 / 30.;
                scene
                    .gpu
                    .request_capture(&frames.join(format!("{style:?}-{j}.png")));
                scene.paint(
                    DesktopLyrics {
                        enabled: true,
                        style,
                        ..Default::default()
                    },
                    &media,
                    &lines,
                    false,
                    time,
                );
                if let Some(e) = scene.gpu.failure() {
                    return Err(e);
                }
            }
        }
        for (time, label) in [
            (7.85, "Album"),
            (7.535, "Slide"),
            (5.99, "Turn"),
            (0.42, "Intro"),
            (8.61, "End"),
        ] {
            scene
                .gpu
                .request_capture(&root.join(format!("{style:?}-{label}.png")));
            scene.paint(
                DesktopLyrics {
                    enabled: true,
                    style,
                    ..Default::default()
                },
                &media,
                &lines,
                false,
                time,
            );
            if let Some(e) = scene.gpu.failure() {
                return Err(e);
            }
        }
    }
    let mut dense = crate::lyrics::lrc("[00:00.00]One two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty\n[00:04.00]Constellations uncover extraordinary possibilities");
    crate::lyrics::prepare_words(&mut dense, 7.);
    for (time, label) in [(3.72, "Rapid"), (4.14, "Long"), (6.92, "Hold")] {
        scene
            .gpu
            .request_capture(&root.join(format!("Stars-{label}.png")));
        scene.paint(
            DesktopLyrics {
                enabled: true,
                style: Style::Stars,
                ..Default::default()
            },
            &media,
            &dense,
            false,
            time,
        );
        if let Some(e) = scene.gpu.failure() {
            return Err(e);
        }
    }
    // Use a detailed rendered frame as a high-contrast album for readability checks.
    let busy = Media {
        artwork: Some(Arc::new(
            std::fs::read(root.join("Stars-Rapid.png")).map_err(|e| e.to_string())?,
        )),
        playing: false,
        position: 2.47,
        ..Default::default()
    };
    let frozen = busy.current_position();
    for (label, calm) in [("Busy", false), ("Paused", false), ("Calm", true)] {
        scene
            .gpu
            .request_capture(&root.join(format!("Stars-{label}.png")));
        scene.paint(
            DesktopLyrics {
                enabled: true,
                style: Style::Stars,
                reduce_star_motion: calm,
                glow: false,
            },
            &busy,
            &dense,
            false,
            busy.current_position(),
        );
        if let Some(e) = scene.gpu.failure() {
            return Err(e);
        }
    }
    if busy.current_position() != frozen {
        return Err("Paused lyrics advanced".into());
    }
    let transition_settings = DesktopLyrics {
        glow: true,
        ..Default::default()
    };
    scene.renderer.glow_area = Some(glow_bounds(
        (960, 540),
        scene.scale,
        [0, 0, 960, 510],
        false,
    ));
    scene.renderer.notch = Some(GlowNotch {
        center: 480. / scene.scale,
        half_width: 85.,
        bottom: 32.,
        radius: 15.,
        shoulder: 12.,
    });
    scene.renderer.glow_time = Some(3.1);
    scene.renderer.reveal = 0.;
    scene.paint(transition_settings, &busy, &[], false, 0.);
    let start = Instant::now();
    scene.renderer.change_album(&scene.gpu, start);
    for ms in [0, 425, 850] {
        scene
            .renderer
            .advance_album(&scene.gpu, start + Duration::from_millis(ms));
        scene
            .gpu
            .request_capture(&root.join(format!("Album-Fade-{ms}.png")));
        scene.paint(transition_settings, &media, &[], false, 0.);
        if let Some(e) = scene.gpu.failure() {
            return Err(e);
        }
    }
    if scene.renderer.previous.is_some() {
        return Err("Album transition failed to settle".into());
    }
    let mut preview = Preview::default();
    let canvas = crate::render::Canvas::new(820, 700, 1.)?;
    preview.show(&canvas, DesktopLyrics::default(), 0., 0., 560., 0.);
    let motion = std::env::var_os("KIEN_INTRO_FRAMES").is_some();
    if motion {
        std::fs::create_dir_all(root.join("motion")).map_err(|e| e.to_string())?;
    }
    for j in 0..if motion { 366 } else { 6 } {
        let (name, pos) = if j < 6 {
            (
                format!("Desktop-{j}.png"),
                [0.6, 2.995, 4.3, 5.6, 6.5, 7.9][j],
            )
        } else {
            (format!("motion/Intro-{}.png", j - 6), (j - 6) as f64 / 60.)
        };
        let style = match j {
            4 | 6.. => Style::Stars,
            5 => Style::Lens,
            _ => Style::Lines,
        };
        let g = &scene.gpu;
        g.request_capture(&root.join(name));
        g.clear();
        preview.renderer.reveal = player::ease_cover((pos - 2.715) as f32);
        preview.renderer.draw(
            g,
            1600.,
            900.,
            DesktopLyrics {
                enabled: true,
                style,
                ..Default::default()
            },
            &preview.media,
            &preview.lines,
            false,
            pos,
            true,
        );
        g.present();
        if let Some(e) = g.failure() {
            return Err(e);
        }
    }
    let g = &scene.gpu;
    g.request_capture(&root.join("Lyric-Icons.png"));
    g.clear();
    g.rect(0., 0., 1600., 900., 0., 0xff141522);
    for (index, key) in [
        "brain",
        "music",
        "sun",
        "night",
        "star",
        "cloud",
        "cry",
        "fire",
        "lightning",
        "lights",
        "love",
        "broken",
        "smile",
        "eye",
        "time",
        "home",
        "world",
        "car",
        "plane",
        "walk",
        "phone",
        "mail",
        "camera",
        "person",
        "people",
        "lock",
        "key",
        "bell",
        "coffee",
        "book",
        "up",
        "down",
        "left",
        "right",
        "king",
        "diamond",
        "flower",
        "leaf",
        "tree",
        "mountain",
        "waves",
        "butterfly",
        "bird",
        "snow",
        "rain",
        "wind",
        "kiss",
        "hand",
        "sad",
        "laugh",
        "ghost",
        "death",
        "forever",
        "ring",
        "gift",
        "headphones",
        "mic",
        "city",
        "rocket",
        "bed",
    ]
    .iter()
    .enumerate()
    {
        let x = 80. + (index % 10) as f32 * 160.;
        let y = 75. + (index / 10) as f32 * 150.;
        g.lyric_icon(
            crate::word_motion::symbol(key).unwrap(),
            x,
            y,
            96.,
            0xffffffff,
        );
    }
    g.present();
    preview.renderer.reveal = 0.;
    preview.renderer.split = 1.;
    let mut brain = crate::lyrics::lrc("[00:00.00]Brain\n[00:02.00]Mind");
    crate::lyrics::prepare_words(&mut brain, 4.);
    for (name, song, time, style) in [
        ("Side-Brain.png", &brain, 0.8, Style::BigWords),
        ("Side-Mind.png", &brain, 2.8, Style::Lens),
        ("Player-Side-Hover.png", &preview.lines, 7.5, Style::Lines),
        ("Player-Side.png", &preview.lines, 7.5, Style::Lines),
        ("Player-Side-Start.png", &preview.lines, 7.82, Style::Lines),
        ("Player-Side-Mid.png", &preview.lines, 8.1, Style::Lines),
        ("Player-Side-End.png", &preview.lines, 8.55, Style::Lines),
        ("Player-Side-Long.png", &dense, 2.7, Style::Lines),
        ("Side-BigWords.png", &dense, 4.65, Style::BigWords),
        ("Side-Lens.png", &dense, 4.65, Style::Lens),
        ("Side-Rush.png", &dense, 3.72, Style::Rush),
        ("Side-Stars.png", &dense, 3.72, Style::Stars),
        ("Glow-A.png", &preview.lines, 6.4, Style::Stars),
        ("Glow-B.png", &preview.lines, 8.1, Style::Stars),
        ("Glow-Controls.png", &preview.lines, 5.16, Style::Stars),
        ("Glow-Thumbnail.png", &preview.lines, 6.3, Style::Stars),
    ] {
        let thumbnail = name == "Glow-Thumbnail.png";
        preview.renderer.split = if thumbnail { 0. } else { 1. };
        preview.renderer.reveal = if thumbnail { 1. } else { 0. };
        preview.renderer.hover = if matches!(name, "Player-Side-Hover.png" | "Glow-Controls.png") {
            [0., 0., 1., 0., 0., 1.]
        } else {
            [0.; 6]
        };
        g.request_capture(&root.join(name));
        g.clear();
        preview.renderer.draw(
            g,
            1600.,
            900.,
            DesktopLyrics {
                style,
                glow: name.starts_with("Glow-"),
                ..Default::default()
            },
            &preview.media,
            song,
            false,
            time,
            true,
        );
        g.present();
        if let Some(e) = g.failure() {
            return Err(e);
        }
    }
    // A long centered word exposes reuse of a narrow Side displacement
    // map when returning to fullscreen on the very same GPU surface.
    for (name, split) in [
        ("Lens-Desktop-Return.png", 0.),
        ("Lens-Side-Return.png", 1.),
    ] {
        preview.renderer.split = split;
        preview.renderer.reveal = 1. - split;
        g.request_capture(&root.join(name));
        g.clear();
        preview.renderer.draw(
            g,
            1600.,
            900.,
            DesktopLyrics {
                style: Style::Lens,
                ..Default::default()
            },
            &preview.media,
            &dense,
            false,
            4.65,
            true,
        );
        g.present();
        if let Some(e) = g.failure() {
            return Err(e);
        }
        #[cfg(test)]
        {
            let data = std::fs::read(root.join(name)).map_err(|e| e.to_string())?;
            let (w, h, p) = crate::render::cover_pixels(&data, 1600.).unwrap();
            let mut left = w;
            let mut right = 0;
            for y in h * 43 / 100..h * 56 / 100 {
                for x in 0..w {
                    let i = ((y * w + x) * 4) as usize;
                    if p[i..i + 3].iter().all(|&v| v > 235) {
                        left = left.min(x);
                        right = right.max(x);
                    }
                }
            }
            let center = if split == 0. { 0.5 } else { 0.715 };
            assert!(
                right > left && (((left + right) as f32 / (2. * w as f32)) - center).abs() < 0.04,
                "{name}: active word outside center: {left}..{right} of {w}"
            );
        }
    }
    preview.renderer.reveal = 0.;
    preview.renderer.split = 0.;
    {
        g.request_capture(&root.join("Desktop-No-Lyrics.png"));
        g.clear();
        preview.renderer.draw(
            g,
            1600.,
            900.,
            DesktopLyrics {
                enabled: true,
                style: Style::Lines,
                ..Default::default()
            },
            &preview.media,
            &[],
            false,
            95.,
            true,
        );
        g.present();
        if let Some(e) = g.failure() {
            return Err(e);
        }
    }
    preview.media.playing = false;
    for (index, icon) in ["Side", "Previous", "Play", "Next", "Exit"]
        .iter()
        .enumerate()
    {
        preview.renderer.hover = [0.; 6];
        preview.renderer.hover[index] = 1.;
        g.request_capture(&root.join(format!("Hover-{icon}.png")));
        g.clear();
        preview.renderer.draw(
            g,
            1600.,
            900.,
            DesktopLyrics {
                ..Default::default()
            },
            &preview.media,
            &preview.lines,
            false,
            95.,
            true,
        );
        g.present();
        if let Some(e) = g.failure() {
            return Err(e);
        }
    }
    // Inspect the glass edge and controls at high DPI.
    preview.renderer.hover = [0.; 6];
    g.request_capture(&root.join("Player-Glass.png"));
    g.clear();
    g.begin_page(1., 0., -826., 4., 800., 450.);
    preview.renderer.draw(
        g,
        1600.,
        900.,
        DesktopLyrics {
            ..Default::default()
        },
        &preview.media,
        &preview.lines,
        false,
        95.,
        true,
    );
    g.end_page();
    g.present();
    if let Some(e) = g.failure() {
        return Err(e);
    }
    crate::settings_ui::capture(&Default::default(), root)?;
    // Verify DirectComposition on the actual Explorer host without showing
    // the test scene or changing the user's preferences.
    let mut glass = false;
    let available = host()
        .and_then(|p| Surface::open(p, (96, 54)))
        .is_some_and(|mut s| {
            s.paint(
                DesktopLyrics {
                    ..Default::default()
                },
                &media,
                &lines,
                false,
                0.5,
            );
            // Reverse the fade halfway through on the actual composition surface.
            let start = Instant::now();
            let mid = start + Duration::from_millis(240);
            let faded = s.fade(true, start)
                && s.opacity == 0.
                && (1..=6).all(|i| s.fade(true, start + Duration::from_millis(i * 40)))
                && (s.opacity - 0.5).abs() < 0.001
                && s.fade(false, mid)
                && (s.opacity - 0.5).abs() < 0.001
                && !s.fade(false, mid + Duration::from_millis(280))
                && s.opacity == 0.;
            glass = s.gpu.has_player_glass() && s.gpu.failure().is_none();
            faded
                && s.alive()
                && s.place(false)
                && IsWindowVisible(s.hwnd) == 0
                && GetWindow(child(s.parent, 0, "SysListView32"), 3) == s.hwnd
                && GetWindowLongPtrW(s.hwnd, -20) & 0x20 == 0
                && player::procedure(s.hwnd, WM_NCHITTEST, 0, 0) == -1
        });
    let buttons = player::verify(scene.hwnd);
    if !buttons {
        return Err("Desktop player hit test failed".into());
    }
    let screen = (GetSystemMetrics(0), GetSystemMetrics(1));
    let bounds = desktop_glow_area(screen, 1.);
    std::fs::write(
        root.join("host.txt"),
        format!("hidden layer above desktop icons: {available}, playback controls: {buttons}, native player glass: {glass}, screen: {screen:?}, glow: {bounds:?}"),
    )
    .map_err(|e| e.to_string())
}
