//! Vector controls transcribed from MainWindow.xaml; never substitute font glyphs.
use crate::render::Canvas;
#[derive(Clone, Copy)]
pub enum Icon {
    Desktop,
    Lyrics,
    MusicNote,
    Play,
    Pause,
    Previous,
    Next,
    Reset,
    Stopwatch,
    Sun,
    Speaker,
    Muted,
    Drop,
    Shelf,
    Target,
    Bolt,
    ArrowLeft,
    ArrowRight,
    Settings,
    CapsLock,
    CapsLockOff,
    Trash,
    PlusCircle,
    Pencil,
    Grid,
}
/// Shared battery artwork for the notch and the Settings sidebar.
pub unsafe fn battery_ring(
    canvas: &Canvas,
    x: f32,
    y: f32,
    diameter: f32,
    percent: u8,
    charging: bool,
) {
    let stroke = (diameter * (2.6 / 12.)).min(5.2);
    let low = percent <= 15 && !charging;
    let track = if low { 0xff421a22 } else { 0xff174237 };
    let fill = if low { 0xffff5b70 } else { 0xff25d37e };
    canvas.arc(x, y, diameter, -90., 360., stroke, track);
    if percent <= 100 {
        canvas.arc(
            x,
            y,
            diameter,
            -90.,
            360. * percent as f32 / 100.,
            stroke,
            fill,
        );
    }
    if charging {
        let bolt = diameter * 0.56;
        // Icon::Bolt's bounding box spans x = 0..13.33 in a 20px viewbox (center 6.665).
        draw(
            canvas,
            Icon::Bolt,
            x + diameter / 2. - bolt * (6.665 / 20.),
            y + (diameter - bolt) / 2.,
            bolt,
            0xffffffff,
        );
    }
}
pub unsafe fn status_ring(canvas: &Canvas, x: f32, y: f32, percent: u8, charging: bool) {
    battery_ring(canvas, x, y, 12., percent, charging);
}
pub unsafe fn moon_phase(canvas: &Canvas, x: f32, y: f32, diameter: f32, phase: f32) {
    let r = diameter / 2.;
    let cx = x + r;
    let cy = y + r;
    canvas.circle(x, y, diameter, 0xff161a24);
    let p = phase.rem_euclid(1.0);
    let k = (p * std::f32::consts::TAU).cos();
    let waxing = p < 0.5;
    let steps = 28;
    let mut pts = Vec::with_capacity(steps * 2 + 2);
    for i in 0..=steps {
        let t = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / steps as f32);
        let ox = if waxing { t.cos() } else { -t.cos() };
        pts.push((cx + r * ox, cy + r * t.sin()));
    }
    for i in (0..=steps).rev() {
        let t = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / steps as f32);
        let tx = if waxing { k * t.cos() } else { -k * t.cos() };
        pts.push((cx + r * tx, cy + r * t.sin()));
    }
    canvas.polygon(&pts, 0xff9ad0ff);
    canvas.arc(x, y, diameter, 0., 360., 1., 0xff2b3344);
}
pub unsafe fn weather_icon(
    canvas: &Canvas,
    condition: &str,
    night: bool,
    x: f32,
    y: f32,
    size: f32,
) {
    let (key, bytes): (&'static str, &[u8]) = match (condition, night) {
        ("Rain" | "Showers", _) => ("rain", include_bytes!("../assets/weather/rain.png")),
        ("Storm", _) => ("storm", include_bytes!("../assets/weather/storm.png")),
        ("Snow", _) => ("snow", include_bytes!("../assets/weather/snow.png")),
        ("Fog", _) => ("fog", include_bytes!("../assets/weather/fog.png")),
        ("Cloudy", true) => (
            "cloudy-night",
            include_bytes!("../assets/weather/cloudy-night.png"),
        ),
        ("Cloudy", false) => (
            "cloudy-day",
            include_bytes!("../assets/weather/cloudy-day.png"),
        ),
        (_, true) => (
            "clear-night",
            include_bytes!("../assets/weather/clear-night.png"),
        ),
        (_, false) => (
            "clear-day",
            include_bytes!("../assets/weather/clear-day.png"),
        ),
    };
    canvas.png_icon(key, bytes, x, y, size);
}
pub unsafe fn glow(canvas: &Canvas, icon: Icon, x: f32, y: f32, size: f32) {
    for (dx, dy, color) in glow_samples() {
        draw(canvas, icon, x + dx, y + dy, size, color);
    }
}
pub unsafe fn mode_glow(
    canvas: &Canvas,
    icon: Icon,
    x: f32,
    y: f32,
    size: f32,
    tint: u32,
    intensity: f32,
) {
    for (dx, dy, sample) in glow_samples() {
        // Compensate for the lower luminance of colored light on black.
        let alpha = ((sample >> 24) as f32 * 1.8 * intensity).round() as u32;
        if alpha > 0 {
            draw(
                canvas,
                icon,
                x + dx,
                y + dy,
                size,
                (alpha << 24) | (tint & 0xffffff),
            );
        }
    }
}
pub fn glow_samples() -> impl Iterator<Item = (f32, f32, u32)> {
    // Keep hover light close to the control so small strokes remain crisp.
    [(1.25, 0x09ffffffu32), (2.5, 0x03ffffff)]
        .into_iter()
        .flat_map(|(r, c)| {
            (0..8).map(move |i| {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                (r * a.cos(), r * a.sin(), c)
            })
        })
}
/// Filled Shelf tray shared by the Settings sidebar and notch navbar.
pub unsafe fn shelf_tray(canvas: &Canvas, x: f32, y: f32, size: f32, fill: u32, inset: u32) {
    let s = size / 20.;
    let shape = |points: &[(f32, f32)], color| {
        canvas.polygon(
            &points
                .iter()
                .map(|&(a, b)| (x + a * s, y + b * s))
                .collect::<Vec<_>>(),
            color,
        );
    };
    shape(
        &[
            (5., 5.3),
            (15., 5.3),
            (16.3, 11.),
            (16.3, 15.),
            (3.7, 15.),
            (3.7, 11.),
        ],
        fill,
    );
    shape(
        &[
            (6.3, 7.),
            (13.7, 7.),
            (14.4, 10.4),
            (12., 10.4),
            (11.2, 12.),
            (8.8, 12.),
            (8., 10.4),
            (5.6, 10.4),
        ],
        inset,
    );
}
/// Monitor outline for both desktop players.
pub(crate) fn monitor(line: impl Fn(f32, f32, f32, f32)) {
    let outline = [
        (2.5, 3.),
        (17.5, 3.),
        (19., 4.5),
        (19., 13.),
        (17.5, 14.5),
        (2.5, 14.5),
        (1., 13.),
        (1., 4.5),
        (2.5, 3.),
    ];
    for segment in outline.windows(2) {
        let [(a, b), (c, d)] = [segment[0], segment[1]];
        line(a, b, c, d);
    }
    line(10., 14.5, 10., 18.);
    line(6., 18., 14., 18.);
}

pub unsafe fn draw(canvas: &Canvas, icon: Icon, x: f32, y: f32, size: f32, c: u32) {
    let s = size / 20.;
    let line = |a: f32, b: f32, d: f32, e: f32| {
        canvas.line(x + a * s, y + b * s, x + d * s, y + e * s, 1.5 * s, c)
    };
    let poly = |p: &[(f32, f32)]| {
        canvas.polygon(
            &p.iter()
                .map(|&(a, b)| (x + a * s, y + b * s))
                .collect::<Vec<_>>(),
            c,
        )
    };
    match icon {
        Icon::CapsLock | Icon::CapsLockOff => {
            let arrow = [
                (10., 1.),
                (1., 10.),
                (5., 10.),
                (5., 14.),
                (15., 14.),
                (15., 10.),
                (19., 10.),
                (10., 1.),
            ];
            if matches!(icon, Icon::CapsLock) {
                poly(&arrow);
                canvas.rect(x + 5. * s, y + 16. * s, 10. * s, 3. * s, 0.4 * s, c);
            } else {
                for edge in arrow.windows(2) {
                    line(edge[0].0, edge[0].1, edge[1].0, edge[1].1);
                }
                for (a, b, d, e) in [
                    (5., 16., 15., 16.),
                    (15., 16., 15., 19.),
                    (15., 19., 5., 19.),
                    (5., 19., 5., 16.),
                ] {
                    line(a, b, d, e);
                }
            }
        }
        Icon::Shelf => {
            shelf_tray(canvas, x, y, size, c, 0xff0b0c0e);
        }
        Icon::Settings => {
            // The same filled gear is used in the navbar and General sidebar.
            // Reverse the inner contour to leave a transparent center.
            let mut gear: Vec<_> = (0..=80)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 80.;
                    let r = if matches!(i % 8, 1..=4) { 9. } else { 7.42857 };
                    (10. + a.cos() * r, 10. + a.sin() * r)
                })
                .collect();
            gear.extend((0..=40).map(|i| {
                let a = -(i as f32) * std::f32::consts::TAU / 40.;
                (10. + a.cos() * 2.71429, 10. + a.sin() * 2.71429)
            }));
            poly(&gear);
        }
        Icon::MusicNote => {
            poly(&[(5., 3.5), (15., 1.5), (15., 4.), (5., 6.)]);
            line(5., 4.5, 5., 16.);
            line(15., 2.5, 15., 14.);
            canvas.circle(x + 1. * s, y + 14. * s, 4. * s, c);
            canvas.circle(x + 11. * s, y + 12. * s, 4. * s, c);
        }
        Icon::Bolt => poly(&[
            (8., 0.),
            (0., 12.),
            (5.33, 12.),
            (4., 20.),
            (13.33, 8.),
            (8., 8.),
            (9.33, 0.),
        ]),
        Icon::ArrowLeft => {
            // WPF M10,2 L5,7 L10,12 in a 14x14 element at panel scale 0.8.
            for (a, b, d, e) in [(10., 2., 5., 7.), (5., 7., 10., 12.)] {
                canvas.line(
                    x + a / 14. * size,
                    y + b / 14. * size,
                    x + d / 14. * size,
                    y + e / 14. * size,
                    2.5 / 14. * size,
                    c,
                );
            }
        }
        Icon::ArrowRight => {
            for (a, b, d, e) in [(4., 2., 9., 7.), (9., 7., 4., 12.)] {
                canvas.line(
                    x + a / 14. * size,
                    y + b / 14. * size,
                    x + d / 14. * size,
                    y + e / 14. * size,
                    2.5 / 14. * size,
                    c,
                );
            }
        }
        Icon::Desktop => {
            canvas.stroke_rect(x + s, y + 2.5 * s, 18. * s, 12. * s, 2.5 * s, 1.5 * s, c);
            line(10., 14.5, 10., 18.);
            line(6., 18., 14., 18.);
        }
        Icon::Lyrics => {
            for (row, end) in [(4.5, 8.5), (8., 8.5), (11.5, 5.5), (15., 4.5)] {
                line(1.5, row, end, row);
            }
            canvas.arc(x + 7. * s, y + 12.25 * s, 6. * s, 0., 360., 1.5 * s, c);
            line(13., 15.25, 13., 2.);
            canvas.bezier(
                [(13., 2.), (15., 5.5), (19., 5.5), (19., 8.5)]
                    .map(|(a, b)| (x + a * s, y + b * s)),
                1.5 * s,
                c,
            );
            canvas.arc(x + 11. * s, y + 4.5 * s, 8. * s, 0., 78., 1.5 * s, c);
        }
        Icon::Play => poly(&[(5., 3.), (16., 10.), (5., 17.)]),
        Icon::Pause => {
            canvas.rect(x + 5. * s, y + 3. * s, 3.4 * s, 14. * s, 0., c);
            canvas.rect(x + 11.6 * s, y + 3. * s, 3.4 * s, 14. * s, 0., c);
        }
        Icon::Previous => {
            poly(&[(2., 10.), (10., 4.), (10., 16.)]);
            poly(&[(10., 10.), (18., 4.), (18., 16.)]);
        }
        Icon::Next => {
            poly(&[(2., 4.), (10., 10.), (2., 16.)]);
            poly(&[(10., 4.), (18., 10.), (10., 16.)]);
        }
        Icon::Reset => {
            // Exact WPF reset path: M3,12 A9,9 0 1 0 12,3 C9.5,3 7,4 5.25,5.75 L3,8 M3,3 V8 H8.
            let k = size / 24.;
            canvas.arc(x + 3. * k, y + 3. * k, 18. * k, 180., -270., 2.2 * k, c);
            canvas.bezier(
                [
                    (x + 12. * k, y + 3. * k),
                    (x + 9.5 * k, y + 3. * k),
                    (x + 7. * k, y + 4. * k),
                    (x + 5.25 * k, y + 5.75 * k),
                ],
                2.2 * k,
                c,
            );
            for (a, b, d, e) in [(5.25, 5.75, 3., 8.), (3., 3., 3., 8.), (3., 8., 8., 8.)] {
                canvas.line(x + a * k, y + b * k, x + d * k, y + e * k, 2.2 * k, c);
            }
        }
        Icon::Stopwatch => {
            canvas.arc(x + 3.3 * s, y + 4.6 * s, 13.4 * s, 0., 360., 1.4 * s, c);
            line(7.5, 2.1, 12.5, 2.1);
            line(10., 2.1, 10., 4.6);
            line(15., 4.6, 16.7, 2.9);
            line(10., 7.1, 10., 11.3);
            line(10., 11.3, 12.5, 12.9);
        }
        Icon::Sun => {
            canvas.arc(x + 5.5 * s, y + 5.5 * s, 9. * s, 0., 360., 1.5 * s, c);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                line(
                    10. + 7. * a.cos(),
                    10. + 7. * a.sin(),
                    10. + 10. * a.cos(),
                    10. + 10. * a.sin(),
                );
            }
        }
        Icon::Speaker | Icon::Muted => {
            // Balanced outline speaker; keep every wave inside the 20px icon box.
            let points = [
                (1.5, 7.),
                (5., 7.),
                (9., 3.5),
                (9., 16.5),
                (5., 13.),
                (1.5, 13.),
                (1.5, 7.),
            ];
            for pair in points.windows(2) {
                line(pair[0].0, pair[0].1, pair[1].0, pair[1].1);
            }
            if matches!(icon, Icon::Muted) {
                line(12.5, 7., 18.5, 13.);
                line(18.5, 7., 12.5, 13.);
            } else {
                for p in [
                    [(12., 6.5), (14.4, 8.4), (14.4, 11.6), (12., 13.5)],
                    [(15., 3.5), (19.4, 7.), (19.4, 13.), (15., 16.5)],
                ] {
                    canvas.bezier(p.map(|(a, b)| (x + a * s, y + b * s)), 1.5 * s, c);
                }
            }
        }
        Icon::Drop => {
            poly(&[
                (8.7, 0.7),
                (11.3, 0.7),
                (11.3, 6.7),
                (14.7, 6.7),
                (10., 11.3),
                (5.3, 6.7),
                (8.7, 6.7),
            ]);
            poly(&[(3.3, 13.3), (16.7, 13.3), (18.7, 18.), (1.3, 18.)]);
            poly(&[
                (1.3, 16.7),
                (6.7, 16.7),
                (8., 18.7),
                (12., 18.7),
                (13.3, 16.7),
                (18.7, 16.7),
                (18.7, 20.7),
                (1.3, 20.7),
            ]);
        }
        Icon::Target => {
            canvas.arc(x + 1.5 * s, y + 1.5 * s, 17. * s, 0., 360., 1.6 * s, c);
            canvas.arc(x + 6. * s, y + 6. * s, 8. * s, 0., 360., 1.6 * s, c);
        }
        Icon::Trash => {
            line(7.5, 2.5, 12.5, 2.5);
            line(7.5, 2.5, 7.5, 4.5);
            line(12.5, 2.5, 12.5, 4.5);
            line(3.5, 4.8, 16.5, 4.8);
            line(5.2, 5.2, 6.2, 16.8);
            line(14.8, 5.2, 13.8, 16.8);
            line(6.2, 16.8, 13.8, 16.8);
            line(8.4, 8., 8.6, 14.2);
            line(11.6, 8., 11.4, 14.2);
        }
        Icon::PlusCircle => {
            canvas.circle(x + 1.5 * s, y + 1.5 * s, 17. * s, c);
            let cut = 0xff169c57;
            canvas.line(
                x + 10. * s,
                y + 5.8 * s,
                x + 10. * s,
                y + 14.2 * s,
                2. * s,
                cut,
            );
            canvas.line(
                x + 5.8 * s,
                y + 10. * s,
                x + 14.2 * s,
                y + 10. * s,
                2. * s,
                cut,
            );
        }
        Icon::Pencil => {
            line(4., 16., 5., 12.5);
            line(5., 12.5, 13.5, 4.);
            line(13.5, 4., 16., 6.5);
            line(16., 6.5, 7.5, 15.);
            line(7.5, 15., 4., 16.);
            line(11.8, 5.7, 14.3, 8.2);
        }
        Icon::Grid => {
            canvas.rect(x + 2. * s, y + 2. * s, 7. * s, 7. * s, 1.5 * s, c);
            canvas.rect(x + 11. * s, y + 2. * s, 7. * s, 7. * s, 1.5 * s, c);
            canvas.rect(x + 2. * s, y + 11. * s, 7. * s, 7. * s, 1.5 * s, c);
            canvas.rect(x + 11. * s, y + 11. * s, 7. * s, 7. * s, 1.5 * s, c);
        }
    }
}
