//! A small ray tracer for light that does not change: soft shade in the creases of a figure, and all the light
//! of a room.

use milanima::math::{vec3, Vec3};
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most light one bounce of one path may bring.
const BRIGHTEST: f32 = 4.0;

#[derive(Clone, Copy)]
pub struct Triangle {
    pub corner: Vec3,
    pub sides: [Vec3; 2],
    pub normal: Vec3,
    /// How much of the light that lands on it goes on.
    pub colour: Vec3,
    /// The light it gives.
    pub glow: Vec3,
}

impl Triangle {
    pub fn new([a, b, c]: [Vec3; 3], colour: Vec3, glow: Vec3) -> Triangle {
        let sides = [b - a, c - a];
        Triangle { corner: a, sides, normal: sides[0].cross(sides[1]).unit(), colour, glow }
    }
    fn area(&self) -> f32 {
        self.sides[0].cross(self.sides[1]).length() * 0.5
    }
}

struct Node {
    low: Vec3,
    high: Vec3,
    /// The first of its two children, or of its triangles.
    first: u32,
    count: u32,
}

/// Triangles in a tree of boxes, so that a ray meets only the few it passes near.
pub struct World {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
    lamps: Vec<usize>,
}

/// A plain random number generator: the same seed gives the same picture.
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: usize) -> Chance {
        Chance((seed as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / 16_777_216.0
    }
    fn ball(&mut self) -> Vec3 {
        let (turn, z) = (self.next() * TAU, self.next() * 2.0 - 1.0);
        let r = (1.0 - z * z).max(0.0).sqrt();
        vec3(r * turn.cos(), r * turn.sin(), z)
    }
    /// A direction off a surface, more often straight out than sideways, as matte light goes.
    fn off(&mut self, normal: Vec3) -> Vec3 {
        (normal + self.ball() * 0.999).unit()
    }
}

fn bounds(triangles: &[Triangle]) -> (Vec3, Vec3) {
    let mut low = Vec3::ONE * f32::MAX;
    let mut high = -low;
    for t in triangles {
        for p in [t.corner, t.corner + t.sides[0], t.corner + t.sides[1]] {
            low = low.min(p);
            high = high.max(p);
        }
    }
    (low, high)
}

fn surface(low: Vec3, high: Vec3) -> f32 {
    let d = high - low;
    d.x * d.y + d.y * d.z + d.z * d.x
}

impl World {
    pub fn new(mut triangles: Vec<Triangle>) -> World {
        triangles.retain(|t| t.area() > 1e-12);
        let mut nodes = vec![Node { low: Vec3::ZERO, high: Vec3::ZERO, first: 0, count: 0 }];
        if !triangles.is_empty() {
            grow(&mut triangles, 0, &mut nodes, 0);
        }
        let lamps = (0..triangles.len()).filter(|&i| triangles[i].glow.length() > 0.0).collect();
        World { triangles, nodes, lamps }
    }

    /// The nearest triangle along a ray, and how far it is. With `any`, whatever is found first will do, and lamps
    /// are not in the way.
    fn hit(&self, from: Vec3, along: Vec3, mut far: f32, any: bool) -> Option<(f32, usize)> {
        let slope = vec3(1.0 / along.x, 1.0 / along.y, 1.0 / along.z);
        let enter = |node: &Node, far: f32| {
            let (a, b) = ((node.low - from).times(slope), (node.high - from).times(slope));
            let (l, h) = (a.min(b), a.max(b));
            let near = l.x.max(l.y).max(l.z).max(0.0);
            if near <= h.x.min(h.y).min(h.z).min(far) {
                near
            } else {
                f32::INFINITY
            }
        };
        let mut found = None;
        let mut waiting = [0u32; 64];
        let mut count = usize::from(enter(&self.nodes[0], far).is_finite());
        while count > 0 {
            count -= 1;
            let node = &self.nodes[waiting[count] as usize];
            if enter(node, far).is_infinite() {
                continue;
            }
            if node.count > 0 {
                let from_to = node.first as usize..(node.first + node.count) as usize;
                for (i, t) in self.triangles[from_to.clone()].iter().enumerate() {
                    if any && t.glow.length() > 0.0 {
                        continue;
                    }
                    let p = along.cross(t.sides[1]);
                    let det = t.sides[0].dot(p);
                    if det.abs() < 1e-14 {
                        continue;
                    }
                    let s = from - t.corner;
                    let u = s.dot(p) / det;
                    let q = s.cross(t.sides[0]);
                    let v = along.dot(q) / det;
                    let z = t.sides[1].dot(q) / det;
                    if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && z > 1e-5 && z < far {
                        far = z;
                        found = Some((z, from_to.start + i));
                        if any {
                            return found;
                        }
                    }
                }
                continue;
            }
            let children = [node.first, node.first + 1].map(|c| (enter(&self.nodes[c as usize], far), c));
            let [near, other] =
                if children[0].0 < children[1].0 { children } else { [children[1], children[0]] };
            for (at, child) in [other, near] {
                if at.is_finite() {
                    waiting[count] = child;
                    count += 1;
                }
            }
        }
        found
    }

    /// How open a point is: 1 with nothing near it, towards 0 deep in a crease.
    pub fn open(&self, at: Vec3, normal: Vec3, reach: f32, rays: usize, chance: &mut Chance) -> f32 {
        let from = at + normal * 1e-3;
        let mut open = 0.0;
        for _ in 0..rays {
            open += match self.hit(from, chance.off(normal), reach, false) {
                Some((far, _)) => (far / reach).powi(2),
                None => 1.0,
            };
        }
        open / rays as f32
    }

    /// Light straight from one of the lamps, picked by chance. `skip` leaves one lamp out.
    fn direct(&self, at: Vec3, normal: Vec3, skip: Option<Vec3>, chance: &mut Chance) -> Vec3 {
        if self.lamps.is_empty() {
            return Vec3::ZERO;
        }
        let pick = (chance.next() * self.lamps.len() as f32) as usize;
        let lamp = &self.triangles[self.lamps[pick.min(self.lamps.len() - 1)]];
        if skip == Some(lamp.glow) {
            return Vec3::ZERO;
        }
        self.straight(lamp, at, normal, chance) * self.lamps.len() as f32
    }

    /// Light straight from one spot on a lamp.
    fn straight(&self, lamp: &Triangle, at: Vec3, normal: Vec3, chance: &mut Chance) -> Vec3 {
        let (mut u, mut v) = (chance.next(), chance.next());
        if u + v > 1.0 {
            (u, v) = (1.0 - u, 1.0 - v);
        }
        let to = lamp.corner + lamp.sides[0] * u + lamp.sides[1] * v - at;
        let far = to.length();
        let along = to * (1.0 / far);
        let (here, there) = (normal.dot(along), -lamp.normal.dot(along));
        if here <= 0.0 || there <= 0.0 || self.hit(at + normal * 1e-4, along, far - 1e-3, true).is_some() {
            return Vec3::ZERO;
        }
        lamp.glow * (here * there * lamp.area() / (far * far) / PI)
    }

    /// All the light that reaches a matte surface, on one path of a few bounces.
    pub fn light(
        &self,
        at: Vec3,
        normal: Vec3,
        bounces: usize,
        skip: Option<Vec3>,
        chance: &mut Chance,
    ) -> Vec3 {
        let (mut at, mut normal) = (at, normal);
        // Where the path begins every lamp is asked, so that a small bright one leaves no specks.
        let mut sum = Vec3::ZERO;
        for lamp in self.lamps.iter().map(|&i| &self.triangles[i]).filter(|lamp| skip != Some(lamp.glow)) {
            sum += self.straight(lamp, at, normal, chance);
        }
        let mut carried = Vec3::ONE;
        for _ in 0..bounces {
            let along = chance.off(normal);
            let Some((far, i)) = self.hit(at + normal * 1e-4, along, 1e9, false) else { break };
            let t = &self.triangles[i];
            if t.glow.length() > 0.0 || t.normal.dot(along) > 0.0 {
                break;
            }
            at += along * far;
            normal = t.normal;
            carried = carried.times(t.colour);
            // One lucky path must not outshine all the others.
            let more = carried.times(self.direct(at, normal, None, chance));
            sum += more * (BRIGHTEST / more.length()).min(1.0);
        }
        sum
    }

    /// The light from everywhere at a point in the open, as nine spherical harmonics that give a matte surface
    /// its light when they are added up along its normal. One lamp is left out: the figure is lit by it directly.
    pub fn around(&self, at: Vec3, key: Vec3, rays: usize) -> [[f32; 3]; 9] {
        let mut chance = Chance::new(7);
        let mut sum = [Vec3::ZERO; 9];
        for _ in 0..rays {
            let along = chance.ball();
            let Some((far, i)) = self.hit(at, along, 1e9, false) else { continue };
            let t = &self.triangles[i];
            if t.normal.dot(along) > 0.0 || t.glow == key {
                continue;
            }
            let seen = if t.glow.length() > 0.0 {
                t.glow
            } else {
                t.colour.times(self.light(at + along * far, t.normal, 3, None, &mut chance))
            };
            for (sum, basis) in sum.iter_mut().zip(harmonics(along)) {
                *sum += seen * basis;
            }
        }
        // A matte surface blurs the light; each band of harmonics keeps this much of itself. Over pi, because
        // light here is counted so that white paper in it comes out as it is.
        let band = [1.0, 2.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 0.25, 0.25, 0.25, 0.25, 0.25];
        std::array::from_fn(|i| (sum[i] * (4.0 * PI / rays as f32 * band[i])).array())
    }

    /// The light one lamp throws straight at a point, on a surface that faces it.
    pub fn one_lamp(&self, at: Vec3, towards: Vec3, glow: Vec3, rays: usize) -> Vec3 {
        let mut chance = Chance::new(3);
        let all = (0..rays).fold(Vec3::ZERO, |sum, _| sum + self.direct(at, towards, None, &mut chance));
        let others =
            (0..rays).fold(Vec3::ZERO, |sum, _| sum + self.direct(at, towards, Some(glow), &mut chance));
        ((all - others) * (1.0 / rays as f32)).max(Vec3::ZERO)
    }
}

pub fn harmonics(n: Vec3) -> [f32; 9] {
    [
        0.282_095,
        0.488_603 * n.y,
        0.488_603 * n.z,
        0.488_603 * n.x,
        1.092_548 * n.x * n.y,
        1.092_548 * n.y * n.z,
        0.315_392 * (3.0 * n.z * n.z - 1.0),
        1.092_548 * n.x * n.z,
        0.546_274 * (n.x * n.x - n.y * n.y),
    ]
}

fn grow(triangles: &mut [Triangle], start: usize, nodes: &mut Vec<Node>, me: usize) {
    let (low, high) = bounds(triangles);
    (nodes[me].low, nodes[me].high) = (low, high);
    let middle = |t: &Triangle| (t.corner + (t.sides[0] + t.sides[1]) * (1.0 / 3.0)).array();
    let mut best = (triangles.len() as f32 * surface(low, high), None);
    for axis in 0..3 {
        let (from, to) = (low.array()[axis], high.array()[axis]);
        if to - from < 1e-6 {
            continue;
        }
        let mut bins: [Vec<Triangle>; 16] = Default::default();
        for t in triangles.iter() {
            bins[(((middle(t)[axis] - from) / (to - from) * 16.0) as usize).min(15)].push(*t);
        }
        let boxes = bins.each_ref().map(|bin| (bin.len(), bounds(bin)));
        let cost = |side: &[(usize, (Vec3, Vec3))]| {
            let filled = side.iter().filter(|b| b.0 > 0);
            let all = filled.fold((0, Vec3::ONE * f32::MAX, Vec3::ONE * f32::MIN), |a, b| {
                (a.0 + b.0, a.1.min(b.1 .0), a.2.max(b.1 .1))
            });
            if all.0 == 0 {
                f32::INFINITY
            } else {
                all.0 as f32 * surface(all.1, all.2)
            }
        };
        for split in 1..16 {
            let total = cost(&boxes[..split]) + cost(&boxes[split..]) + surface(low, high);
            if total < best.0 {
                best = (total, Some((axis, from + (to - from) * split as f32 / 16.0)));
            }
        }
    }
    let mut cut = 0;
    if let (Some((axis, at)), true) = (best.1, triangles.len() > 2) {
        for i in 0..triangles.len() {
            if middle(&triangles[i])[axis] < at {
                triangles.swap(i, cut);
                cut += 1;
            }
        }
    }
    if cut == 0 || cut == triangles.len() {
        (nodes[me].first, nodes[me].count) = (start as u32, triangles.len() as u32);
        return;
    }
    let first = nodes.len();
    nodes[me].first = first as u32;
    for _ in 0..2 {
        nodes.push(Node { low, high, first: 0, count: 0 });
    }
    let (left, right) = triangles.split_at_mut(cut);
    grow(left, start, nodes, first);
    grow(right, start + cut, nodes, first + 1);
}

/// Does the same work for every number below a count, on every core, and keeps the answers in order.
pub fn everywhere<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut parts: Vec<(usize, Vec<T>)> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let from = next.fetch_add(256, Ordering::Relaxed);
                        if from >= count {
                            return done;
                        }
                        done.push((from, (from..count.min(from + 256)).map(&work).collect()));
                    }
                })
            })
            .collect();
        hands.into_iter().flat_map(|hand| hand.join().expect("a worker stopped")).collect()
    });
    parts.sort_by_key(|(from, _)| *from);
    parts.into_iter().flat_map(|(_, part)| part).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(corner: Vec3, across: Vec3, up: Vec3, colour: f32, glow: f32) -> [Triangle; 2] {
        let (colour, glow) = (Vec3::ONE * colour, Vec3::ONE * glow);
        [
            Triangle::new([corner, corner + across, corner + across + up], colour, glow),
            Triangle::new([corner, corner + across + up, corner + up], colour, glow),
        ]
    }

    #[test]
    fn a_floor_is_open_and_a_corner_is_not() {
        let floor = square(vec3(-9.0, 0.0, 9.0), Vec3::X * 18.0, Vec3::Z * -18.0, 0.5, 0.0);
        let wall = square(vec3(-9.0, 0.0, 0.0), Vec3::X * 18.0, Vec3::Y * 9.0, 0.5, 0.0);
        let world = World::new([floor, wall].concat());
        let open = |z| world.open(vec3(0.0, 0.0, z), Vec3::Y, 1.0, 4000, &mut Chance::new(1));
        assert!(open(5.0) > 0.99);
        assert!(open(0.02) < 0.65);
    }

    #[test]
    fn a_lamp_does_not_shade_the_one_behind_it() {
        let floor = square(vec3(-1.0, 0.0, 1.0), vec3(2.0, 0.0, 0.0), vec3(0.0, 0.0, -2.0), 0.5, 0.0);
        let lamp =
            |y: f32, glow| square(vec3(-0.2, y, -0.2), vec3(0.4, 0.0, 0.0), vec3(0.0, 0.0, 0.4), 0.0, glow);
        let lit = |lamps: &[[Triangle; 2]]| {
            let world = World::new(floor.iter().chain(lamps.iter().flatten()).copied().collect());
            let mut chance = Chance::new(1);
            (0..4000).fold(0.0, |sum, _| sum + world.light(Vec3::ZERO, Vec3::Y, 0, None, &mut chance).x)
                / 4000.0
        };
        let (low, high) = (lit(&[lamp(1.0, 1.0)]), lit(&[lamp(2.0, 50.0)]));
        assert!((lit(&[lamp(1.0, 1.0), lamp(2.0, 50.0)]) - low - high).abs() < 0.02 * high);
    }

    #[test]
    fn a_huge_white_ceiling_lights_a_floor_as_bright_as_itself() {
        // Everything above the floor glows with 1, so white paper on the floor comes out as 1.
        let ceiling = square(vec3(-20.0, 1.0, -20.0), Vec3::X * 40.0, Vec3::Z * 40.0, 0.0, 1.0);
        let world = World::new(ceiling.to_vec());
        let mut chance = Chance::new(5);
        let around = world.around(Vec3::ZERO, Vec3::ZERO, 60_000);
        let up: f32 = harmonics(Vec3::Y).iter().zip(&around).map(|(b, c)| b * c[0]).sum();
        assert!((up - 1.0).abs() < 0.05, "{up}");
        let lit = (0..200_000).fold(0.0, |s, _| s + world.light(Vec3::ZERO, Vec3::Y, 0, None, &mut chance).x);
        assert!((lit / 200_000.0 - 1.0).abs() < 0.05, "{}", lit / 200_000.0);
    }
}
