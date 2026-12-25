//! Desktop-only Direct2D passes. Record in logical coordinates, then apply
//! the monitor's scale exactly once when compositing the resulting image.
use super::*;

pub(crate) enum Pass {
    Glow(f32),
    Blur(f32),
    Glass(f32, f32),
}
pub(super) struct LensBuffers {
    projection: ID2D1Bitmap1,
    frame: ID2D1Bitmap1,
    used: bool,
}

impl Gpu {
    // A transition can draw two viewports. Release the outgoing one only
    // after EndDraw, and keep the active projection across steady frames.
    pub(super) fn release_unused_effects(&self) {
        self.lens_maps
            .borrow_mut()
            .retain(|_, lens| std::mem::take(&mut lens.used));
        let mut glow = self.glow_surface.borrow_mut();
        if !std::mem::take(&mut glow.used) && !glow.halo.pixels.is_empty() {
            *glow = GlowSurface::default();
        }
        let mut liquid = self.liquid.borrow_mut();
        if !std::mem::take(&mut liquid.used) && liquid.last_mask.take().is_some() {
            liquid.focus = GlowTexture::default();
            liquid.refraction = GlowTexture::default();
            liquid.reflection = GlowTexture::default();
        }
    }
}

// Only the diffuse halo is interpolated. Each bright edge has a native
// pixel strip, so the empty centre never needs a full-screen upload.
#[derive(Default)]
pub(super) struct GlowSurface {
    used: bool,
    notch: Option<GlowNotch>,
    halo: GlowTexture,
    edges: [GlowTexture; 4],
}
#[derive(Default)]
struct GlowTexture {
    bitmap: Option<ID2D1Bitmap1>,
    dirty: bool,
    pixels: Vec<u8>,
    size: [usize; 2],
}

/// Kien silhouette in logical coordinates relative to the glow work area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlowNotch {
    pub center: f32,
    pub half_width: f32,
    pub bottom: f32,
    pub radius: f32,
    pub shoulder: f32,
}

impl GlowNotch {
    // The gap above a floating notch belongs to the cutout too. Use the same
    // circular shoulders and lower corners as the notch's Direct2D path.
    fn distance(self, dx: f32, y: f32) -> f32 {
        let sh = self.shoulder;
        let r = self.radius;
        if dx >= 0. && dx <= sh && y < sh {
            return sh - ((dx - sh).powi(2) + (y - sh).powi(2)).sqrt();
        }
        let x = dx + r;
        let v = y - self.bottom + r;
        let outside = (x.max(0.).powi(2) + v.max(0.).powi(2)).sqrt() + x.max(v).min(0.) - r;
        // The nearest surface can also be the straight screen edge.
        outside.min(y)
    }
}

fn core_width(short: f32) -> f32 {
    // A nominal 0.15 cm at Windows' logical 96 DPI.
    (14.4 / 2.54_f32).min(short * 0.0078)
}

pub(crate) const GLOW_LAP: f32 = 4.2;

pub(crate) const GLOW_RECOIL: f32 = 0.049;

pub(crate) fn glow_front(seconds: f32, pulse: f32) -> f32 {
    // Screen perimeter is indexed clockwise starting at the top left.
    -seconds / GLOW_LAP + pulse * GLOW_RECOIL
}

impl GlowSurface {
    fn render(&mut self, w: f32, h: f32, scale: f32, seconds: f32, colors: [u32; 2], pulse: f32) {
        let width = (w * scale).round().max(1.) as usize;
        let height = (h * scale).round().max(1.) as usize;
        let strip = (core_width(w.min(h)) * scale * 1.6).ceil().max(1.) as usize;
        self.halo.prepare(width.min(320), height.min(180));
        self.halo
            .paint(w, h, seconds, colors, pulse, None, self.notch);
        for (edge, texture) in self.edges.iter_mut().enumerate() {
            if edge == 0 {
                let extra = self.notch.map_or(0, |n| (n.bottom * scale).ceil() as usize);
                texture.prepare(width, (strip + extra).min(height));
            } else if edge % 2 == 0 {
                texture.prepare(width, strip.min(height));
            } else {
                texture.prepare(strip.min(width), height);
            }
            texture.paint(
                w,
                h,
                seconds,
                colors,
                pulse,
                Some((edge, scale)),
                self.notch,
            );
        }
    }
}

impl GlowTexture {
    fn prepare(&mut self, width: usize, height: usize) {
        self.dirty = true;
        if self.size != [width, height] {
            self.bitmap = None;
            self.size = [width, height];
            self.pixels.resize(width * height * 4, 0);
        }
        self.pixels.fill(0);
    }

    fn paint(
        &mut self,
        w: f32,
        h: f32,
        seconds: f32,
        colors: [u32; 2],
        pulse: f32,
        strip: Option<(usize, f32)>,
        notch: Option<GlowNotch>,
    ) {
        let [gw, gh] = self.size;
        use std::f32::consts::TAU;
        let perimeter = 2. * (w + h);
        let front = glow_front(seconds, pulse);
        let rgb = colors.map(|v| [v & 255, (v >> 8) & 255, (v >> 16) & 255].map(|v| v as f32));

        for (edge, offset, length, along, across, span) in [
            (0, 0., w, gw, gh, h),
            (1, w, h, gh, gw, w),
            (2, w + h, w, gw, gh, h),
            (3, 2. * w + h, h, gh, gw, w),
        ] {
            if strip.is_some_and(|(side, _)| side != edge) {
                continue;
            }
            let unit = strip.map_or(across as f32 / span, |(_, scale)| scale);
            for i in 0..along {
                // Hold the same phase on both sides of each corner join.
                let mut position = (i as f32 + 0.5) * length / along as f32;
                if strip.is_some() {
                    let inset = (core_width(w.min(h)) * unit * 1.6)
                        .ceil()
                        .min(across as f32)
                        / unit;
                    let inset = inset.min(length * 0.25);
                    position = length * ((position - inset) / (length - 2. * inset)).clamp(0., 1.);
                }
                let s = (offset + position) / perimeter;
                let delta = (s - front + 0.5).rem_euclid(1.) - 0.5;
                // Keep peak brightness on a short moving arc. Let the halo
                // trail slightly past both ends without leaving a static frame.
                // Negative delta leads the counterclockwise sweep. Pull its
                // shorter taper back with the kick, including the inner glow.
                let reach = if delta < 0. {
                    0.165 - 0.022 * pulse
                } else {
                    0.235
                } + if strip.is_some() { 0. } else { 0.035 };
                let envelope =
                    crate::visual_effects::smooth((reach - delta.abs()) / (reach - 0.035));
                if envelope == 0. {
                    continue;
                }
                // A periodic palette avoids a colour jump opposite the moving highlight.
                let mix = 0.5 - 0.5 * (TAU * delta).sin();
                let tint = [0, 1, 2].map(|c| rgb[0][c] + (rgb[1][c] - rgb[0][c]) * mix);
                let phase = seconds * TAU / GLOW_LAP;
                let u = (s - pulse * GLOW_RECOIL) * TAU;
                let wave = 0.24 * (4. * u + 2. * phase).sin()
                    + 0.15 * (7. * u - 3. * phase).sin()
                    + 0.065 * (13. * u + 5. * phase).cos();
                let short = w.min(h);
                let core = core_width(short) * (1. + 0.24 * wave + 0.065 * pulse) * unit;
                let depth = short
                    * (0.118 + 0.014 * pulse)
                    * (1. + 0.48 * wave)
                    * (0.84 + 0.16 * envelope)
                    * unit;
                // Saturated bloom around a hot filament, preserving the cover hue.
                let peak = tint.into_iter().fold(1., f32::max);
                // Preserve full luminance through blends of different cover hues.
                let neon = tint.map(|v| {
                    let channel = v / peak;
                    255. * channel * (0.32 + 0.68 * channel)
                });
                let intensity = envelope * (0.92 + 0.08 * pulse);
                let shoulder = (0.38 * core).max(1.);
                let limit = if strip.is_some() {
                    core + 0.5 * shoulder
                } else {
                    depth
                };
                let inv_shoulder = shoulder.recip();
                let inv_filament = (0.58 * core).recip();
                let inv_depth = depth.recip();
                // A mitred join gives every native corner pixel exactly one owner.
                // The broad halo still blends freely across the join.
                let rows = if strip.is_some() {
                    across.min(i.min(along - 1 - i) + usize::from(edge % 2 == 0))
                } else {
                    across
                };
                // The top strip extends down only along the notch silhouette.
                // Keep the normal screen edges on the cheap linear path.
                let bend = notch.filter(|_| edge == 0).and_then(|n| {
                    let x = (i as f32 + 0.5) * w / along as f32;
                    let dx = (x - n.center).abs() - n.half_width;
                    (dx <= n.shoulder.max(limit / unit)).then_some((n, dx))
                });
                let (start, end) = match bend {
                    Some((n, dx)) if dx <= -n.radius => (n.bottom * unit, n.bottom * unit + limit),
                    Some((n, _)) => (0., n.bottom * unit + limit),
                    None => (0., limit),
                };
                for j in (start.floor() as usize)..(end.ceil() as usize).min(rows) {
                    let y = j as f32 + 0.5;
                    let distance = if let Some((n, dx)) = bend {
                        let d = n.distance(dx, y / unit) * unit;
                        if d <= 0. || d > limit {
                            continue;
                        }
                        d
                    } else {
                        y
                    };
                    let (heat, a) = if strip.is_some() {
                        // A crisp shoulder at one core width with a narrow antialiased edge.
                        let band =
                            crate::visual_effects::smooth(0.5 + (core - distance) * inv_shoulder);
                        // A white plateau survives display scaling. The outer part
                        // of the strip falls back to the album color.
                        let filament =
                            crate::visual_effects::smooth((core - distance) * inv_filament);
                        (filament * (0.70 + 0.30 * envelope), band * envelope)
                    } else {
                        let t = distance * inv_depth;
                        let wash = crate::visual_effects::smooth(1. - t);
                        let inner = crate::visual_effects::smooth(1. - t * 2.7);
                        let bloom = crate::visual_effects::smooth(1. - t * 5.5);
                        (
                            0.48 * bloom,
                            intensity * (0.24 * wash + 0.45 * inner + 0.31 * bloom),
                        )
                    };
                    let index = match edge {
                        0 => j * gw + i,
                        1 => i * gw + gw - 1 - j,
                        2 => (gh - 1 - j) * gw + gw - 1 - i,
                        _ => (gh - 1 - i) * gw + j,
                    };
                    let p = &mut self.pixels[4 * index..4 * index + 4];
                    // Each native strip is composited once by Direct2D.
                    if strip.is_some() {
                        for k in 0..3 {
                            let light = neon[k] + (255. - neon[k]) * heat;
                            p[k] = (0.5 + light * a) as u8;
                        }
                        p[3] = (0.5 + 255. * a) as u8;
                        continue;
                    }
                    // Let adjacent waves merge around corners without a diagonal seam.
                    let add = a * (1. - p[3] as f32 / 255.);
                    for k in 0..3 {
                        let light = neon[k] + (255. - neon[k]) * heat;
                        p[k] = (0.5 + p[k] as f32 + light * add) as u8;
                    }
                    p[3] = (0.5 + p[3] as f32 + 255. * add) as u8;
                }
            }
        }
    }

    unsafe fn upload(&mut self, gpu: &Gpu) -> Option<&ID2D1Bitmap1> {
        let [width, height] = self.size;
        let pitch = width as u32 * 4;
        if self.bitmap.is_none() {
            self.bitmap = gpu
                .context
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: width as u32,
                        height: height as u32,
                    },
                    None,
                    pitch,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.,
                        dpiY: 96.,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                        colorContext: std::mem::ManuallyDrop::new(None),
                    },
                )
                .ok();
        }
        let bitmap = self.bitmap.as_ref()?;
        if self.dirty {
            bitmap
                .CopyFromMemory(None, self.pixels.as_ptr().cast(), pitch)
                .ok()?;
            self.dirty = false;
        }
        Some(bitmap)
    }
    unsafe fn draw(&mut self, gpu: &Gpu, dest: D2D_RECT_F, mode: D2D1_BITMAP_INTERPOLATION_MODE) {
        if let Some(bitmap) = self.upload(gpu) {
            let rt: &ID2D1RenderTarget = &gpu.context;
            rt.DrawBitmap(bitmap, Some(&dest), 1., mode, None);
        }
    }
}

#[derive(Default)]
pub(super) struct Liquid {
    used: bool,
    seed: std::collections::hash_map::RandomState,
    focus: GlowTexture,
    refraction: GlowTexture,
    reflection: GlowTexture,
    last_mask: Option<(f64, f32)>,
}

impl Liquid {
    // Sample random control points on a cubic B-spline. Position, speed and
    // acceleration agree across knots, even when the frame rate changes.
    fn drift(&self, lane: u8, time: f64) -> f64 {
        use std::hash::BuildHasher;
        let index = time.floor() as i64;
        let t = time - index as f64;
        let u = 1. - t;
        let point = |i: i64| {
            let bits = self.seed.hash_one((lane, index + i));
            (bits >> 32) as f64 * (2. / u32::MAX as f64) - 1.
        };
        (u * u * u * point(-1)
            + (4. - 6. * t * t + 3. * t * t * t) * point(0)
            + (4. - 6. * u * u + 3. * u * u * u) * point(1)
            + t * t * t * point(2))
            / 6.
    }

    fn render(&mut self, seconds: f64, amount: f32) {
        use crate::visual_effects::smooth;
        const W: usize = 384;
        const H: usize = 216;
        self.focus.prepare(W, H);
        self.refraction.prepare(W, H);
        self.reflection.prepare(W, H);

        // Offset the horizontal and vertical sweeps independently so that
        // neither the path nor the folds retrace the same orbit each pass.
        let angle = |lane, rate, interval, depth| {
            let a: f64 = seconds * rate + depth * self.drift(lane, seconds / interval);
            a.rem_euclid(std::f64::consts::TAU) as f32
        };
        let cx = 0.5 + 0.365 * angle(0, 0.302, 5.6, 1.03).cos();
        let cy = 0.49 - 0.37 * angle(1, 0.379, 6.2, 1.18).sin();
        let phase = angle(2, 0.327, 4.8, 0.82);
        let fold_phase = angle(3, 0.418, 4.3, 0.73);
        let ripple_phase = angle(4, 0.642, 3.7, 0.72);
        let spread = 0.456
            + 0.045 * angle(5, 0.52, 4.5, 0.87).cos()
            + 0.055 * self.drift(6, seconds / 3.9) as f32;
        // Give each half its own drift, reserving enough horizontal space
        // for both large lenses without shrinking them as they approach.
        let clock = (seconds + 1.25 * self.drift(7, seconds / 6.)) / 20.;
        let progress = clock.rem_euclid(1.) as f32;
        let split = smooth((progress.min(1. - progress) - 0.065) / 0.30);
        let tilt = 0.21 * angle(8, 0.215, 4.7, 0.65).sin();
        let slide = 0.045 * self.drift(9, seconds / 3.6) as f32;
        let drops = [-1., 1.].map(|side| {
            let lane: u8 = if side < 0. { 12 } else { 16 };
            let noise = |n, speed| self.drift(lane + n, seconds / speed) as f32;
            let x = 0.5 + slide + side * (0.365 + 0.015 * noise(0, 2.8));
            let y = 0.5 + side * tilt + 0.105 * noise(1, 3.2);
            let radius = 0.30 + 0.02 * noise(2, 3.4);
            (
                cx + (x - cx) * split,
                (cy + (y - cy) * split) * 0.62,
                spread + (radius - spread) * split,
            )
        });
        // Bend each axis in turn, like two crossing currents. Unlike moving
        // both axes independently, the second bend follows the first one.
        let warp = 0.96 - 0.14 * split;
        let tide = angle(20, 0.242, 4.6, 0.87);
        let eddy = angle(21, 0.421, 3.7, 0.63);
        let rows: [_; H * 2] = std::array::from_fn(|j| {
            let y = (j as f32 + 0.5) / H as f32 - 0.5;
            0.087 * (6.4 * y - fold_phase + 0.52 * (10. * y + tide).sin()).sin()
                + 0.047 * (11.3 * y + tide).sin()
                + 0.022 * (18.2 * y - eddy).sin()
                + 0.009 * (27. * y + ripple_phase).cos()
        });
        let neck = 0.086 * split;
        let blend = 0.25 / neck.max(0.0001);
        let columns: [_; W] = std::array::from_fn(|i| {
            let x = (i as f32 + 0.5) / W as f32;
            let bend = 0.125 * (6.3 * x + phase + 0.55 * (9. * x - eddy).sin()).sin()
                + 0.063 * (13.5 * x - phase + fold_phase.sin()).sin()
                + 0.029 * (23. * x + ripple_phase).sin();
            (
                x,
                bend,
                (10. * x + ripple_phase).cos(),
                (21. * x - phase).sin(),
            )
        });
        let mut previous_row = [0.; W];
        for j in 0..H {
            let mut previous = 0.;
            let y = (j as f32 + 0.5) / H as f32;
            let fold = (7. * y - fold_phase).cos();
            let ripple = (15. * y + ripple_phase).sin();
            for (i, &(x, bend, wave, detail)) in columns.iter().enumerate() {
                let flow_y = y + warp * (bend + 0.027 * detail * ripple);
                let row = ((flow_y + 0.5) * H as f32 - 0.5).clamp(0., (rows.len() - 2) as f32);
                let k = row as usize;
                let sway = rows[k] + (rows[k + 1] - rows[k]) * (row - k as f32);
                let px = x + warp * (sway + 0.024 * wave * fold);
                let py = flow_y * 0.62;
                // A smooth union gives the whole surface a single reflection.
                let mut distance = f32::INFINITY;
                for &(x, y, radius) in &drops {
                    let d = ((px - x).powi(2) + (py - y).powi(2)).sqrt() - radius;
                    let overlap = (neck - (distance - d).abs()).max(0.);
                    distance = distance.min(d) - blend * overlap * overlap;
                }
                let clear = smooth(0.5 + distance * 5.4);
                // Sparse grazing highlights, with a soft shoulder on the frosted side.
                let light = smooth(0.46 + 0.47 * wave - 0.34 * fold + 0.2 * detail * ripple);
                let rim = smooth(1. - (distance - 0.008).abs() * 49.);
                let haze = smooth(1. - (distance + 0.008).abs() * 16.);
                let k = 4 * (j * W + i);
                // Refract along the normal of the same smooth union as the frost.
                // The curved shoulder bends details more than the clear interior.
                let dx = if i == 0 {
                    0.
                } else {
                    (distance - previous) * W as f32
                };
                let dy = if j == 0 {
                    0.
                } else {
                    (distance - previous_row[i]) * H as f32 / 0.62
                };
                previous = distance;
                previous_row[i] = distance;
                let shoulder = smooth(1. - (distance - 0.048).abs() * 7.);
                let depth = amount * (0.92 * shoulder + 0.16 * smooth(1. - distance.abs() * 3.));
                let gain = 116. * depth / (0.85 + dx * dx + dy * dy).sqrt();
                // BGRA. Red and green encode horizontal and vertical displacement.
                self.refraction.pixels[k..k + 4].copy_from_slice(&[
                    0,
                    (128. - dy * gain) as u8,
                    (128. - dx * gain) as u8,
                    255,
                ]);
                self.focus.pixels[k + 3] = (amount * clear * 242.) as u8;
                let shine = (amount * ((rim * 46. + haze * 24.) * light + (1. - clear) * 4.)) as u8;
                self.reflection.pixels[k..k + 4].fill(shine);
            }
        }
    }
}

#[test]
fn liquid_separates_and_rejoins() {
    // Trace the actual frost mask, ignoring tiny slivers at screen edges.
    let mut glass = Liquid::default();
    for step in 0..=6 {
        let time = step as f64 * 10.;
        let expected = if step % 2 == 0 { 1 } else { 2 };
        glass.render(time, 1.);
        let [w, h] = glass.focus.size;
        let mut frost: Vec<_> = glass
            .focus
            .pixels
            .chunks_exact(4)
            .map(|p| p[3] < 121)
            .collect();
        let mut lobes = 0;
        for start in 0..w * h {
            if !frost[start] {
                continue;
            }
            let mut pending = vec![start];
            let mut area = 0;
            while let Some(i) = pending.pop() {
                if !std::mem::take(&mut frost[i]) {
                    continue;
                }
                area += 1;
                if i >= w {
                    pending.push(i - w);
                }
                if i + w < w * h {
                    pending.push(i + w);
                }
                if i % w > 0 {
                    pending.push(i - 1);
                }
                if i % w + 1 < w {
                    pending.push(i + 1);
                }
            }
            if area > w * h / 100 {
                assert!(area >= w * h / 6, "small lens at {time} seconds");
                lobes += 1;
            }
        }
        assert_eq!(lobes, expected, "at {time} seconds");
    }
}

#[test]
fn refraction_follows_the_frost_and_fades_with_it() {
    let mut glass = Liquid::default();
    glass.render(8., 1.);
    let field = glass.refraction.pixels.clone();
    assert!(field
        .chunks_exact(4)
        .zip(glass.focus.pixels.chunks_exact(4))
        .any(|(v, m)| m[3] > 128 && v[1].abs_diff(128).max(v[2].abs_diff(128)) > 40));
    glass.render(10., 1.);
    assert_ne!(field, glass.refraction.pixels);
    glass.render(10., 0.);
    assert!(glass
        .refraction
        .pixels
        .chunks_exact(4)
        .all(|v| v == [0, 128, 128, 255]));
}

#[test]
fn liquid_drift_is_smooth_across_knots_and_fades_out() {
    let mut glass = Liquid::default();
    for i in 1..300 {
        let t = i as f64;
        let delta = 0.001;
        let left = glass.drift(0, t - delta);
        let right = glass.drift(0, t + delta);
        assert!((right - left).abs() < 0.004);
        assert!((left + right - 2. * glass.drift(0, t)).abs() < 0.000005);
    }
    glass.render(0., 1.);
    let start = glass.focus.pixels.clone();
    let mut changed = 0;
    for t in [18., 36., 54., 72.] {
        glass.render(t, 1.);
        changed += start
            .iter()
            .zip(&glass.focus.pixels)
            .filter(|(a, b)| a.abs_diff(**b) > 64)
            .count();
        let before = glass.focus.pixels.clone();
        glass.render(t + 1. / 60., 1.);
        assert!(before
            .iter()
            .zip(&glass.focus.pixels)
            .all(|(a, b)| a.abs_diff(*b) < 32));
    }
    assert!(changed > start.len() / 10);
    glass.render(1.3, 0.);
    assert!(glass
        .focus
        .pixels
        .iter()
        .chain(&glass.reflection.pixels)
        .all(|&v| v == 0));
}

impl Gpu {
    pub(crate) unsafe fn desktop_glow(
        &self,
        bounds: [f32; 4],
        notch: Option<GlowNotch>,
        pos: f64,
        colors: [u32; 2],
        pulse: f32,
    ) {
        let [x, y, w, h] = bounds;
        let mut base = Matrix3x2::default();
        self.context.GetTransform(&mut base);
        let scale = base.M11.abs();
        if scale <= 0. || w <= 0. || h <= 0. {
            return;
        }
        let mut surface = self.glow_surface.borrow_mut();
        surface.used = true;
        surface.notch = notch;
        surface.render(w, h, scale, pos as f32, colors, pulse);
        // Light adds to the artwork. Restore normal compositing for the
        // opaque filament so its tinted edge survives on bright covers.
        let blend = self.context.GetPrimitiveBlend();
        self.context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
        surface.halo.draw(
            self,
            rect(x, y, w, h),
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        );
        self.context.SetPrimitiveBlend(blend);
        for (edge, texture) in surface.edges.iter_mut().enumerate() {
            let [sw, sh] = texture.size.map(|v| v as f32 / scale);
            let left = if edge == 1 { x + w - sw } else { x };
            let top = if edge == 2 { y + h - sh } else { y };
            texture.draw(
                self,
                rect(left, top, sw, sh),
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            );
        }
    }
    // Reveal full-resolution artwork through flowing patches of clear glass.
    // Only the soft focus mask and reflections are sampled at low resolution.
    pub(crate) unsafe fn album_lens(
        &self,
        key: usize,
        left: f32,
        w: f32,
        h: f32,
        seconds: f64,
        amount: f32,
    ) -> Result<()> {
        let images = self.images.borrow();
        let Some(bitmap) = images.get(&key) else {
            return Ok(());
        };
        let mut liquid = self.liquid.borrow_mut();
        liquid.used = true;
        // Slow glass drift needs fewer updates than timed lyrics or beat pulses.
        // Reuse both textures between updates, including during album crossfades.
        if liquid.last_mask.is_none_or(|(last, opacity)| {
            opacity != amount || seconds < last || seconds - last >= 1. / 30. - 0.001
        }) {
            liquid.render(seconds, amount);
            liquid.last_mask = Some((seconds, amount));
        }
        let dc = &self.context;
        let [mw, mh] = liquid.focus.size;
        let bounds = rect(left, 0., w, h);
        let dims = bitmap.GetSize();
        let scale = w.max(h) * 1.12 / dims.width.min(dims.height);
        let x = left + (w - dims.width * scale) * 0.5;
        let y = (h - dims.height * scale) * 0.5;
        let affine =
            |src: &ID2D1Bitmap1, sx: f32, sy: f32, tx: f32, ty: f32| -> Result<ID2D1Image> {
                let fx = dc.CreateEffect(&CLSID_D2D12DAffineTransform)?;
                fx.SetInput(0, src, true);
                let matrix = [sx, 0., 0., sy, tx, ty].map(f32::to_ne_bytes);
                fx.SetValue(2, D2D1_PROPERTY_TYPE_MATRIX_3X2, matrix.as_flattened())?;
                fx.GetOutput()
            };
        let field = |src: &ID2D1Bitmap1| affine(src, w / mw as f32, h / mh as f32, left, 0.);
        let Some(mask) = liquid.focus.upload(self).cloned() else {
            return Ok(());
        };
        // Only the low-frequency vector field is uploaded. Sample the original
        // artwork on the GPU, before drawing any text, stars or screen glow.
        let mut refract = || -> Result<ID2D1Image> {
            let map = liquid
                .refraction
                .upload(self)
                .ok_or_else(windows::core::Error::from_win32)?;
            let bend = dc.CreateEffect(&CLSID_D2D1DisplacementMap)?;
            bend.SetInput(0, &affine(bitmap, scale, scale, x, y)?, true);
            bend.SetInput(1, &field(map)?, true);
            bend.SetValue(
                0,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(0.10 * w.min(h)).to_ne_bytes(),
            )?;
            bend.SetValue(1, D2D1_PROPERTY_TYPE_ENUM, &0u32.to_ne_bytes())?;
            bend.SetValue(2, D2D1_PROPERTY_TYPE_ENUM, &1u32.to_ne_bytes())?;
            let masked = dc.CreateEffect(&CLSID_D2D1AlphaMask)?;
            masked.SetInput(0, &bend.GetOutput()?, true);
            masked.SetInput(1, &field(&mask)?, true);
            masked.GetOutput()
        };
        if let Ok(image) = refract() {
            dc.DrawImage(
                &image,
                Some(&pt(left, 0.)),
                Some(&bounds),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
        } else {
            // Drivers without AlphaMask retain the original clear-glass pass.
            let rt: &ID2D1RenderTarget = dc;
            let focus = rt.CreateBitmapBrush(&mask, None, None)?;
            focus.SetTransform(&Matrix3x2 {
                M11: w / mw as f32,
                M22: h / mh as f32,
                M31: left,
                ..Default::default()
            });
            let area = self.factory.CreateRectangleGeometry(&bounds)?;
            let art = rt.CreateBitmapBrush(bitmap, None, None)?;
            art.SetTransform(&Matrix3x2 {
                M11: scale,
                M22: scale,
                M31: x,
                M32: y,
                ..Default::default()
            });
            rt.FillGeometry(&area, &art, &focus);
        }
        liquid
            .reflection
            .draw(self, bounds, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
        Ok(())
    }

    // Fade the composition root so the separate frosted panel fades with the wallpaper.
    pub(crate) unsafe fn desktop_opacity(&self, value: f32) -> Result<()> {
        match &self.window {
            WindowVisual::Glass(target) => target.Root()?.SetOpacity(value),
            WindowVisual::Native(device, _, visual) => {
                let effect = device.CreateEffectGroup()?;
                effect.SetOpacity2(value)?;
                visual.SetEffect(&effect)?;
                device.Commit()
            }
        }
    }

    pub(crate) fn has_player_glass(&self) -> bool {
        self.player_glass.is_some()
    }

    pub(crate) unsafe fn player_panel(&self, x: f32, y: f32, opacity: f32, paint: impl FnOnce()) {
        use windows::Foundation::Numerics::Vector3;
        let Some(panel) = &self.player_glass else {
            return;
        };
        let mut base = Matrix3x2::default();
        self.context.GetTransform(&mut base);
        let offset = Vector3 {
            X: x * base.M11,
            Y: y * base.M22,
            Z: 0.,
        };
        if let Err(e) = panel
            .visual
            .SetOpacity(opacity)
            .and_then(|_| panel.visual.SetOffset(offset))
        {
            self.fail(e);
            return;
        }
        if opacity <= 0. {
            return;
        }
        // Only transport glyphs and a light tint go into this transparent
        // swap chain. Windows samples the live surface below it for blur.
        self.context.SetTarget(&panel.bitmap);
        self.context.Clear(Some(&color(0)));
        self.context.SetTransform(&Matrix3x2 {
            M31: -offset.X,
            M32: -offset.Y,
            ..base
        });
        paint();
        self.context.SetTransform(&base);
        self.context.SetTarget(self.target.as_ref().unwrap());
        panel.pending.set(true);
    }

    // A deferred command list keeps shader state isolated from the D2D context.
    unsafe fn project_lens(&self, w: f32, h: f32, height: f32) -> Result<ID2D1Bitmap1> {
        let device = &self._device.device;
        let width = w.ceil() as u32;
        let rows = h.ceil() as u32;
        let mut shader = None;
        device.CreateComputeShader(
            include_bytes!(concat!(env!("OUT_DIR"), "/lens.cso")),
            None,
            Some(&mut shader),
        )?;
        let mut texture = None;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: rows,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BindFlags: (D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_UNORDERED_ACCESS).0 as u32,
            ..Default::default()
        };
        device.CreateTexture2D(&desc, None, Some(&mut texture))?;
        let texture = texture.unwrap();
        let mut output = None;
        device.CreateUnorderedAccessView(&texture, None, Some(&mut output))?;
        let mut params = None;
        let viewport = [w, h, height, 0.];
        device.CreateBuffer(
            &D3D11_BUFFER_DESC {
                ByteWidth: 16,
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            },
            Some(&D3D11_SUBRESOURCE_DATA {
                pSysMem: viewport.as_ptr().cast(),
                ..Default::default()
            }),
            Some(&mut params),
        )?;
        let mut commands = None;
        device.CreateDeferredContext(0, Some(&mut commands))?;
        let commands = commands.unwrap();
        commands.CSSetShader(shader.as_ref(), None);
        commands.CSSetConstantBuffers(0, Some(&[params]));
        commands.CSSetUnorderedAccessViews(0, 1, Some(&output), None);
        commands.Dispatch(width.div_ceil(8), rows.div_ceil(8), 1);
        let mut list = None;
        commands.FinishCommandList(false, Some(&mut list))?;
        device
            .GetImmediateContext()?
            .ExecuteCommandList(list.as_ref(), true);
        let surface: IDXGISurface = texture.cast()?;
        self.context.CreateBitmapFromDxgiSurface(
            &surface,
            Some(&D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: desc.Format,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
                ..Default::default()
            }),
        )
    }
    // Feature-level 10 devices retain the original mapping via bounded CPU uploads.
    unsafe fn upload_lens(&self, w: f32, h: f32, height: f32) -> Result<ID2D1Bitmap1> {
        let dc = &self.context;
        let width = w.ceil() as u32;
        let rows = h.ceil() as u32;
        // Inverse radial projection. Float channels avoid banding
        // on long glyph edges while the word is in motion.
        let bitmap = dc.CreateBitmap(
            D2D_SIZE_U {
                width,
                height: rows,
            },
            None,
            0,
            &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            },
        )?;
        // Keep the exact 32-bit channel values without a full CPU copy.
        const CHUNK: u32 = 32;
        let mut map = Vec::with_capacity((width * CHUNK) as usize);
        for first in (0..rows).step_by(CHUNK as usize) {
            let bottom = (first + CHUNK).min(rows);
            map.clear();
            for j in first..bottom {
                let y = (j as f32 + 0.5 - h * 0.5) / height;
                for i in 0..width {
                    let x = (i as f32 + 0.5 - w * 0.5) / height;
                    let r = 0.55 * ((x / 0.8).powi(2) + (2. * y).powi(2));
                    map.push([0.5 + x * r * 0.5, 0.5 + y * r * 0.5, 0., 1.]);
                }
            }
            let area = D2D_RECT_U {
                left: 0,
                top: first,
                right: width,
                bottom,
            };
            bitmap.CopyFromMemory(Some(&area), map.as_ptr().cast(), width * 16)?;
        }
        Ok(bitmap)
    }
    pub(crate) unsafe fn effect(&self, pass: Pass, draw: impl FnOnce()) {
        let dc = &self.context;
        let (Ok(old), Ok(list)) = (dc.GetTarget(), dc.CreateCommandList()) else {
            draw();
            return;
        };
        let mut base = Matrix3x2::default();
        dc.GetTransform(&mut base);
        dc.SetTarget(&list);
        dc.SetTransform(&Matrix3x2::identity());
        // Displacement samples outside the pane are transparent. Bound the
        // command list before any intermediate exposure layers are pushed.
        if let Pass::Glass(w, h) = pass {
            self.clip(0., 0., w, h);
        }
        draw();
        if matches!(pass, Pass::Glass(..)) {
            self.unclip();
        }
        dc.SetTarget(&old);
        dc.SetTransform(&base);
        if list.Close().is_err() {
            return;
        }
        let Ok(source) = list.cast::<ID2D1Image>() else {
            return;
        };
        let show = |image: &ID2D1Image| {
            dc.DrawImage(
                image,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            )
        };
        let filter = || -> Result<ID2D1Image> {
            match pass {
                Pass::Blur(s) | Pass::Glow(s) => {
                    let fx = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
                    fx.SetInput(0, &source, true);
                    fx.SetValue(0, D2D1_PROPERTY_TYPE_FLOAT, &s.to_ne_bytes())?;
                    fx.GetOutput()
                }
                Pass::Glass(w, h) => {
                    // The projection depends on the exact logical viewport, not
                    // just the rounded bitmap dimensions. Both views can be
                    // composited in the same frame during the handoff.
                    let key = (w.to_bits(), h.to_bits());
                    let mut maps = self.lens_maps.borrow_mut();
                    let height = h.min(w / 1.6);
                    if !maps.contains_key(&key) {
                        let bitmap = self
                            .project_lens(w, h, height)
                            .or_else(|_| self.upload_lens(w, h, height))?;
                        // Keep at most the fullscreen and Side projections.
                        if maps.len() >= 2 {
                            maps.clear();
                        }
                        let frame = dc.CreateBitmap(
                            D2D_SIZE_U {
                                width: w.ceil() as u32,
                                height: h.ceil() as u32,
                            },
                            None,
                            0,
                            &D2D1_BITMAP_PROPERTIES1 {
                                pixelFormat: D2D1_PIXEL_FORMAT {
                                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                                },
                                dpiX: 96.,
                                dpiY: 96.,
                                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                                ..Default::default()
                            },
                        )?;
                        maps.insert(
                            key,
                            LensBuffers {
                                projection: bitmap,
                                frame,
                                used: true,
                            },
                        );
                    }
                    let lens = maps.get_mut(&key).unwrap();
                    lens.used = true;
                    let (map, frame) = (&lens.projection, &lens.frame);
                    // Displacement expands unbounded command lists by the maximum
                    // shift in every direction. Resolve the visible input once.
                    dc.SetTarget(frame);
                    dc.SetTransform(&Matrix3x2::identity());
                    dc.Clear(Some(&color(0)));
                    show(&source);
                    dc.SetTarget(&old);
                    dc.SetTransform(&base);
                    let fx = dc.CreateEffect(&CLSID_D2D1DisplacementMap)?;
                    fx.SetInput(0, frame, true);
                    fx.SetInput(1, map, true);
                    fx.SetValue(0, D2D1_PROPERTY_TYPE_FLOAT, &(height * 2.).to_ne_bytes())?;
                    fx.SetValue(1, D2D1_PROPERTY_TYPE_ENUM, &0u32.to_ne_bytes())?;
                    fx.SetValue(2, D2D1_PROPERTY_TYPE_ENUM, &1u32.to_ne_bytes())?;
                    fx.GetOutput()
                }
            }
        };
        if let Ok(image) = filter() {
            show(&image);
            if matches!(pass, Pass::Glow(_)) {
                show(&source);
            }
        } else {
            show(&source);
        }
    }

    pub(crate) unsafe fn exposures(&self, n: usize, draw: impl Fn(usize)) {
        if n == 1 {
            draw(0);
            return;
        }
        let dc = &self.context;
        let blend = dc.GetPrimitiveBlend();
        self.begin_content(1.);
        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
        for i in 0..n {
            draw(i);
        }
        dc.SetPrimitiveBlend(blend);
        self.end_content();
    }
}

impl Gpu {
    pub(crate) unsafe fn sung_word(
        &self,
        text: &str,
        x: f32,
        baseline: f32,
        size: f32,
        advance: f32,
        fill: f32,
        dim: u32,
        lit: u32,
        lift: f32,
    ) {
        let Some(layout) = self.layout(text, 10000., 100., 80., true, false, false) else {
            return;
        };
        let dc = &self.context;
        let draw = |glow: bool| {
            let mut base = Matrix3x2::default();
            dc.GetTransform(&mut base);
            let s = size / 80.;
            dc.SetTransform(&Matrix3x2 {
                M11: base.M11 * s,
                M22: base.M22 * s,
                M31: base.M31 + x * base.M11,
                M32: base.M32 + baseline * base.M22,
                ..base
            });
            let mut lines = [DWRITE_LINE_METRICS::default()];
            let mut count = 0;
            let _ = layout.GetLineMetrics(Some(&mut lines), &mut count);
            let origin = pt(0., -lines[0].baseline - (100. - lines[0].height) * 0.5);
            let mut gradient = None;
            if !glow && fill > 0. && fill < 1. {
                let front = (advance + 0.3) * 80. * fill;
                let rt: &ID2D1RenderTarget = dc;
                let stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(lit),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(dim),
                    },
                ];
                if let Ok(ramp) =
                    rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                {
                    gradient = rt
                        .CreateLinearGradientBrush(
                            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                                startPoint: pt(front - 24., 0.),
                                endPoint: pt(front, 0.),
                            },
                            None,
                            &ramp,
                        )
                        .ok();
                }
            }
            if let Some(brush) = gradient {
                dc.DrawTextLayout(origin, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NO_SNAP);
            } else {
                let mut c = color(if fill > 0. { lit } else { dim });
                if glow {
                    c.a *= 0.6 * lift;
                }
                self.brush.SetColor(&c);
                dc.DrawTextLayout(origin, &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_NO_SNAP);
            }
            dc.SetTransform(&base);
        };
        if lift > 0.02 {
            self.effect(Pass::Blur(size * 0.1), || draw(true));
        }
        draw(false);
    }
}

#[cfg(test)]
mod glow_tests {
    use super::*;
    #[test]
    fn neon_routes_below_closed_expanded_and_floating_notches() {
        let mut glow = GlowSurface::default();
        for (width, height, gap) in [(170., 32., 0.), (436., 135., 0.), (170., 32., 12.)] {
            let n = GlowNotch {
                center: 800.,
                half_width: width / 2.,
                bottom: height + gap,
                radius: crate::visual_effects::notch_corner(height),
                shoulder: if gap > 0. {
                    0.
                } else {
                    crate::visual_effects::notch_shoulder(height)
                },
            };
            glow.notch = Some(n);
            glow.render(1600., 900., 1., GLOW_LAP * 0.84, [0xffffff; 2], 0.);
            let top = &glow.edges[0];
            let alpha = |x: usize, y: usize| top.pixels[(y * 1600 + x) * 4 + 3];
            for y in 0..n.bottom as usize {
                assert_eq!(alpha(800, y), 0);
            }
            for x in 490..1110 {
                assert!(
                    (0..top.size[1]).any(|y| alpha(x, y) > 110),
                    "gap at {x} for {width}"
                );
            }
            for dx in 0..n.shoulder as usize {
                let sh = n.shoulder;
                let x = dx as f32 + 0.5;
                let boundary = sh - (sh * sh - (x - sh).powi(2)).sqrt();
                assert!(n.distance(x, boundary).abs() < 0.001);
                assert!(n.distance(x, boundary + 0.1) > 0.);
            }
            assert_eq!(n.distance(50., 2.), 2.);
            assert!(n.distance(-2., 2.) <= 0.);
            assert_eq!(alpha(800, n.bottom as usize), 255);
            assert_eq!(alpha(800, n.bottom as usize + 8), 0);
            for x in [
                (800. - width / 2.) as usize - 1,
                (800. + width / 2.) as usize,
            ] {
                assert!(alpha(x, (gap + height * 0.5) as usize) > 180);
            }
            assert_eq!(glow.halo.pixels[160 * 4 + 3], 0);
            assert!(alpha(500, 0) > 0);
        }
    }

    #[test]
    fn neon_has_white_filament_and_colored_falloff() {
        let mut glow = GlowSurface::default();
        glow.render(1920., 1080., 1., GLOW_LAP * 0.84, [0x3010ff, 0x10a0ff], 0.);
        let top = &glow.edges[0];
        let x = 960;
        for y in 0..2 {
            let i = (y * top.size[0] + x) * 4;
            assert!(top.pixels[i..i + 4].iter().all(|&c| c >= 250));
        }
        let sample = |y: usize| {
            let i = (y * glow.halo.size[0] + glow.halo.size[0] / 2) * 4;
            &glow.halo.pixels[i..i + 4]
        };
        assert!(sample(0)[0] > 210 && sample(0)[2] > 60);
        assert!(sample(3)[0] > 3 * sample(3)[2]);
        assert!(sample(3)[3] > sample(9)[3] && sample(9)[3] > 0);
        assert_eq!(sample(30)[3], 0);
    }

    #[test]
    fn neon_forms_one_fading_arc_across_corner_joins() {
        let mut glow = GlowSurface::default();
        let (w, h) = (1917, 1020);
        for time in [0., 1.2, 3.7, GLOW_LAP - 0.01] {
            glow.render(
                w as f32 / 1.25,
                h as f32 / 1.25,
                1.25,
                time,
                [0x862fff, 0xff9050],
                0.,
            );
            let mut coverage = vec![0u8; w * h];
            for (side, texture) in glow.edges.iter().enumerate() {
                let [sw, sh] = texture.size;
                let left = if side == 1 { w - sw } else { 0 };
                let top = if side == 2 { h - sh } else { 0 };
                for (i, pixel) in texture.pixels.chunks_exact(4).enumerate() {
                    if pixel[3] == 0 {
                        continue;
                    }
                    let alpha = &mut coverage[(top + i / sw) * w + left + i % sw];
                    assert_eq!(*alpha, 0);
                    *alpha = pixel[3];
                }
            }
            let rim: Vec<_> = (0..w)
                .chain((1..h).map(|y| y * w + w - 1))
                .chain((0..w - 1).rev().map(|x| (h - 1) * w + x))
                .chain((1..h - 1).rev().map(|y| y * w))
                .map(|i| coverage[i])
                .collect();
            assert!(rim.contains(&255));
            assert!(rim.iter().filter(|&&a| a == 0).count() > rim.len() / 3);
            let mut starts = 0;
            for (&a, &b) in rim.iter().zip(rim.iter().cycle().skip(1)) {
                assert!(a.abs_diff(b) <= 2);
                if a == 0 && b > 0 {
                    starts += 1;
                }
            }
            assert_eq!(starts, 1);
            assert!(glow
                .halo
                .pixels
                .chunks_exact(4)
                .take(glow.halo.size[0])
                .chain(
                    glow.halo
                        .pixels
                        .chunks_exact(4)
                        .rev()
                        .take(glow.halo.size[0])
                )
                .any(|p| p[3] == 0));
        }
    }

    #[test]
    fn neon_strips_follow_native_pixels_and_dpi() {
        let mut glow = GlowSurface::default();
        for (width, height, scale) in [(1920, 1020, 1.), (1920, 1020, 1.25), (3840, 2160, 2.)] {
            let start = std::time::Instant::now();
            glow.render(
                width as f32 / scale,
                height as f32 / scale,
                scale,
                0.,
                [0xff8800, 0xffc060],
                0.,
            );
            assert_eq!(glow.edges[0].size[0], width);
            assert_eq!(glow.edges[1].size[1], height);
            let top = &glow.edges[0];
            let bright = top
                .pixels
                .chunks_exact(width * 4)
                // Measure just inside the join. The first column is shared with the left edge.
                .filter(|row| row[4 * (top.size[1] - 1) + 3] > 110)
                .count();
            assert!((bright as f32 - 5.67 * scale).abs() < 2.);
            let bytes =
                glow.edges.iter().map(|e| e.pixels.len()).sum::<usize>() + glow.halo.pixels.len();
            assert!(bytes < width * height);
            eprintln!(
                "neon {width}x{height} @ {scale}: {bright}px, {bytes} bytes, {:?}",
                start.elapsed()
            );
        }
    }

    #[test]
    fn leading_edge_and_halo_retreat_with_kick_strength() {
        let mut glow = GlowSurface::default();
        let mut leading = |pulse| {
            glow.render(1920., 1020., 1., GLOW_LAP * 0.75, [0xffffff; 2], pulse);
            let first = |t: &GlowTexture, threshold| {
                let width = t.size[0];
                let x = t.pixels[..4 * width]
                    .chunks_exact(4)
                    .position(|p| p[3] >= threshold)
                    .unwrap();
                x * 1920 / width
            };
            [first(&glow.edges[0], 128), first(&glow.halo, 90)]
        };
        let rest = leading(0.);
        let light = leading(0.15);
        let loud = leading(0.7);
        for i in 0..2 {
            assert!(light[i] > rest[i] && loud[i] > light[i] + 120);
        }
    }

    #[test]
    fn counterclockwise_glow_widens_on_hits_without_covering_center() {
        assert!(glow_front(1., 0.) < glow_front(0., 0.));
        let hit = glow_front(0.04, 0.6);
        assert!(hit > glow_front(0., 0.) && hit < 0.03);
        assert!(glow_front(0.1, 0.45) < hit);
        let mut glow = GlowSurface::default();
        let mut area = |pulse| {
            glow.render(1600., 900., 1., 1., [0xff8800, 0xffc060], pulse);
            let [gw, gh] = glow.halo.size;
            assert_eq!(glow.halo.pixels[4 * (gh / 2 * gw + gw / 2) + 3], 0);
            glow.halo
                .pixels
                .chunks_exact(4)
                .filter(|p| p[3] > 10)
                .count()
        };
        let rest = area(0.);
        let hit = area(0.7);
        assert!(hit > rest && hit < rest * 5 / 4);
    }
}
