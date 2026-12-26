//! Reads a `.clay` file: shapes as the studio made them, before they are rigged, lit and packed.
//!
//! It is a list of records, each a kind and its fields, little endian. `studio/src/clay.blood` writes it.

use milanima::math::{vec3, Vec3};
use milanima::read::{Bytes, Result};

pub struct Joint {
    pub name: String,
    pub parent: String,
    pub position: Vec3,
}

pub struct Picture {
    pub name: String,
    pub repeats: bool,
    pub width: u32,
    pub height: u32,
    /// sRGB and how solid, four bytes to a pixel.
    pub pixels: Vec<u8>,
}

pub struct Finish {
    pub name: String,
    pub shade: u8,
    pub flags: u8,
    pub image: String,
    pub tint: [u8; 4],
    /// soft, gloss, shine, rim
    pub look: [f32; 4],
}

#[derive(Clone, Default)]
pub struct Part {
    pub name: String,
    pub material: String,
    /// What it hangs on; see `rig::weights`.
    pub bind: String,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uv: Vec<[f32; 2]>,
    pub colours: Vec<[u8; 4]>,
    pub triangles: Vec<[u32; 3]>,
    pub shapes: Vec<(String, Vec<Vec3>)>,
}

/// A flat light: a corner, two sides, and how bright it is.
pub struct Lamp {
    pub corner: Vec3,
    pub across: Vec3,
    pub up: Vec3,
    pub glow: Vec3,
}

pub struct Sight {
    pub name: String,
    pub eye: Vec3,
    pub target: Vec3,
    pub angle: f32,
    pub keep: [f32; 2],
}

#[derive(Default)]
pub struct Clay {
    pub joints: Vec<Joint>,
    pub pictures: Vec<Picture>,
    pub finishes: Vec<Finish>,
    pub parts: Vec<Part>,
    pub lamps: Vec<Lamp>,
    pub sights: Vec<Sight>,
    pub notes: Vec<(String, String)>,
}

fn text(b: &mut Bytes) -> Result<String> {
    let length = b.u16()? as usize;
    std::str::from_utf8(b.take(length)?).map(str::to_owned).map_err(|_| "a name is not text")
}

fn point(b: &mut Bytes) -> Result<Vec3> {
    Ok(b.floats::<3>()?.into())
}

fn points(b: &mut Bytes, count: usize) -> Result<Vec<Vec3>> {
    let raw = b.take(count * 12)?;
    let float = |i: usize| f32::from_le_bytes([raw[i], raw[i + 1], raw[i + 2], raw[i + 3]]);
    let list: Vec<Vec3> =
        (0..count).map(|i| vec3(float(i * 12), float(i * 12 + 4), float(i * 12 + 8))).collect();
    if list.iter().all(|p| p.length().is_finite()) {
        Ok(list)
    } else {
        Err("a part has a point that is not finite")
    }
}

impl Clay {
    pub fn read(data: &[u8]) -> Result<Clay> {
        let mut b = Bytes::new(data);
        if b.take(4) != Ok(b"CLAY") || b.u32()? != 1 {
            return Err("this is not a .clay file");
        }
        let mut clay = Clay::default();
        while b.left() > 0 {
            match b.u8()? {
                1 => clay.joints.push(Joint {
                    name: text(&mut b)?,
                    parent: text(&mut b)?,
                    position: point(&mut b)?,
                }),
                2 => {
                    let (name, repeats, width, height) = (text(&mut b)?, b.u8()? != 0, b.u32()?, b.u32()?);
                    let pixels = b.take(width as usize * height as usize * 4)?.to_vec();
                    clay.pictures.push(Picture { name, repeats, width, height, pixels });
                }
                3 => {
                    let (name, shade, flags, image) = (text(&mut b)?, b.u8()?, b.u8()?, text(&mut b)?);
                    let t = b.take(4)?;
                    let tint = [t[0], t[1], t[2], t[3]];
                    clay.finishes.push(Finish { name, shade, flags, image, tint, look: b.floats()? });
                }
                4 => {
                    let (name, material, bind) = (text(&mut b)?, text(&mut b)?, text(&mut b)?);
                    let (count, triangles) = (b.u32()? as usize, b.u32()? as usize);
                    let positions = points(&mut b, count)?;
                    let normals = points(&mut b, count)?;
                    let mut uv = Vec::with_capacity(count);
                    for _ in 0..count {
                        uv.push(b.floats()?);
                    }
                    let colours =
                        b.take(count * 4)?.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
                    let mut list = Vec::with_capacity(triangles);
                    for _ in 0..triangles {
                        let triangle = [b.u32()?, b.u32()?, b.u32()?];
                        if triangle.iter().any(|&i| i as usize >= count) {
                            return Err("a triangle uses a vertex its part does not have");
                        }
                        list.push(triangle);
                    }
                    clay.parts.push(Part {
                        name,
                        material,
                        bind,
                        positions,
                        normals,
                        uv,
                        colours,
                        triangles: list,
                        shapes: Vec::new(),
                    });
                }
                5 => clay.lamps.push(Lamp {
                    corner: point(&mut b)?,
                    across: point(&mut b)?,
                    up: point(&mut b)?,
                    glow: point(&mut b)?,
                }),
                6 => clay.sights.push(Sight {
                    name: text(&mut b)?,
                    eye: point(&mut b)?,
                    target: point(&mut b)?,
                    angle: b.f32()?,
                    keep: b.floats()?,
                }),
                7 => {
                    // How the last part's vertices move when a shape is fully on.
                    let name = text(&mut b)?;
                    let part = clay.parts.last_mut().ok_or("a shape comes before any part")?;
                    let offsets = points(&mut b, part.positions.len())?;
                    part.shapes.push((name, offsets));
                }
                8 => clay.notes.push((text(&mut b)?, text(&mut b)?)),
                _ => return Err("this .clay file has a record forge does not know"),
            }
        }
        Ok(clay)
    }

    pub fn note(&self, key: &str) -> Option<&str> {
        self.notes.iter().find(|(k, _)| k == key).map(|(_, value)| value.as_str())
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|joint| joint.name == name)
    }
}
