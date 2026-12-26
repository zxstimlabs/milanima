//! Fits a few smooth keys to motion that was worked out at every frame. The curve it tries is the engine's own,
//! so the error it measures is the error on screen.

use milanima::clip::{Channel, Curve};
use milanima::math::Quat;

/// The fewest keys found that keep every frame within the tolerance: radians for a turn, else the values' own
/// unit. It starts with both ends and adds a key wherever the curve is furthest off, then takes away any that
/// turned out not to be needed.
pub fn fit(target: u16, channel: Channel, values: &[[f32; 4]], tolerance: f32) -> Curve {
    let last = values.len() - 1;
    let curve = |keys: &[usize]| {
        let flat = keys.iter().flat_map(|&k| values[k][..channel.width()].to_vec()).collect();
        Curve::new(target, channel, keys.iter().map(|&k| k as f32).collect(), flat)
    };
    let errors = |keys: &[usize], from: usize, to: usize| -> (usize, f32) {
        let curve = curve(keys);
        let mut worst = (from, 0.0);
        for (frame, value) in values.iter().enumerate().take(to + 1).skip(from) {
            let off = distance(channel, curve.at(frame as f32), *value);
            if off > worst.1 {
                worst = (frame, off);
            }
        }
        worst
    };
    if errors(&[0], 0, last).1 <= tolerance {
        return curve(&[0]);
    }
    let mut keys = vec![0, last];
    loop {
        let mut added = Vec::new();
        for pair in keys.windows(2) {
            if pair[1] - pair[0] > 1 {
                let (frame, off) = errors(&keys, pair[0] + 1, pair[1] - 1);
                if off > tolerance {
                    added.push(frame);
                }
            }
        }
        if added.is_empty() {
            break;
        }
        keys.extend(added);
        keys.sort_unstable();
    }
    let mut at = 1;
    while at + 1 < keys.len() {
        let mut fewer = keys.clone();
        fewer.remove(at);
        // Only the keys on either side, and theirs, feel the loss.
        let (from, to) = (fewer[at.saturating_sub(3)], fewer[(at + 2).min(fewer.len() - 1)]);
        if errors(&fewer, from, to).1 <= tolerance {
            keys = fewer;
        } else {
            at += 1;
        }
    }
    curve(&keys)
}

fn distance(channel: Channel, a: [f32; 4], b: [f32; 4]) -> f32 {
    if channel == Channel::Rotation {
        let [p, q] = [a, b].map(|v| Quat::new(v[0], v[1], v[2], v[3]));
        // From the sine, not the cosine: near no turn at all the cosine has no digits left.
        let d = (p.back() * q).unit();
        return 2.0 * (d.x * d.x + d.y * d.y + d.z * d.z).sqrt().min(1.0).asin();
    }
    a.iter().zip(&b).take(channel.width()).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use milanima::math::{vec3, Vec3};

    #[test]
    fn a_smooth_swing_needs_few_keys_and_stays_close() {
        let values: Vec<[f32; 4]> = (0..=120)
            .map(|f| {
                let t = f as f32 / 120.0 * std::f32::consts::TAU;
                let q = Quat::about(Vec3::Z, t.sin() * 0.5)
                    * Quat::about(vec3(1.0, 1.0, 0.0), (2.0 * t).cos() * 0.1);
                [q.x, q.y, q.z, q.w]
            })
            .collect();
        let curve = fit(0, Channel::Rotation, &values, 0.004);
        assert!(curve.frames.len() < 30, "{} keys", curve.frames.len());
        for (frame, value) in values.iter().enumerate() {
            assert!(distance(Channel::Rotation, curve.at(frame as f32), *value) <= 0.0041);
        }
    }

    #[test]
    fn what_does_not_move_takes_one_key() {
        assert_eq!(fit(0, Channel::Position, &[[0.1, 0.2, 0.3, 0.0]; 50], 1e-4).frames.len(), 1);
    }
}
