import type { Material, Mesh } from "./core";

/** How many nodes a figure can have. */
export const NODES = 128;
/** How many figures leave a soft dark spot where they stand. */
export const FEET = 8;

const VERTEX = `
layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_uv;
layout(location = 3) in vec2 a_light_uv;
layout(location = 4) in vec3 a_colour;
layout(location = 5) in uvec4 a_joints;
layout(location = 6) in vec4 a_weights;
layout(std140) uniform Pose { vec4 rows[3 * ${NODES}]; };
uniform mat4 u_see;
uniform mat4 u_world;
uniform mat4 u_shade_see;
uniform float u_lift;
out vec3 v_position;
out vec3 v_normal;
out vec2 v_uv;
out vec2 v_light_uv;
out vec3 v_colour;
out vec3 v_in_shade;

void main() {
  vec4 row[3] = vec4[3](vec4(0), vec4(0), vec4(0));
  for (int i = 0; i < 4; i++) {
    int j = int(a_joints[i]) * 3;
    row[0] += rows[j] * a_weights[i];
    row[1] += rows[j + 1] * a_weights[i];
    row[2] += rows[j + 2] * a_weights[i];
  }
  vec4 p = vec4(a_position, 1);
  p = u_world * vec4(dot(row[0], p), dot(row[1], p), dot(row[2], p), 1);
  vec3 n = vec3(dot(row[0].xyz, a_normal), dot(row[1].xyz, a_normal), dot(row[2].xyz, a_normal));
  n = mat3(u_world) * n;
  v_position = p.xyz;
  v_normal = n;
  v_uv = a_uv;
  v_light_uv = a_light_uv;
  v_colour = pow(a_colour, vec3(2.2));
  gl_Position = u_see * p;
#ifndef DEPTH
  v_in_shade = (u_shade_see * vec4(p.xyz + normalize(n + vec3(0, 1e-5, 0)) * u_lift, 1)).xyz * 0.5 + 0.5;
#endif
}`;

const FRAGMENT = `
in vec3 v_position;
in vec3 v_normal;
in vec2 v_uv;
in vec2 v_light_uv;
in vec3 v_colour;
in vec3 v_in_shade;
uniform vec4 u_tint;
uniform vec4 u_finish;
uniform sampler2D u_image;
uniform sampler2D u_light_image;
uniform mediump sampler2DShadow u_shade;
uniform float u_light_scale;
uniform float u_shadow;
uniform float u_blur;
uniform vec3 u_eye;
uniform vec3 u_towards;
uniform vec3 u_key;
uniform vec3 u_around[9];
uniform vec4 u_feet[${FEET}];
out vec4 o_colour;

vec3 around(vec3 n) {
  return max(vec3(0), u_around[0] * 0.282095
    + 0.488603 * (u_around[1] * n.y + u_around[2] * n.z + u_around[3] * n.x)
    + 1.092548 * (u_around[4] * n.x * n.y + u_around[5] * n.y * n.z + u_around[7] * n.x * n.z)
    + 0.315392 * u_around[6] * (3.0 * n.z * n.z - 1.0)
    + 0.546274 * u_around[8] * (n.x * n.x - n.y * n.y));
}

/** How much of the key light gets past the figures: a dozen places on a spiral, each blended by the card. */
float past() {
  vec3 at = vec3(v_in_shade.xy, min(v_in_shade.z, 1.0));
  vec2 edge = min(at.xy, 1.0 - at.xy);
  if (min(edge.x, edge.y) <= 0.0) return 1.0;
  float sum = 0.0;
  for (int i = 0; i < 12; i++) {
    float r = sqrt((float(i) + 0.5) / 12.0) * u_blur, a = float(i) * 2.399963;
    sum += texture(u_shade, vec3(at.xy + r * vec2(cos(a), sin(a)), at.z));
  }
  return mix(1.0, sum / 12.0, smoothstep(0.0, 0.03, min(edge.x, edge.y)));
}

void main() {
  vec4 colour = vec4(v_colour * u_tint.rgb, u_tint.a);
#ifdef IMAGE
  colour *= texture(u_image, v_uv);
#endif
  if (colour.a < 0.004) discard;
#if SHADE > 0
  vec3 n = normalize(gl_FrontFacing ? v_normal : -v_normal);
  vec3 to_eye = normalize(u_eye - v_position);
#endif
#if SHADE == 1
  float soft = u_finish.x * 0.5, facing = dot(n, u_towards);
  float key = max(0.0, (facing + soft) / (1.0 + soft));
  key *= mix(key, 1.0, 1.0 - soft);
  #ifdef RECEIVES
  key *= past();
  #endif
  vec3 light = around(n) + u_key * key;
  float edge = pow(1.0 - max(0.0, dot(n, to_eye)), 3.0);
  vec3 extra = around(reflect(-to_eye, n)) * edge * u_finish.w;
#elif SHADE == 2
  vec3 light = texture(u_light_image, v_light_uv).rgb;
  light *= light * u_light_scale;
  float key = 1.0;
  #ifdef RECEIVES
  key = past();
  light *= mix(1.0, key, u_shadow);
  for (int i = 0; i < ${FEET}; i++) {
    vec3 off = (v_position - u_feet[i].xyz) / max(u_feet[i].w, 1e-4);
    light *= 1.0 - 0.62 * step(1e-3, u_feet[i].w) * exp(-dot(off, off * vec3(1, 9, 1)));
  }
  #endif
  vec3 extra = vec3(0);
#endif
#if SHADE > 0
  if (u_finish.z > 0.0) {
    float sharp = exp2(1.0 + 9.0 * u_finish.y);
    float glint = pow(max(0.0, dot(n, normalize(to_eye + u_towards))), sharp) * (sharp + 8.0) * 0.04;
    extra += u_key * glint * u_finish.z * key * step(0.0, dot(n, u_towards));
  }
  colour.rgb = colour.rgb * light + extra;
#endif
  // Leaves most colours as they are, and rounds off what is too bright for the screen.
  vec3 over = max(colour.rgb - 0.7, 0.0);
  colour.rgb = min(colour.rgb, 0.7) + 0.3 * (1.0 - exp(-over / 0.3));
  vec3 shown = mix(colour.rgb * 12.92, 1.055 * pow(colour.rgb, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, colour.rgb));
  // Half a step of noise, so that slow changes of light show no bands.
  shown += (fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))) - 0.5) / 255.0;
  o_colour = vec4(shown * colour.a, colour.a);
}`;

export interface Program {
  use: WebGLProgram;
  at: Record<string, WebGLUniformLocation | null>;
}

/** Makes each kind of program once, when the first surface needs it. */
export class Programs {
  private readonly made = new Map<string, Program>();

  constructor(private readonly gl: WebGL2RenderingContext) {}

  /** For drawing only how far away things are from the light. */
  depth(): Program {
    return this.get("#define DEPTH\n", "void main() {}");
  }

  surface(material: Material, mesh: Mesh): Program {
    const shade = ["flat", "lit", "baked"].indexOf(material.shade);
    let defines = `#define SHADE ${shade}\n`;
    if (material.image >= 0 && mesh.uv) defines += "#define IMAGE\n";
    if (material.receives) defines += "#define RECEIVES\n";
    return this.get(defines, FRAGMENT);
  }

  private get(defines: string, fragment: string): Program {
    const known = this.made.get(defines);
    if (known) return known;
    const { gl } = this;
    const use = gl.createProgram();
    for (const [type, source] of [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, fragment],
    ] as const) {
      const shader = gl.createShader(type)!;
      gl.shaderSource(shader, `#version 300 es\nprecision highp float;\n${defines}${source}`);
      gl.compileShader(shader);
      gl.attachShader(use, shader);
    }
    gl.linkProgram(use);
    if (!gl.getProgramParameter(use, gl.LINK_STATUS) && !gl.isContextLost()) {
      const logs = gl.getAttachedShaders(use)!.map((shader) => gl.getShaderInfoLog(shader));
      throw new Error(`milanima: a shader does not compile\n${gl.getProgramInfoLog(use)}\n${logs.join("\n")}`);
    }
    gl.uniformBlockBinding(use, gl.getUniformBlockIndex(use, "Pose"), 0);
    const at: Program["at"] = {};
    for (let i = 0; i < gl.getProgramParameter(use, gl.ACTIVE_UNIFORMS); i++) {
      const name = gl.getActiveUniform(use, i)!.name.replace("[0]", "");
      at[name] = gl.getUniformLocation(use, name);
    }
    const program = { use, at };
    this.made.set(defines, program);
    return program;
  }
}
