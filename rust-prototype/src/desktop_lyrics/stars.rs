use super::words::variation;
use super::*;

fn trail(now: f64, next: Option<f64>) -> (f32, f32) {
    let Some(next) = next else { return (1., 1.) };
    let age = now - next;
    let focus = 1. - ease(age / 0.36);
    (focus, 0.43 + 0.28 * focus + 0.29 * (1. - ease(age / 1.65)))
}

#[derive(Clone, Copy, Default)]
struct Star<'a> {
    text: &'a str,
    at: f64,
    x: f32,
    y: f32,
    above: bool,
    advance: f32,
    last: bool,
    focus: f32,
    strength: f32,
}

fn crosses(a: &Star, b: &Star, c: &Star, d: &Star) -> bool {
    let side = |p: &Star, q: &Star, r: &Star| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0.
}

impl Star<'_> {
    fn size(&self, w: f32, unit: f32, focus: f32) -> f32 {
        let size = unit * (0.026 + focus * if self.last { 0.056 } else { 0.036 });
        size.min(w * 0.217 / self.advance.max(0.1))
    }
    // Each trial depends only on the prefix of the current line, so seeking
    // or revealing another word never moves stars already on screen.
    fn place(&mut self, sky: &[Star], w: f32, h: f32, unit: f32) {
        let mut best = f32::NEG_INFINITY;
        let half = self.size(w, unit, 1.) * self.advance * 0.5;
        for trial in 0..112 {
            let (dx, dy, flip) = variation(self.text, self.at, sky.len(), trial);
            let x = w * (0.5 + dx * if sky.is_empty() { 0.19 } else { 0.35 });
            let y = h * (0.48 + dy * if sky.is_empty() { 0.135 } else { 0.235 });
            let mut nearest = f32::MAX;
            let mut space = [f32::MAX; 2];
            for s in sky {
                let (a, b) = ((s.x - x).abs(), (s.y - y).abs());
                let d = a * a + b * b;
                if d < nearest {
                    nearest = d;
                }
                let other = s.size(w, unit, 0.) * s.advance * 0.5;
                // Reserve the new word at full size and the existing label
                // at rest. Check both sides before accepting a collision.
                let horizontal = a - half.max(0.046 * unit) - other - 0.021 * unit;
                let old_extent = if s.above == (s.y > y) { 0.067 } else { 0.016 };
                for (side, room) in space.iter_mut().enumerate() {
                    let extent = if (side == 1) == (y > s.y) {
                        0.169
                    } else {
                        0.051
                    };
                    let vertical = b - (old_extent + extent + 0.014) * unit;
                    *room = room.min(horizontal.max(vertical));
                }
            }
            let preferred = if y < h * 0.36 {
                true
            } else if y > h * 0.60 {
                false
            } else {
                sky.last().map_or(flip, |s| s.y > y)
            };
            let above = if space[preferred as usize] >= 0. {
                preferred
            } else {
                space[1] > space[0]
            };
            let room = space[above as usize];
            // Always connect consecutive words. Favor open space, then
            // uncrossed, short links so the eye can follow the verse.
            let candidate = Star { x, y, ..*self };
            let score = if let Some(previous) = sky.last() {
                let length = (previous.x - x).hypot(previous.y - y) / unit;
                let crossings = sky
                    .windows(2)
                    .filter(|pair| crosses(&pair[0], &pair[1], previous, &candidate))
                    .count();
                let clearance = if room < 0. {
                    -4. + room / unit * 16.
                } else {
                    (room / unit).min(0.045) * 4.
                };
                clearance + (nearest.sqrt() / unit).min(0.31)
                    - (length - 0.42).abs() * 0.65
                    - crossings as f32 * 0.85
            } else {
                1.
            };
            if sky.is_empty() || score > best {
                self.x = x;
                self.y = y;
                self.above = above;
                best = score;
            }
            if sky.is_empty() || score >= 0.43 {
                break;
            }
        }
    }
    fn label(&self, w: f32, unit: f32, calm: bool) -> (f32, f32, f32) {
        let scale = if calm { 0.42 } else { self.focus };
        let em = self.size(w, unit, scale);
        let gap = unit * (0.027 + 0.032 * scale);
        let baseline = if self.above {
            self.y - gap - em * 0.26
        } else {
            self.y + gap + em * 0.82
        };
        (self.advance * em * 0.5, baseline, em)
    }
}

// Return the part of the connector that would run through this label.
fn obstruction(
    a: &Star,
    b: &Star,
    label: &Star,
    w: f32,
    unit: f32,
    calm: bool,
) -> Option<(f32, f32)> {
    let (half, baseline, em) = label.label(w, unit, calm);
    let pad = unit * 0.008;
    let mut lo: f32 = 0.;
    let mut hi: f32 = 1.;
    for (start, delta, min, max) in [
        (a.x, b.x - a.x, label.x - half - pad, label.x + half + pad),
        (
            a.y,
            b.y - a.y,
            baseline - em - pad,
            baseline + 0.3 * em + pad,
        ),
    ] {
        if delta.abs() < 0.001 {
            if start < min || start > max {
                return None;
            }
        } else {
            let (p, q) = ((min - start) / delta, (max - start) / delta);
            lo = lo.max(p.min(q));
            hi = hi.min(p.max(q));
        }
    }
    (lo < hi).then_some((lo, hi))
}

// Choose each branch from the stars visible at its birth. Later words
// cannot reshuffle existing links, even after seeking back into a line.
fn branches(sky: &[Star], unit: f32) -> impl Iterator<Item = (usize, usize)> {
    let mut links = [(0, 0); 3];
    let mut count = 0;
    for end in 3..sky.len() {
        if count == links.len() {
            break;
        }
        if (end + 1) / 4 <= count {
            continue;
        }
        let b = &sky[end];
        let mut nearest = unit * 0.56;
        let mut best = None;
        for start in 0..end - 1 {
            let a = &sky[start];
            let distance = (b.x - a.x).hypot(b.y - a.y);
            if distance < unit * 0.12
                || distance >= nearest
                || links[..count]
                    .iter()
                    .any(|&(i, j)| i == start || j == start || crosses(a, b, &sky[i], &sky[j]))
                || sky[..=end]
                    .windows(2)
                    .any(|pair| crosses(a, b, &pair[0], &pair[1]))
            {
                continue;
            }
            nearest = distance;
            best = Some(start);
        }
        if let Some(start) = best {
            links[count] = (start, end);
            count += 1;
        }
    }
    links.into_iter().take(count)
}

impl Scene<'_> {
    unsafe fn sparkle(&self, x: f32, y: f32, arm: f32, light: f32) {
        let mut points = [(0., 0.); 32];
        for (j, point) in points.iter_mut().enumerate() {
            let t = (j % 8) as f32 / 8.;
            let bend = 0.2 * t * (1. - t);
            let (u, v) = (arm * (t * t + bend), arm * ((1. - t).powi(2) + bend));
            let (dx, dy) = match j / 8 {
                0 => (u, -v),
                1 => (v, u),
                2 => (-u, v),
                _ => (-v, -u),
            };
            *point = (x + dx, y + dy);
        }
        self.g.polygon(&points, alpha(self.ink, light));
    }
    unsafe fn rays(&self, x: f32, y: f32, r: f32, a: f32) {
        for j in 0..12 {
            let f = j as f32 / 12.;
            let ink = alpha(self.ink, a * (1. - f));
            for (dx, dy) in [(r, 0.), (-r, 0.), (0., r), (0., -r)] {
                self.g.line(
                    x + dx * f,
                    y + dy * f,
                    x + dx * (f + 1. / 12.),
                    y + dy * (f + 1. / 12.),
                    self.y * 0.0021,
                    ink,
                );
            }
        }
    }
    pub(super) unsafe fn stars(&self, settings: DesktopLyrics) {
        let now = self.pos + 0.045;
        let Some(i) = (0..self.lines.len()).rev().find(|&i| self.start(i) <= now) else {
            return;
        };
        let age = now - self.start(i);
        if i > 0 && age < 0.32 {
            self.constellation(
                i - 1,
                now,
                1. - ease(age / 0.32),
                Some(self.start(i)),
                settings,
            );
        }
        self.constellation(i, now, 1., None, settings);
    }
    unsafe fn constellation(
        &self,
        i: usize,
        now: f64,
        light: f32,
        mut next: Option<f64>,
        settings: DesktopLyrics,
    ) {
        let calm = settings.reduce_star_motion;
        const SOFT_GLOW: f32 = 0.42;
        let (w, h) = (2. * self.x, 2. * self.y);
        let unit = h.min(w * 0.8);
        let cues = self.cues(i);
        let mut sky = Vec::with_capacity(cues.len());
        for (j, cue) in cues.iter().enumerate() {
            if cue.at > now || next.is_some_and(|end| cue.at >= end) {
                break;
            }
            let text = cue
                .text
                .trim()
                .trim_matches(&[',', '.', ';', ':', '"', '(', ')', '[', ']'][..]);
            if text.is_empty() {
                continue;
            }
            let mut star = Star {
                text,
                at: cue.at,
                last: j + 2 == cues.len(),
                advance: self.g.measure(text, 80.) / 80.,
                ..Default::default()
            };
            star.place(&sky, w, h, unit);
            sky.push(star);
        }
        for s in sky.iter_mut().rev() {
            let (focus, strength) = trail(now, next);
            next = Some(s.at);
            s.focus = focus;
            s.strength = light * strength * ease((now - s.at) / 0.095);
        }
        let mut gaps = Vec::new();
        let trail = (1..sky.len()).map(|i| (i - 1, i));
        for (from, to) in branches(&sky, unit).chain(trail) {
            let (a, b) = (&sky[from], &sky[to]);
            let branch = to != from + 1;
            let (t, strength, width) = if branch {
                let fade = if calm { 1. } else { ease((now - b.at) / 0.38) };
                (1., a.strength.min(b.strength) * 0.36 * fade, 0.0012)
            } else {
                let t = if calm { 1. } else { ease((now - b.at) / 0.21) };
                (t, b.strength * (0.5 + 0.22 * b.focus), 0.00165)
            };
            gaps.clear();
            gaps.extend(
                sky.iter()
                    .filter_map(|s| obstruction(a, b, s, w, unit, calm)),
            );
            gaps.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let point = |s: f32| (a.x + (b.x - a.x) * s, a.y + (b.y - a.y) * s);
            let mut start = 0.;
            for &(lo, hi) in gaps.iter().chain(std::iter::once(&(t, t))) {
                if start < lo.min(t) {
                    let (x, y) = point(start);
                    let (u, v) = point(lo.min(t));
                    self.g
                        .line(x, y, u, v, unit * width, alpha(self.ink, strength));
                    if t < 1. && lo >= t {
                        self.sparkle(u, v, unit * 0.007, strength);
                    }
                }
                start = hi.max(start);
                if start >= t {
                    break;
                }
            }
        }
        for s in sky {
            if s.strength < 0.005 {
                continue;
            }
            let (x, y, f, a) = (s.x, s.y, s.focus, s.strength);
            let age = now - s.at;
            let flare = if calm {
                0.
            } else {
                (1. - ease(age / 0.55)) * SOFT_GLOW
            };
            let pulse = if calm {
                0.
            } else {
                0.5 + 0.5 * (age as f32 * 4.2).sin()
            };
            let arm = unit * (0.008 + f * (0.020 + 0.016 * flare + 0.003 * pulse));
            if f > 0.01 {
                let color = if self.ink == 0xffffffff {
                    0xffa6ceff
                } else {
                    0xff6554cd
                };
                let r = unit * (0.031 + 0.022 * flare + 0.004 * pulse);
                self.g.effect(Pass::Blur(unit * 0.026), || {
                    self.g
                        .circle(x - r, y - r, 2. * r, alpha(color, a * f * 0.86 * SOFT_GLOW));
                });
                self.g.effect(Pass::Glow(unit * 0.006), || {
                    self.rays(
                        x,
                        y,
                        unit * (0.061 + 0.046 * flare),
                        a * f * 0.78 * SOFT_GLOW,
                    );
                    self.sparkle(x, y, arm, a * f * SOFT_GLOW);
                });
                let radius = unit * (0.025 + 0.022 * ease(age / 0.48));
                self.g.arc(
                    x - radius,
                    y - radius,
                    2. * radius,
                    0.,
                    360.,
                    unit * 0.00145,
                    alpha(self.ink, 0.48 * flare * a * f),
                );
            }
            self.sparkle(x, y, arm, a);
            let (half_width, baseline, em) = s.label(w, unit, calm);
            let advance = s.advance;
            self.g.sung_word(
                s.text,
                x - half_width,
                baseline + unit * 0.002,
                em,
                advance,
                1.,
                0,
                alpha(0xff000000, a * 0.72),
                0.,
            );
            self.g.sung_word(
                s.text,
                x - half_width,
                baseline,
                em,
                advance,
                1.,
                0,
                alpha(self.ink, a),
                0.,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearby_branches_are_sparse_and_stable() {
        let sky: Vec<_> = (0..24)
            .map(|i| Star {
                x: (i / 2) as f32 * 30.,
                y: (i % 2) as f32 * 20.,
                ..Default::default()
            })
            .collect();
        let links = branches(&sky, 100.).collect::<Vec<_>>();
        assert_eq!(links, [(1, 3), (5, 7), (9, 11)]);
        for n in 0..=sky.len() {
            assert!(branches(&sky[..n], 100.).eq(links.iter().copied().filter(|&(_, j)| j < n)));
        }
        assert_eq!(branches(&sky, 40.).count(), 0);
    }
    #[test]
    fn faded_words_remain_for_the_entire_line() {
        assert_eq!(trail(9., None), (1., 1.));
        let mut previous = 1.;
        for i in 0..=100 {
            let (_, a) = trail(i as f64 / 10., Some(0.));
            assert!(a <= previous && a >= 0.43);
            previous = a;
        }
        assert_eq!(previous, 0.43);
    }
    #[test]
    fn placement_is_repeatable_without_a_six_word_loop() {
        let mut sky = Vec::new();
        for i in 0..20 {
            let mut star = Star {
                text: "morning",
                at: i as f64 * 0.2,
                advance: 4.,
                ..Default::default()
            };
            star.place(&sky, 1600., 900., 900.);
            let mut replay = star;
            replay.place(&sky, 1600., 900., 900.);
            assert_eq!((star.x, star.y), (replay.x, replay.y));
            assert!(sky.iter().all(|s| (star.x - s.x).hypot(star.y - s.y) > 60.));
            sky.push(star);
        }
        assert_ne!((sky[0].x, sky[0].y), (sky[6].x, sky[6].y));
    }
    #[test]
    fn dense_constellations_keep_labels_on_screen() {
        let mut sky = Vec::new();
        for i in 0..40 {
            let mut star = Star {
                text: "constellations",
                at: i as f64 * 0.15,
                advance: 7.,
                focus: 1.,
                ..Default::default()
            };
            star.place(&sky, 1600., 900., 900.);
            let (half, baseline, em) = star.label(1600., 900., false);
            assert!(star.x - half > 48. && star.x + half < 1552.);
            assert!(baseline - em > 60. && baseline + em * 0.3 < 810.);
            sky.push(star);
        }
    }
    #[test]
    fn connectors_skip_text() {
        let a = Star {
            y: 100.,
            ..Default::default()
        };
        let b = Star { x: 800., ..a };
        let label = Star {
            x: 400.,
            y: 76.,
            advance: 4.,
            ..Default::default()
        };
        let (lo, hi) = obstruction(&a, &b, &label, 800., 500., false).unwrap();
        assert!(lo < 0.5 && hi > 0.5);
    }
}
