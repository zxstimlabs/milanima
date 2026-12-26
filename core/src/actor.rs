//! One figure or room on stage: what it is doing now, and where that puts every part of it.

use crate::clip::{Channel, Role, STUBBORN};
use crate::file::{LookKind, Model};
use crate::math::{ease, vec3, Affine, Pose, Quat, Vec3};

/// A clip that is playing over the base.
struct Play {
    clip: usize,
    time: f32,
    /// How long ago it was told to go, if it was.
    leaving: Option<f32>,
}

/// Follows a value the way a weight on a soft spring does, without ever swinging past it.
#[derive(Clone, Copy, Default)]
struct Follow {
    at: f32,
    speed: f32,
}

impl Follow {
    fn step(&mut self, to: f32, seconds: f32, dt: f32) {
        let k = 2.0 / seconds.max(1e-3);
        let (off, fall) = (self.at - to, (-k * dt).exp());
        let pull = (self.speed + k * off) * dt;
        self.speed = (self.speed - k * pull) * fall;
        self.at = to + (off + pull) * fall;
    }
    fn moving(&self, to: f32) -> bool {
        (self.at - to).abs() > 1e-4 || self.speed.abs() > 1e-3
    }
}

/// What the last update changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub pose: bool,
    pub shapes: bool,
}

pub struct Actor {
    pub model: Model,
    base: Option<usize>,
    base_time: f32,
    plays: Vec<Play>,
    /// Ambient clips, and how long until each plays by itself.
    waiting: Vec<(usize, f32)>,
    follow: Vec<[Follow; 2]>,
    looking_at: [f32; 2],
    still: bool,
    /// Something changed that the next update has to show even if nothing moves.
    stale: bool,
    chance: u32,
    local: Vec<Pose>,
    world: Vec<(Affine, Quat)>,
    from_rest: Vec<Affine>,
    /// For each node, what takes a point of the resting figure to where it is now.
    skin: Vec<Affine>,
    shapes: Vec<f32>,
}

impl Actor {
    /// The seed decides when the clips that play by themselves do.
    pub fn new(model: Model, seed: u32) -> Actor {
        let nodes = model.nodes.len();
        let mut actor = Actor {
            base: model.clips.iter().position(|clip| clip.role == Role::Base),
            base_time: 0.0,
            plays: Vec::new(),
            waiting: Vec::new(),
            follow: vec![Default::default(); model.looks.len()],
            looking_at: [0.0; 2],
            still: false,
            stale: true,
            chance: seed.wrapping_mul(0x9E37_79B9) | 1,
            local: vec![Pose::REST; nodes],
            world: vec![(Affine::NONE, Quat::NONE); nodes],
            from_rest: Vec::new(),
            skin: vec![Affine::NONE; nodes],
            shapes: vec![0.0; model.shapes.len()],
            model,
        };
        actor.settle();
        actor.place();
        actor.from_rest = actor.world.iter().map(|(world, _)| world.back()).collect();
        for clip in 0..actor.model.clips.len() {
            if actor.model.clips[clip].role == Role::Ambient {
                let wait = actor.wait(clip);
                actor.waiting.push((clip, wait));
            }
        }
        actor.pose();
        actor
    }

    pub fn clip(&self, name: &str) -> Option<usize> {
        self.model.clips.iter().position(|clip| clip.name == name)
    }

    /// Plays a clip over the base. False if there is none by that number, if it has only just begun, or if
    /// what is playing now may not be interrupted.
    pub fn play(&mut self, clip: usize) -> bool {
        if clip >= self.model.clips.len() {
            return false;
        }
        if let Some(play) = self.gesture() {
            let now = &self.model.clips[play.clip];
            if now.flags & STUBBORN != 0 || (play.clip == clip && play.time < now.seconds * 0.6) {
                return false;
            }
        }
        self.stop();
        self.plays.push(Play { clip, time: 0.0, leaving: None });
        self.stale = true;
        true
    }

    /// Lets the gesture that is playing fade out.
    pub fn stop(&mut self) {
        for play in &mut self.plays {
            if self.model.clips[play.clip].role != Role::Ambient {
                play.leaving.get_or_insert(0.0);
            }
        }
        self.stale = true;
    }

    /// The number of the clip that was asked for and is playing.
    pub fn playing(&self) -> Option<usize> {
        self.gesture().map(|play| play.clip)
    }

    fn gesture(&self) -> Option<&Play> {
        let role = |play: &&Play| self.model.clips[play.clip].role != Role::Ambient;
        self.plays.iter().rev().filter(role).find(|play| play.leaving.is_none())
    }

    /// Where the pointer is: -1 to 1 from left to right and from below to above.
    pub fn look(&mut self, across: f32, up: f32) {
        let tidy = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
        self.looking_at = [tidy(across), tidy(up)];
    }

    /// For people who asked for less motion. Nothing moves by itself, and a clip that is asked for shows its
    /// one telling moment instead of playing.
    pub fn keep_still(&mut self, still: bool) {
        self.stale |= self.still != still;
        self.still = still;
    }

    /// Lets time pass and works out the new pose.
    pub fn update(&mut self, dt: f32) -> Changed {
        let dt = if dt.is_finite() { dt.clamp(0.0, 0.25) } else { 0.0 };
        let mut moving = !self.still && (self.base.is_some() || !self.plays.is_empty());

        if let (Some(base), false) = (self.base, self.still) {
            self.base_time = (self.base_time + dt) % self.model.clips[base].seconds;
        }

        let clips = &self.model.clips;
        let still = self.still;
        let before = self.plays.len();
        self.plays.retain_mut(|play| {
            let clip = &clips[play.clip];
            play.time += dt;
            if clip.loops() && play.time > clip.seconds + clip.fade_in {
                play.time -= clip.seconds;
            }
            match &mut play.leaving {
                Some(gone) => {
                    *gone += dt;
                    *gone < clip.fade_out && !still
                }
                None => clip.loops() || play.time < clip.seconds,
            }
        });
        moving |= self.plays.len() != before;

        if !still {
            for i in 0..self.waiting.len() {
                self.waiting[i].1 -= dt;
                if self.waiting[i].1 <= 0.0 {
                    let clip = self.waiting[i].0;
                    self.plays.push(Play { clip, time: 0.0, leaving: None });
                    self.waiting[i].1 = self.model.clips[clip].seconds + self.wait(clip);
                    moving = true;
                }
            }
        }

        let to = if still { [0.0; 2] } else { self.looking_at };
        for (follow, look) in self.follow.iter_mut().zip(&self.model.looks) {
            for (axis, follow) in follow.iter_mut().enumerate() {
                if still {
                    *follow = Follow::default();
                } else if follow.moving(to[axis]) {
                    follow.step(to[axis], look.seconds, dt);
                    moving = true;
                }
            }
        }

        if !moving && !self.stale {
            return Changed::default();
        }
        self.stale = false;
        let shapes = self.shapes.clone();
        self.pose();
        Changed { pose: true, shapes: self.shapes.iter().zip(&shapes).any(|(a, b)| (a - b).abs() > 1e-4) }
    }

    /// A time to wait before an ambient clip plays again; for ever if it does not say.
    fn wait(&mut self, clip: usize) -> f32 {
        let [least, most] = self.model.clips[clip].every;
        if most <= 0.0 {
            return f32::INFINITY;
        }
        self.chance ^= self.chance << 13;
        self.chance ^= self.chance >> 17;
        self.chance ^= self.chance << 5;
        least + (most - least).max(0.0) * (self.chance >> 8) as f32 / 16_777_216.0
    }

    fn settle(&mut self) {
        for (local, node) in self.local.iter_mut().zip(&self.model.nodes) {
            *local = node.rest;
        }
        self.shapes.fill(0.0);
    }

    fn pose(&mut self) {
        self.settle();
        if let Some(base) = self.base {
            let time = if self.still { self.model.clips[base].still } else { self.base_time };
            self.lay(base, time, 1.0);
        }
        for i in 0..self.plays.len() {
            let play = &self.plays[i];
            let clip = &self.model.clips[play.clip];
            let (number, time) = (play.clip, play.time);
            if self.still {
                self.lay(number, clip.still, 1.0);
                continue;
            }
            let rise = if clip.fade_in > 0.0 { time / clip.fade_in } else { 1.0 };
            let left = if clip.loops() { f32::INFINITY } else { clip.seconds - time };
            let mut weight = ease(rise);
            if clip.fade_out > 0.0 {
                weight *= ease(left / clip.fade_out);
                weight *= play.leaving.map_or(1.0, |gone| ease(1.0 - gone / clip.fade_out));
            }
            let time = if clip.loops() { time % clip.seconds } else { time };
            self.lay(number, time, weight);
        }
        for (follow, look) in self.follow.iter().zip(&self.model.looks) {
            let [across, up] = [follow[0].at, follow[1].at];
            let by = match look.kind {
                LookKind::Turn => continue,
                LookKind::Slide => vec3(across * look.across, up * look.up, 0.0),
                LookKind::Shift => {
                    vec3(across.abs() * if across < 0.0 { look.across } else { look.up }, 0.0, 0.0)
                }
            };
            self.local[look.node as usize].position += by;
        }
        self.place();
        for ((skin, world), from_rest) in self.skin.iter_mut().zip(&self.world).zip(&self.from_rest) {
            *skin = world.0 * *from_rest;
        }
    }

    /// Moves the figure towards one moment of a clip: all the way at a weight of 1.
    fn lay(&mut self, clip: usize, time: f32, weight: f32) {
        let clip = &self.model.clips[clip];
        for curve in &clip.curves {
            let [x, y, z, w] = curve.at(time * clip.fps);
            let target = curve.target as usize;
            if curve.channel == Channel::Shape {
                self.shapes[target] += (x - self.shapes[target]) * weight;
                continue;
            }
            let (rest, local) = (&self.model.nodes[target].rest, &mut self.local[target]);
            match curve.channel {
                Channel::Rotation => {
                    local.rotation = local.rotation.towards(rest.rotation * Quat::new(x, y, z, w), weight)
                }
                Channel::Position => {
                    local.position = local.position.lerp(rest.position + vec3(x, y, z), weight)
                }
                _ => local.scale = local.scale.lerp(rest.scale.times(Vec3::ONE + vec3(x, y, z)), weight),
            }
        }
    }

    /// Where every node is in the figure's own space, from the root down.
    fn place(&mut self) {
        for i in 0..self.local.len() {
            let mut pose = self.local[i];
            let parent = self.model.nodes[i].parent.map(|p| self.world[p as usize]);
            let mut turned = parent.map_or(Quat::NONE, |p| p.1) * pose.rotation;
            for (follow, look) in self.follow.iter().zip(&self.model.looks) {
                if look.kind == LookKind::Turn && look.node as usize == i {
                    // The figure's own axes, so that a tilted head still turns to the side.
                    let turn = Quat::about(Vec3::Y, follow[0].at * look.across)
                        * Quat::about(Vec3::X, -follow[1].at * look.up);
                    turned = turn * turned;
                    pose.rotation = parent.map_or(Quat::NONE, |p| p.1).back() * turned;
                }
            }
            let own = Affine::of(pose);
            self.world[i] = (parent.map_or(own, |p| p.0 * own), turned);
        }
    }

    /// For each node, what takes a point of the resting figure to where it is now.
    pub fn skin(&self) -> &[Affine] {
        &self.skin
    }

    /// How far each shape is on.
    pub fn shapes(&self) -> &[f32] {
        &self.shapes
    }

    /// Where a node is now.
    pub fn node(&self, node: usize) -> Affine {
        self.world[node].0
    }

    /// The vertices of a mesh with its shapes applied. The skin is still to come.
    pub fn shaped(&self, mesh: usize, out: &mut Vec<[f32; 3]>) {
        let mesh = &self.model.meshes[mesh];
        out.clear();
        out.extend_from_slice(&mesh.positions);
        for shape in &mesh.shapes {
            let number = self.model.shapes.iter().position(|name| *name == shape.name);
            let weight = number.map_or(0.0, |n| self.shapes[n]);
            if weight.abs() < 1e-5 {
                continue;
            }
            for (&index, &offset) in shape.index.iter().zip(&shape.offset) {
                let p = &mut out[index as usize];
                *p = (Vec3::from(*p) + offset * weight).array();
            }
        }
    }
}
