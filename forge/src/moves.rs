//! The library of movements. Each is written once, as a stance that changes over time, and fits any figure whose
//! joints have the shared names: hips, chest, neck, head, and on each side upper_arm, forearm, hand, thigh, shin
//! and foot, with `.L` for the figure's own left. Whatever a figure lacks is left out.
//!
//! A stance says where limbs point, not how joints are turned, so it does not matter how a figure was modelled.

use crate::clay::{Clay, Joint};
use crate::fit::fit;
use milanima::clip::{Channel, Clip, Role, LOOPS};
use milanima::math::{ease, vec3, Quat, Vec3};
use std::f32::consts::TAU;

const FPS: f32 = 60.0;
/// How far a joint may turn from what was meant, in radians: a millimetre at the end of a 40 cm limb.
const TURN: f32 = 0.0025;
const MOVE: f32 = 0.0002;

/// Turn to the figure's left, nod down, and tilt to its right, in degrees.
type Bend = [f32; 3];

/// Directions with x pointing away from the body, on either side.
#[derive(Clone, Copy)]
struct Arm {
    upper: Vec3,
    fore: Vec3,
    hand: Vec3,
    palm: Vec3,
    /// 0 is a flat hand, 1 a fist.
    curl: f32,
}

#[derive(Clone, Copy)]
struct Stance {
    hips: Vec3,
    hips_bend: Bend,
    chest: Bend,
    neck: Bend,
    head: Bend,
    /// The figure's left, then its right.
    arms: [Arm; 2],
    /// How far each foot is off the ground.
    feet: [Vec3; 2],
    /// How much bigger the chest is than at rest, for a breath.
    breath: f32,
    smile: f32,
}

const HANGING: Arm = Arm {
    upper: vec3(0.36, -1.0, 0.02),
    fore: vec3(0.16, -1.0, 0.2),
    hand: vec3(0.06, -1.0, 0.16),
    palm: vec3(-1.0, -0.1, -0.12),
    curl: 0.4,
};

fn mix(a: Arm, b: Arm, t: f32) -> Arm {
    Arm {
        upper: a.upper.unit().lerp(b.upper.unit(), t),
        fore: a.fore.unit().lerp(b.fore.unit(), t),
        hand: a.hand.unit().lerp(b.hand.unit(), t),
        palm: a.palm.unit().lerp(b.palm.unit(), t),
        curl: a.curl + (b.curl - a.curl) * t,
    }
}

/// Up from 0 to 1 between two moments, and down again between two later ones.
fn swell(t: f32, up: [f32; 2], down: [f32; 2]) -> f32 {
    ease((t - up[0]) / (up[1] - up[0])) * (1.0 - ease((t - down[0]) / (down[1] - down[0])))
}

fn wave_of(t: f32, period: f32, late: f32) -> f32 {
    ((t / period - late) * TAU).sin()
}

/// Standing: a slow breath, a little weight going from foot to foot, and a head that is never quite still.
fn idle(t: f32) -> Stance {
    let breath = wave_of(t, 4.0, 0.0);
    let sway = wave_of(t, 8.0, 0.1);
    let hang = |late: f32, side: f32| {
        let swing = wave_of(t, 4.0, 0.12 + late);
        Arm {
            upper: HANGING.upper + vec3(0.02 * swing + 0.012 * sway * side, 0.0, 0.012 * swing),
            fore: HANGING.fore + vec3(0.02 * swing, 0.0, 0.02 * wave_of(t, 4.0, 0.2 + late)),
            hand: HANGING.hand + vec3(0.03 * wave_of(t, 4.0, 0.25 + late), 0.0, 0.0),
            curl: HANGING.curl + 0.04 * swing,
            ..HANGING
        }
    };
    Stance {
        hips: vec3(0.006 * sway, -0.005 - 0.001 * breath, 0.0),
        hips_bend: [1.2 * sway, 0.0, 0.9 * sway],
        chest: [-0.8 * sway, -0.7 * breath, -1.4 * sway],
        neck: [0.0, 0.5 * wave_of(t, 4.0, 0.08), 0.3 * sway],
        head: [
            2.0 + 2.2 * wave_of(t, 8.0, 0.3),
            0.8 * wave_of(t, 4.0, 0.16),
            2.4 + 1.2 * wave_of(t, 8.0, 0.18),
        ],
        arms: [hang(0.0, 1.0), hang(0.05, -1.0)],
        feet: [Vec3::ZERO; 2],
        breath: 0.006 * breath,
        smile: 0.0,
    }
}

const WAVE: f32 = 2.9;

/// A hand up beside the head and three easy waves, the wrist a little behind the elbow.
fn wave(t: f32) -> Stance {
    let mut s = idle(0.0);
    let up = swell(t, [0.1, 0.62], [2.2, 2.8]);
    let late = swell(t, [0.2, 0.74], [2.12, 2.7]);
    let busy = swell(t, [0.5, 0.8], [1.95, 2.3]);
    let beat = |behind: f32| ((t - 0.62 - behind) / 0.46 * TAU).sin() * busy;
    let dip = swell(t, [0.0, 0.12], [0.14, 0.34]);
    let raised = Arm {
        upper: vec3(1.0, 0.18, 0.26),
        fore: vec3(0.34 + 0.34 * beat(0.0), 1.0, 0.22),
        hand: vec3(0.1 + 0.6 * beat(0.07), 1.0, 0.1),
        palm: vec3(-0.12, -0.1, 1.0),
        curl: 0.04,
    };
    let arm = mix(s.arms[1], raised, up);
    s.arms[1] = Arm { hand: mix(s.arms[1], raised, late).hand, ..arm };
    s.arms[0].upper += vec3(0.1, 0.0, 0.0) * up;
    s.hips += vec3(0.008 * up, -0.006 * dip + 0.0015 * beat(0.0).abs(), 0.0);
    s.hips_bend[2] += 1.5 * up;
    s.chest[0] -= 3.0 * up;
    s.chest[2] -= 3.0 * up + 0.8 * beat(0.02);
    s.neck[2] -= 2.0 * up;
    // The head leans away, to make room for the hand.
    s.head[0] -= 6.0 * up;
    s.head[1] -= 2.0 * up - 3.0 * dip;
    s.head[2] -= 7.0 * late + 1.4 * beat(0.1);
    s.smile = swell(t, [0.15, 0.55], [2.4, 2.85]);
    s
}

const NOD: f32 = 1.5;

/// Yes, twice, the second one smaller.
fn nod(t: f32) -> Stance {
    let mut s = idle(0.0);
    let dip = swell(t, [0.05, 0.3], [0.3, 0.6]) + 0.6 * swell(t, [0.6, 0.82], [0.82, 1.15]);
    s.head[1] += 13.0 * dip;
    s.neck[1] += 5.0 * dip;
    s.chest[1] += 2.0 * dip;
    s.smile = 0.6 * swell(t, [0.1, 0.4], [1.1, 1.45]);
    s
}

const CHEER: f32 = 2.4;

/// Both arms up and two hops.
fn cheer(t: f32) -> Stance {
    let mut s = idle(0.0);
    let up = swell(t, [0.12, 0.42], [1.75, 2.25]);
    let hop = |from: f32| {
        let p = ((t - from) / 0.42).clamp(0.0, 1.0);
        4.0 * p * (1.0 - p)
    };
    let crouch = swell(t, [0.0, 0.16], [0.18, 0.3])
        + 0.8 * swell(t, [0.7, 0.8], [0.84, 0.96])
        + 0.8 * swell(t, [1.34, 1.46], [1.5, 1.8]);
    let air = hop(0.3) + hop(0.92);
    let shake = ((t - 0.3) / 0.31 * TAU).sin() * up;
    let raised = Arm {
        upper: vec3(1.0, 0.62, 0.12),
        fore: vec3(0.82 + 0.12 * shake, 1.0, 0.12),
        hand: vec3(0.5 + 0.25 * shake, 1.0, 0.1),
        palm: vec3(-0.3, 0.0, 1.0),
        curl: 0.15,
    };
    s.arms = s.arms.map(|arm| mix(arm, raised, up));
    s.hips += vec3(0.0, 0.055 * air - 0.03 * crouch, 0.0);
    s.feet = [vec3(0.0, 0.05 * air, -0.01 * air); 2];
    s.chest[1] += 6.0 * crouch - 3.0 * up;
    s.head[1] += 5.0 * crouch - 7.0 * up;
    s.head[2] += 4.0 * shake;
    s.smile = up;
    s
}

const BOW: f32 = 2.6;

/// A polite bow from the hips, hands at the sides.
fn bow(t: f32) -> Stance {
    let mut s = idle(0.0);
    let down = swell(t, [0.1, 0.8], [1.35, 2.2]);
    let head = swell(t, [0.2, 0.95], [1.45, 2.4]);
    s.hips += vec3(0.0, -0.004, -0.035) * down;
    s.hips_bend[1] += 14.0 * down;
    s.chest[1] += 24.0 * down;
    s.neck[1] += 6.0 * head;
    s.head[1] += 8.0 * head;
    s.head[2] *= 1.0 - down;
    s.arms = s
        .arms
        .map(|arm| mix(arm, Arm { upper: vec3(0.3, -1.0, 0.5), fore: vec3(0.05, -1.0, 0.55), ..arm }, down));
    s
}

struct Move {
    name: &'static str,
    seconds: f32,
    role: Role,
    fades: [f32; 2],
    still: f32,
    stance: fn(f32) -> Stance,
}

const MOVES: [Move; 5] = [
    Move { name: "idle", seconds: 8.0, role: Role::Base, fades: [0.0, 0.0], still: 0.0, stance: idle },
    Move { name: "wave", seconds: WAVE, role: Role::Gesture, fades: [0.18, 0.4], still: 1.05, stance: wave },
    Move { name: "nod", seconds: NOD, role: Role::Gesture, fades: [0.12, 0.35], still: 0.3, stance: nod },
    Move {
        name: "cheer",
        seconds: CHEER,
        role: Role::Gesture,
        fades: [0.12, 0.4],
        still: 0.52,
        stance: cheer,
    },
    Move { name: "bow", seconds: BOW, role: Role::Gesture, fades: [0.15, 0.45], still: 1.1, stance: bow },
];

/// How a body is built: what a stance needs to know to put it into a pose.
struct Body<'a> {
    joints: &'a [Joint],
    /// How far the head reaches to the side, up and forwards from its middle, if the figure says so.
    skull: Option<Vec3>,
}

fn bend([turn, nod, tilt]: Bend) -> Quat {
    Quat::about(Vec3::Y, turn.to_radians())
        * Quat::about(Vec3::X, nod.to_radians())
        * Quat::about(Vec3::Z, tilt.to_radians())
}

/// The turn that takes one pair of directions to another: the first exactly, the second as nearly as it can.
fn aim(from: [Vec3; 2], to: [Vec3; 2]) -> Quat {
    let first = Quat::between(from[0], to[0]);
    let axis = to[0].unit();
    let flat = |v: Vec3| (v - axis * v.dot(axis)).unit();
    let (now, wanted) = (flat(first.turn(from[1])), flat(to[1]));
    let angle = axis.dot(now.cross(wanted)).atan2(now.dot(wanted));
    Quat::about(axis, angle) * first
}

impl Body<'_> {
    /// Moves a raised arm outwards and forwards, only as far as it takes to keep the hand out of the head: some
    /// figures have a head wider than their arms are long.
    fn beside_head(&self, arm: Arm, mark: &str, out_x: f32) -> Arm {
        let joint = |name: &str| self.at(&format!("{name}.{mark}"));
        let (Some(skull), Some(head), Some(crown)) = (self.skull, self.at("head"), self.at("crown")) else {
            return arm;
        };
        let (Some(shoulder), Some(elbow), Some(wrist)) =
            (joint("upper_arm"), joint("forearm"), joint("hand"))
        else {
            return arm;
        };
        let tip = joint("fingers").map_or(0.0, |f| (f - wrist).length() * 1.6);
        let middle = (head + crown) * 0.5;
        let at = |share: f32| {
            let lean = |v: Vec3, to: Vec3| v.unit().lerp(to.unit(), share);
            Arm {
                upper: lean(arm.upper, vec3(1.0, 0.0, 0.5)),
                fore: lean(arm.fore, vec3(1.0, 0.5, 0.75)),
                hand: lean(arm.hand, vec3(0.5, 1.0, 0.4)),
                ..arm
            }
        };
        let inside = |arm: Arm| {
            let side = |v: Vec3| vec3(v.x * out_x, v.y, v.z).unit();
            let hand = shoulder
                + side(arm.upper) * (elbow - shoulder).length()
                + side(arm.fore) * (wrist - elbow).length();
            [hand, hand + side(arm.hand) * tip].iter().any(|p| {
                let off = *p - middle;
                vec3(off.x / skull.x, off.y / skull.y, off.z / skull.z).length() < 1.0
            })
        };
        if !inside(arm) {
            return arm;
        }
        let (mut least, mut most) = (0.0, 1.0);
        for _ in 0..16 {
            let middle = (least + most) / 2.0;
            if inside(at(middle)) {
                least = middle;
            } else {
                most = middle;
            }
        }
        at(most)
    }

    fn at(&self, name: &str) -> Option<Vec3> {
        self.joints.iter().find(|j| j.name == name).map(|j| j.position)
    }

    /// How each joint is turned and moved, as its parent sees it. Joints rest unturned.
    fn pose(&self, s: &Stance) -> Vec<(String, Channel, [f32; 4])> {
        let mut out = Vec::new();
        let turn = |q: Quat| [q.x, q.y, q.z, q.w];
        let mut put = |name: String, channel, value| {
            if self.joints.iter().any(|j| j.name == name) {
                out.push((name, channel, value));
            }
        };
        let hips = bend(s.hips_bend);
        put("hips".into(), Channel::Position, [s.hips.x, s.hips.y, s.hips.z, 0.0]);
        for (name, by) in [("hips", s.hips_bend), ("chest", s.chest), ("neck", s.neck), ("head", s.head)] {
            put(name.into(), Channel::Rotation, turn(bend(by)));
        }
        put("chest".into(), Channel::Scale, [s.breath * 0.6, s.breath * 0.4, s.breath * 1.6, 0.0]);
        // The head and the arms do not grow with a breath.
        for name in ["neck", "upper_arm.L", "upper_arm.R"] {
            put(name.into(), Channel::Scale, [-s.breath * 0.6, -s.breath * 0.4, -s.breath * 1.6, 0.0]);
        }

        for (side, (mark, arm)) in [("L", s.arms[0]), ("R", s.arms[1])].into_iter().enumerate() {
            let out_x = if side == 0 { 1.0 } else { -1.0 };
            let arm = self.beside_head(arm, mark, out_x);
            let to = |v: Vec3| vec3(v.x * out_x, v.y, v.z).unit();
            let joint = |name: &str| self.at(&format!("{name}.{mark}"));
            if let (Some(shoulder), Some(elbow), Some(wrist)) =
                (joint("upper_arm"), joint("forearm"), joint("hand"))
            {
                let tip = joint("fingers").unwrap_or(wrist + (wrist - elbow));
                let (upper, fore, hand) =
                    ((elbow - shoulder).unit(), (wrist - elbow).unit(), (tip - wrist).unit());
                // A hand rests with its palm towards the body and its thumb in front.
                let palm = vec3(-hand.y.abs() * out_x, -hand.x.abs(), 0.0);
                let upper_turn = Quat::between(upper, to(arm.upper));
                let fore_turn = Quat::between(upper_turn.turn(fore), to(arm.fore)) * upper_turn;
                let hand_turn = aim([hand, palm], [to(arm.hand), to(arm.palm)]);
                // Half of the wrist's twist belongs to the forearm, as in a real arm.
                let twist = (fore_turn.back() * hand_turn).unit();
                let about = vec3(twist.x, twist.y, twist.z).dot(fore);
                let angle = 2.0 * about.atan2(twist.w);
                let angle = if angle > TAU / 2.0 {
                    angle - TAU
                } else if angle < -TAU / 2.0 {
                    angle + TAU
                } else {
                    angle
                };
                let fore_turn = fore_turn * Quat::about(fore, angle * 0.5);
                put(format!("upper_arm.{mark}"), Channel::Rotation, turn(upper_turn));
                put(format!("forearm.{mark}"), Channel::Rotation, turn(upper_turn.back() * fore_turn));
                put(format!("hand.{mark}"), Channel::Rotation, turn(fore_turn.back() * hand_turn));
                // Fingers close about the line across the palm.
                let across = hand.cross(palm);
                for (name, most) in [("fingers", 85.0f32), ("fingertips", 80.0), ("thumb", 30.0)] {
                    let curl = Quat::about(across, (arm.curl * most).to_radians());
                    put(format!("{name}.{mark}"), Channel::Rotation, turn(curl));
                }
            }
            if let (Some(hip), Some(knee), Some(ankle), Some(root)) =
                (joint("thigh"), joint("shin"), joint("foot"), self.at("hips"))
            {
                // The foot stays where it stands, and the knee gives way forwards.
                let top = root + s.hips + hips.turn(hip - root);
                let goal = ankle + s.feet[side];
                let (thigh, shin) = ((knee - hip).length(), (ankle - knee).length());
                let reach = goal - top;
                let far = reach.length().min((thigh + shin) * 0.9998);
                let along = reach.unit();
                let bow = ((thigh * thigh + far * far - shin * shin) / (2.0 * thigh * far)).clamp(-1.0, 1.0);
                let ahead = (vec3(0.1 * out_x, 0.0, 1.0) - along * along.z).unit();
                let knee_now = along * (thigh * bow) + ahead * (thigh * (1.0 - bow * bow).sqrt());
                let shin_now = along * far - knee_now;
                let thigh_turn = Quat::between(knee - hip, knee_now);
                let shin_turn = Quat::between(thigh_turn.turn(ankle - knee), shin_now) * thigh_turn;
                put(format!("thigh.{mark}"), Channel::Rotation, turn(hips.back() * thigh_turn));
                put(format!("shin.{mark}"), Channel::Rotation, turn(thigh_turn.back() * shin_turn));
                put(format!("foot.{mark}"), Channel::Rotation, turn(shin_turn.back()));
            }
        }
        out
    }
}

/// The clips a figure asks for in its notes, fitted to its body.
pub fn clips(clay: &Clay, shapes: &[String]) -> Result<Vec<Clip>, String> {
    let skull = clay.note("skull").and_then(|n| {
        let list: Vec<f32> = n.split_whitespace().filter_map(|n| n.parse().ok()).collect();
        Some(<[f32; 3]>::try_from(list).ok()?.into())
    });
    let body = Body { joints: &clay.joints, skull };
    let wanted: Vec<&str> = clay.note("moves").unwrap_or("").split_whitespace().collect();
    let mut clips = Vec::new();
    for name in wanted {
        clips.push(match name {
            "blink" => blink(clay)?,
            "glance" => glance(clay)?,
            _ => {
                let library = MOVES.iter().find(|m| m.name == name);
                play_out(library.ok_or(format!("there is no movement called {name}"))?, &body, shapes)
            }
        });
    }
    Ok(clips)
}

fn play_out(m: &Move, body: &Body, shapes: &[String]) -> Clip {
    let frames = (m.seconds * FPS).round() as usize;
    let stances: Vec<Stance> = (0..=frames).map(|f| (m.stance)(f as f32 / FPS)).collect();
    let poses: Vec<_> = stances.iter().map(|s| body.pose(s)).collect();
    let mut curves = Vec::new();
    for (i, (name, channel, _)) in poses[0].iter().enumerate() {
        let target = body.joints.iter().position(|j| j.name == *name).unwrap() as u16;
        let values: Vec<[f32; 4]> = poses.iter().map(|pose| pose[i].2).collect();
        let tolerance = match channel {
            Channel::Rotation => TURN,
            Channel::Scale => 0.0005,
            _ => MOVE,
        };
        let curve = fit(target, *channel, &values, tolerance);
        // What only repeats the resting pose is left out of the base, which has nothing under it to undo.
        let at_rest = match channel {
            Channel::Rotation => [0.0, 0.0, 0.0, 1.0],
            _ => [0.0; 4],
        };
        let idle =
            curve.frames.len() == 1 && curve.at(0.0).iter().zip(at_rest).all(|(a, b)| (a - b).abs() < 1e-5);
        if m.role != Role::Base || !idle {
            curves.push(curve);
        }
    }
    if let Some(smile) = shapes.iter().position(|s| s == "smile") {
        if stances.iter().any(|s| s.smile > 0.0) {
            let values: Vec<_> = stances.iter().map(|s| [s.smile, 0.0, 0.0, 0.0]).collect();
            curves.push(fit(smile as u16, Channel::Shape, &values, 0.01));
        }
    }
    Clip {
        name: m.name.into(),
        seconds: m.seconds,
        fps: FPS,
        role: m.role,
        flags: if m.role == Role::Base { LOOPS } else { 0 },
        fade_in: m.fades[0],
        fade_out: m.fades[1],
        every: [0.0; 2],
        still: m.still,
        curves,
    }
}

fn ambient(name: &str, seconds: f32, every: [f32; 2], curves: Vec<milanima::clip::Curve>) -> Clip {
    Clip {
        name: name.into(),
        seconds,
        fps: FPS,
        role: Role::Ambient,
        flags: 0,
        fade_in: 0.0,
        fade_out: 0.0,
        every,
        still: 0.0,
        curves,
    }
}

/// Each eye shuts flat and opens again. The eyes are the joints `eye.L` and `eye.R`, at the middle of each.
fn blink(clay: &Clay) -> Result<Clip, String> {
    let frames = (0.24 * FPS) as usize;
    let shut = |t: f32| -0.94 * swell(t, [0.0, 0.085], [0.11, 0.23]);
    let values: Vec<_> = (0..=frames).map(|f| [0.0, shut(f as f32 / FPS), 0.0, 0.0]).collect();
    let mut curves = Vec::new();
    for name in ["eye.L", "eye.R"] {
        let eye = clay.joint(name).ok_or(format!("a blink needs a joint called {name}"))?;
        curves.push(fit(eye as u16, Channel::Scale, &values, 0.01));
    }
    Ok(ambient("blink", frames as f32 / FPS, [2.2, 6.0], curves))
}

/// The pupils go to the other side, stay a moment and come back. The note `glance` says how far, in metres.
fn glance(clay: &Clay) -> Result<Clip, String> {
    let far: f32 =
        clay.note("glance").and_then(|n| n.parse().ok()).ok_or("a glance needs a note saying how far")?;
    let frames = (1.9 * FPS) as usize;
    let away = |t: f32| far * swell(t, [0.0, 0.12], [1.7, 1.84]);
    let values: Vec<_> = (0..=frames).map(|f| [away(f as f32 / FPS), 0.0, 0.0, 0.0]).collect();
    let mut curves = Vec::new();
    for name in ["pupil.L", "pupil.R"] {
        let pupil = clay.joint(name).ok_or(format!("a glance needs a joint called {name}"))?;
        curves.push(fit(pupil as u16, Channel::Position, &values, 0.0003));
    }
    Ok(ambient("glance", frames as f32 / FPS, [7.0, 16.0], curves))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_still_goes_round_without_a_jump() {
        let (a, b) = (idle(0.0), idle(8.0));
        assert!((a.hips - b.hips).length() < 1e-5);
        assert!(a.head.iter().zip(b.head).all(|(a, b)| (a - b).abs() < 1e-3));
    }

    #[test]
    fn every_gesture_begins_and_ends_standing() {
        for m in MOVES.iter().filter(|m| m.role == Role::Gesture) {
            let stand = idle(0.0);
            for t in [0.0, m.seconds] {
                let s = (m.stance)(t);
                for (a, b) in s.arms.iter().zip(&stand.arms) {
                    assert!((a.fore.unit() - b.fore.unit()).length() < 0.02, "{} at {t}", m.name);
                }
                assert!((s.hips - stand.hips).length() < 0.002, "{} at {t}", m.name);
            }
        }
    }

    #[test]
    fn aiming_keeps_the_first_direction_and_faces_the_second() {
        let q = aim([Vec3::X, Vec3::Y], [vec3(0.0, 1.0, 1.0), Vec3::Z]);
        assert!((q.turn(Vec3::X) - vec3(0.0, 1.0, 1.0).unit()).length() < 1e-5);
        assert!(q.turn(Vec3::Y).z > 0.7);
    }
}
