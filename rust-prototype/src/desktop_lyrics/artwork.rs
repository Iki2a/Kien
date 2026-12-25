//! Reconstruct small Windows media thumbnails once, before caching the GPU bitmap.
//! The blurred background and color sampler still use the unmodified artwork.

pub(super) fn prepare(w: u32, h: u32, data: Vec<u8>) -> (u32, u32, Vec<u8>) {
    // Bound both memory and work even for tiny album icons.
    let factor = match w.max(h) {
        1..=300 => 4,
        301..=400 => 3,
        401..=640 => 2,
        _ => return (w, h, data),
    };
    let width = w as usize;
    let height = h as usize;
    let horizontal = enlarge(&data, width, height, factor, false);
    let result = enlarge(&horizontal, height, width * factor, factor, true);
    (w * factor as u32, h * factor as u32, result)
}

// Separable cubic interpolation with slightly steeper slopes than Catmull-Rom.
// Clamp each segment to its endpoints to avoid bright outlines around lettering.
fn enlarge(src: &[u8], length: usize, lines: usize, factor: usize, vertical: bool) -> Vec<u8> {
    let stride = if vertical { lines } else { 1 };
    let mut dst = vec![0; src.len() * factor];
    let taps: Vec<_> = (0..length * factor)
        .map(|i| {
            let x = ((i as f32 + 0.5) / factor as f32 - 0.5).max(0.);
            let j = x as usize;
            let t = x - j as f32;
            let indices =
                [j.saturating_sub(1), j, j + 1, j + 2].map(|k| k.min(length - 1) * stride * 4);
            (
                indices,
                t * t * (3. - 2. * t),
                0.72 * t * (1. - t) * (1. - t),
                0.72 * t * t * (1. - t),
            )
        })
        .collect();
    for line in 0..lines {
        let input = if vertical { line } else { line * length };
        let output = if vertical {
            line
        } else {
            line * length * factor
        };
        for (i, &([a, b, c, d], mix, left, right)) in taps.iter().enumerate() {
            let out = (output + i * stride) * 4;
            for k in 0..4 {
                let base = input * 4 + k;
                let p = src[base + b] as f32;
                let q = src[base + c] as f32;
                let v = p
                    + (q - p) * mix
                    + (q - src[base + a] as f32) * left
                    + (p - src[base + d] as f32) * right;
                dst[out + k] = v.clamp(p.min(q), p.max(q)).round() as u8;
            }
            let alpha = dst[out + 3];
            for channel in &mut dst[out..out + 3] {
                *channel = (*channel).min(alpha);
            }
        }
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_covers_keep_aspect_and_flat_colors() {
        let color = [11, 34, 51, 90];
        for (w, h, f) in [(300, 300, 4), (320, 180, 3), (200, 512, 2), (641, 1, 1)] {
            let (x, y, data) = prepare(w, h, color.repeat((w * h) as usize));
            assert_eq!((x, y), (w * f, h * f));
            assert_eq!(data.len(), (x * y * 4) as usize);
            assert!(data.chunks_exact(4).all(|p| p == color));
        }
    }
    #[test]
    fn high_contrast_edges_do_not_ring_or_break_transparency() {
        let pixels = [10, 20, 30, 255, 240, 220, 210, 255, 0, 0, 0, 0];
        let (_, _, out) = prepare(3, 1, pixels.to_vec());
        let row = &out[..48];
        assert!(out.chunks_exact(48).all(|r| r == row));
        assert!(row
            .chunks_exact(4)
            .all(|p| p[0] <= 240 && p[..3].iter().all(|v| *v <= p[3])));
        assert!(row[8..16].chunks_exact(4).all(|p| p[0] > 10 && p[0] < 240));
        assert_eq!(&row[44..], &[0; 4]);
    }
}
