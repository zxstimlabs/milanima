import { Core, type Light, type Vec3, type View } from "./core";
import { Figure, type Place } from "./figure";
import { apply, cross, facing, type Mat4, mix, perspective, sub, times, unit } from "./maths";
import { Renderer, STUDIO } from "./renderer";

export interface StageOptions {
  /** Where the engine's `.wasm` file is. Left out, it is next to this script. */
  wasm?: string | URL;
  /** Show moments instead of movement. Left out, the reader's own setting for reduced motion decides. */
  still?: boolean;
  /** Let figures look at the pointer. */
  follow?: boolean;
  /** How many pixels of the canvas there may be to one on the page. */
  sharpness?: number;
  /** "light" fills what is behind everything with the room's own background. */
  background?: "clear" | "light" | Vec3;
}

export interface Camera {
  eye: Vec3;
  target: Vec3;
  angle: number;
  keep?: [number, number];
}

let engine: { from: string; core: Promise<Core> } | undefined;

function load(wasm: string | URL = new URL("./milanima.wasm", import.meta.url)): Promise<Core> {
  const from = String(wasm);
  if (engine?.from !== from) engine = { from, core: Core.load(wasm) };
  const { core } = engine;
  // A page that lost its connection for a moment may try again.
  core.catch(() => (engine = undefined));
  return core;
}

const ease = (t: number) => t * t * (3 - 2 * t);

/** A canvas with figures and rooms on it. It draws only while it can be seen and something moves. */
export class Stage {
  readonly figures: Figure[] = [];
  private renderer: Renderer | null;
  private readonly gone = new AbortController();
  private light: Light | null = null;
  private background: "clear" | "light" | Vec3;
  private readonly sharpness: number;
  private follow: boolean;
  private quiet: boolean;
  private camera: Camera = { eye: [0, 1, 4], target: [0, 0.6, 0], angle: 0.5 };
  private going: { from: Camera; to: Camera; begun: number; seconds: number } | null = null;
  private turn: [number, number] = [0, 0];
  private seen = true;
  private frame = 0;
  private before = 0;
  private stale = true;

  /** Resolves when the engine is ready. Fails if the browser has no WebGL2. */
  static async create(canvas: HTMLCanvasElement, options: StageOptions = {}): Promise<Stage> {
    const core = await load(options.wasm);
    return new Stage(canvas, core, options);
  }

  private constructor(
    readonly canvas: HTMLCanvasElement,
    private readonly core: Core,
    options: StageOptions,
  ) {
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: true, powerPreference: "low-power" });
    if (!gl) throw new Error("milanima: this browser has no WebGL2");
    this.renderer = new Renderer(gl);
    this.background = options.background ?? "clear";
    this.sharpness = options.sharpness ?? 2;
    this.follow = options.follow ?? true;

    const { signal } = this.gone;
    const less = matchMedia("(prefers-reduced-motion: reduce)");
    this.quiet = options.still ?? less.matches;
    if (options.still === undefined) less.addEventListener("change", () => this.keepStill(less.matches), { signal });

    const size = new ResizeObserver(() => this.resize());
    size.observe(canvas);
    const sight = new IntersectionObserver(([entry]) => {
      this.seen = entry!.isIntersecting;
      this.wake();
    });
    sight.observe(canvas);
    signal.addEventListener("abort", () => (size.disconnect(), sight.disconnect()));
    document.addEventListener("visibilitychange", () => this.wake(), { signal });
    addEventListener("pointermove", (event) => this.pointer(event), { signal, passive: true });
    document.addEventListener("pointerleave", () => this.lookAway(), { signal });
    addEventListener("pointerup", (event) => event.pointerType !== "mouse" && this.lookAway(), { signal });

    canvas.addEventListener("webglcontextlost", (event) => (event.preventDefault(), (this.renderer = null)), {
      signal,
    });
    canvas.addEventListener("webglcontextrestored", () => void this.restore(gl), { signal });
    this.resize();
  }

  /** Brings a figure or a room onto the stage. The first one with a view decides where it is seen from. */
  async add(file: string | URL | ArrayBuffer, place: Place = {}): Promise<Figure> {
    let data = file;
    if (!(data instanceof ArrayBuffer)) {
      const answer = await fetch(data);
      if (!answer.ok) throw new Error(`milanima: ${answer.url} answered ${answer.status}`);
      data = await answer.arrayBuffer();
    }
    const actor = await this.core.open(data);
    if (this.gone.signal.aborted || !this.renderer) {
      actor.close();
      throw new Error("milanima: the stage was closed while a file was loading");
    }
    actor.still(this.quiet);
    const figure = new Figure(actor, await this.renderer.load(actor), () => this.wake());
    figure.place(place);
    if (this.gone.signal.aborted) {
      figure.close();
      throw new Error("milanima: the stage was closed while a file was loading");
    }
    if (!this.figures.some((other) => other.views.length > 0)) this.see(figure);
    this.light ??= figure.light;
    this.figures.push(figure);
    this.stale = true;
    this.wake();
    return figure;
  }

  remove(figure: Figure): void {
    const at = this.figures.indexOf(figure);
    if (at < 0) return;
    this.figures.splice(at, 1);
    if (figure.loaded) this.renderer?.unload(figure.loaded);
    if (this.light === figure.light) this.light = this.figures.find((other) => other.light)?.light ?? null;
    figure.close();
    this.stale = true;
    this.wake();
  }

  /** Looks at a figure from one of its own views, or straight at all of it if it has none. */
  see(figure: Figure, view?: string, seconds = 0): void {
    const found = view === undefined ? figure.views[0] : figure.views.find((v) => v.name === view);
    if (found) return this.seeFrom(found, seconds);
    if (view !== undefined) throw new Error(`milanima: ${figure.name} has no view "${view}"`);
    const { low, high } = figure.bounds;
    const [m, middle] = [figure.world, mix(low, high, 0.5)];
    const [x, y, z] = apply(m, middle);
    const [wide, tall] = [(high[0] - low[0]) * 0.72, (high[1] - low[1]) * 0.6];
    const far = tall * 5.2;
    this.seeFrom({ eye: [x, y + tall * 0.3, z + far], target: [x, y, z], angle: 0.4, keep: [wide, tall] }, seconds);
  }

  /** Moves the camera, at once or in so many seconds. */
  seeFrom(to: Camera | View, seconds = 0): void {
    const from = this.going ? this.between() : this.camera;
    const camera = { eye: to.eye, target: to.target, angle: to.angle, keep: to.keep };
    this.going = seconds > 0 && !this.quiet ? { from, to: camera, begun: performance.now(), seconds } : null;
    this.camera = camera;
    this.stale = true;
    this.wake();
  }

  /** Walks round what the camera looks at: radians to the right, and up. */
  orbit(across: number, up: number): void {
    this.turn = [across, up];
    this.stale = true;
    this.wake();
  }

  keepStill(still: boolean): void {
    this.quiet = still;
    this.figures.forEach((figure) => figure.actor.still(still));
    this.stale = true;
    this.wake();
  }

  get still(): boolean {
    return this.quiet;
  }

  /** The figure under a place on the page, such as a click. Rooms do not count. */
  under(clientX: number, clientY: number): Figure | null {
    const box = this.canvas.getBoundingClientRect();
    const [x, y] = [((clientX - box.left) / box.width) * 2 - 1, 1 - ((clientY - box.top) / box.height) * 2];
    const { see } = this.eyes();
    const hit = this.figures.filter((figure) => {
      if (figure.light) return false;
      const { low, high } = figure.bounds;
      const m = times(see, figure.world);
      const xs: number[] = [];
      const ys: number[] = [];
      for (let corner = 0; corner < 8; corner++) {
        const p = [0, 1, 2].map((i) => (corner & (1 << i) ? high[i]! : low[i]!)) as Vec3;
        const [cx, cy, , w] = apply(m, p);
        xs.push(cx / w);
        ys.push(cy / w);
      }
      return x > Math.min(...xs) && x < Math.max(...xs) && y > Math.min(...ys) && y < Math.max(...ys);
    });
    return hit.at(-1) ?? null;
  }

  /** Where a point of the stage is on the page. */
  onPage(point: Vec3): { x: number; y: number } {
    const box = this.canvas.getBoundingClientRect();
    const [x, y, , w] = apply(this.eyes().see, point);
    return { x: box.left + ((x / w + 1) / 2) * box.width, y: box.top + ((1 - y / w) / 2) * box.height };
  }

  /** Draws one moment now, so many seconds after the last. For tests and pictures. */
  step(seconds: number): void {
    this.tick(seconds, true);
  }

  /** Lets go of everything. The canvas cannot be used for another stage. */
  close(): void {
    if (this.gone.signal.aborted) return;
    this.gone.abort();
    cancelAnimationFrame(this.frame);
    for (const figure of this.figures.splice(0)) figure.close();
    this.renderer?.gl.getExtension("WEBGL_lose_context")?.loseContext();
    this.renderer = null;
  }

  private wake(): void {
    if (this.frame || !this.seen || document.hidden || this.gone.signal.aborted) return;
    this.before = 0;
    this.frame = requestAnimationFrame((now) => this.run(now));
  }

  private run(now: number): void {
    this.frame = 0;
    const seconds = this.before ? (now - this.before) / 1000 : 0;
    const moved = this.tick(Math.min(seconds, 0.1), false);
    // With less motion nothing moves by itself, so there is only the end of a gesture to wait for.
    const waiting = !this.quiet || moved || this.figures.some((figure) => figure.current !== null);
    if (!this.seen || document.hidden || this.gone.signal.aborted || !waiting) return;
    this.before = now;
    this.frame = requestAnimationFrame((next) => this.run(next));
  }

  private tick(seconds: number, always: boolean): boolean {
    if (!this.renderer) return false;
    let changed = this.stale || this.going !== null || always;
    for (const figure of this.figures) {
      const { pose, shapes } = figure.update(seconds);
      if (pose && figure.loaded) this.renderer.pose(figure.actor, figure.loaded, shapes);
      changed ||= pose;
    }
    if (!changed) return false;
    this.stale = false;
    const { see, eye } = this.eyes();
    const light = this.light ?? STUDIO;
    const background =
      this.background === "clear" ? null : this.background === "light" ? light.background : this.background;
    const shown = background && (background.map((v) => v ** (1 / 2.2)) as Vec3);
    this.renderer.draw(this.figures, see, eye, light, shown);
    return true;
  }

  private between(): Camera {
    if (!this.going) return this.camera;
    const { from, to, begun, seconds } = this.going;
    const t = (performance.now() - begun) / 1000 / seconds;
    if (t >= 1) {
      this.going = null;
      return to;
    }
    const at = ease(Math.max(t, 0));
    const none: [number, number] = [0, 0];
    const [a, b] = [from.keep ?? none, to.keep ?? none];
    return {
      eye: mix(from.eye, to.eye, at),
      target: mix(from.target, to.target, at),
      angle: from.angle + (to.angle - from.angle) * at,
      keep: [a[0] + (b[0] - a[0]) * at, a[1] + (b[1] - a[1]) * at],
    };
  }

  private eyes(): { see: Mat4; eye: Vec3 } {
    const { eye: from, target, angle, keep } = this.between();
    const aspect = this.canvas.width / Math.max(1, this.canvas.height);
    const off = sub(from, target);
    const far = Math.hypot(...off);
    const [across, up] = this.turn;
    const level = Math.hypot(off[0], off[2]);
    const [yaw, pitch] = [Math.atan2(off[0], off[2]) + across, Math.atan2(off[1], level) + up];
    const eye: Vec3 = [
      target[0] + Math.sin(yaw) * Math.cos(pitch) * far,
      target[1] + Math.sin(pitch) * far,
      target[2] + Math.cos(yaw) * Math.cos(pitch) * far,
    ];
    const half = keep ? Math.max(keep[1], keep[0] / aspect) / far : 0;
    const wide = keep ? 2 * Math.atan(half) : angle;
    return { see: times(perspective(wide, aspect, far * 0.03, far * 12), facing(eye, target)), eye };
  }

  private resize(): void {
    const { canvas } = this;
    const sharp = Math.min(devicePixelRatio || 1, this.sharpness);
    const [w, h] = [Math.round(canvas.clientWidth * sharp), Math.round(canvas.clientHeight * sharp)];
    if (!w || !h || (canvas.width === w && canvas.height === h)) return;
    canvas.width = w;
    canvas.height = h;
    this.stale = true;
    // Changing the size empties the canvas, so it is filled again before anyone sees it.
    if (this.seen && !document.hidden) this.tick(0, true);
    this.wake();
  }

  private pointer(event: PointerEvent): void {
    if (!this.follow || this.quiet || !this.seen) return;
    const reach = Math.max(260, Math.min(innerWidth, innerHeight) * 0.6);
    for (const figure of this.figures) {
      if (figure.light) continue;
      const { low, high } = figure.bounds;
      const head = figure.has("head")
        ? figure.node("head")
        : (apply(figure.world, mix(low, high, 0.6)).slice(0, 3) as Vec3);
      const at = this.onPage(head);
      const soft = (v: number) => v / Math.sqrt(1 + v * v);
      // The figure's own left and right, which differ from the page's when it faces away from it.
      const { eye } = this.eyes();
      const [m, to] = [figure.world, unit(sub(eye, head))];
      const side = cross([m[8]!, m[9]!, m[10]!], to)[1];
      const across = soft((event.clientX - at.x) / reach) + side * 0.8;
      figure.look(Math.max(-1, Math.min(1, across)), -soft((event.clientY - at.y) / reach));
    }
  }

  private lookAway(): void {
    if (this.follow) this.figures.forEach((figure) => figure.look(0, 0));
  }

  private async restore(gl: WebGL2RenderingContext): Promise<void> {
    const renderer = new Renderer(gl);
    for (const figure of this.figures) figure.loaded = await renderer.load(figure.actor);
    this.renderer = renderer;
    this.stale = true;
    this.wake();
  }
}
