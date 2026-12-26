//! Hangs shapes on a skeleton: how much each joint pulls on each vertex.

use crate::clay::Joint;
use milanima::math::{ease, Vec3};

pub enum Hold {
    /// The whole part goes with one joint.
    Stiff(usize),
    /// Up to four joints for each vertex, and their pull out of 255, the strongest first.
    Soft(Vec<([u8; 4], [u8; 4])>),
}

/// Reads how a part is bound and works out its weights:
///
/// - `head` goes with one joint;
/// - `chain upper_arm.L forearm.L hand.L 0.03` is a limb: each joint takes over from the one before it across a
///   band this wide, in metres;
/// - `near hips thigh.L thigh.R 0.05` is a body: each vertex goes with the bones closest to it, and the number
///   says how far one reaches into another;
/// - `thick 0.1 0.08 ...` is a whole figure in one skin: a number for every joint says how thick the body is there.
pub fn weights(bind: &str, positions: &[Vec3], joints: &[Joint]) -> Result<Hold, String> {
    let words: Vec<&str> = bind.split_whitespace().collect();
    let find = |name: &str| {
        joints.iter().position(|j| j.name == name).ok_or(format!("there is no joint called {name}"))
    };
    let (kind, names) = match words[..] {
        [one] => return find(one).map(Hold::Stiff),
        ["thick", ref numbers @ ..] => return by_thickness(numbers, positions, joints),
        [kind @ ("chain" | "near"), ref names @ .., _] if names.len() > 1 => (kind, names),
        _ => return Err(format!("{bind:?} does not say how a part is bound")),
    };
    let width: f32 =
        words[words.len() - 1].parse().map_err(|_| format!("{bind:?} does not end in a width"))?;
    let bones: Vec<usize> = names.iter().map(|name| find(name)).collect::<Result<_, _>>()?;
    let at = |i: usize| joints[bones[i]].position;
    let mut pull = vec![0.0f32; bones.len()];
    let all = positions.iter().map(|&p| {
        if kind == "chain" {
            let mut left = 1.0;
            for i in (1..bones.len()).rev() {
                let before = (at(i) - at(i - 1)).unit();
                let after = if i + 1 < bones.len() { (at(i + 1) - at(i)).unit() } else { before };
                let past = (p - at(i)).dot((before + after).unit());
                let taken = ease(past / width + 0.5);
                pull[i] = left * taken;
                left *= 1.0 - taken;
            }
            pull[0] = left;
        } else {
            let far: Vec<f32> = bones.iter().map(|&bone| to_bone(p, bone, joints)).collect();
            let nearest = far.iter().copied().fold(f32::MAX, f32::min);
            for (pull, far) in pull.iter_mut().zip(&far) {
                *pull = (-((far - nearest) / width).powi(2)).exp();
            }
        }
        strongest(&bones, &pull)
    });
    Ok(Hold::Soft(all.collect()))
}

/// Each vertex goes with the bones it is closest to, counted in how thick those bones are: a wide belly keeps
/// what is far from the spine, and a thin arm lets go of what is near it.
fn by_thickness(numbers: &[&str], positions: &[Vec3], joints: &[Joint]) -> Result<Hold, String> {
    let thick: Vec<f32> = numbers.iter().filter_map(|n| n.parse().ok()).collect();
    if thick.len() != joints.len() {
        return Err("a figure in one skin needs a thickness for every joint".into());
    }
    // Every line from a joint to one that hangs on it, turned by the first.
    let bones: Vec<(usize, usize)> = (0..joints.len())
        .flat_map(|to| joints.iter().position(|j| j.name == joints[to].parent).map(|from| (from, to)))
        .collect();
    let all = positions.iter().map(|&p| {
        let mut far = vec![f32::MAX; joints.len()];
        for &(from, to) in &bones {
            let (t, off) = along(p, joints[from].position, joints[to].position);
            // Only the flat distance counts: how deep a vertex is follows from the picture, not from the bone.
            let flat = (off.x * off.x + off.y * off.y).sqrt();
            far[from] = far[from].min(flat / (thick[from] + (thick[to] - thick[from]) * t));
        }
        let nearest = far.iter().copied().fold(f32::MAX, f32::min);
        let pull: Vec<f32> = far.iter().map(|f| (-((f - nearest) / 0.22).powi(2)).exp()).collect();
        strongest(&(0..joints.len()).collect::<Vec<_>>(), &pull)
    });
    Ok(Hold::Soft(all.collect()))
}

/// How far a point is from a bone: the line from a joint to the first joint that hangs on it.
fn to_bone(p: Vec3, bone: usize, joints: &[Joint]) -> f32 {
    let from = joints[bone].position;
    let to = joints.iter().find(|j| j.parent == joints[bone].name).map_or(from, |j| j.position);
    along(p, from, to).1.length()
}

/// How far along a line the place nearest to a point is, from 0 to 1, and the way from there to the point.
fn along(p: Vec3, from: Vec3, to: Vec3) -> (f32, Vec3) {
    let line = to - from;
    let t = ((p - from).dot(line) / line.dot(line).max(1e-9)).clamp(0.0, 1.0);
    (t, p - from - line * t)
}

fn strongest(bones: &[usize], pull: &[f32]) -> ([u8; 4], [u8; 4]) {
    let mut order: Vec<usize> = (0..bones.len()).collect();
    order.sort_by(|&a, &b| pull[b].total_cmp(&pull[a]));
    order.truncate(4);
    let sum: f32 = order.iter().map(|&i| pull[i]).sum();
    let (mut joints, mut weights) = ([0; 4], [0; 4]);
    for (slot, &i) in order.iter().enumerate() {
        weights[slot] = (pull[i] / sum * 255.0).round() as u8;
        if weights[slot] > 0 {
            joints[slot] = bones[i] as u8;
        }
    }
    weights[0] = 255 - weights[1] - weights[2] - weights[3];
    (joints, weights)
}

#[cfg(test)]
mod tests {
    use super::*;
    use milanima::math::vec3;

    fn arm() -> Vec<Joint> {
        let joint = |name: &str, parent: &str, y: f32| Joint {
            name: name.into(),
            parent: parent.into(),
            position: vec3(0.0, y, 0.0),
        };
        vec![joint("upper", "", 1.0), joint("fore", "upper", 0.5), joint("hand", "fore", 0.1)]
    }

    #[test]
    fn a_limb_is_shared_only_round_its_joints() {
        let points = [vec3(0.0, 0.9, 0.0), vec3(0.0, 0.5, 0.0), vec3(0.0, 0.3, 0.0), vec3(0.0, 0.0, 0.0)];
        let Ok(Hold::Soft(all)) = weights("chain upper fore hand 0.1", &points, &arm()) else { panic!() };
        assert_eq!(all[0], ([0; 4], [255, 0, 0, 0]));
        assert!((i32::from(all[1].1[0]) - 128).abs() <= 1, "half and half at the elbow");
        assert_eq!(all[2], ([1, 0, 0, 0], [255, 0, 0, 0]));
        assert_eq!(all[3], ([2, 0, 0, 0], [255, 0, 0, 0]));
    }

    #[test]
    fn the_pull_on_a_vertex_always_adds_up() {
        let points: Vec<Vec3> = (0..200).map(|i| vec3(0.03, i as f32 * 0.006 - 0.1, 0.0)).collect();
        for bind in ["chain upper fore hand 0.3", "near upper fore hand 0.2"] {
            let Ok(Hold::Soft(all)) = weights(bind, &points, &arm()) else { panic!() };
            assert!(all.iter().all(|(_, w)| w.iter().map(|&w| u32::from(w)).sum::<u32>() == 255));
        }
    }

    #[test]
    fn a_joint_that_is_not_there_is_named() {
        let trouble = weights("tail", &[], &arm()).err().unwrap();
        assert!(trouble.contains("tail"));
    }
}
