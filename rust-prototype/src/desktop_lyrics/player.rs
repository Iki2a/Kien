use super::*;
use crate::model::MediaCommand;
pub const PLAYER_MESSAGE: u32 = 0x8073;
pub(super) const COVER: usize = 0xd350;
pub(super) const BLUR: usize = 0xd351;
pub(super) const PALETTE: usize = 0xd354;

// Drive the handoff from the click, independently of playback and seeking.
#[derive(Default)]
pub(super) struct Reveal {
    requested: bool,
    opened: bool,
    changed: Option<Instant>,
    resume: Option<Instant>,
}
impl Reveal {
    pub(super) fn toggle(&mut self) {
        if self.resume.take().is_none() {
            self.requested = !self.requested;
        }
    }
    pub(super) fn next_track(&mut self, now: Instant) {
        self.opened = false;
        self.changed = None;
        self.resume = self.requested.then_some(now + Duration::from_millis(900));
    }
    pub(super) fn automatic(&self) -> bool {
        self.resume.is_some()
    }
    pub(super) fn update(&mut self, now: Instant, available: bool) -> f32 {
        if let Some(deadline) = self.resume {
            if !available || now < deadline {
                return 0.;
            }
            self.resume = None;
        }
        let open = self.requested && available;
        if open != self.opened {
            self.opened = open;
            self.changed = Some(now);
        }
        let elapsed = self
            .changed
            .map_or(1., |t| now.saturating_duration_since(t).as_secs_f32());
        if elapsed >= 0.56 {
            self.changed = None;
        }
        let p = ease_cover(elapsed);
        if self.opened {
            p
        } else {
            1. - p
        }
    }
    pub(super) fn moving(&self) -> bool {
        self.changed.is_some()
    }
}
pub(super) fn ease_cover(seconds: f32) -> f32 {
    let t = (seconds / 0.56).clamp(0., 1.);
    (t * t * t * (10. + t * (-15. + 6. * t))).clamp(0., 1.)
}

pub fn album(w: f32, h: f32, t: f32) -> (f32, f32, f32) {
    let unit = (h / 900.).min(w / 540.);
    let side = (378. - 312. * t) * unit;
    let x = w / 2. + (w / 2. - 99. * unit) * t - side / 2.;
    let y = h / 2. - 80. * unit + (h / 2. - 56. * unit) * t - side / 2.;
    (x, y, side)
}
pub(super) unsafe fn cover(media: &Media, demo: bool) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h, data) = pixels(media, demo, if demo { 960 } else { 1600 })?;
    Some(super::artwork::prepare(w, h, data))
}

pub(super) unsafe fn pixels(media: &Media, demo: bool, side: usize) -> Option<(u32, u32, Vec<u8>)> {
    if !demo {
        return crate::render::cover_pixels(media.artwork.as_ref()?, side as f32);
    }
    // The preview uses an original dusk landscape, independent of playback.
    let mut pixels = Vec::with_capacity(side * side * 4);
    for j in 0..side {
        for i in 0..side {
            let (x, y) = (i as f32 / side as f32, j as f32 / side as f32);
            let sun = (x - 0.64).hypot(y - 0.43);
            let mut rgb = [45. + 225. * y, 56. + 103. * y, 116. + 29. * y];
            if sun < 0.135 {
                rgb = [255., 235., 188.];
            }
            for k in 0..5 {
                let n = k as f32;
                let ridge = 0.49
                    + 0.09 * n
                    + 0.08 * (x * 5. + n * 2.).sin()
                    + 0.018 * (x * 21. + n).cos()
                    + 0.005 * (x * 89.).sin();
                if y > ridge {
                    rgb = [133. - 30. * n, 73. - 13. * n, 121. - 20. * n];
                }
            }
            let grain = ((i * 173 + j * 137 + i * j * 31) % 13) as f32 - 6.;
            for v in rgb.into_iter().rev() {
                pixels.push((v + grain) as u8);
            }
            pixels.push(255);
        }
    }
    Some((side as u32, side as u32, pixels))
}
const PANEL_HEIGHT: f32 = 184.;
const BAR_HALF: f32 = 141.;
const BAR_Y: f32 = 95.;
const BUTTON_Y: f32 = 144.;
const SIDE_SCALE: f32 = 0.76;
const SIDE_LIFT: f32 = 40.;
pub(super) fn side_size(w: f32, h: f32) -> f32 {
    h.min(w * 0.60)
}
struct Layout {
    cx: f32,
    top: f32,
    u: f32,
}
impl Layout {
    fn new(w: f32, h: f32) -> Self {
        let u = (h / 900.).min(w / 540.);
        Self {
            cx: w / 2.,
            top: h / 2. + 144. * u,
            u: u * 0.68,
        }
    }
    fn at(w: f32, h: f32, split: f32) -> Self {
        let mut layout = Self::new(w, h);
        if w >= h * 1.15 {
            layout.cx += (side_size(w, h) - w) * 0.5 * split;
            layout.top += (h * 0.76 - layout.top) * split;
        } else {
            layout.top += (h * 0.315 - layout.top) * split;
        }
        layout
    }
    fn cover(&self, w: f32, h: f32, t: f32, split: f32) -> (f32, f32, f32) {
        let (x, y, size) = album(w, h, t);
        let s = split * (1. - t);
        let side = if w >= h * 1.15 {
            side_size(w, h)
        } else {
            (0.25 * h).min(w * 0.85)
        };
        let cy = if w >= h * 1.15 { side * 0.5 } else { h * 0.169 };
        (
            x + (self.cx - w * 0.5) * (1. - t) + (size - side) * s * 0.5,
            y + (cy - side * 0.5 - y) * s,
            size + (side - size) * s,
        )
    }
    // Side view uses the resting seek bar as its anchor. Keep the
    // drawing and hit regions in the same coordinate space at every DPI.
    fn strip(w: f32, h: f32) -> Self {
        let wide = w >= h * 1.15;
        let width = SIDE_SCALE
            * if wide {
                (w * 0.29).min(h * 0.5)
            } else {
                (w * 0.75).min(h * 0.44)
            };
        let u = width / 460.;
        let bar = if wide { h * 0.887 } else { h * 0.493 };
        Self {
            cx: if wide {
                w * 0.015 + width / 2.
            } else {
                w * 0.5
            },
            top: bar,
            u,
        }
    }
    fn strip_bar(&self, reveal: f32) -> f32 {
        self.top - SIDE_LIFT * reveal * self.u
    }
    fn strip_buttons(&self, reveal: f32) -> Self {
        let u = self.u;
        let center = self.top + (32. + 25. * (1. - reveal)) * u;
        Self {
            cx: self.cx,
            top: center - BUTTON_Y * u,
            u,
        }
    }
    fn strip_targets(&self, reveal: f32) -> [(f32, f32, f32, f32); 6] {
        let mut targets = self.strip_buttons(reveal).targets();
        targets[3] = (
            self.cx - 230. * self.u,
            self.strip_bar(reveal) - 13. * self.u,
            460. * self.u,
            26. * self.u,
        );
        targets
    }
    fn targets(&self) -> [(f32, f32, f32, f32); 6] {
        let (x, y, u) = (self.cx, self.top, self.u);
        [
            (-140., BUTTON_Y - 30., 88., 64.),
            (-44., BUTTON_Y - 30., 88., 64.),
            (52., BUTTON_Y - 30., 88., 64.),
            (-BAR_HALF, BAR_Y - 17., 2. * BAR_HALF, 34.),
            (-218., BUTTON_Y - 30., 72., 64.),
            (146., BUTTON_Y - 30., 72., 64.),
        ]
        .map(|(a, b, w, h)| (x + a * u, y + b * u, w * u, h * u))
    }
}
pub(super) fn panel_size(w: f32, h: f32) -> (f32, f32, f32) {
    let u = Layout::new(w, h).u;
    (460. * u, PANEL_HEIGHT * u, 29. * u)
}
fn clock(secs: f64) -> String {
    let s = secs.max(0.) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
pub(super) unsafe fn draw(
    g: &Gpu,
    m: &Media,
    w: f32,
    h: f32,
    pos: f64,
    t: f32,
    ink: u32,
    demo: bool,
    has_lyrics: bool,
    split: f32,
    hover: [f32; 6],
    old: Option<&PreviousAlbum>,
    wallpaper: Option<impl Fn(f32)>,
    glow: impl FnOnce(),
) {
    let layout = Layout::at(w, h, split);
    let u = layout.u;
    let (x, y, side) = layout.cover(w, h, t, split);
    let bleed = if w >= h * 1.15 { split * (1. - t) } else { 0. };
    let radius = side * 0.045 * (1. - bleed);
    let light = ink != 0xffffffff;
    let panel = if light { 0xffe9e9ed } else { 0xff242429 };
    let cover = |offset: f32| {
        let x = x + offset;
        if bleed > 0. {
            let edge = x + side;
            g.begin_cover_fade(edge - side * 0.30 * bleed, edge, h);
            if side_size(w, h) < h {
                g.begin_sleeve_fade(x, y, side, bleed);
            }
        }
        let draw_cover = |m: &Media, key: usize| {
            if bleed < 1. || (m.artwork.is_none() && !demo) {
                g.rect(
                    x,
                    y,
                    side,
                    side,
                    radius,
                    alpha(
                        panel,
                        if m.artwork.is_some() || demo {
                            1. - bleed
                        } else {
                            1.
                        },
                    ),
                );
            }
            if m.artwork.is_some() || demo {
                g.image(
                    COVER + key,
                    || cover(m, demo),
                    x,
                    y,
                    side,
                    bleed == 0.,
                    radius,
                );
            } else {
                g.text(
                    "\u{266b}",
                    x,
                    y,
                    side,
                    side,
                    side * 0.42,
                    true,
                    alpha(ink, 0.7),
                    true,
                );
            }
        };
        if let Some(prev) = old {
            draw_cover(&prev.art, OLD);
            g.begin_page(prev.mix, 0., 0., 1., 0., 0.);
        }
        draw_cover(m, if demo { 2 } else { 0 });
        if old.is_some() {
            g.end_page();
        }
        if bleed > 0. {
            g.rect(x, y, side, side, radius, alpha(0xff000000, 0.17 * bleed));
            if side_size(w, h) < h {
                g.end_content();
            }
            g.end_content();
        }
    };
    // The full-height Side sleeve belongs to the backdrop. The floating
    // thumbnail and the controls must stay in front of the edge lighting.
    if bleed > 0. {
        cover(0.);
        glow();
    } else {
        glow();
        cover(0.);
    }
    let buttons = |cx: f32, cy: f32, u: f32, ink: u32| {
        let light = ink != 0xffffffff;
        let radius = (25. + hover[2] * 1.5) * u;
        g.circle(
            cx - radius,
            cy - radius,
            2. * radius,
            alpha(ink, 0.045 + 0.035 * hover[2]),
        );
        g.glass_rim(
            cx - radius,
            cy - radius,
            2. * radius,
            2. * radius,
            radius,
            1.25 * u,
            light,
        );
        // The glow follows the full clickable area, including the space around each glyph.
        for (offset, amount) in [-182., -96., 0., 96., 182.].into_iter().zip(hover) {
            if amount <= 0.001 {
                continue;
            }
            let x = cx + offset * u;
            let halo = if light { 0xff486bcf } else { 0xffffffff };
            g.effect(Pass::Blur(9. * u), || {
                g.circle(
                    x - 15. * u,
                    cy - 15. * u,
                    30. * u,
                    alpha(halo, 0.19 * amount),
                );
            });
        }
        // Side toggles synced lines. Keep the small icons inside generous hit areas.
        let left = cx - 182. * u;
        let right = cx + 182. * u;
        let glyph = alpha(ink, if has_lyrics { 0.93 } else { 0.32 });
        if split > 0. {
            g.rect(
                left - 18. * u,
                cy - 16. * u,
                36. * u,
                32. * u,
                9. * u,
                alpha(ink, 0.16 * split),
            );
        }
        g.rect(left - 10. * u, cy - 7. * u, 7. * u, 14. * u, 2. * u, glyph);
        for dy in [-6., 0., 6.] {
            g.line(
                left + u,
                cy + dy * u,
                left + 10. * u,
                cy + dy * u,
                2. * u,
                glyph,
            );
        }
        crate::icons::monitor(|x, y, xx, yy| {
            g.line(
                right + (x - 10.) * u,
                cy + (y - 10.) * u,
                right + (xx - 10.) * u,
                cy + (yy - 10.) * u,
                1.8 * u,
                alpha(ink, 0.94),
            );
        });
        let tri = |center: f32, dir: f32, dim: f32| {
            // Round the three tips with the GPU's round line caps.
            let d = dim * u;
            let points = [
                (center - dir * 0.56 * d, cy - 0.72 * d),
                (center + dir * 0.7 * d, cy),
                (center - dir * 0.56 * d, cy + 0.72 * d),
            ];
            g.polygon(&points, ink);
            for i in 0..3 {
                let (x, y) = points[i];
                let (a, b) = points[(i + 1) % 3];
                g.line(x, y, a, b, d * 0.54, ink);
            }
        };
        for dir in [-1., 1.] {
            for shift in [-6.7, 6.7] {
                tri(cx + (dir * 96. + shift) * u, dir, 8.7);
            }
        }
        if m.playing {
            for shift in [-7.5, 2.] {
                g.rect(cx + shift * u, cy - 10. * u, 5.5 * u, 20. * u, 1.8 * u, ink);
            }
        } else {
            tri(cx + u, 1., 11.);
        }
    };
    let side_alpha = split * (1. - t);
    if side_alpha > 0. {
        let strip = Layout::strip(w, h);
        let u = strip.u;
        let bar = strip.strip_bar(hover[5]);
        let left = strip.cx - 230. * u;
        let width = 460. * u;
        let ink = if w >= h * 1.15 { 0xffffffff } else { ink };
        g.begin_page(side_alpha, 0., (1. - side_alpha) * 16. * u, 1., 0., 0.);
        if w >= h * 1.15 {
            g.begin_cover_fade(w * 0.31, w * 0.455, h);
            g.side_shade(w * 0.46, h, strip.top - 245. * u);
            g.end_content();
        }
        let label = |s: &str, dy: f32, size: f32, bold: bool, opacity: f32, right: bool| {
            let size = size * u;
            let mut value = s.to_owned();
            if g.measure_text(s, size, bold) > width {
                while !value.is_empty() && g.measure_text(&value, size, bold) > width - size {
                    value.pop();
                }
                value.push('\u{2026}');
            }
            let x = if right {
                left + width - g.measure_text(&value, size, bold)
            } else {
                left
            };
            g.text(
                &value,
                x,
                bar + dy * u - size * 0.8,
                width,
                size * 1.6,
                size,
                bold,
                alpha(ink, opacity),
                false,
            );
        };
        label(&m.title, -57., 23., true, 1., false);
        label(&m.artist, -32., 16., false, 0.76, false);
        let track = if ink == 0xffffffff {
            0x43ffffff
        } else {
            0x55000000
        };
        g.rect(left, bar - 4. * u, width, 8. * u, 4. * u, track);
        if m.duration > 0. {
            let fill = (pos / m.duration).clamp(0., 1.) as f32;
            g.clip(left, bar - 5. * u, width * fill, 10. * u);
            g.rect(left, bar - 4. * u, width, 8. * u, 4. * u, 0xffffffff);
            g.unclip();
        }
        label(&clock(pos), 18., 12.5, false, 0.75, false);
        label(&clock(m.duration), 18., 12.5, false, 0.75, true);
        if hover[5] > 0. {
            g.begin_page(hover[5], 0., 0., 1., 0., 0.);
            let row = strip.strip_buttons(hover[5]);
            buttons(row.cx, row.top + BUTTON_Y * row.u, row.u, ink);
            g.end_page();
        }
        g.end_page();
    }
    let exit = (t * 1.58).max(split).min(1.);
    if exit < 1. {
        let py = layout.top;
        let cx = layout.cx;
        let dx = w * 0.205 * exit;
        let (width, height, r) = panel_size(w, h);
        let left = cx - width * 0.5;
        let text = |s: &str, dx: f32, dy: f32, width: f32, size: f32, bold: bool, a: f32| {
            let mut label = s.to_owned();
            if g.measure_text(s, size * u, bold) > width * u {
                while !label.is_empty()
                    && g.measure_text(&label, size * u, bold) > (width - size) * u
                {
                    label.pop();
                }
                label.push('\u{2026}');
            }
            g.text(
                &label,
                cx + (dx - width / 2.) * u,
                py + (dy - size * 0.8) * u,
                width * u,
                size * 1.6 * u,
                size * u,
                bold,
                alpha(ink, a),
                true,
            );
        };
        let controls = || {
            // A low tint leaves the live album colors visible through the glass.
            let tint = if light { 0x28111c31 } else { 0x0d050608 };
            g.rect(left, py, width, height, r, tint);
            if bleed > 0. {
                g.rect(
                    left,
                    py,
                    width,
                    height,
                    r,
                    alpha(if light { 0xffffffff } else { 0xff050608 }, bleed * 0.34),
                );
            }
            g.glass_rim(left, py, width, height, r, 1.55 * u, light);
            text(&m.title, 0., 29., 413., 25., true, 1.);
            text(&m.artist, 0., 61., 406., 20., false, 0.90);
            text(&clock(pos), -184., BAR_Y, 76., 17., false, 0.92);
            text(&clock(m.duration), 184., BAR_Y, 76., 17., false, 0.92);
            let bar = |ratio: f32, color| {
                g.rect(
                    cx - BAR_HALF * u,
                    py + (BAR_Y - 3.) * u,
                    2. * BAR_HALF * ratio * u,
                    6. * u,
                    3. * u,
                    color,
                )
            };
            bar(1., if light { 0x55000000 } else { 0x45ffffff });
            if m.duration > 0. {
                bar((pos / m.duration).clamp(0., 1.) as f32, 0xffffffff);
            }
            let cy = py + BUTTON_Y * u;
            buttons(cx, cy, u, ink);
        };
        if g.has_player_glass() {
            g.player_panel(left - dx, py, 1. - exit, || {
                g.begin_page(1., -dx, 0., 1., 0., 0.);
                controls();
                g.end_page();
            });
        } else {
            // Offscreen previews and unsupported composition hosts.
            g.begin_page(1. - exit, -dx, 0., 1., 0., 0.);
            if wallpaper.is_some() || bleed > 0. {
                let sigma = crate::settings_ui::BACKDROP_BLUR * u;
                let pad = sigma * 3.;
                g.begin_panel(left, py, width, height, r);
                g.effect(Pass::Blur(sigma), || {
                    g.clip(left - pad, py - pad, width + 2. * pad, height + 2. * pad);
                    if let Some(wallpaper) = wallpaper {
                        wallpaper(dx);
                    }
                    if bleed > 0. {
                        cover(dx);
                    }
                    g.unclip();
                });
                g.end_content();
            }
            controls();
            g.end_page();
        }
    } else if g.has_player_glass() {
        g.player_panel(0., 0., 0., || {});
    }
}

pub struct Preview {
    reveal: Reveal,
    pub(super) renderer: Renderer,
    pub(super) lines: Vec<Line>,
    pub(super) media: Media,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            reveal: Self::lyrics_open(),
            renderer: Renderer {
                reveal: 1.,
                ..Default::default()
            },
            lines: Vec::new(),
            media: Media::default(),
        }
    }
}
impl Preview {
    fn lyrics_open() -> Reveal {
        Reveal {
            requested: true,
            opened: true,
            ..Default::default()
        }
    }
    pub fn toggle(&mut self) {
        self.reveal.toggle();
    }
    pub fn reset(&mut self) {
        self.reveal = Self::lyrics_open();
        self.renderer.reveal = 1.;
    }
    pub fn target(&self) -> Option<(f32, f32, f32)> {
        (!self.reveal.moving()).then(|| album(1600., 900., self.renderer.reveal))
    }

    pub unsafe fn show(
        &mut self,
        canvas: &crate::render::Canvas,
        settings: DesktopLyrics,
        x: f32,
        y: f32,
        w: f32,
        elapsed: f64,
    ) {
        self.renderer.reveal = self.reveal.update(Instant::now(), true);
        let pos = if self.renderer.reveal > 0. {
            2.8 + (elapsed + 0.6).rem_euclid(12.2)
        } else {
            elapsed.rem_euclid(192.)
        };
        if self.lines.is_empty() {
            self.lines=crate::lyrics::lrc("[00:02.80]The city wakes again\n[00:05.40]We follow silver clouds\n[00:08.10]Across the morning sky\n[00:10.90]The rain fades away\n[00:13.00]A new day begins");
            crate::lyrics::prepare_words(&mut self.lines, 15.);
            self.media = Media {
                title: "After the Rain".into(),
                artist: "Kien".into(),
                duration: 192.,
                playing: true,
                ..Default::default()
            };
        }
        let h = w * 9. / 16.;
        canvas.rect(x - 1., y - 1., w + 2., h + 2., 15., 0x35ffffff);
        if let Some(g) = canvas.desktop_gpu() {
            g.begin_panel(x, y, w, h, 14.);
            g.begin_page(1., x, y, w / 1600., 0., 0.);
            self.renderer.preview_time = Some(elapsed);
            self.renderer.draw(
                g,
                1600.,
                900.,
                settings,
                &self.media,
                &self.lines,
                false,
                pos,
                true,
            );
            self.renderer.preview_time = None;
            g.end_page();
            g.end_content();
        } else {
            canvas.rect(x, y, w, h, 14., 0xff111116);
            let i = self.lines.partition_point(|l| l.at <= pos);
            canvas.text(
                if i == 0 || self.renderer.reveal == 0. {
                    &self.media.title
                } else {
                    &self.lines[i - 1].text
                },
                x,
                y,
                w,
                h,
                20.,
                true,
                0xffffffff,
                true,
            );
        }
    }
}

// Hit-test the DirectComposition window itself. Separate input windows
// occlude the image beneath them when Explorer clips its child windows.
const OWNER: i32 = -21; // GWLP_USERDATA
const MODE: i32 = 0;
const PRESSED: i32 = std::mem::size_of::<isize>() as i32;
const HOT: i32 = 2 * PRESSED;
const SIDE_HOVER_TIMER: usize = 1;
// Share the rendered animation position with Win32 pointer events.
const REVEAL: i32 = 3 * PRESSED;
pub(super) const EXTRA: i32 = 4 * PRESSED;
const ICON_IDS: [isize; 5] = [6, 2, 3, 4, 7];

unsafe fn update_hover(hwnd: Hwnd, id: isize) {
    let hot = if ICON_IDS.contains(&id) {
        id
    } else if GetWindowLongPtrW(hwnd, MODE) == 3 && (id == 5 || id == 8) {
        8
    } else {
        0
    };
    if GetWindowLongPtrW(hwnd, HOT) == hot {
        return;
    }
    let previous = SetWindowLongPtrW(hwnd, HOT, hot);
    // Most of the desktop window returns HTTRANSPARENT. Crossing out of
    // the strip can stop mouse messages without leaving the full HWND.
    if hot == 0 {
        KillTimer(hwnd, SIDE_HOVER_TIMER);
    } else if previous == 0 && GetWindowLongPtrW(hwnd, MODE) == 3 {
        SetTimer(hwnd, SIDE_HOVER_TIMER, 40, null());
    }
    if hot != 0 {
        let mut track = TrackMouse {
            size: std::mem::size_of::<TrackMouse>() as u32,
            flags: 2,
            hwnd,
            hover_time: 0,
        };
        TrackMouseEvent(&mut track);
    }
    // Zero is a repaint request, never a media command.
    PostMessageW(
        GetWindowLongPtrW(hwnd, OWNER),
        PLAYER_MESSAGE,
        hwnd as usize,
        0,
    );
}

#[derive(Default)]
pub(super) struct Hover {
    fades: [crate::visual_effects::HoverFade; 6],
}
impl Hover {
    pub(super) unsafe fn sample(
        &mut self,
        hwnd: Hwnd,
        now: Instant,
        moving: bool,
    ) -> ([f32; 6], bool) {
        let id = if moving {
            0
        } else {
            GetWindowLongPtrW(hwnd, HOT)
        };
        self.fades[5].set(id != 0 && GetWindowLongPtrW(hwnd, MODE) == 3, now);
        for (icon, fade) in ICON_IDS.iter().zip(&mut self.fades) {
            fade.set(*icon == id, now);
        }
        let values = self.fades.each_ref().map(|fade| fade.value(now));
        let bits = values[5].to_bits() as isize;
        if GetWindowLongPtrW(hwnd, REVEAL) != bits {
            SetWindowLongPtrW(hwnd, REVEAL, bits);
        }
        (values, self.fades.iter().any(|fade| fade.active(now)))
    }
}
pub(super) unsafe fn configure(
    hwnd: Hwnd,
    owner: Hwnd,
    moving: bool,
    small: bool,
    split: bool,
    lyrics: bool,
) {
    let mode = if moving {
        0
    } else if split {
        3
    } else if !lyrics {
        4
    } else if small {
        2
    } else {
        1
    };
    if GetWindowLongPtrW(hwnd, OWNER) != owner {
        SetWindowLongPtrW(hwnd, OWNER, owner);
    }
    if GetWindowLongPtrW(hwnd, MODE) != mode {
        update_hover(hwnd, 0);
        SetWindowLongPtrW(hwnd, MODE, mode);
        SetWindowLongPtrW(hwnd, PRESSED, 0);
    }
}
fn hit(w: f32, h: f32, mode: isize, x: f32, y: f32, reveal: f32) -> Option<(isize, isize)> {
    if mode == 0 || w <= 0. || h <= 0. {
        return None;
    }
    let split = (mode == 3) as u8 as f32;
    let layout = Layout::at(w, h, split);
    let (ax, ay, side) = layout.cover(w, h, (mode == 2) as u8 as f32, split);
    // Side artwork is decorative. Only its transport strip handles input.
    let on_cover = mode != 3 && (ax..ax + side).contains(&x) && (ay..ay + side).contains(&y);
    let cover = on_cover.then_some((1, 0));
    if mode == 2 {
        return cover;
    }
    let strip = Layout::strip(w, h);
    let targets = if mode == 3 {
        strip.strip_targets(reveal)
    } else {
        layout.targets()
    };
    let pw = 460. * layout.u;
    // Include the gap between the bar and buttons, but not the empty
    // space where the hidden row will appear.
    let bottom = strip.top + (30. + 36. * reveal) * strip.u;
    let in_strip = mode == 3
        && (x - strip.cx).abs() <= 230. * strip.u
        && (strip.strip_bar(reveal) - 80. * strip.u..bottom).contains(&y);
    let in_panel = mode != 3
        && (layout.cx - pw / 2. ..layout.cx + pw / 2.).contains(&x)
        && (layout.top..layout.top + PANEL_HEIGHT * layout.u).contains(&y);
    targets
        .into_iter()
        .enumerate()
        .find_map(|(i, (a, b, width, height))| {
            if (i == 4 && mode == 4) || (mode == 3 && i != 3 && reveal < 0.5) {
                return None;
            }
            ((a..a + width).contains(&x) && (b..b + height).contains(&y))
                .then(|| (i as isize + 2, ((x - a) * 10000. / width).round() as isize))
        })
        .or(if in_strip {
            Some((8, 0))
        } else if in_panel {
            None
        } else {
            cover
        })
}
unsafe fn target(hwnd: Hwnd, l: isize, screen: bool) -> Option<(isize, isize)> {
    let mut r = Rect::default();
    if GetWindowRect(hwnd, &mut r) == 0 {
        return None;
    }
    let x = l as i16 as i32 - if screen { r.left } else { 0 };
    let y = (l >> 16) as i16 as i32 - if screen { r.top } else { 0 };
    hit(
        (r.right - r.left) as f32,
        (r.bottom - r.top) as f32,
        GetWindowLongPtrW(hwnd, MODE),
        x as f32,
        y as f32,
        f32::from_bits(GetWindowLongPtrW(hwnd, REVEAL) as u32),
    )
}
unsafe fn check_side_hover(hwnd: Hwnd, cursor: Point) {
    if GetWindowLongPtrW(hwnd, MODE) != 3 || GetWindowLongPtrW(hwnd, HOT) == 0 {
        return;
    }
    let screen = ((cursor.y as u16 as isize) << 16) | cursor.x as u16 as isize;
    let id = target(hwnd, screen, true).map_or(0, |v| v.0);
    update_hover(hwnd, id);
}
pub(super) unsafe extern "system" fn procedure(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_NCHITTEST => {
            if target(hwnd, l, true).is_some() {
                1
            } else {
                -1
            }
        }
        0x21 => 3, // MA_NOACTIVATE
        0x14 => 1,
        WM_TIMER if w == SIDE_HOVER_TIMER => {
            let mut cursor = Point::default();
            if GetCursorPos(&mut cursor) != 0 {
                check_side_hover(hwnd, cursor);
            }
            0
        }
        WM_MOUSEMOVE => {
            update_hover(hwnd, target(hwnd, l, false).map_or(0, |v| v.0));
            0
        }
        WM_MOUSELEAVE => {
            update_hover(hwnd, 0);
            0
        }
        WM_LBUTTONDOWN => {
            if let Some((id, _)) = target(hwnd, l, false).filter(|v| v.0 != 8) {
                SetWindowLongPtrW(hwnd, PRESSED, id);
                SetCapture(hwnd);
            }
            0
        }
        0x215 => {
            SetWindowLongPtrW(hwnd, PRESSED, 0);
            0
        } // WM_CAPTURECHANGED
        WM_LBUTTONUP => {
            let down = SetWindowLongPtrW(hwnd, PRESSED, 0);
            if down != 0 {
                ReleaseCapture();
                if let Some((id, ratio)) = target(hwnd, l, false) {
                    if id == down {
                        PostMessageW(
                            GetWindowLongPtrW(hwnd, OWNER),
                            PLAYER_MESSAGE,
                            hwnd as usize,
                            (id << 16) | ratio,
                        );
                    }
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
#[cfg(not(feature = "production"))]
#[link(name = "user32")]
extern "system" {
    fn PeekMessageW(out: *mut Msg, hwnd: Hwnd, min: u32, max: u32, flags: u32) -> i32;
}
#[cfg(not(feature = "production"))]
pub(super) unsafe fn verify(hwnd: Hwnd) -> bool {
    let mut r = Rect::default();
    if GetWindowRect(hwnd, &mut r) == 0 {
        return false;
    }
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let pack = |x: i32, y: i32| ((y as u16 as isize) << 16) | x as u16 as isize;
    for (small, split) in [(false, false), (true, false), (false, true)] {
        configure(hwnd, hwnd, false, small, split, true);
        SetWindowLongPtrW(hwnd, REVEAL, (split as u8 as f32).to_bits() as isize);
        let v = split as u8 as f32;
        let layout = Layout::at(w, h, v);
        let (x, y, side) = layout.cover(w, h, small as u8 as f32, v);
        let targets = std::iter::once((x, y, side, side)).chain(
            (if split {
                Layout::strip(w, h).strip_targets(1.)
            } else {
                layout.targets()
            })
            .into_iter()
            .take(if small { 0 } else { 6 }),
        );
        for (i, (x, y, a, b)) in targets.enumerate() {
            let x = (x + a / 2.).round() as i32;
            let y = (y + b / 2.).round() as i32;
            let hit = procedure(hwnd, WM_NCHITTEST, 0, pack(r.left + x, r.top + y));
            if split && i == 0 {
                if hit != -1 {
                    return false;
                }
                continue;
            }
            if hit != 1 {
                return false;
            }
            let p = pack(x, y);
            procedure(hwnd, WM_MOUSEMOVE, 0, p);
            let id = i as isize + 1;
            if ICON_IDS.contains(&id) || (split && id == 5) {
                if GetWindowLongPtrW(hwnd, HOT) != (if id == 5 { 8 } else { id }) {
                    return false;
                }
                if split {
                    // Simulate leaving for the artwork without WM_MOUSELEAVE.
                    check_side_hover(
                        hwnd,
                        Point {
                            x: r.left + x,
                            y: r.top + y,
                        },
                    );
                    if GetWindowLongPtrW(hwnd, HOT) == 0 {
                        return false;
                    }
                    check_side_hover(
                        hwnd,
                        Point {
                            x: r.left + (w / 2.) as i32,
                            y: r.top + (h / 2.) as i32,
                        },
                    );
                } else {
                    procedure(hwnd, WM_MOUSELEAVE, 0, 0);
                }
                if GetWindowLongPtrW(hwnd, HOT) != 0 {
                    return false;
                }
                for _ in 0..2 {
                    let mut refresh: Msg = std::mem::zeroed();
                    if PeekMessageW(&mut refresh, hwnd, PLAYER_MESSAGE, PLAYER_MESSAGE, 1) == 0
                        || refresh.lparam != 0
                    {
                        return false;
                    }
                }
            }
            procedure(hwnd, WM_LBUTTONDOWN, 0, p);
            procedure(hwnd, WM_LBUTTONUP, 0, p);
            let mut msg: Msg = std::mem::zeroed();
            if PeekMessageW(&mut msg, hwnd, PLAYER_MESSAGE, PLAYER_MESSAGE, 1) == 0
                || msg.wparam != hwnd as usize
                || msg.lparam >> 16 != i as isize + 1
                || (i == 4 && !(4900..=5100).contains(&(msg.lparam & 65535)))
            {
                return false;
            }
        }
    }
    true
}
pub enum PlayerAction {
    Media(MediaCommand),
    Exit,
}
impl Desktop {
    pub fn command(&mut self, window: usize, packed: isize, media: &Media) -> Option<PlayerAction> {
        if self.surface.as_ref()?.hwnd as usize != window {
            return None;
        }
        let index = (packed >> 16) - 1;
        let progress = packed & 65535;
        match index {
            0 => {
                if self.side.requested {
                    self.side.toggle();
                }
                self.reveal.toggle();
                None
            }
            1 => Some(PlayerAction::Media(MediaCommand::Previous)),
            2 => Some(PlayerAction::Media(MediaCommand::Toggle)),
            3 => Some(PlayerAction::Media(MediaCommand::Next)),
            4 if media.duration > 0. => Some(PlayerAction::Media(MediaCommand::Seek(
                media.duration * progress.clamp(0, 10000) as f64 / 10000.,
            ))),
            5 => {
                self.reveal = Reveal::default();
                self.side.toggle();
                None
            }
            6 => Some(PlayerAction::Exit),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_preview_opens_on_lyrics_without_changing_live_player() {
        let mut preview = Preview::default();
        let now = Instant::now();
        assert_eq!(preview.reveal.update(now, true), 1.);
        preview.toggle();
        preview.reveal.update(now, true);
        preview.reset();
        assert_eq!(preview.reveal.update(now, true), 1.);
        assert!(!preview.reveal.moving());
        assert_eq!(Reveal::default().update(now, true), 0.);
    }
    #[test]
    fn player_hit_regions_match_controls_and_pass_through_elsewhere() {
        for (x, y, id) in [
            (960., 444., 1),
            (882., 830., 2),
            (960., 830., 3),
            (1038., 830., 4),
            (960., 790., 5),
            (811., 830., 6),
            (1109., 830., 7),
        ] {
            assert_eq!(hit(1920., 1080., 1, x, y, 0.).unwrap().0, id);
            assert!(hit(1920., 1080., 2, x, y, 0.).is_none());
            assert!(hit(1920., 1080., 0, x, y, 0.).is_none());
        }
        assert_eq!(hit(1920., 1080., 2, 1800., 916., 0.), Some((1, 0)));
        assert!(hit(1920., 1080., 1, 400., 300., 0.).is_none());
    }
    #[test]
    fn side_album_fits_without_cropping() {
        for (w, h) in [
            (1920., 1080.),
            (3440., 1440.),
            (1280., 1024.),
            (900., 1600.),
        ] {
            let (x, y, size) = Layout::at(w, h, 1.).cover(w, h, 0., 1.);
            if w >= h * 1.15 {
                assert!(y.abs() < 0.001 && x.abs() < 0.001);
            }
            assert!(x >= -0.001 && y >= -0.001 && x + size <= w + 0.001 && y + size <= h + 0.001);
        }
    }
    #[test]
    fn side_artwork_passes_clicks_through_even_with_controls_visible() {
        for (w, h) in [(1920., 1080.), (3440., 1440.), (900., 1600.)] {
            let (x, y, size) = Layout::at(w, h, 1.).cover(w, h, 0., 1.);
            for reveal in [0., 0.5, 1.] {
                assert!(hit(w, h, 3, x + size * 0.5, y + size * 0.5, reveal).is_none());
            }
        }
    }
    #[test]
    fn side_controls_take_priority_over_full_height_cover() {
        let (w, h) = (1920., 1080.);
        let layout = Layout::at(w, h, 1.);
        let (_, _, size) = layout.cover(w, h, 0., 1.);
        assert_eq!(size, h);
        let layout = Layout::strip(w, h);
        assert_eq!(
            hit(w, h, 3, layout.cx, layout.strip_bar(0.), 0.),
            Some((5, 5000))
        );
        assert_eq!(
            hit(
                w,
                h,
                3,
                layout.cx,
                layout.strip_bar(0.) - 50. * layout.u,
                0.
            ),
            Some((8, 0))
        );
        assert_eq!(
            hit(w, h, 3, layout.cx, layout.top + 32. * layout.u, 1.)
                .unwrap()
                .0,
            3
        );
        assert!(hit(w, h, 3, w * 0.48, h * 0.5, 0.).is_none());
        assert!(hit(w, h, 3, layout.cx, h * 0.5, 0.).is_none());
    }
    #[test]
    fn side_hover_closes_off_strip_without_crossing_taskbar() {
        let (w, h) = (1920., 1080.);
        let strip = Layout::strip(w, h);
        let active = |x, y| hit(w, h, 3, x, y, 1.).is_some();
        assert!(!active(strip.cx, strip.top - 125. * strip.u));
        assert!(!active(strip.cx + 235. * strip.u, strip.top));
        assert!(!active(strip.cx - 235. * strip.u, strip.top));
        assert!(!active(strip.cx, strip.top + 68. * strip.u));
        for dy in -40..=32 {
            assert!(active(strip.cx, strip.top + dy as f32 * strip.u));
        }
    }
    #[test]
    fn side_seek_follows_lift_and_hidden_buttons_are_inert() {
        for (w, h) in [(1920., 1080.), (900., 1600.), (2560., 1080.)] {
            let strip = Layout::strip(w, h);
            let x = strip.cx;
            assert!(strip.strip_bar(1.) < strip.strip_bar(0.));
            for t in [0., 0.25, 0.5, 0.75, 1.] {
                let y = strip.strip_bar(t);
                assert_eq!(hit(w, h, 3, x, y, t), Some((5, 5000)));
                let (_, top, _, height) = strip.strip_targets(t)[1];
                assert!(top > y + 25. * strip.u && top + height < h);
                assert_eq!(
                    hit(w, h, 3, x, top + height / 2., t).map(|p| p.0),
                    if t < 0.5 { None } else { Some(3) }
                );
                assert!(matches!(hit(w, h, 3, x, strip.top, t), Some((5 | 8, _))));
            }
        }
    }
    #[test]
    fn controls_are_separate_and_centered_under_the_art() {
        for (w, h) in [(1600., 900.), (900., 1600.), (2560., 1080.)] {
            let p = Layout::new(w, h);
            let [prev, play, next, seek, side, exit] = p.targets();
            assert!(side.0 + side.2 < prev.0 && next.0 + next.2 < exit.0);
            assert!(prev.0 + prev.2 < play.0 && play.0 + play.2 < next.0);
            assert!((play.0 + play.2 / 2. - w / 2.).abs() < 0.01);
            assert!(seek.1 + seek.3 < play.1 && seek.0 > 0. && seek.0 + seek.2 < w);
        }
    }
    #[test]
    fn next_track_shows_cover_then_resumes_only_when_requested() {
        let mut state = Reveal::default();
        let start = Instant::now();
        state.next_track(start);
        assert_eq!(state.update(start + Duration::from_secs(2), true), 0.);
        state.toggle();
        state.update(start + Duration::from_secs(2), true);
        let next = start + Duration::from_secs(3);
        assert_eq!(state.update(next, true), 1.);
        state.next_track(next);
        assert_eq!(state.update(next + Duration::from_millis(800), true), 0.);
        assert_eq!(state.update(next + Duration::from_secs(8), false), 0.);
        state.next_track(next + Duration::from_secs(9));
        assert_eq!(state.update(next + Duration::from_secs(10), true), 0.);
        assert_eq!(state.update(next + Duration::from_secs(11), true), 1.);
        state.toggle();
        state.next_track(next + Duration::from_secs(12));
        assert_eq!(state.update(next + Duration::from_secs(14), true), 0.);
        assert!(!state.moving());
    }
    #[test]
    fn only_a_click_can_reveal_available_lyrics() {
        let mut state = Reveal::default();
        let now = Instant::now();
        assert_eq!(state.update(now, true), 0.);
        state.toggle();
        assert_eq!(state.update(now, false), 0.);
        assert_eq!(state.update(now, true), 0.);
        assert!((state.update(now + Duration::from_millis(280), true) - 0.5).abs() < 0.001);
        let later = now + Duration::from_secs(1);
        assert_eq!(state.update(later, true), 1.);
        state.toggle();
        assert_eq!(state.update(later, true), 1.);
        assert_eq!(state.update(later + Duration::from_secs(1), true), 0.);
    }
}
