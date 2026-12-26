/** The engine, compiled from `core/`, as TypeScript sees it. `core/src/web.rs` is the other side. */

interface Calls {
  memory: WebAssembly.Memory;
  mila_alloc(length: number): number;
  mila_free(at: number, length: number): void;
  mila_open(at: number, length: number, seed: number): number;
  mila_trouble(): number;
  mila_trouble_length(): number;
  mila_close(stage: number): void;
  mila_counts(stage: number): number;
  mila_name(stage: number, kind: number, i: number): number;
  mila_image(stage: number, i: number): number;
  mila_material(stage: number, i: number): number;
  mila_mesh(stage: number, i: number): number;
  mila_shaped(stage: number, i: number): number;
  mila_clip(stage: number, i: number): number;
  mila_view(stage: number, i: number): number;
  mila_light(stage: number): number;
  mila_bounds(stage: number): number;
  mila_update(stage: number, seconds: number): number;
  mila_skin(stage: number): number;
  mila_node(stage: number, i: number): number;
  mila_play(stage: number, clip: number): number;
  mila_stop(stage: number): void;
  mila_playing(stage: number): number;
  mila_look(stage: number, across: number, up: number): void;
  mila_still(stage: number, still: number): void;
}

export type Vec3 = [number, number, number];

export interface Material {
  name: string;
  shade: "flat" | "lit" | "baked";
  twoSided: boolean;
  blended: boolean;
  casts: boolean;
  receives: boolean;
  image: number;
  lightImage: number;
  tint: [number, number, number, number];
  soft: number;
  gloss: number;
  shine: number;
  rim: number;
  lightScale: number;
}

export interface Mesh {
  node: number;
  material: number;
  shapes: number;
  positions: Float32Array;
  normals: Int8Array | null;
  uv: Float32Array | null;
  lightUv: Float32Array | null;
  colours: Uint8Array | null;
  joints: Uint8Array | null;
  weights: Uint8Array | null;
  indices: Uint16Array;
}

export interface View {
  name: string;
  eye: Vec3;
  target: Vec3;
  /** From the bottom of the picture to the top, in radians. */
  angle: number;
  /** Half the width and height round the target that stay in the picture, whatever its proportions. */
  keep: [number, number];
}

export interface Light {
  towards: Vec3;
  key: Vec3;
  around: Float32Array;
  background: Vec3;
  shadow: number;
}

export interface Clip {
  name: string;
  kind: "base" | "gesture" | "ambient";
  seconds: number;
}

/** The engine on the page. One is enough for everything the page shows. */
export class Core {
  private constructor(readonly calls: Calls) {}

  static async load(source: string | URL | Response | BufferSource): Promise<Core> {
    if (typeof source === "string" || source instanceof URL) source = await fetch(source);
    if (source instanceof Response) {
      if (!source.ok) throw new Error(`milanima: ${source.url} answered ${source.status}`);
      // Not the streaming call: some servers send .wasm files under another type, which it refuses.
      source = await source.arrayBuffer();
    }
    const { instance } = await WebAssembly.instantiate(source, {});
    return new Core(instance.exports as unknown as Calls);
  }

  /** Reads a `.mila` file, zipped or not. */
  async open(data: ArrayBuffer, seed = (Math.random() * 2 ** 32) >>> 0): Promise<Actor> {
    let bytes = new Uint8Array(data);
    if (bytes[0] === 0x1f && bytes[1] === 0x8b) {
      const open = new Blob([data]).stream().pipeThrough(new DecompressionStream("gzip"));
      bytes = new Uint8Array(await new Response(open).arrayBuffer());
    }
    const { calls } = this;
    const at = calls.mila_alloc(bytes.length);
    new Uint8Array(calls.memory.buffer).set(bytes, at);
    const stage = calls.mila_open(at, bytes.length, seed);
    calls.mila_free(at, bytes.length);
    if (!stage) throw new Error(`milanima: ${this.text(calls.mila_trouble(), calls.mila_trouble_length())}`);
    return new Actor(this, stage);
  }

  text(at: number, length: number): string {
    return new TextDecoder().decode(new Uint8Array(this.calls.memory.buffer, at, length));
  }
}

const SHADES = ["flat", "lit", "baked"] as const;
const KINDS = ["base", "gesture", "ambient"] as const;

/** One figure or room. What it hands out points into the engine's memory: use it before the next call. */
export class Actor {
  readonly name: string;
  readonly nodes: string[];
  readonly clips: Clip[];
  readonly views: View[];
  readonly materials: Material[];
  readonly light: Light | null;
  readonly low: Vec3;
  readonly high: Vec3;
  readonly meshes: number;
  readonly images: number;

  constructor(
    private readonly core: Core,
    private stage: number,
  ) {
    const { calls } = core;
    const [nodes, images, materials, meshes, clips, views, , light] = this.whole(calls.mila_counts(stage), 8);
    const list = <T>(count: number, each: (i: number) => T) => Array.from({ length: count }, (_, i) => each(i));
    const name = (kind: number, i: number) => {
      const [at, length] = this.whole(calls.mila_name(stage, kind, i), 2);
      return core.text(at!, length!);
    };
    this.name = name(6, 0);
    this.images = images!;
    this.meshes = meshes!;
    this.nodes = list(nodes!, (i) => name(0, i));
    this.clips = list(clips!, (i) => {
      const [kind, seconds] = this.numbers(calls.mila_clip(stage, i), 2);
      return { name: name(4, i), kind: KINDS[kind!]!, seconds: seconds! };
    });
    this.views = list(views!, (i) => {
      const v = [...this.numbers(calls.mila_view(stage, i), 9)];
      const keep = v.slice(7) as [number, number];
      return { name: name(5, i), eye: v.slice(0, 3) as Vec3, target: v.slice(3, 6) as Vec3, angle: v[6]!, keep };
    });
    this.materials = list(materials!, (i) => {
      const m = [...this.numbers(calls.mila_material(stage, i), 13)];
      const flags = m[1]!;
      return {
        name: name(2, i),
        shade: SHADES[m[0]!]!,
        twoSided: (flags & 1) !== 0,
        blended: (flags & 2) !== 0,
        casts: (flags & 4) !== 0,
        receives: (flags & 8) !== 0,
        image: m[2]!,
        lightImage: m[3]!,
        tint: m.slice(4, 8) as [number, number, number, number],
        soft: m[8]!,
        gloss: m[9]!,
        shine: m[10]!,
        rim: m[11]!,
        lightScale: m[12]!,
      };
    });
    const l = light ? [...this.numbers(calls.mila_light(stage), 37)] : null;
    this.light = l && {
      towards: l.slice(0, 3) as Vec3,
      key: l.slice(3, 6) as Vec3,
      around: new Float32Array(l.slice(6, 33)),
      background: l.slice(33, 36) as Vec3,
      shadow: l[36]!,
    };
    const box = [...this.numbers(calls.mila_bounds(stage), 6)];
    this.low = box.slice(0, 3) as Vec3;
    this.high = box.slice(3) as Vec3;
  }

  private whole(at: number, count: number) {
    return new Uint32Array(this.core.calls.memory.buffer, at, count);
  }

  private numbers(at: number, count: number) {
    return new Float32Array(this.core.calls.memory.buffer, at, count);
  }

  image(i: number): { blob: Blob; repeats: boolean } {
    const [at, length, kind, repeats] = this.whole(this.core.calls.mila_image(this.stage, i), 4);
    const bytes = new Uint8Array(this.core.calls.memory.buffer, at!, length!).slice();
    return { blob: new Blob([bytes], { type: kind === 1 ? "image/webp" : "image/png" }), repeats: repeats === 1 };
  }

  mesh(i: number): Mesh {
    const { buffer } = this.core.calls.memory;
    const [node, material, count, indexCount, shapes, ...at] = this.whole(this.core.calls.mila_mesh(this.stage, i), 13);
    const n = count!;
    return {
      node: node!,
      material: material!,
      shapes: shapes!,
      positions: new Float32Array(buffer, at[0]!, n * 3),
      normals: at[1] ? new Int8Array(buffer, at[1], n * 4) : null,
      uv: at[2] ? new Float32Array(buffer, at[2], n * 2) : null,
      lightUv: at[3] ? new Float32Array(buffer, at[3], n * 2) : null,
      colours: at[4] ? new Uint8Array(buffer, at[4], n * 4) : null,
      joints: at[5] ? new Uint8Array(buffer, at[5], n * 4) : null,
      weights: at[6] ? new Uint8Array(buffer, at[6], n * 4) : null,
      indices: new Uint16Array(buffer, at[7]!, indexCount!),
    };
  }

  /** The positions of a mesh with its shapes applied. */
  shaped(i: number, count: number): Float32Array {
    return this.numbers(this.core.calls.mila_shaped(this.stage, i), count * 3);
  }

  /** Lets time pass, and says what changed. */
  update(seconds: number): { pose: boolean; shapes: boolean } {
    const changed = this.core.calls.mila_update(this.stage, seconds);
    return { pose: (changed & 1) !== 0, shapes: (changed & 2) !== 0 };
  }

  /** For every node three rows of four numbers, which take the resting figure to where it is now. */
  skin(): Float32Array {
    return this.numbers(this.core.calls.mila_skin(this.stage), this.nodes.length * 12);
  }

  /** Where a node is in the figure's own space. */
  node(i: number): Vec3 {
    const m = this.numbers(this.core.calls.mila_node(this.stage, i), 12);
    return [m[3]!, m[7]!, m[11]!];
  }

  play(clip: number): boolean {
    return this.core.calls.mila_play(this.stage, clip) !== 0;
  }

  stop(): void {
    this.core.calls.mila_stop(this.stage);
  }

  /** The clip that was asked for and is playing, or -1. */
  playing(): number {
    return this.core.calls.mila_playing(this.stage);
  }

  look(across: number, up: number): void {
    this.core.calls.mila_look(this.stage, across, up);
  }

  still(still: boolean): void {
    this.core.calls.mila_still(this.stage, still ? 1 : 0);
  }

  close(): void {
    if (this.stage) this.core.calls.mila_close(this.stage);
    this.stage = 0;
  }
}
