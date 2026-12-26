import type { Actor, Light, Material, Vec3 } from "./core";
import type { Figure } from "./figure";
import { apply, box, facing, type Mat4, times } from "./maths";
import { FEET, NODES, type Program, Programs } from "./shaders";

interface Surface {
  program: Program;
  material: Material;
  array: WebGLVertexArrayObject;
  positions: WebGLBuffer;
  /** The number of the mesh, and how many vertices and indices it has. */
  mesh: number;
  vertices: number;
  count: number;
  moves: boolean;
}

/** A figure as the graphics card holds it. */
export interface Loaded {
  pose: WebGLBuffer;
  surfaces: Surface[];
  images: WebGLTexture[];
  buffers: WebGLBuffer[];
}

/** For figures that stand nowhere in particular: a big soft window to the front and left, and a pale room. */
export const STUDIO: Light = {
  towards: [-0.42, 0.62, 0.66],
  key: [0.62, 0.6, 0.57],
  // prettier-ignore
  around: new Float32Array([
    2.45, 2.42, 2.44,   0.42, 0.43, 0.46,   0.3, 0.29, 0.28,   0, 0, 0,
    0, 0, 0,   0, 0, 0,   0, 0, 0,   0, 0, 0,   0, 0, 0,
  ]),
  background: [1, 1, 1],
  shadow: 0.45,
};

const SHADE_SIZE = 1024;

export class Renderer {
  private readonly programs: Programs;
  private readonly shade: { image: WebGLTexture; frame: WebGLFramebuffer };
  private readonly nothing: WebGLTexture;

  constructor(readonly gl: WebGL2RenderingContext) {
    this.programs = new Programs(gl);
    const image = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, image);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, SHADE_SIZE, SHADE_SIZE);
    for (const [key, value] of [
      [gl.TEXTURE_MIN_FILTER, gl.LINEAR],
      [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
      [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE],
      [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
      [gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE],
      [gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL],
    ] as const)
      gl.texParameteri(gl.TEXTURE_2D, key, value);
    const frame = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, image, 0);
    gl.drawBuffers([gl.NONE]);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    this.shade = { image, frame };
    this.nothing = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.nothing);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4).fill(255));
  }

  /** Hands a figure to the graphics card. */
  async load(actor: Actor): Promise<Loaded> {
    const { gl } = this;
    if (actor.nodes.length > NODES) throw new Error(`milanima: ${actor.name} has more than ${NODES} nodes`);
    // Light is a number, not a colour, so its picture is not taken as sRGB.
    const light = new Set(actor.materials.map((material) => material.lightImage));
    const pictures = await Promise.all(
      Array.from({ length: actor.images }, async (_, i) => {
        const { blob, repeats } = actor.image(i);
        const options = { colorSpaceConversion: "none", premultiplyAlpha: "none" } as const;
        return { bitmap: await createImageBitmap(blob, options), repeats, light: light.has(i) };
      }),
    );
    const images = pictures.map(({ bitmap, repeats, light }) => {
      const image = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, image);
      gl.texImage2D(gl.TEXTURE_2D, 0, light ? gl.RGBA8 : gl.SRGB8_ALPHA8, gl.RGBA, gl.UNSIGNED_BYTE, bitmap);
      const wrap = repeats ? gl.REPEAT : gl.CLAMP_TO_EDGE;
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, light ? gl.LINEAR : gl.LINEAR_MIPMAP_LINEAR);
      if (!light) {
        gl.generateMipmap(gl.TEXTURE_2D);
        const sharper = gl.getExtension("EXT_texture_filter_anisotropic");
        if (sharper) gl.texParameteri(gl.TEXTURE_2D, sharper.TEXTURE_MAX_ANISOTROPY_EXT, 4);
      }
      bitmap.close();
      return image;
    });

    const buffers: WebGLBuffer[] = [];
    const buffer = (target: number, data: ArrayBufferView, use: number = gl.STATIC_DRAW) => {
      const made = gl.createBuffer();
      gl.bindBuffer(target, made);
      gl.bufferData(target, data as BufferSource, use);
      buffers.push(made);
      return made;
    };
    const surfaces = Array.from({ length: actor.meshes }, (_, i): Surface => {
      const mesh = actor.mesh(i);
      const material = actor.materials[mesh.material]!;
      const array = gl.createVertexArray();
      gl.bindVertexArray(array);
      const list = (at: number, data: ArrayBufferView | null, size: number, type: number, normalized = false) => {
        if (!data) return;
        buffer(gl.ARRAY_BUFFER, data);
        gl.enableVertexAttribArray(at);
        gl.vertexAttribPointer(at, size, type, normalized, 0, 0);
      };
      const moves = mesh.shapes > 0;
      const positions = buffer(gl.ARRAY_BUFFER, mesh.positions, moves ? gl.DYNAMIC_DRAW : gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
      if (mesh.normals) {
        buffer(gl.ARRAY_BUFFER, mesh.normals);
        gl.enableVertexAttribArray(1);
        gl.vertexAttribPointer(1, 3, gl.BYTE, true, 4, 0);
      }
      list(2, mesh.uv, 2, gl.FLOAT);
      list(3, mesh.lightUv, 2, gl.FLOAT);
      if (mesh.colours) {
        buffer(gl.ARRAY_BUFFER, mesh.colours);
        gl.enableVertexAttribArray(4);
        gl.vertexAttribPointer(4, 3, gl.UNSIGNED_BYTE, true, 4, 0);
      }
      list(6, mesh.weights, 4, gl.UNSIGNED_BYTE, true);
      if (mesh.joints) {
        buffer(gl.ARRAY_BUFFER, mesh.joints);
        gl.enableVertexAttribArray(5);
        gl.vertexAttribIPointer(5, 4, gl.UNSIGNED_BYTE, 0, 0);
      }
      buffer(gl.ELEMENT_ARRAY_BUFFER, mesh.indices);
      gl.bindVertexArray(null);
      const [vertices, count] = [mesh.positions.length / 3, mesh.indices.length];
      return {
        program: this.programs.surface(material, mesh),
        material,
        array,
        positions,
        mesh: i,
        vertices,
        count,
        moves,
      };
    });
    // See-through surfaces come last, over what is behind them.
    surfaces.sort((a, b) => Number(a.material.blended) - Number(b.material.blended));
    const pose = buffer(gl.UNIFORM_BUFFER, new Float32Array(NODES * 12), gl.DYNAMIC_DRAW);
    const loaded = { pose, surfaces, images, buffers };
    this.pose(actor, loaded, true);
    return loaded;
  }

  /** Takes over a new pose. */
  pose(actor: Actor, loaded: Loaded, shapes: boolean): void {
    const { gl } = this;
    gl.bindBuffer(gl.UNIFORM_BUFFER, loaded.pose);
    gl.bufferSubData(gl.UNIFORM_BUFFER, 0, actor.skin());
    if (!shapes) return;
    for (const surface of loaded.surfaces) {
      if (!surface.moves) continue;
      gl.bindBuffer(gl.ARRAY_BUFFER, surface.positions);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, actor.shaped(surface.mesh, surface.vertices));
    }
  }

  unload(loaded: Loaded): void {
    const { gl } = this;
    loaded.surfaces.forEach((surface) => gl.deleteVertexArray(surface.array));
    loaded.buffers.forEach((buffer) => gl.deleteBuffer(buffer));
    loaded.images.forEach((image) => gl.deleteTexture(image));
  }

  draw(figures: Figure[], see: Mat4, eye: Vec3, light: Light, background: Vec3 | null): void {
    const { gl } = this;
    const shown = figures.filter((figure) => figure.visible && figure.loaded);
    const { see: shadeSee, texel } = this.castShade(shown, light);

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight);
    if (background) gl.clearColor(...background, 1);
    else gl.clearColor(0, 0, 0, 0);
    gl.depthMask(true);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.cullFace(gl.BACK);

    const feet = new Float32Array(FEET * 4);
    let foot = 0;
    for (const figure of shown)
      for (const name of ["foot.L", "foot.R"])
        if (foot < FEET && figure.has(name)) {
          const [x, , z] = figure.node(name);
          feet.set([x, figure.world[13]!, z, 0.11 * Math.hypot(figure.world[0]!, figure.world[2]!)], foot++ * 4);
        }

    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, this.shade.image);
    // Rooms first, and see-through surfaces after everything else.
    const all = shown.flatMap((figure) => figure.loaded!.surfaces.map((surface) => ({ figure, surface })));
    all.sort((a, b) => Number(a.surface.material.blended) - Number(b.surface.material.blended));
    let last: Program | null = null;
    for (const { figure, surface } of all) {
      const { material, program } = surface;
      const { at } = program;
      if (program !== last) {
        gl.useProgram(program.use);
        gl.uniformMatrix4fv(at.u_see!, false, see);
        gl.uniformMatrix4fv(at.u_shade_see!, false, shadeSee);
        gl.uniform1i(at.u_image!, 0);
        gl.uniform1i(at.u_light_image!, 1);
        gl.uniform1i(at.u_shade!, 2);
        gl.uniform3fv(at.u_eye!, eye);
        gl.uniform3fv(at.u_towards!, light.towards);
        gl.uniform3fv(at.u_key!, light.key);
        gl.uniform3fv(at.u_around!, light.around);
        gl.uniform1f(at.u_shadow!, light.shadow);
        gl.uniform4fv(at.u_feet!, feet);
        last = program;
      }
      const moving = material.shade === "lit";
      // Shade is soft on a floor and close on the figure itself.
      gl.uniform1f(at.u_blur!, (moving ? 0.012 : 0.035) / (texel * SHADE_SIZE));
      gl.uniform1f(at.u_lift!, moving ? texel * 2.5 : 0);
      gl.uniformMatrix4fv(at.u_world!, false, figure.world);
      const [r, g, b, a] = material.tint;
      gl.uniform4f(at.u_tint!, r ** 2.2, g ** 2.2, b ** 2.2, a);
      gl.uniform4f(at.u_finish!, material.soft, material.gloss, material.shine, material.rim);
      gl.uniform1f(at.u_light_scale!, material.lightScale);
      const image = (number: number) => figure.loaded!.images[number] ?? this.nothing;
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, image(material.image));
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, image(material.lightImage));
      if (material.twoSided) gl.disable(gl.CULL_FACE);
      else gl.enable(gl.CULL_FACE);
      if (material.blended) gl.enable(gl.BLEND);
      else gl.disable(gl.BLEND);
      gl.depthMask(!material.blended);
      this.surface(figure, surface);
    }
    gl.bindVertexArray(null);
    gl.depthMask(true);
  }

  private surface(figure: Figure, surface: Surface): void {
    const { gl } = this;
    gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, figure.loaded!.pose);
    gl.bindVertexArray(surface.array);
    // What a surface has no list of is the same for all of it.
    const mesh = this.whole(figure, surface);
    gl.vertexAttrib3f(1, 0, 1, 0);
    gl.vertexAttrib3f(4, 1, 1, 1);
    gl.vertexAttribI4ui(5, mesh, 0, 0, 0);
    gl.vertexAttrib4f(6, 1, 0, 0, 0);
    gl.drawElements(gl.TRIANGLES, surface.count, gl.UNSIGNED_SHORT, 0);
  }

  private readonly nodeOf = new WeakMap<Surface, number>();
  private whole(figure: Figure, surface: Surface): number {
    let node = this.nodeOf.get(surface);
    if (node === undefined) this.nodeOf.set(surface, (node = figure.actor.mesh(surface.mesh).node));
    return node;
  }

  /** Draws how far every figure is from the light, as seen from it. */
  private castShade(shown: Figure[], light: Light): { see: Mat4; texel: number } {
    const { gl } = this;
    const casting = shown.filter((f) => f.loaded!.surfaces.some((s) => s.material.casts && s.material.shade === "lit"));
    const turn = facing(light.towards, [0, 0, 0]);
    const [low, high]: [Vec3, Vec3] = [
      [Infinity, Infinity, Infinity],
      [-Infinity, -Infinity, -Infinity],
    ];
    for (const figure of casting) {
      const { low: from, high: to } = figure.bounds;
      // Raised arms and hops go past the box a figure rests in.
      const room = (to[1] - from[1]) * 0.22;
      for (let corner = 0; corner < 8; corner++) {
        const p = [0, 1, 2].map((i) => {
          const wide = i === 1 && !(corner & 2) ? 0.01 : room;
          return corner & (1 << i) ? to[i]! + wide : from[i]! - wide;
        }) as Vec3;
        const [x, y, z] = apply(times(turn, figure.world), p);
        [x, y, z].forEach((v, i) => {
          low[i] = Math.min(low[i]!, v);
          high[i] = Math.max(high[i]!, v);
        });
      }
    }
    if (casting.length === 0) [0, 1, 2].forEach((i) => ((low[i] = -1), (high[i] = 1)));
    const wide = Math.max(high[0] - low[0], high[1] - low[1]);
    [0, 1].forEach((i) => (high[i] = low[i]! + wide));
    const see = times(box(low, high), turn);

    gl.bindFramebuffer(gl.FRAMEBUFFER, this.shade.frame);
    gl.viewport(0, 0, SHADE_SIZE, SHADE_SIZE);
    gl.depthMask(true);
    gl.enable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    gl.disable(gl.CULL_FACE);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    if (casting.length > 0) {
      const depth = this.programs.depth();
      gl.useProgram(depth.use);
      gl.uniformMatrix4fv(depth.at.u_see!, false, see);
      gl.enable(gl.POLYGON_OFFSET_FILL);
      gl.polygonOffset(1.5, 3);
      for (const figure of casting) {
        gl.uniformMatrix4fv(depth.at.u_world!, false, figure.world);
        for (const surface of figure.loaded!.surfaces) if (surface.material.casts) this.surface(figure, surface);
      }
      gl.disable(gl.POLYGON_OFFSET_FILL);
    }
    return { see, texel: wide / SHADE_SIZE };
  }
}
