import type { Actor, Clip, Light, Vec3, View } from "./core";
import { type Mat4, placed } from "./maths";
import type { Loaded } from "./renderer";

export interface Place {
  position?: Vec3;
  /** Which way it faces, in radians to its own left. */
  turn?: number;
  scale?: number;
}

/** A character or a room that stands on a stage. */
export class Figure {
  /** Whether it is drawn. */
  visible = true;
  /** @internal */
  world: Mat4;
  private spot: Required<Place> = { position: [0, 0, 0], turn: 0, scale: 1 };
  private playing: { name: string; done: (finished: boolean) => void } | null = null;

  /** @internal */
  constructor(
    /** @internal */ readonly actor: Actor,
    /** @internal */ loaded: Loaded | null,
    private readonly wake: () => void,
  ) {
    this.loaded = loaded;
    this.world = placed([0, 0, 0], 0, 1);
  }

  /** @internal */
  loaded: Loaded | null;

  get name(): string {
    return this.actor.name;
  }

  /** What it can be asked to do. */
  get gestures(): string[] {
    return this.actor.clips.filter((clip) => clip.kind === "gesture").map((clip) => clip.name);
  }

  get clips(): readonly Clip[] {
    return this.actor.clips;
  }

  get views(): readonly View[] {
    return this.actor.views;
  }

  get light(): Light | null {
    return this.actor.light;
  }

  /** Where a room says that a figure stands. */
  get stand(): Vec3 | null {
    return this.has("stand") ? this.node("stand") : null;
  }

  /** The corners of the box round it at rest, in its own space. */
  get bounds(): { low: Vec3; high: Vec3 } {
    return { low: this.actor.low, high: this.actor.high };
  }

  /**
   * Plays a gesture. The promise is true once it is over, and false if it was cut short or could not begin: it
   * had only just begun, or what is playing may not be interrupted. A name it does not know is an error.
   */
  play(name: string): Promise<boolean> {
    const number = this.actor.clips.findIndex((clip) => clip.name === name);
    if (number < 0) {
      const known = this.actor.clips.map((clip) => clip.name).join(", ");
      throw new Error(`milanima: ${this.name} does not know "${name}". It knows: ${known}`);
    }
    if (!this.actor.play(number)) return Promise.resolve(false);
    this.playing?.done(false);
    this.wake();
    return new Promise((done) => (this.playing = { name, done }));
  }

  /** Lets go of the gesture that is playing. */
  stop(): void {
    this.actor.stop();
    this.wake();
  }

  /** The gesture that is playing. */
  get current(): string | null {
    const number = this.actor.playing();
    return number < 0 ? null : this.actor.clips[number]!.name;
  }

  /** Looks somewhere: -1 to 1 from left to right and from below to above, as someone facing it sees it. */
  look(across: number, up: number): void {
    this.actor.look(across, up);
    this.wake();
  }

  place(place: Place): void {
    this.spot = { ...this.spot, ...place };
    this.world = placed(this.spot.position, this.spot.turn, this.spot.scale);
    this.wake();
  }

  /** Where one of its nodes is now, in the space of the stage. */
  node(name: string): Vec3 {
    const number = this.actor.nodes.indexOf(name);
    if (number < 0) throw new Error(`milanima: ${this.name} has no node "${name}"`);
    const [x, y, z] = this.actor.node(number);
    const m = this.world;
    return [0, 1, 2].map((r) => m[r]! * x + m[4 + r]! * y + m[8 + r]! * z + m[12 + r]!) as Vec3;
  }

  /** @internal */
  has(node: string): boolean {
    return this.actor.nodes.includes(node);
  }

  /** @internal */
  update(seconds: number): { pose: boolean; shapes: boolean } {
    const changed = this.actor.update(seconds);
    if (this.playing && this.current !== this.playing.name) {
      const { done } = this.playing;
      this.playing = null;
      done(true);
    }
    return changed;
  }

  /** @internal */
  close(): void {
    this.playing?.done(false);
    this.playing = null;
    this.actor.close();
  }
}
