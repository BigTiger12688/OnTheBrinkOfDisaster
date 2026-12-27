//! WSOLA for the cached 24 kHz mono speech. Move whole waveform fragments
//! without resampling, then blend their phase-aligned overlaps.

const HOP: usize = 600; // 25 ms, half the synthesis window
const SEARCH: usize = 288; // +/-12 ms

fn align(src: &[i16], overlap: &[i16], expected: usize) -> usize {
    let hop = overlap.len();
    let lo = expected.saturating_sub(SEARCH);
    let hi = (expected + SEARCH).min(src.len() - 2 * hop);
    // As in the C++ engine, compare every third sample. Use i64 so a full
    // scale i16 waveform cannot overflow the dot product or energy.
    let energy: i64 = overlap
        .iter()
        .step_by(3)
        .map(|&x| i64::from(x).pow(2))
        .sum();
    if energy == 0 {
        return expected;
    }
    let score = |pos: usize| {
        let mut dot = 0i64;
        let mut power = 0i64;
        for (&a, &b) in overlap.iter().zip(&src[pos..pos + hop]).step_by(3) {
            dot += i64::from(a) * i64::from(b);
            power += i64::from(b).pow(2);
        }
        dot as f64 / (energy as f64 * power.max(1) as f64).sqrt()
            - 0.00004 * pos.abs_diff(expected) as f64
    };
    let mut best = expected;
    let mut quality = score(best);
    // Coarse search, then refine to the nearest sample.
    for pos in (lo..=hi).step_by(3) {
        let q = score(pos);
        if q > quality {
            (quality, best) = (q, pos);
        }
    }
    for pos in best.saturating_sub(2).max(lo)..=(best + 2).min(hi) {
        let q = score(pos);
        if q > quality {
            (quality, best) = (q, pos);
        }
    }
    best
}

/// Change the duration of one dry, signed 16-bit little-endian PCM utterance.
/// Call before adding any inter-phrase silence.
pub fn change(pcm: &mut Vec<u8>, speed: f64) {
    if !(0.6..=1.6).contains(&speed) || speed == 1.0 || pcm.len() % 2 != 0 {
        return;
    }
    let n = pcm.len() / 2;
    let size = ((n as f64 / speed).round() as usize).max(n.min(2));
    if n == size {
        return;
    }
    let src: Vec<_> = pcm
        .chunks_exact(2)
        .map(|p| i16::from_le_bytes([p[0], p[1]]))
        .collect();
    let mut out = vec![0i16; size];
    let hop = HOP.min(n.min(size) / 3);
    if hop == 0 {
        // A fragment shorter than three samples cannot form an overlap.
        out.fill(src[0]);
        out[size - 1] = src[n - 1];
    } else {
        out[..2 * hop].copy_from_slice(&src[..2 * hop]);
        // The last window includes the fractional hop. Pin it to the end of
        // the recording, retaining at least a full unblended hop of final audio.
        let steps = size / hop - 2;
        let tail = size - steps * hop;
        let last = n - tail;
        for step in 1..=steps {
            let pos = step * hop;
            let (start, len) = if step == steps {
                (last, tail)
            } else {
                let expected =
                    ((step as u64 * last as u64 + steps as u64 / 2) / steps as u64) as usize;
                (align(&src, &out[pos..pos + hop], expected), 2 * hop)
            };
            for i in 0..hop {
                let a = i32::from(out[pos + i]);
                let b = i32::from(src[start + i]);
                out[pos + i] = (a + (b - a) * i as i32 / hop as i32) as i16;
            }
            out[pos + hop..pos + len].copy_from_slice(&src[start + hop..start + len]);
        }
    }
    pcm.resize(size * 2, 0);
    for (pair, sample) in pcm.chunks_exact_mut(2).zip(out) {
        pair.copy_from_slice(&sample.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_first_and_last_hops_even_with_a_partial_window() {
        for n in [2400, 5161, 24000, 24701] {
            let input: Vec<_> = (0..n)
                .flat_map(|i| ((i * 31) as i16).to_le_bytes())
                .collect();
            for speed in [0.6, 0.8, 1.05, 1.25, 1.6] {
                let mut v = input.clone();
                change(&mut v, speed);
                let size = (n as f64 / speed).round() as usize;
                let bytes = 2 * HOP.min(n.min(size) / 3);
                assert_eq!(v.len(), 2 * size);
                assert_eq!(&v[..bytes], &input[..bytes]);
                assert_eq!(&v[v.len() - bytes..], &input[input.len() - bytes..]);
            }
        }
    }

    #[test]
    fn stable_pitch_across_rates() {
        let input: Vec<_> = (0..24000)
            .flat_map(|i| {
                let t = i as f64 / 24000.;
                ((16000. * (std::f64::consts::TAU * 220. * t).sin()) as i16).to_le_bytes()
            })
            .collect();
        for speed in [0.6, 0.9, 1.15, 1.6] {
            let mut v = input.clone();
            change(&mut v, speed);
            let samples: Vec<_> = v
                .chunks_exact(2)
                .map(|p| i16::from_le_bytes([p[0], p[1]]))
                .collect();
            let cycles = samples.windows(2).filter(|p| p[0] <= 0 && p[1] > 0).count();
            let hz = cycles as f64 * 24000. / samples.len() as f64;
            assert!((hz - 220.).abs() < 4., "speed={speed}, pitch={hz}");
        }
    }

    #[test]
    fn bypass_and_edge_cases() {
        let original = vec![1, 2, 3, 4, 5, 6];
        for speed in [1., 0., f64::NAN, f64::INFINITY] {
            let mut v = original.clone();
            change(&mut v, speed);
            assert_eq!(v, original);
        }
        for n in [0, 1, 2, 3, 5, 599, 1199, 1200, 1799, 1800, 1801] {
            for speed in [0.6, 1.6] {
                for sample in [i16::MIN, 0, i16::MAX] {
                    let mut v = sample.to_le_bytes().repeat(n);
                    change(&mut v, speed);
                    assert!(v.chunks_exact(2).all(|p| p == sample.to_le_bytes()));
                }
            }
        }
        let mut odd = vec![1, 2, 3];
        change(&mut odd, 0.8);
        assert_eq!(odd, [1, 2, 3]);
    }
}
