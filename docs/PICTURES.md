# A figure from one picture

`forge puff` takes a PNG and a list of places. It blows the outline up like a cushion, thick where the picture is wide,
lays the picture over the front and the back, and hangs a skeleton in it.

```sh
cargo run --release -p milanima-forge -- puff me.png places.txt me.mila
bun tools/look.ts me.mila pictures    # pictures from all sides and in the middle of a wave
```

## A good picture

- The whole figure from the front, standing, on a **transparent** background.
- Arms away from the body, and legs apart: what touches in the picture is one piece in 3D.
- Flat colours with little shading. The light on the page adds its own.
- 500 to 1000 pixels high.

It suits round, simple characters. Thin things such as glasses, straps or a fringe become part of the surface. For
those, see [SHAPES.md](SHAPES.md).

## The list

One thing on each line. What follows a `#` is a remark. The joints page (`bun run demo`) writes the joints for you.

| Line | |
| --- | --- |
| `name Pip` | What the figure is called. |
| `height 0.9` | How tall it is, in metres. |
| `depth 0.8` | How thick it is: 1 makes a circle into a ball. |
| `front 184 160 458 366` | A box in the picture, as left, top, right, bottom, that belongs on the front only, such as the face. The back gets the colours round it. There may be several. |
| `joint head neck 320 350` | A joint, the one it hangs on (`-` for none), and its place in pixels from the top left. |
| `skull 0.29 0.22 0.24` | How far the head reaches sideways, up and forwards, in metres. Raised hands stay out of it. |
| `moves idle wave nod` | Which movements the figure gets. |
| `looks head turn 0.34 0.22 0.22` | What follows the pointer: a joint, `turn`, how far across and up in radians, and how many seconds it takes. Several are separated by commas. |

## Joints

The movements look for these names. `.L` is the figure's own left, which is on the right of the picture. Leave out what a
figure does not have, and the rest still moves.

```
hips
├── chest
│   ├── neck ── head ── crown
│   └── upper_arm ── forearm ── hand ── fingers      .L and .R
└── thigh ── shin ── foot ── toe                     .L and .R
```

`crown`, `fingers` and `toe` only mark where the head, the hands and the feet end.
