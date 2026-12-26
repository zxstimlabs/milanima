//! Takes away corners that a shape does not need, for surfaces that came off a grid with far too many.

use crate::clay::Part;
use milanima::math::Vec3;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// The sum of squared distances to a set of planes, as ten numbers. Garland and Heckbert's quadric.
#[derive(Clone, Copy, Default)]
struct Planes([f64; 10], f64);

impl Planes {
    fn of(n: Vec3, d: f32, weight: f64) -> Planes {
        let [a, b, c, d] = [n.x, n.y, n.z, d].map(f64::from);
        Planes(
            [a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d].map(|v| v * weight),
            weight,
        )
    }
    fn plus(mut self, o: Planes) -> Planes {
        self.0.iter_mut().zip(o.0).for_each(|(a, b)| *a += b);
        self.1 += o.1;
        self
    }
    /// The mean squared distance.
    fn off(&self, p: Vec3) -> f64 {
        let [x, y, z] = p.array().map(f64::from);
        let [aa, ab, ac, ad, bb, bc, bd, cc, cd, dd] = self.0;
        let sum = aa * x * x
            + bb * y * y
            + cc * z * z
            + dd
            + 2.0 * (ab * x * y + ac * x * z + bc * y * z + ad * x + bd * y + cd * z);
        (sum / self.1.max(1e-30)).max(0.0)
    }
}

struct Step {
    cost: f64,
    keep: usize,
    lose: usize,
    to: Vec3,
    age: (u32, u32),
}
impl PartialEq for Step {
    fn eq(&self, o: &Step) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, o: &Step) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Step {
    fn cmp(&self, o: &Step) -> Ordering {
        // The cheapest first, and always in the same order.
        o.cost.total_cmp(&self.cost).then_with(|| (o.keep, o.lose).cmp(&(self.keep, self.lose)))
    }
}

/// Joins corners as long as the surface stays within `far` metres of where it was. A corner whose colour differs
/// from its neighbour's stays, and so does the rim of an open surface.
pub fn slim(part: &mut Part, far: f32) {
    let limit = f64::from(far) * f64::from(far);
    let count = part.positions.len();
    let mut at = part.positions.clone();
    let mut faces: Vec<Option<[usize; 3]>> =
        part.triangles.iter().map(|t| Some(t.map(|v| v as usize))).collect();
    let mut touching: Vec<HashSet<usize>> = vec![HashSet::new(); count];
    let mut planes = vec![Planes::default(); count];
    let mut sides: HashMap<(usize, usize), u32> = HashMap::new();
    for (f, t) in faces.iter().enumerate() {
        let t = t.unwrap();
        let n = (at[t[1]] - at[t[0]]).cross(at[t[2]] - at[t[0]]);
        let plane = Planes::of(n.unit(), -n.unit().dot(at[t[0]]), f64::from(n.length()).max(1e-12));
        for e in 0..3 {
            planes[t[e]] = planes[t[e]].plus(plane);
            touching[t[e]].insert(f);
            let (a, b) = (t[e], t[(e + 1) % 3]);
            *sides.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut fixed = vec![false; count];
    for (&(a, b), &n) in &sides {
        if n != 2 {
            (fixed[a], fixed[b]) = (true, true);
        }
    }
    let mut age = vec![0u32; count];
    let step = |a: usize, b: usize, at: &[Vec3], planes: &[Planes], age: &[u32]| -> Option<Step> {
        if fixed[a] || fixed[b] || part.colours[a] != part.colours[b] {
            return None;
        }
        let both = planes[a].plus(planes[b]);
        let choices = [(at[a] + at[b]) * 0.5, at[a], at[b]];
        let to = choices.into_iter().min_by(|p, q| both.off(*p).total_cmp(&both.off(*q))).unwrap();
        Some(Step { cost: both.off(to), keep: a, lose: b, to, age: (age[a], age[b]) })
    };
    let mut order: Vec<(usize, usize)> = sides.keys().copied().collect();
    order.sort_unstable();
    let mut steps: BinaryHeap<Step> =
        order.iter().filter_map(|&(a, b)| step(a, b, &at, &planes, &age)).collect();
    while let Some(Step { cost, keep, lose, to, age: seen }) = steps.pop() {
        if cost > limit {
            break;
        }
        if seen != (age[keep], age[lose]) {
            continue;
        }
        let near = |v: usize| -> HashSet<usize> {
            touching[v].iter().flat_map(|&f| faces[f].unwrap()).filter(|&w| w != v).collect()
        };
        // Two corners that share more than the two beside their edge would fold the surface.
        if near(keep).intersection(&near(lose)).count() != 2 {
            continue;
        }
        let turns = [keep, lose].iter().any(|&v| {
            touching[v]
                .iter()
                .filter(|&&f| !(faces[f].unwrap().contains(&keep) && faces[f].unwrap().contains(&lose)))
                .any(|&f| {
                    let t = faces[f].unwrap();
                    let normal = |p: [Vec3; 3]| (p[1] - p[0]).cross(p[2] - p[0]).unit();
                    let before = normal(t.map(|w| at[w]));
                    let after = normal(t.map(|w| if w == v { to } else { at[w] }));
                    before.dot(after) < 0.75
                })
        });
        if turns {
            continue;
        }
        for f in std::mem::take(&mut touching[lose]) {
            let t = faces[f].unwrap();
            if t.contains(&keep) {
                faces[f] = None;
                t.iter().for_each(|&w| {
                    touching[w].remove(&f);
                });
            } else {
                faces[f] = Some(t.map(|w| if w == lose { keep } else { w }));
                touching[keep].insert(f);
            }
        }
        at[keep] = to;
        planes[keep] = planes[keep].plus(planes[lose]);
        age[lose] += 1;
        let mut around: Vec<usize> =
            touching[keep].iter().flat_map(|&f| faces[f].unwrap()).filter(|&w| w != keep).collect();
        around.sort_unstable();
        around.dedup();
        age[keep] += 1;
        steps.extend(around.iter().filter_map(|&w| step(keep, w, &at, &planes, &age)));
    }
    part.positions = at;
    part.triangles = faces.into_iter().flatten().map(|t| t.map(|v| v as u32)).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use milanima::math::vec3;

    #[test]
    fn a_ball_keeps_its_shape_with_fewer_corners() {
        let (across, along) = (48u32, 24u32);
        let mut part = Part::default();
        let spot = |i: u32, j: u32| {
            let (a, b) = (
                i as f32 / across as f32 * std::f32::consts::TAU,
                j as f32 / along as f32 * std::f32::consts::PI,
            );
            vec3(b.sin() * a.cos(), b.cos(), b.sin() * a.sin())
        };
        part.positions.push(Vec3::Y);
        for j in 1..along {
            (0..across).for_each(|i| part.positions.push(spot(i, j)));
        }
        part.positions.push(-Vec3::Y);
        let last = part.positions.len() as u32 - 1;
        for i in 0..across {
            let next = (i + 1) % across;
            part.triangles.push([0, 1 + next, 1 + i]);
            for j in 0..along - 2 {
                let row = 1 + j * across;
                part.triangles.push([row + i, row + next, row + across + next]);
                part.triangles.push([row + i, row + across + next, row + across + i]);
            }
            part.triangles.push([last - across + i, last - across + next, last]);
        }
        part.colours = vec![[255; 4]; part.positions.len()];
        let before = part.triangles.len();
        slim(&mut part, 0.01);
        assert!(part.triangles.len() * 2 < before, "{} of {before}", part.triangles.len());
        for t in &part.triangles {
            let middle = t.iter().fold(Vec3::ZERO, |s, &v| s + part.positions[v as usize]) * (1.0 / 3.0);
            assert!((middle.length() - 1.0).abs() < 0.08);
        }
    }
}
