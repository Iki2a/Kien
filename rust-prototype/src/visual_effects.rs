use std::time::{Duration, Instant};
fn eye_ease(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    (t * t * t * (t * (t * 6. - 15.) + 10.)).clamp(0., 1.)
}
// The frame clock wakes before a blink starts so a 250ms idle poll cannot
// skip the first part of a blink.
pub fn mascot_animation_due(seconds: f32, _idle_seconds: f32, sleeping: bool) -> bool {
    !sleeping && seconds.rem_euclid(5.4) >= 4.79
}
pub fn mascot_lid(seconds: f32, sleep: f32) -> f32 {
    let phase = seconds.rem_euclid(5.4);
    let blink = if phase < 5.04 {
        0.
    } else if phase < 5.16 {
        eye_ease((phase - 5.04) / 0.12)
    } else if phase < 5.20 {
        1.
    } else {
        1. - eye_ease((phase - 5.20) / 0.20)
    };
    let resting = sleep.clamp(0., 1.);
    resting + (1. - resting) * blink
}
// Eyelids have their own timing; button hover fades remain fast.
pub struct EyeFade {
    from: f32,
    target: f32,
    started: Instant,
    duration: f32,
}
impl Default for EyeFade {
    fn default() -> Self {
        Self {
            from: 0.,
            target: 0.,
            started: Instant::now(),
            duration: 0.9,
        }
    }
}
impl EyeFade {
    pub fn value(&self, now: Instant) -> f32 {
        self.from
            + (self.target - self.from)
                * eye_ease(
                    now.saturating_duration_since(self.started).as_secs_f32() / self.duration,
                )
    }
    pub fn set(&mut self, closed: bool, now: Instant) {
        let target = if closed { 1. } else { 0. };
        if target != self.target {
            self.from = self.value(now);
            self.target = target;
            self.started = now;
            self.duration = if closed { 0.9 } else { 1.05 };
        }
    }
    pub fn active(&self, now: Instant) -> bool {
        self.from != self.target
            && now.saturating_duration_since(self.started).as_secs_f32() < self.duration
    }
    pub fn waking_progress(&self, now: Instant) -> Option<f32> {
        (self.target == 0. && self.active(now)).then(|| {
            (now.saturating_duration_since(self.started).as_secs_f32() / self.duration)
                .clamp(0., 1.)
        })
    }
}
pub fn wake_happy(progress: f32) -> f32 {
    if progress < 0.22 {
        eye_ease(progress / 0.22)
    } else if progress < 0.75 {
        1.
    } else {
        1. - eye_ease((progress - 0.75) / 0.25)
    }
}
pub fn cursor_gaze(
    cursor: (f32, f32),
    eye_center: (f32, f32),
    radius: f32,
    max_offset: (f32, f32),
) -> (f32, f32) {
    let dx = cursor.0 - eye_center.0;
    let dy = cursor.1 - eye_center.1;
    let distance = (dx * dx + dy * dy).sqrt();
    if distance < 0.5 || distance >= radius {
        return (0., 0.);
    }
    let approach = (distance / (radius * 0.34)).clamp(0., 1.);
    let edge_fade = ((radius - distance) / (radius * 0.18)).clamp(0., 1.);
    let strength = approach * edge_fade;
    (
        dx / distance * max_offset.0 * strength,
        dy / distance * max_offset.1 * strength,
    )
}
pub fn contain_image(width: f32, height: f32, size: f32) -> (f32, f32, f32, f32) {
    let width = width.max(1.);
    let height = height.max(1.);
    let scale = size / width.max(height);
    let w = width * scale;
    let h = height * scale;
    ((size - w) / 2., (size - h) / 2., w, h)
}
pub struct MouseIdle {
    position: Option<(i32, i32)>,
    moved: Instant,
}
impl Default for MouseIdle {
    fn default() -> Self {
        Self {
            position: None,
            moved: Instant::now(),
        }
    }
}
impl MouseIdle {
    pub fn sleeping(&mut self, position: (i32, i32), now: Instant) -> bool {
        if self.position != Some(position) {
            self.position = Some(position);
            self.moved = now;
        }
        self.seconds(now) >= 90.
    }
    pub fn seconds(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.moved).as_secs_f32()
    }
    pub fn bored(&self, now: Instant) -> bool {
        self.seconds(now) >= 60.
    }
    pub fn preview(seconds: f32, now: Instant) -> Self {
        Self {
            position: None,
            moved: now - Duration::from_secs_f32(seconds),
        }
    }
}
pub struct LyricScroll {
    pub from: f32,
    pub to: usize,
    pub started: Instant,
}
impl LyricScroll {
    pub fn progress(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.started).as_secs_f32() / 0.32).clamp(0., 1.);
        1. - (1. - t).powi(3)
    }
    pub fn position(&self, now: Instant) -> f32 {
        self.from + (self.to as f32 - self.from) * self.progress(now)
    }
    pub fn active(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) < Duration::from_millis(320)
    }
}
// Shared geometry follows the rendered height, so changing modes cannot snap corners.
pub fn notch_corner(height: f32) -> f32 {
    (if height < 32. {
        5. + 10. * ((height - 12.) / 20.).clamp(0., 1.)
    } else {
        15. + 14. * ((height - 32.) / 103.).clamp(0., 1.)
    })
    .min((height / 2.).max(0.))
}
pub fn notch_shoulder(height: f32) -> f32 {
    ((12. + 16. * ((height - 32.) / 103.).clamp(0., 1.)) * ((height - 12.) / 20.).clamp(0., 1.))
        .min((height / 2.).max(0.))
}
pub fn notch_lower(height: f32, radius: f32) -> (f32, f32, f32, f32, f32, f32) {
    let inset = 0_f32;
    let length = (inset * inset + height * height).sqrt().max(0.001);
    let ux = inset / length;
    let uy = height / length;
    let angle = height.atan2(inset);
    let tangent = radius * (angle / 2.).tan();
    let handle = 4. / 3. * (angle / 4.).tan() * radius;
    (
        inset - ux * tangent,
        height - uy * tangent,
        inset + tangent,
        ux * handle,
        uy * handle,
        handle,
    )
}
pub fn notch_contains(width: f32, height: f32, x: f32, y: f32) -> bool {
    if y < 0. || y > height {
        return false;
    }
    let left = (617. - width) / 2.;
    let radius = notch_corner(height);
    let shoulder = notch_shoulder(height);
    let edge = x.min(617. - x) - left;
    if y < shoulder && shoulder > 0. {
        // Invert the same cubic shoulder used by Direct2D.
        let mut lo = 0_f32;
        let mut hi = 1_f32;
        for _ in 0..16 {
            let t = (lo + hi) / 2.;
            let u = 1. - t;
            let py = shoulder * (3. * u * t * t * 0.44771525 + t * t * t);
            if py < y {
                lo = t;
            } else {
                hi = t;
            }
        }
        let t = (lo + hi) / 2.;
        let u = 1. - t;
        return edge >= -shoulder * (u * u * u + 3. * u * u * t * 0.44771525);
    }
    if edge < 0. {
        return false;
    }
    let (sx, sy, bx, hx, hy, handle) = notch_lower(height, radius);
    if y <= sy {
        return edge >= sx * ((y - shoulder) / (sy - shoulder).max(0.001)).clamp(0., 1.);
    }
    let mut lo = 0_f32;
    let mut hi = 1_f32;
    for _ in 0..16 {
        let t = (lo + hi) / 2.;
        let u = 1. - t;
        let py = u * u * u * sy
            + 3. * u * u * t * (sy + hy)
            + 3. * u * t * t * height
            + t * t * t * height;
        if py < y {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = (lo + hi) / 2.;
    let u = 1. - t;
    edge >= u * u * u * sx
        + 3. * u * u * t * (sx + hx)
        + 3. * u * t * t * (bx - handle)
        + t * t * t * bx
}
pub fn styled_notch_contains(width: f32, height: f32, x: f32, y: f32, floating: bool) -> bool {
    if !floating {
        return notch_contains(width, height, x, y);
    }
    let left = (617. - width) / 2.;
    if x < left || x > left + width || y < 0. || y > height {
        return false;
    }
    let r = notch_corner(height).min(width / 2.);
    let cx = x.clamp(left + r, left + width - r);
    let cy = y.clamp(r, height - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}
pub fn notch_outline(width: f32, height: f32, floating: bool) -> Vec<(f32, f32)> {
    let left = (617. - width) / 2.;
    let right = left + width;
    let r = notch_corner(height).min(width / 2.);
    let mut points = Vec::with_capacity(72);
    fn curve(points: &mut Vec<(f32, f32)>, a: (f32, f32), b: (f32, f32), end: (f32, f32)) {
        let start = *points.last().unwrap();
        for i in 1..=16 {
            let t = i as f32 / 16.;
            let u = 1. - t;
            points.push((
                u.powi(3) * start.0
                    + 3. * u * u * t * a.0
                    + 3. * u * t * t * b.0
                    + t.powi(3) * end.0,
                u.powi(3) * start.1
                    + 3. * u * u * t * a.1
                    + 3. * u * t * t * b.1
                    + t.powi(3) * end.1,
            ));
        }
    }
    if floating {
        let k = r * 0.55228475;
        points.push((left + r, 0.));
        points.push((right - r, 0.));
        curve(&mut points, (right - r + k, 0.), (right, r - k), (right, r));
        points.push((right, height - r));
        curve(
            &mut points,
            (right, height - r + k),
            (right - r + k, height),
            (right - r, height),
        );
        points.push((left + r, height));
        curve(
            &mut points,
            (left + r - k, height),
            (left, height - r + k),
            (left, height - r),
        );
        points.push((left, r));
        curve(
            &mut points,
            (left, r - k),
            (left + r - k, 0.),
            (left + r, 0.),
        );
    } else {
        let sh = notch_shoulder(height);
        let (sx, sy, bx, hx, hy, handle) = notch_lower(height, r);
        points.push((left - sh, 0.));
        curve(
            &mut points,
            (left - sh * 0.44771525, 0.),
            (left, sh * 0.44771525),
            (left, sh),
        );
        points.push((left + sx, sy));
        curve(
            &mut points,
            (left + sx + hx, sy + hy),
            (left + bx - handle, height),
            (left + bx, height),
        );
        points.push((right - bx, height));
        curve(
            &mut points,
            (right - bx + handle, height),
            (right - sx - hx, sy + hy),
            (right - sx, sy),
        );
        points.push((right, sh));
        curve(
            &mut points,
            (right, sh * 0.44771525),
            (right + sh * 0.44771525, 0.),
            (right + sh, 0.),
        );
    }
    points
}
pub fn smooth(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub fn blend_color(from: u32, to: u32, amount: f32) -> u32 {
    let t = amount.clamp(0., 1.);
    [0, 8, 16, 24].into_iter().fold(0, |color, shift| {
        let a = ((from >> shift) & 255) as f32;
        let b = ((to >> shift) & 255) as f32;
        color | (((a + (b - a) * t).round() as u32) << shift)
    })
}
pub struct HoverFade {
    from: f32,
    target: f32,
    started: Instant,
}

// Presence transitions also retain their current value when reversed quickly.
pub struct Presence {
    from: f32,
    target: f32,
    started: Instant,
}
impl Presence {
    pub fn settled(visible: bool) -> Self {
        let value = if visible { 1. } else { 0. };
        Self {
            from: value,
            target: value,
            started: Instant::now(),
        }
    }
    pub fn value(&self, now: Instant) -> f32 {
        self.from
            + (self.target - self.from)
                * smooth(now.saturating_duration_since(self.started).as_secs_f32() / 0.28)
    }
    pub fn set(&mut self, visible: bool, now: Instant) {
        let target = if visible { 1. } else { 0. };
        if target != self.target {
            self.from = self.value(now);
            self.target = target;
            self.started = now;
        }
    }
    pub fn active(&self, now: Instant) -> bool {
        self.from != self.target
            && now.saturating_duration_since(self.started) < Duration::from_millis(280)
    }
}
impl Default for HoverFade {
    fn default() -> Self {
        Self {
            from: 0.,
            target: 0.,
            started: Instant::now(),
        }
    }
}
impl HoverFade {
    pub fn value(&self, now: Instant) -> f32 {
        self.from
            + (self.target - self.from)
                * smooth(now.duration_since(self.started).as_secs_f32() / 0.16)
    }
    pub fn set(&mut self, hot: bool, now: Instant) {
        let target = if hot { 1. } else { 0. };
        if self.target != target {
            self.from = self.value(now);
            self.target = target;
            self.started = now;
        }
    }
    pub fn active(&self, now: Instant) -> bool {
        self.from != self.target && now.duration_since(self.started) < Duration::from_millis(160)
    }
}
pub fn light_levels(hover: f32, drop_time: Option<f32>) -> (f32, f32, f32) {
    let t = drop_time.unwrap_or(-1.);
    let rise = if (0.0..1.1).contains(&t) {
        (smooth(t / 1.1) * std::f32::consts::PI).sin()
    } else {
        0.
    };
    let fade = if t < 0.9 {
        1.
    } else {
        1. - smooth((t - 0.9) / 1.1)
    };
    (
        (0.26 * hover + 0.34 * rise) * fade,
        (0.42 * hover + 0.28 * rise) * fade,
        rise,
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn mascot_blinks_smoothly_and_sleep_keeps_eyes_closed() {
        use super::mascot_lid;
        assert_eq!(mascot_lid(1., 0.), 0.);
        assert_eq!(mascot_lid(5.18, 0.), 1.);
        assert!(mascot_lid(5.10, 0.) > 0. && mascot_lid(5.10, 0.) < 1.);
        assert!(mascot_lid(5.32, 0.) > 0. && mascot_lid(5.32, 0.) < 1.);
        for t in [0., 1., 5.15, 5.25, 5.39, 5.4, 10.8] {
            assert_eq!(mascot_lid(t, 1.), 1.);
            assert!(mascot_lid(t, 0.5) >= 0.5);
        }
        assert!((mascot_lid(5.3999, 0.) - mascot_lid(5.4, 0.)).abs() < 0.001);
    }
    #[test]
    fn eye_transitions_close_slowly_and_reverse_without_jumping() {
        let now = Instant::now();
        let mut fade = EyeFade::default();
        fade.set(true, now);
        let middle = now + Duration::from_millis(450);
        assert!((fade.value(middle) - 0.5).abs() < 0.001);
        assert!(fade.active(middle));
        fade.set(false, middle);
        assert!((fade.value(middle) - 0.5).abs() < 0.001);
        let end = middle + Duration::from_millis(1050);
        assert_eq!(fade.value(end), 0.);
        assert!(!fade.active(end));
        fade.set(true, end);
        assert_eq!(fade.value(end + Duration::from_millis(900)), 1.);
    }
    #[test]
    fn waking_eyes_hold_a_happy_arc_then_return_to_normal() {
        let now = Instant::now();
        let mut fade = EyeFade::default();
        fade.set(true, now);
        assert_eq!(fade.waking_progress(now + Duration::from_millis(450)), None);
        let asleep = now + Duration::from_millis(900);
        fade.set(false, asleep);
        let middle = asleep + Duration::from_millis(525);
        assert!((fade.waking_progress(middle).unwrap() - 0.5).abs() < 0.001);
        assert_eq!(wake_happy(0.), 0.);
        assert_eq!(wake_happy(0.5), 1.);
        assert!(wake_happy(0.9) > 0. && wake_happy(0.9) < 1.);
        assert_eq!(
            fade.waking_progress(asleep + Duration::from_millis(1050)),
            None
        );
    }
    #[test]
    fn nearby_cursor_gaze_is_bounded_and_returns_to_center() {
        let center = (100., 20.);
        let right = cursor_gaze((150., 20.), center, 120., (3.2, 2.4));
        assert!(right.0 > 0. && right.0 <= 3.2);
        assert!(right.1.abs() < 0.001);
        let diagonal = cursor_gaze((130., 50.), center, 120., (3.2, 2.4));
        assert!(diagonal.0 > 0. && diagonal.1 > 0.);
        assert_eq!(cursor_gaze((250., 20.), center, 120., (3.2, 2.4)), (0., 0.));
        assert_eq!(cursor_gaze(center, center, 120., (3.2, 2.4)), (0., 0.));
    }
    #[test]
    fn frame_clock_wakes_before_blink_and_peek_begin() {
        for poll_offset in 0..250 {
            let poll = 4.79 + poll_offset as f32 / 1000.;
            assert!(mascot_animation_due(poll, 1., false));
            assert_eq!(mascot_lid(poll, 0.), 0.);
        }
        assert!(!mascot_animation_due(1., 100., true));
        assert!(!mascot_animation_due(1., 122., true));
        assert!(!mascot_animation_due(5.1, 100., true));
    }
    #[test]
    fn presence_reverses_without_jumping_and_stops_after_settling() {
        use super::*;
        let start = Instant::now();
        let mut motion = Presence::settled(false);
        motion.set(true, start);
        let halfway = start + Duration::from_millis(140);
        assert!((motion.value(halfway) - 0.5).abs() < 0.001);
        motion.set(false, halfway);
        assert!((motion.value(halfway) - 0.5).abs() < 0.001);
        assert!(motion.active(halfway));
        let end = halfway + Duration::from_millis(280);
        assert_eq!(motion.value(end), 0.);
        assert!(!motion.active(end));
    }
    #[test]
    fn shelf_photos_keep_their_ratio_and_fit_inside_the_slot() {
        for (width, height, expected) in [
            (200., 100., (0., 25., 100., 50.)),
            (100., 200., (25., 0., 50., 100.)),
            (100., 100., (0., 0., 100., 100.)),
        ] {
            let bounds = super::contain_image(width, height, 100.);
            assert_eq!(bounds, expected);
            assert_eq!(bounds.2 / bounds.3, width / height);
            assert!(
                bounds.0 >= 0.
                    && bounds.1 >= 0.
                    && bounds.0 + bounds.2 <= 100.
                    && bounds.1 + bounds.3 <= 100.
            );
        }
    }
    use super::*;
    #[test]
    fn eyes_are_normal_for_one_minute_bored_for_thirty_seconds_then_sleep() {
        let now = Instant::now();
        let mut idle = MouseIdle::default();
        assert!(!idle.sleeping((100, 200), now));
        assert!(!idle.bored(now + Duration::from_secs(59)));
        assert!(idle.bored(now + Duration::from_secs(60)));
        assert!(!idle.sleeping((100, 200), now + Duration::from_secs(89)));
        assert!(idle.sleeping((100, 200), now + Duration::from_secs(90)));
        assert!(!idle.sleeping((101, 200), now + Duration::from_secs(91)));
        assert!(!idle.bored(now + Duration::from_secs(91)));
        assert!(!idle.sleeping((101, 200), now + Duration::from_secs(180)));
        assert!(idle.sleeping((101, 200), now + Duration::from_secs(181)));
    }
    #[test]
    fn lyric_scroll_retargets_from_the_visible_position_and_settles() {
        let now = Instant::now();
        let first = LyricScroll {
            from: 3.,
            to: 4,
            started: now,
        };
        assert_eq!(first.position(now), 3.);
        let mid = now + Duration::from_millis(100);
        let visible = first.position(mid);
        assert!(visible > 3. && visible < 4.);
        let reversed = LyricScroll {
            from: visible,
            to: 3,
            started: mid,
        };
        assert_eq!(reversed.position(mid), visible);
        assert_eq!(reversed.position(mid + Duration::from_millis(320)), 3.);
        assert!(!reversed.active(mid + Duration::from_millis(320)));
        assert_eq!(first.position(now + Duration::from_millis(320)), 4.);
    }
    #[test]
    fn hit_area_tracks_visual_bounds_through_resize() {
        for (w, h) in [
            (72., 9.),
            (170., 32.),
            (310., 32.),
            (436., 28.),
            (310., 58.),
            (436., 135.),
            (545., 135.),
        ] {
            let left = (617. - w) / 2.;
            assert!(notch_contains(w, h, 308.5, h / 2.));
            assert!(!notch_contains(w, h, 308.5, h + 1.));
            assert!(!notch_contains(w, h, left - 1., h - 1.));
            assert!(!notch_contains(w, h, left + 0.1, h - 0.1));
            assert!(notch_contains(
                w,
                h,
                left + notch_lower(h, notch_corner(h)).2,
                h - 0.1
            ));
        }
    }
    #[test]
    fn floating_geometry_and_input_stay_inside_the_visible_rounded_pill() {
        for (width, height) in [
            (72., 9.),
            (170., 32.),
            (310., 40.),
            (310., 58.),
            (436., 135.),
            (545., 149.),
        ] {
            let left = (617. - width) / 2.;
            assert!(styled_notch_contains(
                width,
                height,
                308.5,
                height / 2.,
                true
            ));
            assert!(!styled_notch_contains(
                width,
                height,
                left - 0.1,
                height / 2.,
                true
            ));
            assert!(!styled_notch_contains(width, height, left + 0.1, 0.1, true));
            let points = notch_outline(width, height, true);
            for (x, y) in points {
                assert!(
                    x >= left - 0.001
                        && x <= left + width + 0.001
                        && y >= -0.001
                        && y <= height + 0.001
                );
            }
            assert_eq!(
                styled_notch_contains(width, height, 308.5, height / 2., false),
                notch_contains(width, height, 308.5, height / 2.)
            );
        }
    }
    #[test]
    fn notch_geometry_is_continuous_and_fits_small_modes() {
        assert_eq!(notch_corner(12.), 5.);
        assert_eq!(notch_corner(32.), 15.);
        assert_eq!(notch_corner(135.), 29.);
        let mut previous = (0., 0.);
        for i in 0..1601 {
            let h = i as f32 / 10.;
            let current = (notch_corner(h), notch_shoulder(h));
            assert!(current.0 >= previous.0 && current.1 >= previous.1);
            assert!(current.0 <= h / 2. && current.1 <= h / 2.);
            assert!(current.0 - previous.0 <= 0.051 && current.1 - previous.1 <= 0.061);
            previous = current;
        }
    }
    #[test]
    fn hidden_arrow_fades_in_and_reverses_without_a_jump() {
        let now = Instant::now();
        let mut fade = HoverFade::default();
        assert_eq!(fade.value(now), 0.);
        fade.set(true, now);
        let middle = now + Duration::from_millis(80);
        let visible = fade.value(middle);
        assert!((visible - 0.5).abs() < 0.001);
        fade.set(false, middle);
        assert_eq!(fade.value(middle), visible);
        assert_eq!(fade.value(middle + Duration::from_millis(160)), 0.);
        assert!(!fade.active(middle + Duration::from_millis(160)));
    }
    #[test]
    fn shelf_light_turns_off_after_drop_animation() {
        assert_eq!(light_levels(0., None), (0., 0., 0.));
        let (base, pool, rise) = light_levels(0., Some(0.55));
        assert!(base > 0.3 && pool > 0.25 && rise > 0.99);
        assert_eq!(light_levels(0., Some(2.)), (0., 0., 0.));
    }
}
