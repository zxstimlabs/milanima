//! Turns clay into a finished file: rigged, moving, lit and packed.

use crate::bake::{bake, Settings};
use crate::clay::{Clay, Lamp, Part, Picture};
use crate::colour::{light_of, stored, to_light};
use crate::moves;
use crate::rig::{weights, Hold};
use crate::slim::slim;
use crate::smooth::smooth;
use crate::trace::{everywhere, Chance, Triangle, World};
use milanima::file::{Image, Light, Look, LookKind, Material, Mesh, Model, Node, Shade, Shape, View};
use milanima::math::{vec3, Pose, Vec3};

pub struct Options {
    /// Fewer rays: a rougher picture, much sooner.
    pub quick: bool,
}

pub fn make(mut clay: Clay, options: &Options) -> Result<Model, String> {
    // The note `slim` names parts that came off a fine grid, and how far their surface may move, in metres.
    let list: Vec<String> = clay.note("slim").unwrap_or("").split_whitespace().map(str::to_owned).collect();
    if let Some((far, names)) = list.split_last() {
        let far = far.parse().map_err(|_| "the note slim has to end in a distance")?;
        for part in clay.parts.iter_mut().filter(|p| names.contains(&p.name)) {
            slim(part, far);
        }
    }
    // Parts that come without normals leave it to forge to work them out.
    for part in clay.parts.iter_mut().filter(|p| p.normals.iter().all(|n| *n == Vec3::ZERO)) {
        smooth(part);
    }
    let clay = &clay;
    let mut model = Model { name: clay.note("name").unwrap_or("unnamed").into(), ..Model::default() };
    model.nodes = nodes(clay)?;
    for picture in &clay.pictures {
        let quality = clay.note("quality").and_then(|q| q.parse().ok()).unwrap_or(88.0);
        model.images.push(image(picture, quality));
    }
    model.materials = materials(clay, &model.images)?;

    let shade = |part: &Part| clay.finishes.iter().find(|f| f.name == part.material).map(|f| f.shade);
    if clay.lamps.is_empty() {
        let mut parts = clay.parts.clone();
        shade_creases(clay, &mut parts, if options.quick { 48 } else { 400 });
        model.meshes = figure(clay, &model, &parts)?;
    } else {
        let world = world(clay);
        let number = |key: &str, other: usize| clay.note(key).and_then(|n| n.parse().ok()).unwrap_or(other);
        let settings = Settings {
            size: number("light-size", 1024),
            rays: if options.quick { 12 } else { number("rays", 160) },
            bounces: 5,
        };
        let (plain, lit): (Vec<_>, Vec<_>) = clay.parts.iter().cloned().partition(|p| shade(p) == Some(0));
        let baked = bake(&lit, &world, &settings);
        println!("light: {:.0} texels a metre, white is {:.2}", baked.texels_per_metre, baked.scale);
        let light_image = model.images.len() as u8;
        model.images.push(light_picture(&baked.picture, settings.size, baked.scale));
        for material in model.materials.iter_mut().filter(|m| m.shade == Shade::Baked) {
            material.light_image = Some(light_image);
            material.light_scale = baked.scale;
        }
        model.meshes = room(&model, &baked.parts, &plain)?;
        model.light = Some(light_for_figures(clay, &world)?);
    }
    let positions = || model.meshes.iter().flat_map(|m| m.positions.iter().map(|&p| Vec3::from(p)));
    model.low = positions().fold(Vec3::ONE * f32::MAX, Vec3::min);
    model.high = positions().fold(Vec3::ONE * f32::MIN, Vec3::max);
    for shape in model.meshes.iter().flat_map(|m| &m.shapes) {
        if !model.shapes.contains(&shape.name) {
            model.shapes.push(shape.name.clone());
        }
    }
    model.clips = moves::clips(clay, &model.shapes)?;
    model.looks = looks(clay)?;
    let view = |s: &crate::clay::Sight| View {
        name: s.name.clone(),
        eye: s.eye,
        target: s.target,
        angle: s.angle,
        keep: s.keep,
    };
    model.views = clay.sights.iter().map(view).collect();
    Ok(model)
}

fn nodes(clay: &Clay) -> Result<Vec<Node>, String> {
    if clay.joints.is_empty() {
        return Ok(vec![Node { name: "root".into(), parent: None, rest: Pose::REST }]);
    }
    let mut nodes = Vec::new();
    for (i, joint) in clay.joints.iter().enumerate() {
        let parent = clay.joint(&joint.parent);
        if !joint.parent.is_empty() && parent.is_none_or(|p| p >= i) {
            return Err(format!("{} hangs on {}, which has to come before it", joint.name, joint.parent));
        }
        let position = joint.position - parent.map_or(Vec3::ZERO, |p| clay.joints[p].position);
        let rest = Pose { position, ..Pose::REST };
        nodes.push(Node { name: joint.name.clone(), parent: parent.map(|p| p as u16), rest });
    }
    Ok(nodes)
}

fn image(picture: &Picture, quality: f32) -> Image {
    let encoder = webp::Encoder::from_rgba(&picture.pixels, picture.width, picture.height);
    let data = encoder.encode(quality).to_vec();
    Image { name: picture.name.clone(), kind: 1, repeats: picture.repeats, data }
}

/// Light as a picture: the square root of it, which spends the eight bits where the eye sees steps.
fn light_picture(light: &[Vec3], size: usize, scale: f32) -> Image {
    let byte = |v: f32| ((v / scale).clamp(0.0, 1.0).sqrt() * 255.0).round() as u8;
    let pixels: Vec<u8> = light.iter().flat_map(|l| l.array().map(byte)).collect();
    let data = webp::Encoder::from_rgb(&pixels, size as u32, size as u32).encode(86.0).to_vec();
    Image { name: "light".into(), kind: 1, repeats: false, data }
}

fn materials(clay: &Clay, images: &[Image]) -> Result<Vec<Material>, String> {
    let all = clay.finishes.iter().map(|f| {
        let image = match &f.image[..] {
            "" => None,
            name => Some(
                images.iter().position(|i| i.name == name).ok_or(format!("there is no picture {name}"))?
                    as u8,
            ),
        };
        let shade = match f.shade {
            0 => Shade::Flat,
            1 => Shade::Lit,
            _ => Shade::Baked,
        };
        let [soft, gloss, shine, rim] = f.look;
        let (name, flags, tint) = (f.name.clone(), f.flags, f.tint);
        Ok(Material {
            name,
            shade,
            flags,
            image,
            light_image: None,
            tint,
            soft,
            gloss,
            shine,
            rim,
            light_scale: 1.0,
        })
    });
    all.collect()
}

/// A ray that meets a part meets its triangles with the part's own colours.
fn world(clay: &Clay) -> World {
    let mut triangles = Vec::new();
    for part in &clay.parts {
        let Some(finish) = clay.finishes.iter().find(|f| f.name == part.material && f.shade != 0) else {
            continue;
        };
        let picture = clay.pictures.iter().find(|p| p.name == finish.image);
        let tint = light_of(finish.tint);
        for t in &part.triangles {
            let corners = t.map(|v| part.positions[v as usize]);
            let third = |sum: Vec3, by: Vec3| sum + by * (1.0 / 3.0);
            let mut colour =
                t.iter().map(|&v| light_of(part.colours[v as usize])).fold(Vec3::ZERO, third).times(tint);
            if let Some(picture) = picture {
                colour = colour.times(average(picture, t.map(|v| part.uv[v as usize])));
            }
            triangles.push(Triangle::new(corners, colour, Vec3::ZERO));
        }
    }
    for Lamp { corner, across, up, glow } in &clay.lamps {
        let far = *corner + *across + *up;
        triangles.push(Triangle::new([*corner, *corner + *across, far], Vec3::ZERO, *glow));
        triangles.push(Triangle::new([*corner, far, *corner + *up], Vec3::ZERO, *glow));
    }
    World::new(triangles)
}

/// The colour of a picture within a triangle, from a handful of places in it.
fn average(picture: &Picture, uv: [[f32; 2]; 3]) -> Vec3 {
    let mut sum = Vec3::ZERO;
    let mut count = 0.0;
    for i in 0..6 {
        for j in 0..6 - i {
            let (a, b) = ((i as f32 + 0.33) / 6.0, (j as f32 + 0.33) / 6.0);
            let at = [0, 1].map(|k| uv[0][k] * (1.0 - a - b) + uv[1][k] * a + uv[2][k] * b);
            let place = |v: f32, size: u32| ((v - v.floor()) * size as f32) as usize % size as usize;
            let i = (place(at[1], picture.height) * picture.width as usize + place(at[0], picture.width)) * 4;
            sum += light_of([picture.pixels[i], picture.pixels[i + 1], picture.pixels[i + 2], 255]);
            count += 1.0;
        }
    }
    sum * (1.0 / count)
}

/// Darkens each vertex by how shut in it is, and warms it a little, as light in a fold does.
fn shade_creases(clay: &Clay, parts: &mut [Part], rays: usize) {
    let number = |key: &str, other: f32| clay.note(key).and_then(|n| n.parse().ok()).unwrap_or(other);
    let (reach, strength) = (number("crease", 0.12), number("crease-strength", 0.75));
    let world = world(clay);
    for part in parts.iter_mut() {
        if clay.finishes.iter().any(|f| f.name == part.material && f.shade == 0) {
            continue;
        }
        let open = everywhere(part.positions.len(), |i| {
            world.open(part.positions[i], part.normals[i], reach, rays, &mut Chance::new(i))
        });
        for (colour, open) in part.colours.iter_mut().zip(open) {
            let shut = (1.0 - open) * strength;
            let left = vec3(1.0 - shut * 0.92, 1.0 - shut, 1.0 - shut * 0.98).max(Vec3::ZERO);
            let [r, g, b] = stored(light_of(*colour).times(left));
            *colour = [r, g, b, 255];
        }
    }
}

fn bytes(n: Vec3) -> [i8; 4] {
    let [x, y, z] = n.array().map(|v| (v * 127.0).round() as i8);
    [x, y, z, 0]
}

/// A mesh that is being put together from parts with the same material.
struct Heap {
    mesh: Mesh,
    limit: usize,
}

impl Heap {
    fn new(name: &str, material: usize) -> Heap {
        let mesh = Mesh {
            name: name.into(),
            node: 0,
            material: material as u8,
            positions: Vec::new(),
            normals: Vec::new(),
            uv: Vec::new(),
            light_uv: Vec::new(),
            colours: Vec::new(),
            joints: Vec::new(),
            weights: Vec::new(),
            indices: Vec::new(),
            shapes: Vec::new(),
        };
        Heap { mesh, limit: 0x10000 }
    }

    fn add(&mut self, part: &Part, light_uv: &[[f32; 2]]) -> Result<(), String> {
        let m = &mut self.mesh;
        let first = m.positions.len();
        if first + part.positions.len() > self.limit {
            return Err(format!(
                "the parts made of {} have more than 65536 vertices together",
                part.material
            ));
        }
        m.positions.extend(part.positions.iter().map(|p| p.array()));
        m.normals.extend(part.normals.iter().map(|&n| bytes(n)));
        m.uv.extend(&part.uv);
        m.light_uv.extend(light_uv);
        m.colours.extend(&part.colours);
        m.indices.extend(part.triangles.iter().flatten().map(|&v| (v as usize + first) as u16));
        for (name, offsets) in &part.shapes {
            let moved = offsets.iter().enumerate().filter(|(_, by)| by.length() > 2e-5);
            let (index, offset): (Vec<_>, Vec<_>) = moved.map(|(i, &by)| ((i + first) as u32, by)).unzip();
            match m.shapes.iter_mut().find(|s| s.name == *name) {
                Some(shape) => {
                    shape.index.extend(index);
                    shape.offset.extend(offset);
                }
                None => m.shapes.push(Shape { name: name.clone(), index, offset }),
            }
        }
        Ok(())
    }

    /// Leaves out what says nothing.
    fn done(mut self, material: &Material) -> Mesh {
        if material.image.is_none() {
            self.mesh.uv.clear();
        }
        if self.mesh.colours.iter().all(|c| c[..3] == [255; 3]) {
            self.mesh.colours.clear();
        }
        if material.shade == Shade::Flat {
            self.mesh.normals.clear();
        }
        self.mesh
    }
}

/// One mesh for each material, so that a figure takes few calls to draw.
fn figure(clay: &Clay, model: &Model, parts: &[Part]) -> Result<Vec<Mesh>, String> {
    if let Some(part) = parts.iter().find(|p| !model.materials.iter().any(|m| m.name == p.material)) {
        return Err(format!("{} is made of {}, which does not exist", part.name, part.material));
    }
    let mut meshes = Vec::new();
    for (number, material) in model.materials.iter().enumerate() {
        let mut heap = Heap::new(&material.name, number);
        let mut stiff = Vec::new();
        for part in parts.iter().filter(|p| p.material == material.name && !p.triangles.is_empty()) {
            heap.add(part, &[])?;
            match weights(&part.bind, &part.positions, &clay.joints)
                .map_err(|e| format!("{}: {e}", part.name))?
            {
                Hold::Stiff(joint) => {
                    stiff.push(Some(joint));
                    heap.mesh.joints.extend(vec![[joint as u8, 0, 0, 0]; part.positions.len()]);
                    heap.mesh.weights.extend(vec![[255, 0, 0, 0]; part.positions.len()]);
                }
                Hold::Soft(all) => {
                    stiff.push(None);
                    heap.mesh.joints.extend(all.iter().map(|(joints, _)| joints));
                    heap.mesh.weights.extend(all.iter().map(|(_, weights)| weights));
                }
            }
        }
        if stiff.is_empty() {
            continue;
        }
        if let (Some(joint), true) = (stiff[0], stiff.iter().all(|s| *s == stiff[0])) {
            heap.mesh.node = joint as u16;
            heap.mesh.joints.clear();
            heap.mesh.weights.clear();
        }
        meshes.push(heap.done(material));
    }
    Ok(meshes)
}

fn room(model: &Model, lit: &[(Part, Vec<[f32; 2]>)], plain: &[Part]) -> Result<Vec<Mesh>, String> {
    let mut meshes = Vec::new();
    for (number, material) in model.materials.iter().enumerate() {
        let mut heap = Heap::new(&material.name, number);
        for (part, light_uv) in lit.iter().filter(|(p, _)| p.material == material.name) {
            heap.add(part, light_uv)?;
        }
        for part in plain.iter().filter(|p| p.material == material.name) {
            heap.add(part, &[])?;
        }
        if !heap.mesh.indices.is_empty() {
            let mut mesh = heap.done(material);
            if material.shine == 0.0 {
                mesh.normals.clear();
            }
            meshes.push(mesh);
        }
    }
    Ok(meshes)
}

/// The light where a figure will stand: the first lamp by itself, and everything else from all around.
fn light_for_figures(clay: &Clay, world: &World) -> Result<Light, String> {
    let numbers = |key: &str| -> Option<Vec3> {
        let list: Vec<f32> = clay.note(key)?.split_whitespace().filter_map(|n| n.parse().ok()).collect();
        Some(<[f32; 3]>::try_from(list).ok()?.into())
    };
    let at = numbers("stand").ok_or("a room needs a note saying where a figure will stand")? + Vec3::Y * 0.8;
    let lamp = &clay.lamps[0];
    let towards = (lamp.corner + (lamp.across + lamp.up) * 0.5 - at).unit();
    let key = world.one_lamp(at, towards, lamp.glow, 60_000);
    let around = world.around(at, lamp.glow, 60_000);
    let background = numbers("background").unwrap_or(Vec3::ZERO).array().map(to_light).into();
    let shadow = clay.note("shadow").and_then(|n| n.parse().ok()).unwrap_or(0.5);
    println!("light for figures: from the first lamp {:.2?}, from around {:.2?}", key.array(), around[0]);
    Ok(Light { towards, key, around, background, shadow })
}

/// What follows the pointer: `head turn 0.5 0.3 0.25, pupil.L slide 0.02 0.01 0.1`.
fn looks(clay: &Clay) -> Result<Vec<Look>, String> {
    let list = clay.note("looks").unwrap_or("").split(',').filter(|l| !l.trim().is_empty());
    let all = list.map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [name, kind, across, up, seconds] = words[..] else {
            return Err(format!("{line:?} does not say how something looks"));
        };
        let number = |w: &str| w.parse::<f32>().map_err(|_| format!("{w} is not a number"));
        let node = clay.joint(name).ok_or(format!("there is no joint called {name}"))? as u16;
        let kind = match kind {
            "turn" => LookKind::Turn,
            "slide" => LookKind::Slide,
            "shift" => LookKind::Shift,
            _ => return Err(format!("{kind} is not a way to look")),
        };
        Ok(Look { node, kind, across: number(across)?, up: number(up)?, seconds: number(seconds)? })
    });
    all.collect()
}
