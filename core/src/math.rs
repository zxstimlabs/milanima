//! The little vector algebra the engine needs.

use std::ops::{Add, AddAssign, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn vec3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    pub const ZERO: Vec3 = vec3(0.0, 0.0, 0.0);
    pub const ONE: Vec3 = vec3(1.0, 1.0, 1.0);
    pub const X: Vec3 = vec3(1.0, 0.0, 0.0);
    pub const Y: Vec3 = vec3(0.0, 1.0, 0.0);
    pub const Z: Vec3 = vec3(0.0, 0.0, 1.0);

    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Vec3) -> Vec3 {
        vec3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    /// One unit long; the zero vector stays as it is.
    pub fn unit(self) -> Vec3 {
        let length = self.length();
        if length > 1e-12 {
            self * (1.0 / length)
        } else {
            self
        }
    }
    pub fn lerp(self, o: Vec3, t: f32) -> Vec3 {
        self + (o - self) * t
    }
    /// Each part times the other's.
    pub fn times(self, o: Vec3) -> Vec3 {
        vec3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    pub fn min(self, o: Vec3) -> Vec3 {
        vec3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: Vec3) -> Vec3 {
        vec3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

impl From<[f32; 3]> for Vec3 {
    fn from([x, y, z]: [f32; 3]) -> Vec3 {
        vec3(x, y, z)
    }
}
impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        vec3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Vec3) {
        *self = *self + o;
    }
}
impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        vec3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, k: f32) -> Vec3 {
        vec3(self.x * k, self.y * k, self.z * k)
    }
}
impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        self * -1.0
    }
}

/// A turn, as a unit quaternion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Quat {
    pub const NONE: Quat = Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };

    pub fn new(x: f32, y: f32, z: f32, w: f32) -> Quat {
        Quat { x, y, z, w }
    }
    /// A turn about an axis, counterclockwise when the axis points at you.
    pub fn about(axis: Vec3, radians: f32) -> Quat {
        let (sin, cos) = (radians * 0.5).sin_cos();
        let a = axis.unit() * sin;
        Quat::new(a.x, a.y, a.z, cos)
    }
    /// The shortest turn that takes one direction to another.
    pub fn between(from: Vec3, to: Vec3) -> Quat {
        let (a, b) = (from.unit(), to.unit());
        let d = a.dot(b);
        if d < -0.99999 {
            let side = if a.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
            return Quat::about(a.cross(side), std::f32::consts::PI);
        }
        let c = a.cross(b);
        Quat::new(c.x, c.y, c.z, 1.0 + d).unit()
    }
    pub fn dot(self, o: Quat) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z + self.w * o.w
    }
    pub fn unit(self) -> Quat {
        let length = self.dot(self).sqrt();
        if length < 1e-12 {
            return Quat::NONE;
        }
        let k = 1.0 / length;
        Quat::new(self.x * k, self.y * k, self.z * k, self.w * k)
    }
    pub fn back(self) -> Quat {
        Quat::new(-self.x, -self.y, -self.z, self.w)
    }
    pub fn turn(self, v: Vec3) -> Vec3 {
        let u = vec3(self.x, self.y, self.z);
        let t = u.cross(v) * 2.0;
        v + t * self.w + u.cross(t)
    }
    /// Part of the way to another turn, the short way round.
    pub fn towards(self, o: Quat, t: f32) -> Quat {
        let d = self.dot(o);
        let sign = if d < 0.0 { -1.0 } else { 1.0 };
        let angle = d.abs().min(1.0).acos();
        let (a, b) = if angle < 1e-3 {
            (1.0 - t, t)
        } else {
            let k = 1.0 / angle.sin();
            (((1.0 - t) * angle).sin() * k, (t * angle).sin() * k)
        };
        let b = b * sign;
        Quat::new(self.x * a + o.x * b, self.y * a + o.y * b, self.z * a + o.z * b, self.w * a + o.w * b)
            .unit()
    }
    /// The angle between two turns, in radians.
    pub fn angle(self, o: Quat) -> f32 {
        2.0 * self.dot(o).abs().min(1.0).acos()
    }
}

/// The right one first, then the left one.
impl Mul for Quat {
    type Output = Quat;
    fn mul(self, o: Quat) -> Quat {
        Quat::new(
            self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
            self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
        )
    }
}

/// Where a node is, as its parent sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Pose {
    pub const REST: Pose = Pose { position: Vec3::ZERO, rotation: Quat::NONE, scale: Vec3::ONE };
}

/// Three rows of four: turns, stretches and moves.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Affine(pub [f32; 12]);

impl Affine {
    pub const NONE: Affine = Affine([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);

    pub fn of(pose: Pose) -> Affine {
        let x = pose.rotation.turn(Vec3::X) * pose.scale.x;
        let y = pose.rotation.turn(Vec3::Y) * pose.scale.y;
        let z = pose.rotation.turn(Vec3::Z) * pose.scale.z;
        let p = pose.position;
        Affine([x.x, y.x, z.x, p.x, x.y, y.y, z.y, p.y, x.z, y.z, z.z, p.z])
    }
    pub fn point(&self, v: Vec3) -> Vec3 {
        self.vector(v) + self.origin()
    }
    pub fn vector(&self, v: Vec3) -> Vec3 {
        let m = &self.0;
        vec3(
            m[0] * v.x + m[1] * v.y + m[2] * v.z,
            m[4] * v.x + m[5] * v.y + m[6] * v.z,
            m[8] * v.x + m[9] * v.y + m[10] * v.z,
        )
    }
    pub fn origin(&self) -> Vec3 {
        vec3(self.0[3], self.0[7], self.0[11])
    }
    /// The way back. A flattened node has none, and gives the identity.
    pub fn back(&self) -> Affine {
        let m = &self.0;
        let (a, b, c) = (vec3(m[0], m[4], m[8]), vec3(m[1], m[5], m[9]), vec3(m[2], m[6], m[10]));
        let det = a.dot(b.cross(c));
        if det.abs() < 1e-18 {
            return Affine::NONE;
        }
        let k = 1.0 / det;
        let (r0, r1, r2) = (b.cross(c) * k, c.cross(a) * k, a.cross(b) * k);
        let p = self.origin();
        Affine([r0.x, r0.y, r0.z, -r0.dot(p), r1.x, r1.y, r1.z, -r1.dot(p), r2.x, r2.y, r2.z, -r2.dot(p)])
    }
}

impl Mul for Affine {
    type Output = Affine;
    fn mul(self, o: Affine) -> Affine {
        let (a, b) = (&self.0, &o.0);
        let mut m = [0.0; 12];
        for row in 0..3 {
            for column in 0..4 {
                let r = row * 4;
                m[r + column] = a[r] * b[column] + a[r + 1] * b[4 + column] + a[r + 2] * b[8 + column];
            }
            m[row * 4 + 3] += a[row * 4 + 3];
        }
        Affine(m)
    }
}

/// From 0 to 1 with a soft start and a soft end.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) {
        assert!((a - b).length() < 1e-5, "{a:?} is not {b:?}");
    }

    #[test]
    fn a_quarter_turn_about_y_takes_z_to_x() {
        near(Quat::about(Vec3::Y, std::f32::consts::FRAC_PI_2).turn(Vec3::Z), Vec3::X);
    }

    #[test]
    fn turns_multiply_right_to_left() {
        let (a, b) = (Quat::about(Vec3::X, 0.7), Quat::about(Vec3::Y, -1.1));
        let v = vec3(0.3, -0.8, 0.5);
        near((a * b).turn(v), a.turn(b.turn(v)));
    }

    #[test]
    fn the_shortest_turn_lands_even_when_it_is_half_way_round() {
        for to in [Vec3::X, -Vec3::Y, Vec3::Y, vec3(0.2, -0.9, 0.4)] {
            near(Quat::between(Vec3::Y, to).turn(Vec3::Y), to.unit());
        }
    }

    #[test]
    fn an_affine_undoes_itself() {
        let pose = Pose {
            position: vec3(1.0, -2.0, 0.5),
            rotation: Quat::about(vec3(1.0, 2.0, 3.0), 1.3),
            scale: vec3(1.0, 0.5, 2.0),
        };
        let m = Affine::of(pose);
        let v = vec3(0.1, 0.2, 0.3);
        near((m.back() * m).point(v), v);
        near(m.back().point(m.point(v)), v);
    }
}
