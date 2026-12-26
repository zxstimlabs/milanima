//! Makes a figure out of one flat picture. The outline becomes a body that is thick where the picture is wide, the
//! picture is laid over its front and back, and a skeleton is hung in it by a short list of places.

use crate::clay::{Clay, Finish, Joint, Part, Picture};
use milanima::file::{CASTS, RECEIVES};
use milanima::math::{vec3, Vec3};
use std::collections::HashMap;

/// How many cells there are from the top of the figure to the bottom.
const CELLS: f32 = 76.0;

/// Reads the list of places. Each line is a word and what belongs to it; `joint name parent x y` puts a joint at
/// a pixel of the picture. docs/PICTURES.md has the rest.
pub fn puff(picture: &Picture, places: &str) -> Result<Clay, String> {
    let mut clay = Clay::default();
    let (mut height, mut depth, mut front_only) = (1.0f32, 0.8f32, Vec::new());
    let mut spots: Vec<(String, String, [f32; 2])> = Vec::new();
    for (number, line) in places.lines().enumerate() {
        let line = line.split('#').next().unwrap().trim();
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let numbers = || -> Result<Vec<f32>, String> {
            rest.split_whitespace()
                .filter(|w| !w.chars().next().unwrap().is_alphabetic() && *w != "-")
                .map(|w| w.parse().map_err(|_| format!("line {}: {w} is not a number", number + 1)))
                .collect()
        };
        match word {
            "" => {}
            "height" => height = *numbers()?.first().ok_or("height needs a number")?,
            "depth" => depth = *numbers()?.first().ok_or("depth needs a number")?,
            "front" => front_only
                .push(<[f32; 4]>::try_from(numbers()?).map_err(|_| "front needs left, top, right, bottom")?),
            "joint" => {
                let words: Vec<&str> = rest.split_whitespace().collect();
                let [name, parent, x, y] = words[..] else {
                    return Err(format!("line {}: a joint is a name, a parent, x and y", number + 1));
                };
                let place = |w: &str| {
                    w.parse::<f32>().map_err(|_| format!("line {}: {w} is not a number", number + 1))
                };
                let parent = if parent == "-" { "" } else { parent };
                spots.push((name.into(), parent.into(), [place(x)?, place(y)?]));
            }
            _ => clay.notes.push((word.into(), rest.trim().into())),
        }
    }

    let (w, h) = (picture.width as usize, picture.height as usize);
    let solid = |x: usize, y: usize| f32::from(picture.pixels[(y * w + x) * 4 + 3]) / 255.0;
    let rows: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| solid(x, y) > 0.5)).collect();
    let columns: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| solid(x, y) > 0.5)).collect();
    let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else {
        return Err("the picture has nothing in it that is not see-through".into());
    };
    let metres = height / (bottom + 1 - top) as f32;
    let cell = (bottom + 1 - top) as f32 / CELLS;
    let middle = spots
        .iter()
        .find(|s| s.0 == "hips")
        .map_or((columns[0] + columns[columns.len() - 1]) as f32 / 2.0, |s| s.2[0]);
    let to_world = |x: f32, y: f32| vec3((x - middle) * metres, ((bottom + 1) as f32 - y) * metres, 0.0);

    // How solid the picture is round each corner of the grid, softly, so that the outline is smooth.
    let (gw, gh) = ((w as f32 / cell).ceil() as usize + 3, (h as f32 / cell).ceil() as usize + 3);
    let pixel = |i: usize| (i as f32 - 1.0) * cell;
    let cover: Vec<f32> = (0..gw * gh)
        .map(|i| {
            let (cx, cy) = (pixel(i % gw), pixel(i / gw));
            let (mut sum, mut all) = (0.0, 0.0);
            let reach = cell * 0.9;
            for y in (cy - reach).floor() as i32..=(cy + reach).ceil() as i32 {
                for x in (cx - reach).floor() as i32..=(cx + reach).ceil() as i32 {
                    let far = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / reach;
                    let weight = (1.0 - far).max(0.0);
                    all += weight;
                    if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
                        sum += weight * solid(x as usize, y as usize);
                    }
                }
            }
            sum / all.max(1e-6)
        })
        .collect();
    let inside = |i: usize| cover[i] > 0.5;

    // A sheet held at the outline and blown up from behind. Its square root is round at the edge, and a ball for
    // a circle.
    let mut sheet = vec![0.0f32; gw * gh];
    for _ in 0..4000 {
        let mut most = 0.0f32;
        for i in 0..gw * gh {
            if inside(i) {
                let around = sheet[i - 1] + sheet[i + 1] + sheet[i - gw] + sheet[i + gw];
                let new = (around + 4.0) / 4.0;
                let step = (new - sheet[i]) * 1.8;
                sheet[i] += step;
                most = most.max(step.abs());
            }
        }
        if most < 1e-3 {
            break;
        }
    }
    let thick = |i: usize| sheet[i].max(0.0).sqrt() * cell * metres * depth;

    let mut part = Part { name: "body".into(), material: "picture".into(), ..Part::default() };
    let mut known: HashMap<(usize, usize, bool), u32> = HashMap::new();
    let mut thickness = Vec::new();
    // A corner of the grid, or the place on one of its edges where the outline crosses.
    let mut vertex = |a: usize, b: usize, front: bool, part: &mut Part| {
        let (a, b) = (a.min(b), a.max(b));
        *known.entry((a, b, front)).or_insert_with(|| {
            let t = if a == b { 0.0 } else { ((0.5 - cover[a]) / (cover[b] - cover[a])).clamp(0.02, 0.98) };
            let x = pixel(a % gw) + t * (pixel(b % gw) - pixel(a % gw));
            let y = pixel(a / gw) + t * (pixel(b / gw) - pixel(a / gw));
            let z = if a == b { thick(a) } else { 0.0 };
            let side = if front { 1.0 } else { -1.0 };
            part.positions.push(to_world(x, y) + vec3(0.0, 0.0, z * side));
            // The front of the picture is the left half of the image, and the back the right.
            let u = (x / w as f32).clamp(0.0, 1.0) * 0.5;
            part.uv.push([if front { u } else { u + 0.5 }, (y / h as f32).clamp(0.0, 1.0)]);
            part.colours.push([255; 4]);
            thickness.push(z);
            part.positions.len() as u32 - 1
        })
    };
    for y in 0..gh - 1 {
        for x in 0..gw - 1 {
            let i = y * gw + x;
            let corners = [i, i + gw, i + gw + 1, i + 1];
            for front in [true, false] {
                let mut ring = Vec::new();
                for c in 0..4 {
                    let (a, b) = (corners[c], corners[(c + 1) % 4]);
                    if inside(a) {
                        ring.push(vertex(a, a, front, &mut part));
                    }
                    if inside(a) != inside(b) {
                        ring.push(vertex(a, b, front, &mut part));
                    }
                }
                for c in 2..ring.len() {
                    let t = [ring[0], ring[c - 1], ring[c]];
                    part.triangles.push(if front { t } else { [t[0], t[2], t[1]] });
                }
            }
        }
    }
    smooth(&mut part, 6);
    part.normals = normals(&part);

    for (name, parent, at) in &spots {
        clay.joints.push(Joint {
            name: name.clone(),
            parent: parent.clone(),
            position: to_world(at[0], at[1]),
        });
    }
    // How thick the body is round each joint says how far that joint reaches.
    let reach: Vec<f32> = spots
        .iter()
        .map(|(_, _, at)| {
            let (x, y) = ((at[0] / cell + 1.0).round() as usize, (at[1] / cell + 1.0).round() as usize);
            thick(y.min(gh - 1) * gw + x.min(gw - 1)).max(cell * metres)
        })
        .collect();
    part.bind = format!("thick {}", reach.iter().map(|r| format!("{r:.4}")).collect::<Vec<_>>().join(" "));
    clay.parts.push(part);
    clay.pictures.push(both_sides(picture, &front_only));
    clay.finishes.push(Finish {
        name: "picture".into(),
        shade: 1,
        flags: CASTS | RECEIVES,
        image: picture.name.clone(),
        tint: [255; 4],
        look: [0.5, 0.35, 0.12, 0.25],
    });
    Ok(clay)
}

pub fn normals(part: &Part) -> Vec<Vec3> {
    // Vertices in one place share their normal, whatever side they are on.
    let mut sum: HashMap<[i32; 3], Vec3> = HashMap::new();
    for t in &part.triangles {
        let [a, b, c] = t.map(|v| part.positions[v as usize]);
        let face = (b - a).cross(c - a);
        for p in [a, b, c] {
            *sum.entry(spot(p)).or_insert(Vec3::ZERO) += face;
        }
    }
    part.positions.iter().map(|&p| sum.get(&spot(p)).map_or(Vec3::Y, |n| n.unit())).collect()
}

/// Vertices in one place are one vertex, whatever side of the picture they belong to.
fn spot(p: Vec3) -> [i32; 3] {
    p.array().map(|v| (v * 1e5).round() as i32)
}

/// Takes the steps of the grid out of the surface: every vertex goes towards the middle of its neighbours and
/// most of the way back, which evens out small bumps and leaves the figure as big as it was.
fn smooth(part: &mut Part, rounds: usize) {
    let mut number: HashMap<[i32; 3], usize> = HashMap::new();
    let same: Vec<usize> = part
        .positions
        .iter()
        .map(|&p| {
            let next = number.len();
            *number.entry(spot(p)).or_insert(next)
        })
        .collect();
    let mut places = vec![Vec3::ZERO; number.len()];
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); number.len()];
    for (&n, &p) in same.iter().zip(&part.positions) {
        places[n] = p;
    }
    // The outline is smoothed along itself, or what is inside it would pull it in here and there.
    let outline: Vec<bool> = places.iter().map(|p| p.z == 0.0).collect();
    for t in &part.triangles {
        for e in 0..3 {
            let (a, b) = (same[t[e] as usize], same[t[(e + 1) % 3] as usize]);
            for (a, b) in [(a, b), (b, a)] {
                if !outline[a] || outline[b] {
                    near[a].push(b);
                }
            }
        }
    }
    for _ in 0..rounds {
        for by in [0.6, -0.62] {
            let before = places.clone();
            for (place, near) in places.iter_mut().zip(&near) {
                let sum = near.iter().fold(Vec3::ZERO, |sum, &n| sum + before[n]);
                *place = place.lerp(sum * (1.0 / near.len().max(1) as f32), by);
            }
        }
    }
    for (p, &n) in part.positions.iter_mut().zip(&same) {
        *p = places[n];
    }
}

/// The picture twice: as it is, and with what belongs only on the front, such as a face, taken off for the back. Colours run out past the
/// outline, so that no edge shows what was behind the drawing.
fn both_sides(picture: &Picture, front_only: &[[f32; 4]]) -> Picture {
    let (w, h) = (picture.width as usize, picture.height as usize);
    let mut front: Vec<Option<[f32; 3]>> = picture
        .pixels
        .chunks_exact(4)
        .map(|p| (p[3] > 200).then(|| [p[0], p[1], p[2]].map(f32::from)))
        .collect();
    spread(&mut front, w, h);
    let mut back = front.clone();
    for &[left, top, right, bottom] in front_only {
        let within = |i: usize| {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            x >= left && x < right && y >= top && y < bottom
        };
        let hidden: Vec<usize> = (0..w * h).filter(|&i| within(i)).collect();
        // Starts from the edge of the face and settles to a smooth blend of it.
        let edge = hidden.iter().filter(|&&i| i % w == left as usize || i / w == top as usize);
        let (sum, count) = edge.fold(([0.0; 3], 0.0), |(s, n), &i| {
            let c = front[i].unwrap();
            ([s[0] + c[0], s[1] + c[1], s[2] + c[2]], n + 1.0)
        });
        for &i in &hidden {
            back[i] = Some(sum.map(|v| v / f32::max(count, 1.0)));
        }
        for _ in 0..600 {
            for &i in &hidden {
                if i % w == 0 || i % w == w - 1 || i / w == 0 || i / w == h - 1 {
                    continue;
                }
                let near = [i - 1, i + 1, i - w, i + w].map(|n| back[n].unwrap());
                back[i] = Some(std::array::from_fn(|c| near.iter().map(|n| n[c]).sum::<f32>() / 4.0));
            }
        }
    }
    let mut pixels = Vec::with_capacity(w * h * 8);
    for y in 0..h {
        for side in [&front, &back] {
            for colour in &side[y * w..(y + 1) * w] {
                pixels.extend(colour.unwrap_or([255.0; 3]).map(|v| v.round() as u8));
                pixels.push(255);
            }
        }
    }
    Picture { name: picture.name.clone(), repeats: false, width: w as u32 * 2, height: h as u32, pixels }
}

/// Fills what is empty from what is next to it, one ring at a time.
fn spread(colours: &mut [Option<[f32; 3]>], w: usize, h: usize) {
    let mut edge: Vec<usize> = (0..w * h).filter(|&i| colours[i].is_some()).collect();
    while !edge.is_empty() {
        let mut next = Vec::new();
        for i in edge {
            let (x, y) = (i % w, i / w);
            let near = [
                (x > 0, i.wrapping_sub(1)),
                (x + 1 < w, i + 1),
                (y > 0, i.wrapping_sub(w)),
                (y + 1 < h, i + w),
            ];
            for (there, n) in near {
                if there && colours[n].is_none() {
                    colours[n] = colours[i];
                    next.push(n);
                }
            }
        }
        edge = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disc() -> Picture {
        let pixels = (0..100 * 100)
            .flat_map(|i| {
                let (x, y) = ((i % 100) as f32 - 49.5, (i / 100) as f32 - 49.5);
                [200, 100, 50, if x * x + y * y < 40.0 * 40.0 { 255 } else { 0 }]
            })
            .collect();
        Picture { name: "disc".into(), repeats: false, width: 100, height: 100, pixels }
    }

    #[test]
    fn a_circle_becomes_a_ball_with_no_holes() {
        let clay = puff(&disc(), "height 1\ndepth 1\njoint hips - 50 50\n").unwrap();
        let part = &clay.parts[0];
        let deepest = part.positions.iter().map(|p| p.z).fold(0.0, f32::max);
        assert!((deepest - 0.5).abs() < 0.02, "{deepest}");
        let key = |v: u32| spot(part.positions[v as usize]);
        let mut sides: HashMap<_, i32> = HashMap::new();
        for t in &part.triangles {
            for e in 0..3 {
                let (a, b) = (key(t[e]), key(t[(e + 1) % 3]));
                *sides.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
        }
        assert!(sides.values().all(|&n| n == 0), "every edge has a triangle on both sides");
        for (p, n) in part.positions.iter().zip(&part.normals) {
            assert!(n.dot(*p - vec3(0.0, 0.5, 0.0)) > 0.0, "faces outwards");
        }
    }

    #[test]
    fn a_line_that_makes_no_sense_is_named() {
        let trouble = puff(&disc(), "height 1\njoint hips - 50\n").err().unwrap();
        assert!(trouble.contains("line 2"));
    }
}
