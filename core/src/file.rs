//! The `.mila` file, as docs/FORMAT.md describes it. `forge/src/encode.rs` is the writer.

use crate::clip::{Channel, Clip, Curve, Role};
use crate::math::{vec3, Pose, Quat, Vec3};
use crate::read::{Bytes, Result};

pub const MAGIC: &[u8; 4] = b"MILA";
pub const VERSION: u16 = 1;
/// "No parent", where a node number is expected.
pub const NO_NODE: u16 = 0xFFFF;
/// "No image", where an image number is expected.
pub const NO_IMAGE: u8 = 0xFF;

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub parent: Option<u16>,
    pub rest: Pose,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub name: String,
    /// 1 is WebP, 2 is PNG.
    pub kind: u8,
    pub repeats: bool,
    pub data: Vec<u8>,
}

/// How a surface takes light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Shade {
    /// Its own colour, whatever the light.
    Flat = 0,
    /// Lit as it moves.
    Lit = 1,
    /// Its light was worked out beforehand and is in an image.
    Baked = 2,
}

pub const TWO_SIDED: u8 = 1;
pub const BLENDED: u8 = 2;
pub const CASTS: u8 = 4;
pub const RECEIVES: u8 = 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    pub shade: Shade,
    pub flags: u8,
    pub image: Option<u8>,
    pub light_image: Option<u8>,
    /// sRGB, and how solid it is.
    pub tint: [u8; 4],
    /// How far light wraps round into the shade, as it does on skin and cloth.
    pub soft: f32,
    /// How small and sharp a highlight is.
    pub gloss: f32,
    /// How strong a highlight is.
    pub shine: f32,
    /// How bright the edges are against the light behind.
    pub rim: f32,
    /// What white in the light image stands for.
    pub light_scale: f32,
}

/// A morph target: how far some vertices move when it is fully on.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub name: String,
    pub index: Vec<u32>,
    pub offset: Vec<Vec3>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub name: String,
    pub node: u16,
    pub material: u8,
    pub positions: Vec<[f32; 3]>,
    /// Out of 127. Empty if it has none, like every list below.
    pub normals: Vec<[i8; 4]>,
    pub uv: Vec<[f32; 2]>,
    pub light_uv: Vec<[f32; 2]>,
    pub colours: Vec<[u8; 4]>,
    /// Node numbers.
    pub joints: Vec<[u8; 4]>,
    /// Out of 255, adding up to 255.
    pub weights: Vec<[u8; 4]>,
    pub indices: Vec<u16>,
    pub shapes: Vec<Shape>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookKind {
    /// The node turns towards the pointer, by up to so many radians.
    Turn,
    /// It slides, by up to so many metres.
    Slide,
    /// It slides sideways: by `across` metres to look all the way left, and by `up` metres to look right.
    Shift,
}

/// A node that follows the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub node: u16,
    pub kind: LookKind,
    pub across: f32,
    pub up: f32,
    /// How long it takes to catch up.
    pub seconds: f32,
}

/// The light of a place, for the figures that stand in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub towards: Vec3,
    pub key: Vec3,
    /// Light from everywhere, as nine spherical harmonics, ready to use on a matte surface.
    pub around: [[f32; 3]; 9],
    pub background: Vec3,
    /// How much of the baked light a figure's shadow takes away.
    pub shadow: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub name: String,
    pub eye: Vec3,
    pub target: Vec3,
    /// The angle from the bottom of the picture to the top, in radians.
    pub angle: f32,
    /// Half the width and height round the target that stay in the picture, whatever its proportions.
    pub keep: [f32; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub name: String,
    pub low: Vec3,
    pub high: Vec3,
    pub nodes: Vec<Node>,
    pub images: Vec<Image>,
    pub materials: Vec<Material>,
    pub meshes: Vec<Mesh>,
    pub clips: Vec<Clip>,
    pub looks: Vec<Look>,
    pub light: Option<Light>,
    pub views: Vec<View>,
    /// The names of all the shapes, each once.
    pub shapes: Vec<String>,
}

impl Model {
    /// Reads a file that has been unzipped.
    pub fn read(data: &[u8]) -> Result<Model> {
        let mut bytes = Bytes::new(data);
        if bytes.take(4) != Ok(MAGIC) {
            return Err("this is not a .mila file");
        }
        if bytes.u16()? != VERSION {
            return Err("this .mila file has a version the player does not know");
        }
        let mut model = Model::default();
        for _ in 0..bytes.u16()? {
            let tag = bytes.take(4)?;
            let length = bytes.u32()? as usize;
            let mut chunk = Bytes::new(bytes.take(length)?);
            match tag {
                b"HEAD" => model.head(&mut chunk)?,
                b"NODE" => model.nodes(&mut chunk)?,
                b"IMAG" => model.images(&mut chunk)?,
                b"MATL" => model.materials(&mut chunk)?,
                b"MESH" => model.meshes(&mut chunk)?,
                b"CLIP" => model.clips(&mut chunk)?,
                b"LOOK" => model.looks(&mut chunk)?,
                b"LITE" => model.light(&mut chunk)?,
                b"VIEW" => model.views(&mut chunk)?,
                // A chunk whose tag starts with a small letter is one a player may leave out.
                [b'a'..=b'z', ..] => {}
                _ => return Err("this .mila file needs a newer player"),
            }
        }
        Ok(model)
    }

    pub fn node(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.name == name)
    }

    fn head(&mut self, b: &mut Bytes) -> Result<()> {
        self.name = b.text()?;
        self.low = b.floats::<3>()?.into();
        self.high = b.floats::<3>()?.into();
        Ok(())
    }

    fn nodes(&mut self, b: &mut Bytes) -> Result<()> {
        for i in 0..b.u16()? {
            let name = b.text()?;
            let parent = match b.u16()? {
                NO_NODE => None,
                parent if parent < i => Some(parent),
                _ => return Err("a node comes before its parent"),
            };
            let position = b.floats::<3>()?.into();
            let [x, y, z, w] = b.floats::<4>()?;
            let scale = b.floats::<3>()?.into();
            let rest = Pose { position, rotation: Quat::new(x, y, z, w).unit(), scale };
            self.nodes.push(Node { name, parent, rest });
        }
        Ok(())
    }

    fn images(&mut self, b: &mut Bytes) -> Result<()> {
        for _ in 0..b.u8()? {
            let name = b.text()?;
            let kind = b.u8()?;
            let repeats = b.u8()? != 0;
            let length = b.u32()? as usize;
            self.images.push(Image { name, kind, repeats, data: b.take(length)?.to_vec() });
        }
        Ok(())
    }

    fn image(&self, number: u8) -> Result<Option<u8>> {
        match number {
            NO_IMAGE => Ok(None),
            i if (i as usize) < self.images.len() => Ok(Some(i)),
            _ => Err("a material uses an image the file does not have"),
        }
    }

    fn materials(&mut self, b: &mut Bytes) -> Result<()> {
        for _ in 0..b.u8()? {
            let name = b.text()?;
            let shade = match b.u8()? {
                0 => Shade::Flat,
                1 => Shade::Lit,
                2 => Shade::Baked,
                _ => return Err("a material takes light in a way the player does not know"),
            };
            let flags = b.u8()?;
            let image = b.u8()?;
            let light_image = b.u8()?;
            let mut four = [[0; 4]; 2];
            for part in &mut four {
                part.copy_from_slice(b.take(4)?);
            }
            let [tint, finish] = four;
            let [soft, gloss, shine, rim] = finish.map(|v| f32::from(v) / 255.0);
            self.materials.push(Material {
                name,
                shade,
                flags,
                image: self.image(image)?,
                light_image: self.image(light_image)?,
                tint,
                soft,
                gloss,
                shine,
                rim,
                light_scale: b.f32()?,
            });
        }
        Ok(())
    }

    fn meshes(&mut self, b: &mut Bytes) -> Result<()> {
        for _ in 0..b.u16()? {
            let mesh = self.mesh(b)?;
            self.meshes.push(mesh);
        }
        Ok(())
    }

    fn mesh(&mut self, b: &mut Bytes) -> Result<Mesh> {
        let name = b.text()?;
        let node = b.u16()?;
        let material = b.u8()?;
        if node as usize >= self.nodes.len() || material as usize >= self.materials.len() {
            return Err("a mesh uses a node or a material the file does not have");
        }
        let has = b.u8()?;
        let count = b.count(6)?;
        if count > 0x10000 {
            return Err("a mesh has too many vertices");
        }
        let index_count = b.count(1)?;

        let low: Vec3 = b.floats::<3>()?.into();
        let step = b.f32()?;
        let (x, y, z) = (b.plane16(count)?, b.plane16(count)?, b.plane16(count)?);
        let positions =
            (0..count).map(|i| (low + vec3(x[i].into(), y[i].into(), z[i].into()) * step).array()).collect();

        let mut normals = Vec::new();
        if has & 1 != 0 {
            let (u, v) = (b.plane8(count)?, b.plane8(count)?);
            normals = u.iter().zip(&v).map(|(&u, &v)| unfold(u as i8, v as i8)).collect();
        }
        let uv = if has & 2 != 0 { places(b, count)? } else { Vec::new() };
        let light_uv = if has & 4 != 0 { places(b, count)? } else { Vec::new() };
        let mut colours = Vec::new();
        if has & 8 != 0 {
            let (r, g, bl) = (b.plane8(count)?, b.plane8(count)?, b.plane8(count)?);
            colours = (0..count).map(|i| [r[i], g[i], bl[i], 255]).collect();
        }
        let (mut joints, mut weights) = (Vec::new(), Vec::new());
        if has & 16 != 0 {
            let columns = [b.take(count)?, b.take(count)?, b.take(count)?, b.take(count)?];
            let lesser = [b.take(count)?, b.take(count)?, b.take(count)?];
            for i in 0..count {
                let joint = columns.map(|column| column[i]);
                if joint.iter().any(|&j| j as usize >= self.nodes.len()) {
                    return Err("a mesh hangs on a node the file does not have");
                }
                let [b, c, d] = lesser.map(|column| column[i]);
                // The first weight is the largest and is what the others leave over.
                joints.push(joint);
                weights.push([255u8.saturating_sub(b).saturating_sub(c).saturating_sub(d), b, c, d]);
            }
        }

        let mut top = 0u32;
        let mut indices = Vec::with_capacity(index_count);
        for _ in 0..index_count {
            let below = b.varint()?;
            if below > top || top - below >= count as u32 {
                return Err("a triangle uses a vertex its mesh does not have");
            }
            let index = top - below;
            top += u32::from(below == 0);
            indices.push(index as u16);
        }

        let mut shapes = Vec::new();
        for _ in 0..b.u8()? {
            let name = b.text()?;
            let moved = b.count(7)?;
            let step = b.f32()?;
            let mut at = 0u32;
            let mut index = Vec::with_capacity(moved);
            for _ in 0..moved {
                at = at.saturating_add(b.varint()?);
                if at as usize >= count {
                    return Err("a shape moves a vertex its mesh does not have");
                }
                index.push(at);
            }
            let (x, y, z) = (b.plane16(moved)?, b.plane16(moved)?, b.plane16(moved)?);
            let signed = |v: u16| f32::from(v as i16);
            let offset = (0..moved).map(|i| vec3(signed(x[i]), signed(y[i]), signed(z[i])) * step).collect();
            if !self.shapes.contains(&name) {
                self.shapes.push(name.clone());
            }
            shapes.push(Shape { name, index, offset });
        }
        Ok(Mesh {
            name,
            node,
            material,
            positions,
            normals,
            uv,
            light_uv,
            colours,
            joints,
            weights,
            indices,
            shapes,
        })
    }

    fn clips(&mut self, b: &mut Bytes) -> Result<()> {
        for _ in 0..b.u8()? {
            let name = b.text()?;
            let [seconds, fps] = b.floats()?;
            if seconds <= 0.0 || fps <= 0.0 {
                return Err("a clip has no length");
            }
            let role = match b.u8()? {
                0 => Role::Base,
                1 => Role::Gesture,
                2 => Role::Ambient,
                _ => return Err("a clip has a role the player does not know"),
            };
            let flags = b.u8()?;
            let [fade_in, fade_out, least, most, still] = b.floats()?;
            let mut curves = Vec::new();
            for _ in 0..b.u16()? {
                curves.push(self.curve(b)?);
            }
            self.clips.push(Clip {
                name,
                seconds,
                fps,
                role,
                flags,
                fade_in,
                fade_out,
                every: [least, most],
                still,
                curves,
            });
        }
        Ok(())
    }

    fn curve(&self, b: &mut Bytes) -> Result<Curve> {
        let target = b.u16()?;
        let channel = match b.u8()? {
            0 => Channel::Rotation,
            1 => Channel::Position,
            2 => Channel::Scale,
            3 => Channel::Shape,
            _ => return Err("a clip moves something the player does not know"),
        };
        let limit = if channel == Channel::Shape { self.shapes.len() } else { self.nodes.len() };
        if target as usize >= limit {
            return Err("a clip moves something the file does not have");
        }
        let count = b.count(3)?;
        if count == 0 {
            return Err("a curve has no keys");
        }
        let mut frames = Vec::with_capacity(count);
        let mut at = 0u32;
        for key in 0..count {
            let step = b.varint()?;
            if key > 0 && step == 0 {
                return Err("two keys of a curve are on the same frame");
            }
            at = at.saturating_add(step);
            frames.push(at as f32);
        }
        let mut values = Vec::with_capacity(count * channel.width());
        if channel == Channel::Rotation {
            let (x, y, z) = (b.plane16(count)?, b.plane16(count)?, b.plane16(count)?);
            for i in 0..count {
                let q = whole_turn([x[i], y[i], z[i]]);
                values.extend([q.x, q.y, q.z, q.w]);
            }
        } else {
            let step = b.f32()?;
            let columns = (0..channel.width()).map(|_| b.plane16(count)).collect::<Result<Vec<_>>>()?;
            for i in 0..count {
                values.extend(columns.iter().map(|column| f32::from(column[i] as i16) * step));
            }
        }
        Ok(Curve::new(target, channel, frames, values))
    }

    fn looks(&mut self, b: &mut Bytes) -> Result<()> {
        for _ in 0..b.u8()? {
            let node = b.u16()?;
            if node as usize >= self.nodes.len() {
                return Err("the pointer moves a node the file does not have");
            }
            let kind = match b.u8()? {
                0 => LookKind::Turn,
                1 => LookKind::Slide,
                2 => LookKind::Shift,
                _ => return Err("a node looks in a way the player does not know"),
            };
            let [across, up, seconds] = b.floats()?;
            self.looks.push(Look { node, kind, across, up, seconds });
        }
        Ok(())
    }

    fn light(&mut self, b: &mut Bytes) -> Result<()> {
        let towards = b.floats::<3>()?.into();
        let key = b.floats::<3>()?.into();
        let mut around = [[0.0; 3]; 9];
        for colour in &mut around {
            *colour = b.floats()?;
        }
        let background = b.floats::<3>()?.into();
        self.light = Some(Light { towards, key, around, background, shadow: b.f32()? });
        Ok(())
    }

    fn views(&mut self, b: &mut Bytes) -> Result<()> {
        for _ in 0..b.u8()? {
            self.views.push(View {
                name: b.text()?,
                eye: b.floats::<3>()?.into(),
                target: b.floats::<3>()?.into(),
                angle: b.f32()?,
                keep: b.floats()?,
            });
        }
        Ok(())
    }
}

/// Places in an image, as 12-bit steps across the part of it the mesh uses.
fn places(b: &mut Bytes, count: usize) -> Result<Vec<[f32; 2]>> {
    let [left, top, width, height] = b.floats()?;
    let (u, v) = (b.plane16(count)?, b.plane16(count)?);
    let at = |i: usize| [left + f32::from(u[i]) / 4095.0 * width, top + f32::from(v[i]) / 4095.0 * height];
    Ok((0..count).map(at).collect())
}

/// A direction from the two bytes it was folded into: a sphere pressed flat onto a square.
fn unfold(u: i8, v: i8) -> [i8; 4] {
    let (x, y) = (f32::from(u) / 127.0, f32::from(v) / 127.0);
    let z = 1.0 - x.abs() - y.abs();
    let under = (-z).max(0.0);
    let n = vec3(x - under.copysign(x), y - under.copysign(y), z).unit() * 127.0;
    [n.x.round() as i8, n.y.round() as i8, n.z.round() as i8, 0]
}

/// The first three parts of a turn are written; the largest is left out, and which it was is in the top bits.
fn whole_turn(parts: [u16; 3]) -> Quat {
    let left_out = (parts[0] >> 15 | parts[1] >> 15 << 1) as usize;
    let [a, b, c] =
        parts.map(|part| (f32::from(part & 0x7FFF) / 32767.0 * 2.0 - 1.0) * std::f32::consts::FRAC_1_SQRT_2);
    let d = (1.0 - a * a - b * b - c * c).max(0.0).sqrt();
    match left_out {
        0 => Quat::new(d, a, b, c),
        1 => Quat::new(a, d, b, c),
        2 => Quat::new(a, b, d, c),
        _ => Quat::new(a, b, c, d),
    }
}
