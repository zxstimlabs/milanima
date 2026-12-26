//! Works out which way every corner of a part faces, and joins corners that are the same.

use crate::clay::Part;
use milanima::math::Vec3;
use std::collections::HashMap;

/// Faces that meet at less than this angle look like one bent surface; past it there is an edge.
const EDGE: f32 = 52.0;

fn spot(p: Vec3) -> [i32; 3] {
    p.array().map(|v| (v * 2e4).round() as i32)
}

/// What makes two corners the same: place, normal, place on the picture and colour, all rounded.
type Corner = ([i32; 3], [i32; 3], [i32; 2], [u8; 4]);

/// A corner's normal is the sum of the faces round it that are not across an edge, each counted by its angle and
/// its size, so that a wide face stays flat and a cut edge looks round.
pub fn smooth(part: &mut Part) {
    let corner = |t: &[u32; 3], e: usize| part.positions[t[e] as usize];
    let faces: Vec<Vec3> = part
        .triangles
        .iter()
        .map(|t| (corner(t, 1) - corner(t, 0)).cross(corner(t, 2) - corner(t, 0)))
        .collect();
    let mut round: HashMap<[i32; 3], Vec<(usize, f32)>> = HashMap::new();
    for (i, t) in part.triangles.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (corner(t, (e + 1) % 3) - corner(t, e), corner(t, (e + 2) % 3) - corner(t, e));
            let angle = a.unit().dot(b.unit()).clamp(-1.0, 1.0).acos();
            round.entry(spot(corner(t, e))).or_default().push((i, angle));
        }
    }
    let least = EDGE.to_radians().cos();
    let mut known: HashMap<Corner, u32> = HashMap::new();
    let mut out = Part {
        name: part.name.clone(),
        material: part.material.clone(),
        bind: part.bind.clone(),
        ..Part::default()
    };
    let mut came_from = Vec::new();
    for (i, t) in part.triangles.iter().enumerate() {
        if t.iter().map(|&v| spot(part.positions[v as usize])).collect::<std::collections::HashSet<_>>().len()
            < 3
        {
            continue;
        }
        let facing = faces[i].unit();
        let corners = std::array::from_fn(|e| {
            let v = t[e] as usize;
            let normal = round[&spot(part.positions[v])]
                .iter()
                .filter(|(f, _)| faces[*f].unit().dot(facing) > least)
                .fold(Vec3::ZERO, |sum, (f, angle)| sum + faces[*f] * *angle)
                .unit();
            let key = (
                spot(part.positions[v]),
                normal.array().map(|n| (n * 60.0).round() as i32),
                part.uv[v].map(|p| (p * 8192.0).round() as i32),
                part.colours[v],
            );
            *known.entry(key).or_insert_with(|| {
                out.positions.push(part.positions[v]);
                out.normals.push(normal);
                out.uv.push(part.uv[v]);
                out.colours.push(part.colours[v]);
                came_from.push(v);
                came_from.len() as u32 - 1
            })
        });
        out.triangles.push(corners);
    }
    for (name, by) in &part.shapes {
        out.shapes.push((name.clone(), came_from.iter().map(|&v| by[v]).collect()));
    }
    *part = out;
}

#[cfg(test)]
mod tests {
    use super::*;
    use milanima::math::vec3;

    /// Two squares that meet at an angle, with no corner shared between them.
    fn bent(degrees: f32) -> Part {
        let (s, c) = degrees.to_radians().sin_cos();
        let positions = vec![
            vec3(-1.0, 0.0, 0.0),
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 1.0, 0.0),
            vec3(-1.0, 1.0, 0.0),
            vec3(0.0, 0.0, 0.0),
            vec3(c, 0.0, -s),
            vec3(c, 1.0, -s),
            vec3(0.0, 1.0, 0.0),
        ];
        Part {
            normals: vec![Vec3::ZERO; 8],
            uv: vec![[0.0; 2]; 8],
            colours: vec![[255; 4]; 8],
            triangles: vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]],
            positions,
            ..Part::default()
        }
    }

    #[test]
    fn a_slight_bend_is_smooth_and_a_sharp_one_is_an_edge() {
        let mut slight = bent(20.0);
        smooth(&mut slight);
        assert_eq!(slight.positions.len(), 6);
        let mut sharp = bent(90.0);
        smooth(&mut sharp);
        assert_eq!(sharp.positions.len(), 8);
        assert!((sharp.normals[0] - Vec3::Z).length() < 1e-5);
    }
}
