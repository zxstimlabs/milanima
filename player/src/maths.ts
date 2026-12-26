import type { Vec3 } from "./core";

/** Sixteen numbers, column by column, as WebGL takes them. */
export type Mat4 = Float32Array;

export const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const mix = (a: Vec3, b: Vec3, t: number) => a.map((v, i) => v + (b[i]! - v) * t) as Vec3;
export const cross = (a: Vec3, b: Vec3): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
export const unit = (a: Vec3): Vec3 => {
  const length = Math.hypot(...a) || 1;
  return [a[0] / length, a[1] / length, a[2] / length];
};

export function times(a: Mat4, b: Mat4): Mat4 {
  const out = new Float32Array(16);
  for (let c = 0; c < 4; c++)
    for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) out[c * 4 + r]! += a[k * 4 + r]! * b[c * 4 + k]!;
  return out;
}

export function apply(m: Mat4, [x, y, z]: Vec3): [number, number, number, number] {
  return [0, 1, 2, 3].map((r) => m[r]! * x + m[4 + r]! * y + m[8 + r]! * z + m[12 + r]!) as never;
}

/** Turns the world so that a viewer at `eye` looks down its -z at `target`. */
export function facing(eye: Vec3, target: Vec3): Mat4 {
  const back = unit(sub(eye, target));
  const across = unit(cross(Math.abs(back[1]) > 0.999 ? [0, 0, 1] : [0, 1, 0], back));
  const up = cross(back, across);
  const axes = [across, up, back];
  const out = new Float32Array(16);
  axes.forEach((axis, r) => {
    for (let c = 0; c < 3; c++) out[c * 4 + r] = axis[c]!;
    out[12 + r] = -dot(axis, eye);
  });
  out[15] = 1;
  return out;
}

export function perspective(angle: number, aspect: number, near: number, far: number): Mat4 {
  const f = 1 / Math.tan(angle / 2);
  // prettier-ignore
  return new Float32Array([f / aspect, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) / (near - far), -1, 0, 0, (2 * far * near) / (near - far), 0]);
}

/** A box seen straight on: what is between these corners fills the picture. */
export function box(low: Vec3, high: Vec3): Mat4 {
  const s = [0, 1, 2].map((i) => 2 / (high[i]! - low[i]!));
  const o = [0, 1, 2].map((i) => -(high[i]! + low[i]!) / (high[i]! - low[i]!));
  // prettier-ignore
  return new Float32Array([s[0]!, 0, 0, 0, 0, s[1]!, 0, 0, 0, 0, -s[2]!, 0, o[0]!, o[1]!, -o[2]!, 1]);
}

/** Where a figure stands, which way it faces (radians to its left) and how big it is. */
export function placed(position: Vec3, turn: number, scale: number): Mat4 {
  const [c, s] = [Math.cos(turn) * scale, Math.sin(turn) * scale];
  return new Float32Array([c, 0, -s, 0, 0, scale, 0, 0, s, 0, c, 0, ...position, 1]);
}
