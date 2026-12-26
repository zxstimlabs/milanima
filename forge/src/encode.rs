//! Writes a `.mila` file, as docs/FORMAT.md describes it. `core/src/file.rs` is the reader.

use milanima::clip::{Channel, Clip};
use milanima::file::{Light, Look, Material, Mesh, Model, Node, View, MAGIC, NO_IMAGE, NO_NODE, VERSION};
use std::collections::HashMap;
use std::io::Write;

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn raw(&mut self, data: &[u8]) {
        self.0.extend_from_slice(data);
    }
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.raw(&v.to_le_bytes());
    }
    fn floats(&mut self, values: &[f32]) {
        for v in values {
            self.raw(&v.to_le_bytes());
        }
    }
    fn text(&mut self, text: &str) {
        self.u8(text.len().try_into().expect("a name is at most 255 bytes"));
        self.raw(text.as_bytes());
    }
    fn varint(&mut self, mut v: u32) {
        while v > 127 {
            self.u8(v as u8 & 127 | 128);
            v >>= 7;
        }
        self.u8(v as u8);
    }
    fn plane16(&mut self, values: impl Iterator<Item = u16>) {
        let mut before = 0u16;
        let steps: Vec<u16> = values
            .map(|v| {
                let step = v.wrapping_sub(before) as i16;
                before = v;
                ((step << 1) ^ (step >> 15)) as u16
            })
            .collect();
        self.0.extend(steps.iter().map(|s| *s as u8));
        self.0.extend(steps.iter().map(|s| (s >> 8) as u8));
    }
    fn plane8(&mut self, values: impl Iterator<Item = u8>) {
        let mut before = 0u8;
        for v in values {
            self.u8(v.wrapping_sub(before));
            before = v;
        }
    }
}

/// How finely positions are kept, in metres.
const STEP: f32 = 0.0002;

pub fn encode(model: &Model) -> Vec<u8> {
    let mut chunks: Vec<(&[u8; 4], Out)> = Vec::new();
    let mut chunk = |tag, wanted: bool, fill: &dyn Fn(&mut Out)| {
        if wanted {
            let mut out = Out::default();
            fill(&mut out);
            chunks.push((tag, out));
        }
    };
    chunk(b"HEAD", true, &|o| {
        o.text(&model.name);
        o.floats(&model.low.array());
        o.floats(&model.high.array());
    });
    chunk(b"NODE", true, &|o| {
        o.u16(model.nodes.len() as u16);
        model.nodes.iter().for_each(|n| node(o, n));
    });
    chunk(b"IMAG", !model.images.is_empty(), &|o| {
        o.u8(model.images.len() as u8);
        for image in &model.images {
            o.text(&image.name);
            o.u8(image.kind);
            o.u8(image.repeats.into());
            o.raw(&(image.data.len() as u32).to_le_bytes());
            o.raw(&image.data);
        }
    });
    chunk(b"MATL", true, &|o| {
        o.u8(model.materials.len() as u8);
        model.materials.iter().for_each(|m| material(o, m));
    });
    chunk(b"MESH", true, &|o| {
        o.u16(model.meshes.len() as u16);
        model.meshes.iter().for_each(|m| mesh(o, &in_drawing_order(m)));
    });
    chunk(b"CLIP", !model.clips.is_empty(), &|o| {
        o.u8(model.clips.len() as u8);
        model.clips.iter().for_each(|c| clip(o, c));
    });
    chunk(b"LOOK", !model.looks.is_empty(), &|o| {
        o.u8(model.looks.len() as u8);
        model.looks.iter().for_each(|l| look(o, l));
    });
    chunk(b"LITE", model.light.is_some(), &|o| light(o, model.light.as_ref().unwrap()));
    chunk(b"VIEW", !model.views.is_empty(), &|o| {
        o.u8(model.views.len() as u8);
        model.views.iter().for_each(|v| view(o, v));
    });

    let mut file = Out::default();
    file.raw(MAGIC);
    file.u16(VERSION);
    file.u16(chunks.len() as u16);
    for (tag, data) in chunks {
        file.raw(tag);
        file.raw(&(data.0.len() as u32).to_le_bytes());
        file.raw(&data.0);
    }
    file.0
}

/// The file as it is stored: gzipped, with no date in it, so that the same input gives the same bytes.
pub fn pack(data: &[u8]) -> Vec<u8> {
    let mut zip = flate2::GzBuilder::new().write(Vec::new(), flate2::Compression::best());
    zip.write_all(data).and_then(|()| zip.finish()).expect("writing to memory")
}

/// How many gzipped bytes each chunk takes by itself, to see where a file's weight is.
pub fn sizes(data: &[u8]) -> Vec<(String, usize)> {
    let mut at = 8;
    let mut found = Vec::new();
    while at + 8 <= data.len() {
        let length = u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
        let tag = String::from_utf8_lossy(&data[at..at + 4]).into_owned();
        found.push((tag, pack(&data[at + 8..at + 8 + length]).len()));
        at += 8 + length;
    }
    found
}

fn node(o: &mut Out, n: &Node) {
    o.text(&n.name);
    o.u16(n.parent.unwrap_or(NO_NODE));
    o.floats(&n.rest.position.array());
    let q = n.rest.rotation;
    o.floats(&[q.x, q.y, q.z, q.w]);
    o.floats(&n.rest.scale.array());
}

fn material(o: &mut Out, m: &Material) {
    o.text(&m.name);
    o.u8(m.shade as u8);
    o.u8(m.flags);
    o.u8(m.image.unwrap_or(NO_IMAGE));
    o.u8(m.light_image.unwrap_or(NO_IMAGE));
    o.raw(&m.tint);
    o.raw(&[m.soft, m.gloss, m.shine, m.rim].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
    o.floats(&[m.light_scale]);
}

fn mesh(o: &mut Out, m: &Mesh) {
    let count = m.positions.len();
    assert!(count <= 0x10000, "{} has {count} vertices; a mesh can have at most 65536", m.name);
    o.text(&m.name);
    o.u16(m.node);
    o.u8(m.material);
    let has = [
        !m.normals.is_empty(),
        !m.uv.is_empty(),
        !m.light_uv.is_empty(),
        !m.colours.is_empty(),
        !m.joints.is_empty(),
    ];
    o.u8(has.iter().enumerate().map(|(i, &h)| u8::from(h) << i).sum());
    o.varint(count as u32);
    o.varint(m.indices.len() as u32);

    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &m.positions {
        for i in 0..3 {
            low[i] = low[i].min(p[i]);
            high[i] = high[i].max(p[i]);
        }
    }
    let widest = (0..3).map(|i| high[i] - low[i]).fold(0.0, f32::max);
    let step = STEP.max(widest / 65000.0);
    o.floats(&low);
    o.floats(&[step]);
    for i in 0..3 {
        o.plane16(m.positions.iter().map(|p| ((p[i] - low[i]) / step).round() as u16));
    }
    if has[0] {
        let folded: Vec<[i8; 2]> = m.normals.iter().map(|n| fold(*n)).collect();
        o.plane8(folded.iter().map(|n| n[0] as u8));
        o.plane8(folded.iter().map(|n| n[1] as u8));
    }
    for uv in [&m.uv, &m.light_uv].into_iter().filter(|uv| !uv.is_empty()) {
        places(o, uv);
    }
    if has[3] {
        for i in 0..3 {
            o.plane8(m.colours.iter().map(|c| c[i]));
        }
    }
    if has[4] {
        for i in 0..4 {
            m.joints.iter().for_each(|j| o.u8(j[i]));
        }
        for i in 1..4 {
            m.weights.iter().for_each(|w| o.u8(w[i]));
        }
    }
    // An index is written as how far it is below the highest seen so far, which is 0 for a new vertex.
    let mut top = 0;
    for &index in &m.indices {
        let below = top - u32::from(index);
        o.varint(below);
        top += u32::from(below == 0);
    }
    o.u8(m.shapes.len() as u8);
    for shape in &m.shapes {
        o.text(&shape.name);
        o.varint(shape.index.len() as u32);
        let furthest = shape.offset.iter().flat_map(|v| v.array()).fold(0.0f32, |a, v| a.max(v.abs()));
        let step = (furthest / 32000.0).max(1e-5);
        o.floats(&[step]);
        let mut before = 0;
        for &index in &shape.index {
            o.varint(index - before);
            before = index;
        }
        for i in 0..3 {
            o.plane16(shape.offset.iter().map(|v| (v.array()[i] / step).round() as i16 as u16));
        }
    }
}

fn places(o: &mut Out, uv: &[[f32; 2]]) {
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in uv {
        for i in 0..2 {
            low[i] = low[i].min(p[i]);
            high[i] = high[i].max(p[i]);
        }
    }
    let size = [0, 1].map(|i| (high[i] - low[i]).max(1e-6));
    o.floats(&low);
    o.floats(&size);
    for i in 0..2 {
        o.plane16(uv.iter().map(|p| ((p[i] - low[i]) / size[i] * 4095.0).round() as u16));
    }
}

/// A direction as two bytes: the sphere pressed flat onto a square.
fn fold(n: [i8; 4]) -> [i8; 2] {
    let v = [n[0], n[1], n[2]].map(f32::from);
    let sum = v.iter().map(|v| v.abs()).sum::<f32>().max(1.0);
    let (x, y) = (v[0] / sum, v[1] / sum);
    let (x, y) = if v[2] < 0.0 { ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y)) } else { (x, y) };
    [(x * 127.0).round() as i8, (y * 127.0).round() as i8]
}

fn clip(o: &mut Out, c: &Clip) {
    o.text(&c.name);
    o.floats(&[c.seconds, c.fps]);
    o.u8(c.role as u8);
    o.u8(c.flags);
    o.floats(&[c.fade_in, c.fade_out, c.every[0], c.every[1], c.still]);
    o.u16(c.curves.len() as u16);
    for curve in &c.curves {
        o.u16(curve.target);
        o.u8(curve.channel as u8);
        o.varint(curve.frames.len() as u32);
        let mut before = 0.0;
        for &frame in &curve.frames {
            o.varint((frame - before) as u32);
            before = frame;
        }
        let width = curve.channel.width();
        if curve.channel == Channel::Rotation {
            let parts: Vec<[u16; 3]> = curve.values.chunks_exact(4).map(smallest_three).collect();
            for i in 0..3 {
                o.plane16(parts.iter().map(|p| p[i]));
            }
        } else {
            let furthest = curve.values.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            let step = (furthest / 32000.0).max(1e-6);
            o.floats(&[step]);
            for i in 0..width {
                o.plane16(
                    curve.values.iter().skip(i).step_by(width).map(|v| (v / step).round() as i16 as u16),
                );
            }
        }
    }
}

/// A turn as three 16-bit numbers: the largest part is left out, and which it was goes on top.
fn smallest_three(q: &[f32]) -> [u16; 3] {
    let largest = (0..4).max_by(|&a, &b| q[a].abs().total_cmp(&q[b].abs())).unwrap();
    let sign = if q[largest] < 0.0 { -1.0 } else { 1.0 };
    let mut out = [0; 3];
    for (slot, i) in (0..4).filter(|&i| i != largest).enumerate() {
        let part = (q[i] * sign * std::f32::consts::SQRT_2 + 1.0) / 2.0;
        out[slot] = (part.clamp(0.0, 1.0) * 32767.0).round() as u16;
    }
    out[0] |= (largest as u16 & 1) << 15;
    out[1] |= (largest as u16 >> 1) << 15;
    out
}

fn look(o: &mut Out, l: &Look) {
    o.u16(l.node);
    o.u8(l.kind as u8);
    o.floats(&[l.across, l.up, l.seconds]);
}

fn light(o: &mut Out, l: &Light) {
    o.floats(&l.towards.array());
    o.floats(&l.key.array());
    o.floats(l.around.as_flattened());
    o.floats(&l.background.array());
    o.floats(&[l.shadow]);
}

fn view(o: &mut Out, v: &View) {
    o.text(&v.name);
    o.floats(&v.eye.array());
    o.floats(&v.target.array());
    o.floats(&[v.angle, v.keep[0], v.keep[1]]);
}

/// The same mesh with its triangles sorted so that neighbours follow each other, and its vertices in the order
/// they are first used: both make for smaller steps, and so for a smaller file.
fn in_drawing_order(m: &Mesh) -> Mesh {
    let triangles: Vec<[u16; 3]> = m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
    let mut touching: HashMap<u16, Vec<usize>> = HashMap::new();
    for (t, triangle) in triangles.iter().enumerate() {
        for &v in triangle {
            touching.entry(v).or_default().push(t);
        }
    }
    let mut done = vec![false; triangles.len()];
    let mut recent: Vec<u16> = Vec::new();
    let mut order = Vec::with_capacity(triangles.len());
    let mut first = 0;
    while order.len() < triangles.len() {
        // Of the triangles that touch a recent vertex, the one that shares the most and the latest.
        let mut best = None;
        for v in recent.iter().rev().take(12) {
            for &t in touching[v].iter().filter(|&&t| !done[t]) {
                let score: usize = triangles[t]
                    .iter()
                    .filter_map(|w| recent.iter().rev().position(|r| r == w))
                    .map(|age| 64 - age.min(48))
                    .sum();
                if best.is_none_or(|(s, _)| score > s) {
                    best = Some((score, t));
                }
            }
        }
        let t = best.map(|(_, t)| t).unwrap_or_else(|| {
            while done[first] {
                first += 1;
            }
            first
        });
        done[t] = true;
        order.push(t);
        for v in triangles[t] {
            recent.retain(|r| *r != v);
            recent.push(v);
        }
        if recent.len() > 32 {
            recent.drain(..recent.len() - 32);
        }
    }
    let mut place = vec![u32::MAX; m.positions.len()];
    let mut keep = Vec::new();
    let mut indices = Vec::with_capacity(m.indices.len());
    for v in order.iter().flat_map(|&t| triangles[t]) {
        let new = &mut place[v as usize];
        if *new == u32::MAX {
            *new = keep.len() as u32;
            keep.push(v as usize);
        }
        indices.push(*new as u16);
    }
    fn pick<T: Copy>(list: &[T], keep: &[usize]) -> Vec<T> {
        if list.is_empty() {
            Vec::new()
        } else {
            keep.iter().map(|&i| list[i]).collect()
        }
    }
    let mut out = m.clone();
    out.positions = pick(&m.positions, &keep);
    out.normals = pick(&m.normals, &keep);
    out.uv = pick(&m.uv, &keep);
    out.light_uv = pick(&m.light_uv, &keep);
    out.colours = pick(&m.colours, &keep);
    out.joints = pick(&m.joints, &keep);
    out.weights = pick(&m.weights, &keep);
    out.indices = indices;
    for shape in &mut out.shapes {
        let mut moved: Vec<_> = shape
            .index
            .iter()
            .zip(&shape.offset)
            .filter(|(&i, _)| place[i as usize] != u32::MAX)
            .map(|(&i, &by)| (place[i as usize], by))
            .collect();
        moved.sort_by_key(|(i, _)| *i);
        (shape.index, shape.offset) = moved.into_iter().unzip();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clay::Picture;
    use crate::make::{make, Options};
    use crate::puff::puff;

    /// A ball with a spine, made the way a real figure is.
    fn ball() -> Model {
        let size = 96u32;
        let inside = |i: u32| ((i % size) as f32 - 48.0).hypot((i / size) as f32 - 48.0) < 40.0;
        let pixels = (0..size * size).flat_map(|i| [200, 80, 60, if inside(i) { 255 } else { 0 }]).collect();
        let picture = Picture { name: "ball".into(), repeats: false, width: size, height: size, pixels };
        let places = "name Ball\nheight 1\nmoves idle nod\nlooks head turn 0.3 0.2 0.2
            joint hips - 48 76\njoint chest hips 48 56\njoint neck chest 48 40\njoint head neck 48 34\njoint crown head 48 14";
        make(puff(&picture, places).unwrap(), &Options { quick: true }).unwrap()
    }

    #[test]
    fn what_is_written_can_be_read_back() {
        let made = ball();
        let read = Model::read(&encode(&made)).unwrap();
        assert_eq!(
            (&read.name, read.nodes.len(), read.looks.len()),
            (&made.name, made.nodes.len(), made.looks.len())
        );
        let names = |m: &Model| m.clips.iter().map(|c| (c.name.clone(), c.curves.len())).collect::<Vec<_>>();
        assert_eq!(names(&read), names(&made));
        for (a, b) in read.meshes.iter().zip(&made.meshes) {
            assert_eq!((a.positions.len(), a.indices.len()), (b.positions.len(), b.indices.len()));
            // Vertices change places, so the triangles are compared by where their middles are.
            let middles = |m: &Mesh| {
                let middle = |t: &[u16]| {
                    [0, 1, 2].map(|k| t.iter().map(|&i| m.positions[i as usize][k]).sum::<f32>() / 3.0)
                };
                let mut all: Vec<[f32; 3]> = m.indices.chunks_exact(3).map(middle).collect();
                all.sort_by(|a, b| {
                    a.map(|v| (v * 500.0).round()).partial_cmp(&b.map(|v| (v * 500.0).round())).unwrap()
                });
                all.iter()
                    .fold([0.0f32; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]])
                    .map(|v| v / all.len() as f32)
            };
            middles(a).iter().zip(middles(b)).for_each(|(a, b)| assert!((a - b).abs() < STEP));
        }
        // Once rounded, a file stays as it is.
        let again = Model::read(&encode(&read)).unwrap();
        assert_eq!(again.clips.len(), read.clips.len());
        assert_eq!(again.low, read.low);
    }

    #[test]
    fn a_broken_file_is_refused_and_never_stops_the_player() {
        let data = encode(&ball());
        for length in (0..data.len()).step_by(data.len() / 400) {
            assert!(Model::read(&data[..length]).is_err(), "cut off after {length} bytes");
        }
        // A changed byte may go unnoticed, but it must not lead outside the file or the lists.
        let mut chance = 1u32;
        for _ in 0..3000 {
            let mut broken = data.clone();
            for _ in 0..3 {
                chance = chance.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = chance as usize % broken.len();
                broken[at] ^= (chance >> 24) as u8 | 1;
            }
            let _ = Model::read(&broken);
        }
    }
}
