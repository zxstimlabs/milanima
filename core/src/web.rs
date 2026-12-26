//! The engine as a web page calls it: plain functions over numbers and addresses in the module's memory.
//! `player/src/core.ts` is the other side.

use crate::actor::Actor;
use crate::file::Model;
use std::alloc::{alloc, dealloc, Layout};
use std::sync::Mutex;

/// What an actor needs around it to be called from outside.
pub struct Stage {
    actor: Actor,
    /// Room for whatever was asked for last, read before the next call.
    answer: [u32; 16],
    numbers: [f32; 40],
    shaped: Vec<[f32; 3]>,
}

static TROUBLE: Mutex<&str> = Mutex::new("");

fn layout(length: usize) -> Layout {
    Layout::from_size_align(length.max(1), 8).unwrap()
}

#[no_mangle]
pub extern "C" fn mila_alloc(length: usize) -> *mut u8 {
    unsafe { alloc(layout(length)) }
}

/// # Safety
/// The address and length are ones `mila_alloc` gave and was asked for.
#[no_mangle]
pub unsafe extern "C" fn mila_free(at: *mut u8, length: usize) {
    dealloc(at, layout(length));
}

/// Reads a file. Gives 0 if it cannot, and `mila_trouble` says why.
///
/// # Safety
/// `length` bytes at `at` are the file.
#[no_mangle]
pub unsafe extern "C" fn mila_open(at: *const u8, length: usize, seed: u32) -> *mut Stage {
    match Model::read(std::slice::from_raw_parts(at, length)) {
        Ok(model) => Box::into_raw(Box::new(Stage {
            actor: Actor::new(model, seed),
            answer: [0; 16],
            numbers: [0.0; 40],
            shaped: Vec::new(),
        })),
        Err(trouble) => {
            *TROUBLE.lock().unwrap() = trouble;
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "C" fn mila_trouble() -> *const u8 {
    TROUBLE.lock().unwrap().as_ptr()
}

#[no_mangle]
pub extern "C" fn mila_trouble_length() -> usize {
    TROUBLE.lock().unwrap().len()
}

/// # Safety
/// The stage came from `mila_open` and is not used again.
#[no_mangle]
pub unsafe extern "C" fn mila_close(stage: *mut Stage) {
    drop(Box::from_raw(stage));
}

macro_rules! calls {
    ($($(#[$doc:meta])* fn $name:ident($stage:ident $(, $arg:ident: $type:ty)*) $(-> $out:ty)? $body:block)*) => {
        $(
            $(#[$doc])*
            /// # Safety
            /// The stage is open, and numbers of things are below how many there are.
            #[no_mangle]
            pub unsafe extern "C" fn $name($stage: *mut Stage $(, $arg: $type)*) $(-> $out)? {
                let $stage = &mut *$stage;
                $body
            }
        )*
    };
}

fn place<T>(list: &[T]) -> [u32; 2] {
    [list.as_ptr() as u32, list.len() as u32]
}

calls! {
    /// How many nodes, images, materials, meshes, clips, views and shapes there are, and if there is a light.
    fn mila_counts(stage) -> *const u32 {
        let m = &stage.actor.model;
        stage.answer[..8].copy_from_slice(&[
            m.nodes.len() as u32,
            m.images.len() as u32,
            m.materials.len() as u32,
            m.meshes.len() as u32,
            m.clips.len() as u32,
            m.views.len() as u32,
            m.shapes.len() as u32,
            u32::from(m.light.is_some()),
        ]);
        stage.answer.as_ptr()
    }

    /// The name of a node (0), image, material, mesh, clip or view (5), or of the whole file (6).
    fn mila_name(stage, kind: u32, number: usize) -> *const u32 {
        let m = &stage.actor.model;
        let name = match kind {
            0 => &m.nodes[number].name,
            1 => &m.images[number].name,
            2 => &m.materials[number].name,
            3 => &m.meshes[number].name,
            4 => &m.clips[number].name,
            5 => &m.views[number].name,
            _ => &m.name,
        };
        stage.answer[..2].copy_from_slice(&place(name.as_bytes()));
        stage.answer.as_ptr()
    }

    /// Address, length, kind, and if it repeats.
    fn mila_image(stage, number: usize) -> *const u32 {
        let image = &stage.actor.model.images[number];
        let [at, length] = place(&image.data);
        stage.answer[..4].copy_from_slice(&[at, length, image.kind.into(), image.repeats.into()]);
        stage.answer.as_ptr()
    }

    /// Shade, flags, image and light image (-1 for none), tint as four numbers from 0 to 1, soft, gloss, shine,
    /// rim, light scale.
    fn mila_material(stage, number: usize) -> *const f32 {
        let m = &stage.actor.model.materials[number];
        let image = |i: Option<u8>| i.map_or(-1.0, f32::from);
        let [r, g, b, a] = m.tint.map(|v| f32::from(v) / 255.0);
        stage.numbers[..13].copy_from_slice(&[
            m.shade as u8 as f32,
            m.flags.into(),
            image(m.image),
            image(m.light_image),
            r,
            g,
            b,
            a,
            m.soft,
            m.gloss,
            m.shine,
            m.rim,
            m.light_scale,
        ]);
        stage.numbers.as_ptr()
    }

    /// Node, material, how many vertices and indices, and how many shapes; then the addresses of the positions,
    /// normals, image places, light places, colours, joints, weights and indices, 0 for what it does not have.
    fn mila_mesh(stage, number: usize) -> *const u32 {
        let m = &stage.actor.model.meshes[number];
        fn at<T>(list: &[T]) -> u32 {
            if list.is_empty() { 0 } else { list.as_ptr() as u32 }
        }
        stage.answer[..13].copy_from_slice(&[
            m.node.into(),
            m.material.into(),
            m.positions.len() as u32,
            m.indices.len() as u32,
            m.shapes.len() as u32,
            at(&m.positions),
            at(&m.normals),
            at(&m.uv),
            at(&m.light_uv),
            at(&m.colours),
            at(&m.joints),
            at(&m.weights),
            at(&m.indices),
        ]);
        stage.answer.as_ptr()
    }

    /// The positions of a mesh with its shapes applied.
    fn mila_shaped(stage, number: usize) -> *const [f32; 3] {
        stage.actor.shaped(number, &mut stage.shaped);
        stage.shaped.as_ptr()
    }

    /// Its role, and how many seconds it lasts.
    fn mila_clip(stage, number: usize) -> *const f32 {
        let clip = &stage.actor.model.clips[number];
        stage.numbers[..2].copy_from_slice(&[clip.role as u8 as f32, clip.seconds]);
        stage.numbers.as_ptr()
    }

    /// Eye, target, angle, and half the width and height to keep in the picture.
    fn mila_view(stage, number: usize) -> *const f32 {
        let view = &stage.actor.model.views[number];
        stage.numbers[..3].copy_from_slice(&view.eye.array());
        stage.numbers[3..6].copy_from_slice(&view.target.array());
        stage.numbers[6..9].copy_from_slice(&[view.angle, view.keep[0], view.keep[1]]);
        stage.numbers.as_ptr()
    }

    /// Towards the key light, its colour, the light from everywhere (27), the background, the shadow's strength.
    fn mila_light(stage) -> *const f32 {
        let Some(light) = &stage.actor.model.light else { return std::ptr::null() };
        stage.numbers[..3].copy_from_slice(&light.towards.array());
        stage.numbers[3..6].copy_from_slice(&light.key.array());
        stage.numbers[6..33].copy_from_slice(light.around.as_flattened());
        stage.numbers[33..36].copy_from_slice(&light.background.array());
        stage.numbers[36] = light.shadow;
        stage.numbers.as_ptr()
    }

    /// The corners of the box round it at rest.
    fn mila_bounds(stage) -> *const f32 {
        stage.numbers[..3].copy_from_slice(&stage.actor.model.low.array());
        stage.numbers[3..6].copy_from_slice(&stage.actor.model.high.array());
        stage.numbers.as_ptr()
    }

    /// Lets time pass. Adds 1 if the pose changed and 2 if the shapes did.
    fn mila_update(stage, seconds: f32) -> u32 {
        let changed = stage.actor.update(seconds);
        u32::from(changed.pose) | u32::from(changed.shapes) << 1
    }

    /// Twelve numbers for each node, three rows of four: from the resting figure to where it is now.
    fn mila_skin(stage) -> *const f32 {
        stage.actor.skin().as_ptr().cast()
    }

    /// Where a node is now, as three rows of four.
    fn mila_node(stage, number: usize) -> *const f32 {
        stage.numbers[..12].copy_from_slice(&stage.actor.node(number).0);
        stage.numbers.as_ptr()
    }

    fn mila_play(stage, clip: usize) -> u32 {
        stage.actor.play(clip).into()
    }

    fn mila_stop(stage) {
        stage.actor.stop();
    }

    /// The clip that was asked for and is playing, or -1.
    fn mila_playing(stage) -> i32 {
        stage.actor.playing().map_or(-1, |clip| clip as i32)
    }

    fn mila_look(stage, across: f32, up: f32) {
        stage.actor.look(across, up);
    }

    fn mila_still(stage, still: u32) {
        stage.actor.keep_still(still != 0);
    }
}
