use super::*;
use crate::word_motion::{pose, spring, Pose};

// Keep scatter and rotation stable on seeks and across render rates.
pub(super) fn variation(text: &str, time: f64, index: usize, trial: usize) -> (f32, f32, bool) {
    let mut v = text.encode_utf16().fold(0xcbf29ce484222325u64, |v, c| {
        (v ^ c as u64).wrapping_mul(0x100000001b3)
    });
    v ^= (time * 1e7).round() as u64 ^ ((index as u64) << 48) ^ ((trial as u64) << 56);
    v = v.wrapping_mul(0x100000001b3);
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    v ^= v >> 27;
    let unit = |bits: u64| (bits & 0x1fffff) as f32 / 1048575.5 - 1.;
    (unit(v), unit(v >> 21), v & (1 << 42) != 0)
}

impl Scene<'_> {
    fn poses(&self, now: f64, lens: bool) -> Vec<Pose<'_>> {
        let mut result = Vec::with_capacity(6);
        let line = self.lines.partition_point(|l| l.at <= now);
        let mut first = line.saturating_sub(5);
        let stop = (line + 3).min(self.lines.len());
        while first < stop {
            let mut last = first;
            while !lens && last + 1 < stop && self.start(last + 1) - self.end(last) <= 1.4 {
                last += 1;
            }
            let begin = self.start(first);
            let finish = self.end(last);
            let next = if last + 1 < self.lines.len() {
                self.start(last + 1)
            } else {
                f64::INFINITY
            };
            let clear = if next - finish > 1. {
                finish + 0.4
            } else {
                next
            };
            let announce = if first == 0 {
                begin - 1.2
            } else {
                (begin - 1.2).max(
                    self.cues(first - 1)
                        .iter()
                        .rev()
                        .find(|w| !w.text.trim().is_empty())
                        .map_or(self.lines[first - 1].at, |w| w.at),
                )
            };
            let cues = || {
                (first..=last).flat_map(|i| {
                    self.cues(i)
                        .iter()
                        .filter(|w| !w.text.trim().is_empty())
                        .enumerate()
                        .map(move |(k, w)| (i, k, w))
                })
            };
            let mut add = |i: usize, k: usize, w, place: f32, opacity: f32| {
                if let Some(mut p) = pose(w, place, lens, opacity) {
                    let (a, b, flip) = variation(p.text, self.start(i), k, 0);
                    p.x = a * 0.1575 * (0.65 + 0.35 * place.abs().min(1.));
                    p.angle = b * 0.9_f32.to_radians();
                    p.after = flip;

                    result.push(p);
                }
            };
            if now < begin && now >= announce {
                if let Some((i, k, w)) = cues().next() {
                    add(i, k, w, 2. - spring(now - announce), 1.);
                }
            } else if now >= begin && now < clear + 0.25 && now < next + 0.14 {
                let time = now.min(next);
                let fade = (1. - ((time - clear) / 0.25).clamp(0., 1.))
                    * (1. - ((now - next) / 0.14).clamp(0., 1.));
                let moved: f32 = cues()
                    .skip(1)
                    .take_while(|(_, _, w)| w.at < time)
                    .map(|(_, _, w)| spring(time - w.at))
                    .sum();
                let entry = 1. - spring(time - begin);
                for (j, (i, k, w)) in cues().enumerate() {
                    if j as f32 > moved + 2.1 {
                        break;
                    }
                    let place = j as f32 - moved;
                    if now >= next && place >= 1. {
                        continue;
                    }
                    if lens && j == 0 {
                        let lit = ((time - begin) / 0.06).min(1.) as f32;
                        add(i, k, w, place, fade as f32 * lit);
                        if lit < 1. {
                            add(i, k, w, 1., 1. - lit);
                        }
                    } else {
                        add(i, k, w, place + entry, fade as f32);
                    }
                }
            }
            first = last + 1;
        }
        result
    }
    pub(super) unsafe fn words(&self, lens: bool, running: bool) {
        let now = self.pos + 0.045;
        let height = (self.y * 2.).min(self.x * 1.25);
        let frame = self.poses(now, lens);
        // Reuse the oldest sample when checking motion. Keep the same 42 ms
        // exposure interval while reducing repeated text layout and draw calls.
        let oldest = running.then(|| self.poses(now - 0.042, lens));
        let samples = if oldest.as_ref().is_some_and(|p| *p != frame) {
            4
        } else {
            1
        };
        let paint = || {
            if lens {
                // A single centered backdrop remains sharp during the shutter
                // interval. Fade its width between successive sung words.
                let mut total = 0.;
                let mut center = 0.;
                let mut width = 0.;
                let mut height_sum = 0.;
                for p in &frame {
                    let weight = (1. - p.y.abs() / 0.155).clamp(0., 1.) * p.opacity;
                    if weight <= 0. {
                        continue;
                    }
                    let units = self.g.measure_text(p.text, 40., true) / 40.;
                    let extra = if p.icon.is_some() { 0.66 } else { 0. };
                    let em = 0.229_f32.min(1.30 / (units + extra).max(0.01));
                    let limit = (0.76 - (units + extra) * em * 0.5).max(0.);
                    let side = if p.after { 1. } else { -1. };
                    center += weight * (p.x.clamp(-limit, limit) - side * extra * em * 0.5);
                    width += weight * em * (units + 0.18);
                    height_sum += weight * em;
                    total += weight;
                }
                if total > 0. {
                    let unit = height / total;
                    self.g.rect(
                        self.x + (center - width * 0.5) * unit,
                        self.y - height_sum * unit * 0.60,
                        width * unit,
                        height_sum * unit * 1.18,
                        height_sum * unit * 0.05,
                        alpha(self.ink, 0.13 * (total * 1.6).min(1.)),
                    );
                }
            }
            self.g.exposures(samples, |s| {
                let earlier;
                let poses = if s == 0 {
                    &frame
                } else if s == samples - 1 {
                    oldest.as_ref().unwrap()
                } else {
                    earlier = self.poses(now - s as f64 * 0.014, lens);
                    &earlier
                };
                for mut p in poses.iter().copied() {
                    p.panel = 0.;
                    p.opacity /= samples as f32;
                    // The desktop lens bends the composed frame including its icons.
                    self.g
                        .staged_word(p, self.x, self.y, height, false, self.ink);
                }
            })
        };
        if lens {
            self.g.effect(Pass::Glass(self.x * 2., self.y * 2.), paint)
        } else {
            paint()
        }
    }
}
