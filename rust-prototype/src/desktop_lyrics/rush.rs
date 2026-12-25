use super::*;
use crate::word_motion::{symbol, Pose};

// Camera coordinates use the same units as the word lanes and cue indices.
// Project the whole scene from one eye, including the round dust particles.
#[derive(Clone, Copy)]
struct Camera {
    bank: f32,
    x: f32,
    z: f32,
}

impl Camera {
    fn project_x(self, world_x: f32, slot: f32) -> f32 {
        // Compress only the near edge of the field of view. Without this
        // the turn and the perspective divide compound as a word exits.
        let magnification = perspective(slot);
        let near = (magnification - 1.).max(0.);
        // Keep the incoming word steady. Let the departing word flare
        // outwards only once it is past the readable part of the pass.
        let flare = crate::visual_effects::smooth((-slot - 0.36) / 0.42);
        let lateral = magnification.min(1.)
            + near / (1. + 5. * near)
            + 0.16 * flare * near
            + 0.45 * crate::visual_effects::smooth((-slot - 0.61) / 0.17);
        (world_x - self.x) * lateral
    }
}

fn perspective(slot: f32) -> f32 {
    1. / (1. + 0.93 * slot.max(-0.82))
}

// A cue travels from the vanishing point to the foreground, then past
// the viewer. Each transition is tied to playback time so seeks are exact.
fn depth(slot: f32) -> (f32, f32, f32) {
    // Continue the same perspective curve through the focus plane. Bound
    // the near clip before the denominator reaches zero.
    let z = perspective(slot);
    let exit = crate::visual_effects::smooth((-slot - 0.38) / 0.41);
    (
        0.019 - 0.305 * (1. - z) - 0.020 * (slot - 1.).max(0.),
        0.195 * z * (1. - 0.055 * (slot - 1.).clamp(0., 2.)),
        (1. - exit) * (1. - crate::visual_effects::smooth((slot - 1.27) / 2.30)).powf(0.9),
    )
}

// A slow approach continues during held notes. The faster pass spans both
// sides of the cue, so unevenly timed words never reset the camera.
fn advance(now: f64, previous: f64, at: f64, until: f64) -> f32 {
    let span = (at - previous).clamp(0.055, 1.3);
    let duration = (span.min(until - at) * 0.94).clamp(0.08, 0.355);
    let approach = crate::visual_effects::smooth(((now - at) / span) as f32 + 1.);
    let t = (((now - at) / duration) as f32 + 0.56).clamp(0., 1.);
    0.26 * approach + 0.74 * t * t * t * (10. + t * (6. * t - 15.))
}

// One unit is the normal distance between successive words. The cruise
// continues on playback time, including before the first and after the last cue.
const CRUISE: f64 = 0.38;

fn extra_space(span: f64) -> f64 {
    if span < 1.3 {
        return 0.;
    }
    1. + 1.35 * crate::visual_effects::smooth(((span - 1.3) / 1.7) as f32) as f64
}

type Cue<'a> = (usize, usize, f64, &'a str);
pub(super) struct Flight<'a> {
    cues: Vec<Cue<'a>>,
    ordinal: usize,
    prior_space: f64,
    current: usize,
    now: f64,
}

impl Flight<'_> {
    fn progress(&self, time: f64) -> f32 {
        let start = self.current.saturating_sub(3);
        let mut progress = start as f32 - 1.;
        for k in start..(self.current + 1).min(self.cues.len()) {
            let at = self.cues[k].2;
            let prev = if k == 0 { at - 0.7 } else { self.cues[k - 1].2 };
            let next = self.cues.get(k + 1).map_or(at + 0.7, |cue| cue.2);
            progress += advance(time, prev, at, next);
        }
        progress
    }
    // Add empty space between phrases without introducing dummy words or
    // changing the lane order. The first unit carries the last word past
    // the eye. The rest is traversed on approach to the next timestamp.
    fn gap(&self, i: usize) -> f64 {
        self.cues
            .get(i + 1)
            .map_or(1., |next| extra_space(next.2 - self.cues[i].2))
    }

    // The camera and dust share one continuous path. Finish the outgoing
    // pass, coast, then ease into the incoming word's normal zoom.
    fn travel(&self, time: f64, progress: f32) -> f64 {
        let mut distance = progress as f64 + CRUISE * time;
        for (i, cue) in self.cues.iter().enumerate() {
            if time <= cue.2 {
                break;
            }
            let gap = self.gap(i);
            if gap == 0. {
                continue;
            }
            let depart = crate::visual_effects::smooth(((time - cue.2 - 0.38) / 0.49) as f32);
            distance += depart as f64;
            if gap > 1. {
                let next = self.cues[i + 1].2;
                let span = (next - cue.2 - 0.87).clamp(0.4, 1.25);
                let u = ((time - next) / span + 1.).clamp(0., 1.) as f32;
                distance += (gap - 1.) * crate::visual_effects::smooth(u * u * u) as f64;
            }
        }
        distance
    }

    fn word_depth(&self, index: usize) -> f64 {
        // Center the drift correction in the readable part of the pass.
        index as f64
            + CRUISE * (self.cues[index].2 + 0.20)
            + (0..index).map(|i| self.gap(i)).sum::<f64>()
    }

    // Interpolate in distance, not wall time. When forward motion slows at
    // a word the camera settles too, instead of sliding past a held note.
    fn camera(&self, time: f64) -> Camera {
        let z = self.progress(time);
        if self.cues.is_empty() {
            return Camera { x: 0., z, bank: 0. };
        }
        let target = |i| self.lane(i) * (0.28 + 0.08 * self.spacing(i));
        let i = (z.floor() as usize).min(self.cues.len() - 1);
        let from = target(i);
        let to = target((i + 1).min(self.cues.len() - 1));
        // Turn after the focal plane. Roll follows the derivative of the
        // turn and settles to zero on both sides, even during a held note.
        let (x, bank) = if z < 0. {
            (from * crate::visual_effects::smooth(z + 1.), 0.)
        } else {
            let t = ((z - i as f32 - 0.16) / 0.78).clamp(0., 1.);
            let turn = crate::visual_effects::smooth(t);
            let velocity = 4. * t * (1. - t);
            (
                from + (to - from) * turn,
                (from - to) * 0.28 * velocity * velocity,
            )
        };
        Camera { x, z, bank }
    }

    fn side(&self, index: usize) -> f32 {
        if (self.ordinal + index) % 2 == 0 {
            -1.
        } else {
            1.
        }
    }
    // The gap between cues sets lane spacing, independent of playback position.
    fn spacing(&self, index: usize) -> f32 {
        let at = self.cues[index].2;
        let before = if index == 0 {
            f64::INFINITY
        } else {
            at - self.cues[index - 1].2
        };
        let after = self
            .cues
            .get(index + 1)
            .map_or(f64::INFINITY, |cue| cue.2 - at);
        crate::visual_effects::smooth(((before.min(after) - 0.14) / 0.46) as f32)
    }
    fn lane(&self, index: usize) -> f32 {
        let spacing = self.spacing(index);
        // Keep a stagger even in rapid passages. Seed by cue, not window
        // position, so the same word stays put as older cues drop out.
        let (_, k, at, text) = self.cues[index];
        let (offset, _, _) = words::variation(text, at, k, 3);
        self.side(index) * (0.166 + 0.062 * spacing + 0.034 * offset)
    }
}

// staged_word centers the text and trailing icon as a group. Offset only
// the icon's half-width so the text stays on its projected anchor.
fn icon_offset(extra: f32, em: f32) -> f32 {
    extra * em * 0.5
}

fn cue_window<'a>(
    words: impl Iterator<Item = Cue<'a>>,
    first: usize,
    now: f64,
) -> (Vec<Cue<'a>>, usize, f64) {
    let mut cues = Vec::with_capacity(16);
    let mut skipped = 0;
    // Preserve the dust phase when the moving window discards a gap.
    let mut prior_space = 0.;
    let mut prev = None;
    let mut count_space = |at: f64| {
        if let Some(last) = prev {
            prior_space += extra_space(at - last);
        }
        prev = Some(at);
    };
    for cue in words {
        if cue.3.is_empty() {
            continue;
        }
        if cue.0 < first {
            count_space(cue.2);
            skipped += 1;
        } else if cue.2 <= now + 3.0 {
            // Include 0.6s beyond the reveal so the next gap is known before drawing.
            cues.push(cue);
        }
    }
    cues.sort_by(|a, b| a.2.total_cmp(&b.2));
    let drop_count = cues.partition_point(|w| w.2 <= now).saturating_sub(4);
    for cue in cues.iter().take(drop_count + 1) {
        count_space(cue.2);
    }
    cues.drain(..drop_count);
    (cues, skipped + drop_count, prior_space)
}

impl<'a> Scene<'a> {
    pub(super) fn flight(&self) -> Flight<'_> {
        let now = self.pos + 0.046;
        let line = self.lines.partition_point(|l| l.at <= now);
        let first = line.saturating_sub(3);
        let stop = (line + 5).min(self.lines.len());
        // Drop only a contiguous prefix. Dropping a word from each of several
        // lines would flip every following lane as the end markers pass.
        let (cues, ordinal, prior_space) = cue_window(
            (0..stop).flat_map(|i| {
                self.cues(i)
                    .iter()
                    .enumerate()
                    .map(move |(k, w)| (i, k, w.at, w.text.trim()))
            }),
            first,
            now,
        );
        let current = cues.partition_point(|w| w.2 <= now);
        Flight {
            cues,
            current,
            now,
            ordinal,
            prior_space,
        }
    }

    pub(super) unsafe fn rush(&self, running: bool, flight: &Flight<'_>) {
        let cues = &flight.cues;
        let now = flight.now;
        let current = flight.current;
        let start = current.saturating_sub(3);
        let unit = (self.y * 2.).min(self.x * 1.25);
        let shutter = if running { 0.046 } else { 0. };
        let camera = flight.camera(now);
        let previous = flight.camera(now - shutter);
        let travel = flight.travel(now, camera.z);
        let previous_travel = flight.travel(now - shutter, previous.z);
        let speed = ((travel - previous_travel) * 2.).clamp(0., 1.) as f32;
        let distance = flight.ordinal as f64 + flight.prior_space + travel;
        for n in 0..65 {
            let (a, b, _) = words::variation("", 0., n, 2);
            let phase = (distance * (0.16 + 0.035 * b as f64) + a as f64).rem_euclid(1.) as f32;
            let r = 0.10 + 1.25 * phase * phase;
            let (dy, dx) = (n as f32 * 2.39996 + a * 0.24).sin_cos();
            let x = self.x + (dx * self.x - camera.x * unit) * r;
            let y = self.y - unit * 0.23 + dy * r * self.y;
            let diameter = (unit * (0.0016 + phase * 0.0026)).max(1.);
            let visibility = (phase * std::f32::consts::PI).sin() * (0.30 + speed * 0.42);
            self.g.circle(
                x - diameter * 0.5,
                y - diameter * 0.5,
                diameter,
                alpha(self.ink, visibility),
            );
        }
        for j in (start..(current + 4).min(cues.len())).rev() {
            let (_, _, at, text) = cues[j];
            let reveal = ease((now - at + 2.4) / 0.34);
            if reveal <= 0. {
                continue;
            }
            let icon = symbol(text);
            let depth_at_word = flight.word_depth(j);
            let slot = (depth_at_word - travel) as f32;
            let before_break = flight.gap(j) > 0.;
            // Keep approaching letters readable, then lengthen the streak
            // as the departing word accelerates out of the frame.
            let exposure = 0.32 + 0.67 * crate::visual_effects::smooth((-slot - 0.11) * 3.2);
            let sample_time = now - shutter * exposure as f64;
            let earlier = flight.camera(sample_time);
            let old = (depth_at_word - flight.travel(sample_time, earlier.z)) as f32;
            let blur_speed = speed.max(((old - slot) * 3.).clamp(0., 1.));
            let samples = if old - slot < 0.008 || slot > 1.6 {
                1
            } else if slot < -0.2 {
                8
            } else if slot > 0.65 {
                2
            } else {
                4
            };
            if old <= -0.82 || slot >= 3.58 {
                continue;
            }
            // Long words use more of the central field. Reserve the icon
            // once, in world units, rather than reducing both text margins.
            let extra = if icon.is_some() { 0.66 } else { 0. };
            let width = self.g.measure(text, 40.) / 40. + extra;
            let fit = (1.12 / (0.225 * width.max(0.1))).min(1.);
            let wide = crate::visual_effects::smooth((width - 2.6) / 2.5);
            let world_x = flight.lane(j) * (1. - 0.68 * wide) - icon_offset(extra, 0.195 * fit);
            let draw = |sample: usize| {
                let t = sample as f32 / samples as f32;
                let eye = Camera {
                    bank: camera.bank + (earlier.bank - camera.bank) * t,
                    x: camera.x + (earlier.x - camera.x) * t,
                    z: camera.z + (earlier.z - camera.z) * t,
                };
                let z = slot + (old - slot) * t;
                let x = eye.project_x(world_x, z);
                let (y, em, opacity) = depth(z);
                // During a break the word stays solid until it leaves the viewport.
                let opacity = if before_break && z < 0. { 1. } else { opacity };
                let (sin, cos) = eye.bank.sin_cos();
                let anchor_x = self.x + unit * (x * cos - y * sin);
                let y = y * cos + x * sin;
                let zoom = (em / 0.225).max(1.);
                let em = em * fit / zoom;
                let pose = Pose {
                    text,
                    x: icon_offset(extra, em),
                    y: y / zoom,
                    em,
                    lean: 0.,
                    angle: eye.bank,
                    opacity: opacity * reveal / samples as f32,
                    panel: 0.,
                    icon,
                    after: true,
                };
                self.g
                    .staged_word(pose, anchor_x, self.y, unit * zoom, false, self.ink);
            };
            if samples == 1 {
                draw(0);
                continue;
            }
            // Limit temporary additive layers to the visible shutter sweep.
            // Include the overshoot, icon and Gaussian filter at both ends.
            let (near_y, em, _) = depth(slot);
            let (far_y, _, _) = depth(old);
            let pad = em * 0.86 + 0.045;
            let top = (self.y + unit * (far_y - pad)).max(0.);
            let bottom = (self.y + unit * (near_y + pad)).min(self.y * 2.);
            if bottom <= top {
                continue;
            }
            let paint = || {
                self.g.clip(0., top, self.x * 2., bottom - top);
                self.g.exposures(samples, draw);
                self.g.unclip();
            };
            if slot < -0.12 {
                self.g
                    .effect(Pass::Blur(unit * 0.012 * blur_speed * exposure), paint);
            } else {
                paint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incoming_words_get_smaller_and_recede_upwards() {
        for i in 0..35 {
            let (y, size, opacity) = depth(i as f32 * 0.1);
            let (y2, size2, opacity2) = depth((i + 1) as f32 * 0.1);
            assert!(y2 < y && size2 < size && opacity2 <= opacity);
        }
        assert_eq!(depth(-1.).2, 0.);
        assert_eq!(depth(0.).2, 1.);
        assert!(depth(-0.6).0 > depth(0.).0);
    }
    #[test]
    fn world_positions_stay_fixed_during_a_pass_and_narrow_for_fast_words() {
        let mut flight = Flight {
            cues: vec![(0, 0, 1., "one"), (0, 1, 1.12, "two"), (0, 2, 2., "three")],
            ordinal: 0,
            prior_space: 0.,
            current: 1,
            now: 1.,
        };
        let x = flight.lane(1);
        assert!((0.10..0.20).contains(&x));
        assert!(x - flight.lane(0) > 0.20);
        assert!((-0.263..-0.16).contains(&flight.lane(2)));
        for time in [0.85, 1.12, 1.24] {
            flight.now = time;
            flight.current = flight.cues.partition_point(|cue| cue.2 <= time);
            assert_eq!(flight.lane(1), x);
        }
        flight.cues[0].2 = 0.77;
        assert!(flight.lane(1) > x && flight.lane(1) < 0.26);
    }
    #[test]
    fn rapid_words_stagger_without_forming_two_straight_columns() {
        let flight = Flight {
            cues: (0..20).map(|k| (0, k, k as f64 * 0.2, "word")).collect(),
            ordinal: 0,
            prior_space: 0.,
            current: 1,
            now: 0.,
        };
        for i in 1..20 {
            assert!((flight.lane(i) - flight.lane(i - 1)).abs() > 0.20);
        }
        assert!((2..20).any(|i| (flight.lane(i) - flight.lane(i - 2)).abs() > 0.04));
    }
    #[test]
    fn zoom_keeps_text_centered_with_or_without_an_icon() {
        for extra in [0., 0.66] {
            for step in -78..358 {
                let (_, size, _) = depth(step as f32 / 100.);
                let zoom = (size / 0.225).max(1.);
                let em = size / zoom;
                let center = icon_offset(extra, em);
                let text_x = (center - extra * em * 0.5) * zoom;
                assert!(text_x.abs() < 1e-6);
            }
        }
    }
    #[test]
    fn camera_holds_lateral_position_on_held_notes() {
        let mut flight = Flight {
            cues: (0..5).map(|k| (0, k, k as f64 * 2., "word")).collect(),
            ordinal: 0,
            prior_space: 0.,
            current: 2,
            now: 2.2,
        };
        let a = flight.camera(2.2);
        assert!(a.x > 0.);
        assert_eq!(a.x, flight.camera(2.5).x);
        flight.current = 3;
        let b = flight.camera(4.2);
        assert!(b.x < 0. && b.z > a.z);
        let shift = |slot| b.project_x(0., slot) - a.project_x(0., slot);
        assert!(shift(0.) > 2. * shift(2.));
    }

    #[test]
    fn turn_starts_after_focus_and_levels_out_before_the_next_word() {
        let mut flight = Flight {
            cues: (0..5).map(|k| (0, k, k as f64 * 0.5, "word")).collect(),
            ordinal: 0,
            prior_space: 0.,
            current: 2,
            now: 0.5,
        };
        let mut peak = 0f32;
        for step in 0..=100 {
            let t = 0.5 + step as f64 / 100.;
            flight.current = flight.cues.partition_point(|cue| cue.2 <= t);
            let camera = flight.camera(t);
            if camera.z.fract() <= 0.16 || camera.z.fract() >= 0.94 {
                assert!(camera.bank.abs() < 1e-5);
            }
            peak = peak.max(camera.bank.abs());
        }
        assert!((0.015..0.055).contains(&peak));
    }

    #[test]
    fn passing_word_grows_faster_than_it_drifts_sideways() {
        let mut flight = Flight {
            cues: (0..6).map(|k| (0, k, k as f64 * 0.75, "word")).collect(),
            ordinal: 0,
            prior_space: 0.,
            current: 3,
            now: 1.5,
        };
        let lane = flight.lane(2);
        let focused = flight.camera(1.65);
        let near_x = focused.project_x(lane, 2. - focused.z);
        let (_, near_em, _) = depth(2. - focused.z);
        for step in 0..65 {
            let time = 1.65 + step as f64 * 0.01;
            flight.current = flight.cues.partition_point(|cue| cue.2 <= time);
            let eye = flight.camera(time);
            let slot = 2. - eye.z;
            if slot < -0.65 {
                break;
            }
            let drift = (eye.project_x(lane, slot) - near_x).abs();
            let (_, em, _) = depth(slot);
            assert!(drift < 0.04 + (em - near_em) * 0.6, "{slot}: {drift}");
        }
    }
    #[test]
    fn camera_keeps_moving_through_focus() {
        let mut flight = Flight {
            cues: (0..8).map(|k| (0, k, k as f64 * 0.4, "word")).collect(),
            ordinal: 0,
            prior_space: 0.,
            current: 3,
            now: 1.2,
        };
        let before = flight.progress(1.2 - 0.0001);
        flight.current = 4;
        let after = flight.progress(1.2 + 0.0001);
        assert!(after > before && after - before < 0.01);
        let (a, b, _) = depth(-0.001);
        let (c, d, _) = depth(0.);
        let (e, f, _) = depth(0.001);
        assert!((a - 2. * c + e).abs() < 0.00001 && (b - 2. * d + f).abs() < 0.00001);
    }
    #[test]
    fn word_keeps_lane_as_earlier_lines_and_end_markers_expire() {
        let words = (0..6)
            .flat_map(|line| {
                (0..6).map(move |k| {
                    (
                        line,
                        k,
                        (line * 5 + k) as f64,
                        if k == 5 { "" } else { "word" },
                    )
                })
            })
            .collect::<Vec<_>>();
        for beat in 1..29 {
            let (cues, offset, _) = cue_window(
                words.iter().copied(),
                (beat / 5usize).saturating_sub(2),
                beat as f64,
            );
            for (j, cue) in cues.iter().enumerate() {
                assert_eq!(offset + j, cue.0 * 5 + cue.1);
            }
        }
    }
    #[test]
    fn breaks_clear_by_travel_and_leave_room_for_the_next_phrase() {
        let mut flight = Flight {
            cues: vec![(0, 0, 0., "one"), (1, 0, 4., "two"), (1, 1, 4.3, "three")],
            ordinal: 0,
            prior_space: 0.,
            current: 1,
            now: 0.,
        };
        let slot = |f: &Flight, i, t| f.word_depth(i) - f.travel(t, f.progress(t));
        assert!(slot(&flight, 0, 0.32).abs() < 0.06);
        assert!(slot(&flight, 0, 0.9) < -0.82);
        assert!(slot(&flight, 1, 2.) > 2.5);
        assert!(slot(&flight, 1, 3.5) < slot(&flight, 1, 2.));
        let before = slot(&flight, 1, 3.99999);
        flight.current = 2;
        assert!(slot(&flight, 0, 4. - 0.046) < -0.82);
        assert!((slot(&flight, 1, 4.) - before).abs() < 0.001);
        assert!((slot(&flight, 2, 4.1) - slot(&flight, 1, 4.1) - (1. + 0.3 * CRUISE)).abs() < 1e-6);
        flight.current = 3;
        assert!(slot(&flight, 2, 5.3) < -0.82);
    }
    #[test]
    fn cruise_survives_long_breaks_and_accelerates_into_the_next_word() {
        let mut flight = Flight {
            cues: vec![(0, 0, 0., "one"), (1, 0, 10., "two")],
            ordinal: 0,
            prior_space: 0.,
            current: 1,
            now: 0.,
        };
        let path = |f: &Flight, t| f.travel(t, f.progress(t));
        for frame in 60..600 {
            let t = frame as f64 / 60.;
            assert!(path(&flight, t + 1. / 60.) - path(&flight, t) >= CRUISE / 60. - 1e-6);
        }
        assert!(path(&flight, 9.8) - path(&flight, 9.6) > 3. * CRUISE * 0.2);
        let start = path(&flight, 5.);
        flight.cues.pop();
        assert_eq!(start, path(&flight, 5.));
        assert!(path(&flight, 12.) > path(&flight, 11.));
    }
    #[test]
    fn particle_phase_survives_window_changes_after_a_gap() {
        let words = [(0, 0, 0., "one"), (1, 0, 5., "two"), (1, 1, 5.3, "three")];
        let distance = |first| {
            let (cues, ordinal, prior_space) = cue_window(words.into_iter(), first, 5.3);
            let flight = Flight {
                current: cues.len(),
                cues,
                ordinal,
                prior_space,
                now: 5.3,
            };
            ordinal as f64 + prior_space + flight.travel(5.3, flight.progress(5.3))
        };
        assert!((distance(0) - distance(1)).abs() < 1e-5);
    }
    #[test]
    fn transitions_fit_fast_cues() {
        assert_eq!(advance(1.1, 0.9, 1., 1.1), 1.);
        assert_eq!(advance(0.9, 0.9, 1., 1.1), 0.);
    }
}
