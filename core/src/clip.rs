//! Clips: motion as a few keys with smooth curves between them.

use crate::math::Quat;

/// What a clip is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Role {
    /// What a figure does when it is asked for nothing. The first one plays.
    Base = 0,
    /// Played when asked for, over the base.
    Gesture = 1,
    /// Plays by itself now and then, over everything: a blink, a glance.
    Ambient = 2,
}

/// The clip goes round.
pub const LOOPS: u8 = 1;
/// Nothing but `stop` ends it early.
pub const STUBBORN: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Channel {
    Rotation = 0,
    Position = 1,
    Scale = 2,
    Shape = 3,
}

impl Channel {
    /// How many numbers a key has.
    pub fn width(self) -> usize {
        match self {
            Channel::Rotation => 4,
            Channel::Position | Channel::Scale => 3,
            Channel::Shape => 1,
        }
    }
}

/// How one part of one node moves. Everything is told as a difference from rest: a turn after the node's
/// own, an offset to its position, a change to its scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub target: u16,
    pub channel: Channel,
    pub frames: Vec<f32>,
    pub values: Vec<f32>,
    slopes: Vec<f32>,
}

impl Curve {
    pub fn new(target: u16, channel: Channel, frames: Vec<f32>, mut values: Vec<f32>) -> Curve {
        let (count, width) = (frames.len(), channel.width());
        if channel == Channel::Rotation {
            // q and -q are the same turn; the curve has to stay on one side.
            for key in 1..count {
                let (before, now) = values[(key - 1) * 4..].split_at_mut(4);
                if before.iter().zip(&*now).map(|(a, b)| a * b).sum::<f32>() < 0.0 {
                    now[..4].iter_mut().for_each(|v| *v = -*v);
                }
            }
        }
        let mut slopes = vec![0.0; values.len()];
        if count > 1 {
            let line = |key: usize, i: usize| {
                (values[(key + 1) * width + i] - values[key * width + i]) / (frames[key + 1] - frames[key])
            };
            for key in 0..count {
                for i in 0..width {
                    slopes[key * width + i] = if key == 0 {
                        line(0, i)
                    } else if key == count - 1 {
                        line(key - 1, i)
                    } else {
                        // The slope of the parabola through a key and both its neighbours.
                        let (before, after) = (frames[key] - frames[key - 1], frames[key + 1] - frames[key]);
                        (line(key - 1, i) * after + line(key, i) * before) / (before + after)
                    };
                }
            }
        }
        Curve { target, channel, frames, values, slopes }
    }

    /// The value at a frame, which need not be a whole one.
    pub fn at(&self, frame: f32) -> [f32; 4] {
        let width = self.channel.width();
        let mut out = [0.0; 4];
        let next = self.frames.partition_point(|&f| f <= frame);
        if next == 0 || next == self.frames.len() {
            let key = next.saturating_sub(1) * width;
            out[..width].copy_from_slice(&self.values[key..key + width]);
        } else {
            let (from, to) = (self.frames[next - 1], self.frames[next]);
            let h = to - from;
            let t = (frame - from) / h;
            let (t2, t3) = (t * t, t * t * t);
            let k = [2.0 * t3 - 3.0 * t2 + 1.0, (t3 - 2.0 * t2 + t) * h, 3.0 * t2 - 2.0 * t3, (t3 - t2) * h];
            let (a, b) = ((next - 1) * width, next * width);
            for (i, out) in out.iter_mut().enumerate().take(width) {
                *out = k[0] * self.values[a + i]
                    + k[1] * self.slopes[a + i]
                    + k[2] * self.values[b + i]
                    + k[3] * self.slopes[b + i];
            }
        }
        if self.channel == Channel::Rotation {
            let q = Quat::new(out[0], out[1], out[2], out[3]).unit();
            out = [q.x, q.y, q.z, q.w];
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    pub seconds: f32,
    pub fps: f32,
    pub role: Role,
    pub flags: u8,
    pub fade_in: f32,
    pub fade_out: f32,
    /// An ambient clip plays by itself, this many seconds apart: at least, at most.
    pub every: [f32; 2],
    /// The moment that stands for the clip when nothing may move.
    pub still: f32,
    pub curves: Vec<Curve>,
}

impl Clip {
    pub fn loops(&self) -> bool {
        self.flags & LOOPS != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_goes_through_its_keys_and_holds_at_the_ends() {
        let curve = Curve::new(0, Channel::Shape, vec![2.0, 5.0, 9.0], vec![1.0, -1.0, 3.0]);
        for (frame, value) in [(0.0, 1.0), (2.0, 1.0), (5.0, -1.0), (9.0, 3.0), (20.0, 3.0)] {
            assert!((curve.at(frame)[0] - value).abs() < 1e-6);
        }
    }

    #[test]
    fn a_straight_line_stays_straight() {
        let curve = Curve::new(0, Channel::Shape, vec![0.0, 1.0, 5.0, 6.0], vec![0.0, 2.0, 10.0, 12.0]);
        for frame in 0..60 {
            let frame = frame as f32 / 10.0;
            assert!((curve.at(frame)[0] - frame * 2.0).abs() < 1e-4);
        }
    }

    #[test]
    fn a_turn_takes_the_short_way_even_if_the_file_says_it_with_the_other_sign() {
        let q = Quat::about(crate::math::Vec3::Y, 0.4);
        let values = vec![0.0, 0.0, 0.0, 1.0, -q.x, -q.y, -q.z, -q.w];
        let curve = Curve::new(0, Channel::Rotation, vec![0.0, 10.0], values);
        let [x, y, z, w] = curve.at(5.0);
        let half = Quat::new(x, y, z, w);
        assert!(half.angle(Quat::about(crate::math::Vec3::Y, 0.2)) < 1e-3);
    }
}
