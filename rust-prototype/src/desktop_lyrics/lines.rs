use super::*;

fn seat(d: f32) -> (f32, f32, f32) {
    let v = (d + 4.).clamp(0., 8.);
    let k = (v as usize).min(7);
    let lerp = |a: [f32; 9]| a[k] + (a[k + 1] - a[k]) * (v - k as f32);
    (
        lerp([
            0.066, 0.066, 0.0692, 0.0726, 0.0873, 0.0745, 0.0728, 0.0711, 0.07,
        ]),
        lerp([0., 0., 0.095, 0.265, 0.42, 0.42, 0.25, 0.1, 0.]),
        lerp([0., 0., 0.095, 0.265, 1., 1., 1., 1., 1.]),
    )
}

struct Row {
    start: usize,
    end: usize,
    width: f32,
}
fn balanced(widths: &[(f32, f32)], limit: f32) -> Vec<Row> {
    let wrap = |cap: f32| {
        let mut rows = vec![];
        let mut row = Row {
            start: 0,
            end: 0,
            width: 0.,
        };
        for (j, &(width, _)) in widths.iter().enumerate() {
            let extra = if j > row.start { widths[j - 1].1 } else { 0. };
            if j > row.start && row.width + extra + width > cap {
                rows.push(row);
                row = Row {
                    start: j,
                    end: j,
                    width: 0.,
                };
            } else {
                row.width += extra;
            }
            row.width += width;
            row.end = j + 1;
        }
        rows.push(row);
        rows
    };
    let mut rows = wrap(limit);
    if rows.len() > 1 {
        let (mut lo, mut hi) = (0., limit);
        for _ in 0..12 {
            let mid = (lo + hi) * 0.5;
            let trial = wrap(mid);
            if trial.len() > rows.len() {
                lo = mid;
            } else {
                rows = trial;
                hi = mid;
            }
        }
    }
    rows
}

// One shared timeline keeps wrapped rows together through the entire handoff.
fn smooth(t: f64) -> f32 {
    let p = t.clamp(0., 1.);
    (p * p * p * (10. + p * (-15. + p * 6.))) as f32
}

impl Scene<'_> {
    pub(super) unsafe fn lines(&self) {
        self.draw_lines(self.y * 2., 1.8 * self.x, None);
    }
    pub(super) unsafe fn side_lines(&self) {
        let (w, h) = (self.x * 2., self.y * 2.);
        let width = w * 0.91;
        let scale = (h * 0.82).min(width * 0.84);
        self.draw_lines(scale, width, Some((w * 0.04, h * 0.52)));
    }
    unsafe fn draw_lines(&self, h: f32, width: f32, side: Option<(f32, f32)>) {
        let cap = width / (0.0873 * h);
        let lead = if side.is_some() { 0.34 } else { 0.16 };
        let current = self
            .lines
            .partition_point(|l| {
                l.display(self.roman).1.first().map_or(l.at, |w| w.at) <= self.pos + lead
            })
            .saturating_sub(1);
        let lo = current.saturating_sub(6);
        let hi = (current + 5).min(self.lines.len());
        let layouts: Vec<_> = (lo..hi)
            .map(|i| {
                let cues = self.cues(i);
                let widths: Vec<_> = cues
                    .iter()
                    .take(cues.len().saturating_sub(1))
                    .map(|w| {
                        (
                            self.g.measure(w.text.trim(), 80.) / 80.,
                            if w.text.ends_with(char::is_whitespace) {
                                0.25
                            } else {
                                0.
                            },
                        )
                    })
                    .collect();
                let rows = balanced(&widths, cap);
                (rows, widths)
            })
            .collect();
        let baseline = |index: usize, focus: usize| {
            let size = |i: usize| seat(i as f32 - focus as f32).0;
            let extra = |i: usize| (layouts[i - lo].0.len() - 1) as f32 * 1.1 * size(i);
            let mut y = -0.05 - extra(focus) * 0.5;
            for k in index.min(focus)..index.max(focus) {
                let step = extra(k) + 0.25 * size(k) + 0.025 + size(k + 1);
                y += if index < focus { -step } else { step };
            }
            y
        };
        for i in current.saturating_sub(4)..hi {
            let mut scroll = current as f32;
            for j in (lo.max(1)..=current).rev() {
                let age = self.pos + lead - self.start(j);
                let progress = if side.is_some() {
                    smooth(age / 0.78)
                } else {
                    glide(age - 0.03 * (i + 1).saturating_sub(j).min(4) as f64)
                };
                if progress >= 1. {
                    break;
                }
                scroll -= 1. - progress;
            }
            let scroll = scroll.max(lo as f32);
            let d = i as f32 - scroll;
            let (scale, dim, lit) = seat(d);
            if dim <= 0. {
                continue;
            }
            let a = scroll.floor() as usize;
            let b = (a + 1).min(hi - 1);
            let top = side.map_or(self.y, |v| v.1)
                + h * (baseline(i, a) * (1. - scroll.fract()) + baseline(i, b) * scroll.fract());
            let (rows, widths) = &layouts[i - lo];
            let em = h * scale * (cap / rows.iter().map(|r| r.width).fold(0f32, f32::max).max(cap));
            let cues = self.cues(i);
            let blur = if side.is_some() {
                let until = self.start(i) - self.pos;
                let since = if i + 1 < self.lines.len() {
                    self.pos - self.start(i + 1)
                } else {
                    0.
                };
                h * 0.0035
                    * smooth(until.max(since) / 0.32)
                    * (1. + 0.22 * (d.abs() - 1.).clamp(0., 2.))
            } else {
                0.
            };
            let paint = || {
                for (row, r) in rows.iter().enumerate() {
                    let mut left = side.map_or(self.x - r.width * em * 0.5, |v| v.0);
                    for k in r.start..r.end {
                        let word = &cues[k];
                        let age = self.pos - word.at;
                        let end = cues[k + 1].at;
                        let fill = (age / (end - word.at).max(0.001)).clamp(0., 1.) as f32;
                        let down = if k + 2 < cues.len() {
                            ease((self.pos - end) / 0.18)
                        } else {
                            0.
                        };
                        let lift = ease(age / 0.18) * (1. - down) * (1. + d).clamp(0., 1.);
                        let size = em * (1. + 0.045 * lift);
                        let y = top + em * (row as f32 * 1.1 - 0.035 * lift);
                        self.g.sung_word(
                            word.text.trim(),
                            left - widths[k].0 * (size - em) * 0.5,
                            y,
                            size,
                            widths[k].0,
                            fill,
                            alpha(self.ink, dim),
                            alpha(
                                self.ink,
                                if side.is_some() {
                                    if d < 0. {
                                        lit + (dim - lit) * d.abs().min(1.) * 0.72
                                    } else {
                                        lit
                                    }
                                } else {
                                    lit
                                },
                            ),
                            if blur > 0.1 { 0. } else { lift },
                        );
                        left += (widths[k].0 + widths[k].1) * em;
                    }
                }
            };
            if blur > 0.1 {
                self.g.effect(Pass::Blur(blur), paint);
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
    fn side_scroll_is_continuous_and_monotone() {
        assert_eq!(smooth(-0.01), 0.);
        assert_eq!(smooth(1.01), 1.);
        for i in 0..100 {
            let p = i as f64 / 100.;
            let delta = smooth(p + 0.01) - smooth(p);
            assert!((0.0..0.019).contains(&delta));
        }
        assert!(smooth(0.01) < 0.00002 && smooth(0.99) > 0.99998);
    }
    #[test]
    fn balances_rows_without_losing_words() {
        let rows = balanced(&[(1., 0.25); 6], 5.);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].end, rows[1].start, rows[1].end), (3, 3, 6));
    }
}
