//! Works out all the light of a room and puts it in one picture, laid over every surface.

use crate::clay::Part;
use crate::trace::{everywhere, Chance, World};
use milanima::math::{vec3, Vec3};
use std::collections::HashMap;

pub struct Settings {
    /// How wide and high the picture is.
    pub size: usize,
    pub rays: usize,
    pub bounces: usize,
}

/// A piece of surface that is nearly flat, and where it lies in the picture.
struct Chart {
    part: usize,
    /// The vertices of the part it uses, and where each lies on the flat piece, in metres.
    vertices: Vec<(u32, [f32; 2])>,
    triangles: Vec<[u32; 3]>,
    size: [f32; 2],
    /// How much finer than the rest it is kept.
    detail: f32,
    at: [usize; 2],
    texels: [usize; 2],
}

/// Room round each piece, so that one never bleeds into the next.
const GAP: usize = 1;

pub struct Baked {
    pub parts: Vec<(Part, Vec<[f32; 2]>)>,
    /// Three numbers a pixel, from 0 to 1 once divided by `scale`.
    pub picture: Vec<Vec3>,
    pub scale: f32,
    pub texels_per_metre: f32,
}

pub fn bake(parts: &[Part], world: &World, settings: &Settings) -> Baked {
    let mut charts: Vec<Chart> = parts.iter().enumerate().flat_map(|(i, part)| cut(i, part)).collect();
    let density = lay_out(&mut charts, settings.size);

    let spots: Vec<(usize, usize, usize)> = charts
        .iter()
        .enumerate()
        .flat_map(|(c, chart)| {
            (0..chart.texels[1]).flat_map(move |y| (0..chart.texels[0]).map(move |x| (c, x, y)))
        })
        .collect();
    let light = everywhere(spots.len(), |i| {
        let (c, x, y) = spots[i];
        let chart = &charts[c];
        let mut chance = Chance::new(i);
        let mut sum = Vec3::ZERO;
        for _ in 0..settings.rays {
            let flat = [x as f32 + chance.next() - 0.5, y as f32 + chance.next() - 0.5];
            let (at, normal) =
                on_surface(chart, &parts[chart.part], flat.map(|v| v / (density * chart.detail)));
            sum += world.light(at, normal, settings.bounces, None, &mut chance);
        }
        sum * (1.0 / settings.rays as f32)
    });

    let mut picture = vec![Vec3::ZERO; settings.size * settings.size];
    let mut from = 0;
    for chart in &charts {
        let count = chart.texels[0] * chart.texels[1];
        let smooth = calm(&light[from..from + count], chart.texels);
        from += count;
        // The gap round a piece repeats its edge.
        for y in 0..chart.texels[1] + 2 * GAP {
            for x in 0..chart.texels[0] + 2 * GAP {
                let inside = |v: usize, most: usize| v.saturating_sub(GAP).min(most - 1);
                let texel = inside(y, chart.texels[1]) * chart.texels[0] + inside(x, chart.texels[0]);
                picture[(chart.at[1] + y) * settings.size + chart.at[0] + x] = smooth[texel];
            }
        }
    }
    let mut brightness: Vec<f32> = light.iter().map(|l| l.x.max(l.y).max(l.z)).collect();
    brightness.sort_by(f32::total_cmp);
    let scale = brightness[(brightness.len() - 1) * 998 / 1000].max(1e-3);

    let mut out: Vec<(Part, Vec<[f32; 2]>)> = parts
        .iter()
        .map(|p| (Part { name: p.name.clone(), material: p.material.clone(), ..Part::default() }, Vec::new()))
        .collect();
    for chart in &charts {
        let (whole, (part, places)) = (&parts[chart.part], &mut out[chart.part]);
        let first = part.positions.len() as u32;
        for &(v, flat) in &chart.vertices {
            part.positions.push(whole.positions[v as usize]);
            part.normals.push(whole.normals[v as usize]);
            part.uv.push(whole.uv[v as usize]);
            part.colours.push(whole.colours[v as usize]);
            places.push(std::array::from_fn(|i| {
                ((chart.at[i] + GAP) as f32 + 0.5 + flat[i] * density * chart.detail) / settings.size as f32
            }));
        }
        part.triangles.extend(chart.triangles.iter().map(|t| t.map(|v| v + first)));
    }
    Baked { parts: out, picture, scale, texels_per_metre: density }
}

/// Cuts a part into pieces whose triangles touch and face nearly the same way, and lays each flat.
fn cut(number: usize, part: &Part) -> Vec<Chart> {
    let face = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|v| part.positions[v as usize]);
        (b - a).cross(c - a)
    };
    let detail = part.bind.strip_prefix("detail ").and_then(|n| n.parse().ok()).unwrap_or(1.0);
    let mut beside: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in part.triangles.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            beside.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let mut taken = vec![false; part.triangles.len()];
    let mut charts = Vec::new();
    for seed in 0..part.triangles.len() {
        if taken[seed] || face(&part.triangles[seed]).length() < 1e-12 {
            continue;
        }
        let facing = face(&part.triangles[seed]).unit();
        taken[seed] = true;
        let mut piece = vec![seed];
        let mut next = 0;
        while next < piece.len() {
            let t = part.triangles[piece[next]];
            next += 1;
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                for &other in &beside[&(a.min(b), a.max(b))] {
                    if !taken[other] && face(&part.triangles[other]).unit().dot(facing) > 0.6 {
                        taken[other] = true;
                        piece.push(other);
                    }
                }
            }
        }
        charts.push(flatten(number, part, &piece, detail));
    }
    charts
}

fn flatten(number: usize, part: &Part, piece: &[usize], detail: f32) -> Chart {
    let mut place = HashMap::new();
    let mut used = Vec::new();
    let mut facing = Vec3::ZERO;
    let mut longest = Vec3::ZERO;
    let triangles: Vec<[u32; 3]> = piece
        .iter()
        .map(|&t| {
            let corners = part.triangles[t];
            let [a, b, c] = corners.map(|v| part.positions[v as usize]);
            facing += (b - a).cross(c - a);
            for side in [b - a, c - b, a - c] {
                // Of a rectangle cut in two, a side and not the cut.
                let square = side.dot(b - a).abs().min(side.dot(c - b).abs()).min(side.dot(a - c).abs());
                if side.length() > longest.length() && (piece.len() > 2 || square < 1e-6) {
                    longest = side;
                }
            }
            corners.map(|v| {
                *place.entry(v).or_insert_with(|| {
                    used.push(v);
                    used.len() as u32 - 1
                })
            })
        })
        .collect();
    let facing = facing.unit();
    if longest == Vec3::ZERO {
        longest = part.positions[used[1] as usize] - part.positions[used[0] as usize];
    }
    let across = (longest - facing * longest.dot(facing)).unit();
    let up = facing.cross(across);
    let flat: Vec<[f32; 2]> = used
        .iter()
        .map(|&v| {
            let p = part.positions[v as usize];
            [p.dot(across), p.dot(up)]
        })
        .collect();
    let low = [0, 1].map(|i| flat.iter().map(|p| p[i]).fold(f32::MAX, f32::min));
    let size = [0, 1].map(|i| flat.iter().map(|p| p[i]).fold(f32::MIN, f32::max) - low[i]);
    let vertices = used.iter().zip(&flat).map(|(&v, p)| (v, [p[0] - low[0], p[1] - low[1]])).collect();
    Chart { part: number, vertices, triangles, size, detail, at: [0; 2], texels: [0; 2] }
}

/// Finds the finest grid at which every piece fits in the picture, and gives each its place.
fn lay_out(charts: &mut [Chart], size: usize) -> f32 {
    let mut order: Vec<usize> = (0..charts.len()).collect();
    let mut fits = |density: f32| {
        for chart in charts.iter_mut() {
            chart.texels = chart.size.map(|s| (s * density * chart.detail).ceil() as usize + 1);
        }
        order.sort_by_key(|&i| (std::cmp::Reverse(charts[i].texels[1]), charts[i].texels[0], i));
        let (mut x, mut y, mut row) = (0, 0, 0);
        for &i in &order {
            let [w, h] = charts[i].texels.map(|t| t + 2 * GAP);
            if x + w > size {
                (x, y, row) = (0, y + row, 0);
            }
            if w > size || y + h > size {
                return false;
            }
            charts[i].at = [x, y];
            x += w;
            row = row.max(h);
        }
        true
    };
    let (mut least, mut most) = (0.1, 4096.0);
    for _ in 0..24 {
        let middle = f32::sqrt(least * most);
        if fits(middle) {
            least = middle;
        } else {
            most = middle;
        }
    }
    assert!(fits(least), "the room has too many pieces for a light picture this small");
    least
}

/// The point of a piece nearest to a place on its flat side, and which way it faces there.
fn on_surface(chart: &Chart, part: &Part, p: [f32; 2]) -> (Vec3, Vec3) {
    let mut best = (f32::MAX, [0.0; 3], [0; 3]);
    for t in &chart.triangles {
        let [a, b, c] = t.map(|v| chart.vertices[v as usize].1);
        let (far, share) = nearest(p, a, b, c);
        if far < best.0 {
            best = (far, share, *t);
            if far == 0.0 {
                break;
            }
        }
    }
    let (_, share, t) = best;
    // A hair inside the triangle, so that a surface that ends on another does not start its rays within it.
    let share = share.map(|s| s * 0.99 + 0.01 / 3.0);
    let blend = |list: &[Vec3]| {
        let at = |i: usize| list[chart.vertices[t[i] as usize].0 as usize] * share[i];
        at(0) + at(1) + at(2)
    };
    (blend(&part.positions), blend(&part.normals).unit())
}

/// How far a point is from a triangle on the flat, squared, and what share each corner has in the nearest place.
fn nearest(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> (f32, [f32; 3]) {
    let cross =
        |o: [f32; 2], u: [f32; 2], v: [f32; 2]| (u[0] - o[0]) * (v[1] - o[1]) - (u[1] - o[1]) * (v[0] - o[0]);
    let whole = cross(a, b, c);
    let share = [cross(p, b, c), cross(p, c, a), cross(p, a, b)].map(|s| s / whole);
    if share.iter().all(|&s| s >= 0.0) {
        return (0.0, share);
    }
    let mut best = (f32::MAX, [0.0; 3]);
    for (i, (u, v)) in [(a, b), (b, c), (c, a)].into_iter().enumerate() {
        let side = [v[0] - u[0], v[1] - u[1]];
        let along = (p[0] - u[0]) * side[0] + (p[1] - u[1]) * side[1];
        let t = (along / (side[0] * side[0] + side[1] * side[1]).max(1e-12)).clamp(0.0, 1.0);
        let off = [u[0] + side[0] * t - p[0], u[1] + side[1] * t - p[1]];
        let far = off[0] * off[0] + off[1] * off[1];
        if far < best.0 {
            let mut share = [0.0; 3];
            share[i] = 1.0 - t;
            share[(i + 1) % 3] = t;
            best = (far, share);
        }
    }
    best
}

/// Evens out the grain that is left, but not the edges of shadows.
fn calm(light: &[Vec3], [w, h]: [usize; 2]) -> Vec<Vec3> {
    let bright = |v: Vec3| v.dot(vec3(0.3, 0.6, 0.1));
    let mut now = light.to_vec();
    for step in [1i32, 2] {
        let before = now.clone();
        for y in 0..h {
            for x in 0..w {
                let here = before[y * w + x];
                let (mut sum, mut all) = (Vec3::ZERO, 0.0);
                for dy in -2..=2i32 {
                    for dx in -2..=2i32 {
                        let (u, v) = (x as i32 + dx * step, y as i32 + dy * step);
                        if u < 0 || v < 0 || u >= w as i32 || v >= h as i32 {
                            continue;
                        }
                        let there = before[v as usize * w + u as usize];
                        let apart = (bright(there) - bright(here)) / (0.12 * bright(here) + 1e-4);
                        let weight = (-((dx * dx + dy * dy) as f32) / 3.0 - apart * apart).exp();
                        sum += there * weight;
                        all += weight;
                    }
                }
                now[y * w + x] = sum * (1.0 / all);
            }
        }
    }
    now
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::Triangle;

    fn plate(corner: Vec3, across: Vec3, up: Vec3) -> Part {
        Part {
            positions: vec![corner, corner + across, corner + across + up, corner + up],
            normals: vec![across.cross(up).unit(); 4],
            uv: vec![[0.0; 2]; 4],
            colours: vec![[255; 4]; 4],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            ..Part::default()
        }
    }

    #[test]
    fn a_shadow_falls_where_something_is_in_the_way() {
        let floor = plate(vec3(-1.0, 0.0, 1.0), Vec3::X * 2.0, Vec3::Z * -2.0);
        // A shelf over the left half, and a lamp above.
        let shelf = plate(vec3(-1.0, 0.3, 1.0), Vec3::X, Vec3::Z * -2.0);
        let lamp = [vec3(-0.2, 2.0, -0.2), vec3(0.2, 2.0, -0.2), vec3(0.2, 2.0, 0.2), vec3(-0.2, 2.0, 0.2)];
        let mut triangles = Vec::new();
        for part in [&floor, &shelf] {
            for t in &part.triangles {
                triangles.push(Triangle::new(
                    t.map(|v| part.positions[v as usize]),
                    Vec3::ONE * 0.5,
                    Vec3::ZERO,
                ));
            }
        }
        let glow = Vec3::ONE * 30.0;
        triangles.push(Triangle::new([lamp[0], lamp[1], lamp[2]], Vec3::ZERO, glow));
        triangles.push(Triangle::new([lamp[0], lamp[2], lamp[3]], Vec3::ZERO, glow));
        let baked =
            bake(&[floor, shelf], &World::new(triangles), &Settings { size: 64, rays: 64, bounces: 1 });
        let at = |part: usize, corner: usize| {
            let uv = baked.parts[part].1[corner];
            baked.picture[(uv[1] * 64.0) as usize * 64 + (uv[0] * 64.0) as usize].x
        };
        assert!(at(0, 1) > 4.0 * at(0, 0), "open {} shaded {}", at(0, 1), at(0, 0));
    }
}
