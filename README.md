# Milanima

Milanima turns a character into a rigged, animated 3D figure that plays on a web page. It can start from one flat
picture, or from shapes written as code. It makes rooms for figures to stand in too, with their light worked out
beforehand.

[See it at work: a Milady in a bookshop](https://milady.zxstim.com).

![Pip, the example figure, waving](docs/pip.png)

- **Small.** The player and engine are about 41 KB zipped. Pip, the example, is a 62 KB file with five movements.
- **Movement comes free.** Name the joints and a figure can stand, wave, nod, cheer and bow. It looks at the pointer.
- **One canvas for everything.** A room and all the figures in it share one WebGL2 context, and nothing is drawn while
  the canvas is out of sight.
- **It respects reduced motion.** For people who ask for less motion, a gesture is shown as one still moment.

It is young: version 0.1, not on npm yet, and the file format may still change.

## Try it

You need [Bun](https://bun.sh) and [Rust](https://rustup.rs). From this folder:

```sh
bun install
bun run build     # the engine and the player, into player/dist
bun run assets    # Pip, from one picture, into assets/build
bun run demo      # a viewer on http://127.0.0.1:4321
```

`bun run check` runs every check: formatting, lints, tests, and the player in a real browser. It uses the Chrome that
Playwright installs (`bunx playwright install chromium-headless-shell`).

## Make a figure from a picture

1. Draw a character from the front, arms a little away from the body, on a transparent background. Save it as a PNG.
2. Run `bun run demo`, open the joints page, and click where the joints are. Save the list.
3. Make the file:

```sh
cargo run --release -p milanima-forge -- puff me.png places.txt me.mila
```

[docs/PICTURES.md](docs/PICTURES.md) says what makes a good picture and what else the list can say.

For more control, such as real clothes, separate hair, or a whole room, shapes can be written as code:
[docs/SHAPES.md](docs/SHAPES.md).

## Put it on a page

```js
import { Stage } from "milanima";

const stage = await Stage.create(document.querySelector("canvas"));
const pip = await stage.add("/pip.mila");
await pip.play("wave");
```

Until it is on npm, copy `player/dist` into your project. `milanima.wasm` has to stay beside the script, or be named
with `Stage.create(canvas, { wasm: "/somewhere/milanima.wasm" })`.

With React 18 or 19:

```jsx
import { Milanima } from "milanima/react";

<Milanima ref={pip} src="/pip.mila" label="Pip, a small round creature" style={{ height: 400 }} />;
// pip.current.play("wave")
```

With a room:

```js
const stage = await Stage.create(canvas, { background: "light" });
const room = await stage.add("/room.mila");
await stage.add("/pip.mila", { position: room.stand });
```

| On a stage | |
| --- | --- |
| `add(file, place?)` | Loads a figure or a room. `place` has `position`, `turn` and `scale`. |
| `remove(figure)` | Takes it away. |
| `see(figure, view?, seconds?)` | Looks from one of the views a file brings. |
| `seeFrom(camera, seconds?)` | Looks from anywhere. `keep` is how much round the target always stays in the picture. |
| `orbit(across, up)` | Turns the camera round its target. |
| `under(x, y)` | The figure at a place on the page, such as a click. |
| `close()` | Lets go of everything. |

| On a figure | |
| --- | --- |
| `play(name)` | Plays a gesture. The promise is true at its end, and false if it was cut short. |
| `gestures` | The names it knows. |
| `current` | The one that is playing. |
| `look(across, up)` | Looks somewhere, from -1 to 1. It follows the pointer by itself unless `follow` is false. |
| `node(name)` | Where one of its joints is now. |

`Stage.create` fails in a browser without WebGL2, so have a picture ready for that.

## How it fits together

| Folder | |
| --- | --- |
| `core/` | The engine, in Rust without dependencies: reads `.mila` files and decides everything that moves. Becomes WebAssembly. |
| `player/` | Draws it with WebGL2, in TypeScript. |
| `forge/` | Makes `.mila` files, in Rust: skeletons, movements, baked light, packing. |
| `studio/` | Tools for shaping figures and rooms in [Blood](https://github.com/anomalyco/blood) with [bloodshot](https://github.com/anomalyco/bloodshot). |
| `pages/` | The viewer and the joints page. |

[docs/FORMAT.md](docs/FORMAT.md) describes the file format, and [FINDINGS.md](FINDINGS.md) what was hard and what was
measured.

## What it does not do yet

- It has only been tried in Chrome on a computer, at phone sizes too, but not on a real phone.
- Movements come from a built-in list. There is no way to bring your own without writing Rust.
- The studio works on Macs with Apple silicon only, because it shuts the compiler in with a tool that only macOS has.

## License

MIT, see [LICENSE](LICENSE). It covers the engine and Pip. The Milady and the bookshop on milady.zxstim.com are not
part of this repository: they have [one of their own](https://github.com/zxstimlabs/milady), also under MIT. Blood and
bloodshot are projects of their own with their own licenses; `bun run studio:setup` downloads them, and none of their
code is in here.
