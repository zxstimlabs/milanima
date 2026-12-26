//! Between colours as they are stored and light as it adds up.

use milanima::math::{vec3, Vec3};

pub fn to_light(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub fn to_stored(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

pub fn light_of(c: [u8; 4]) -> Vec3 {
    let [r, g, b, _] = c.map(|v| to_light(f32::from(v) / 255.0));
    vec3(r, g, b)
}

pub fn stored(v: Vec3) -> [u8; 3] {
    v.array().map(|v| (to_stored(v) * 255.0).round() as u8)
}
