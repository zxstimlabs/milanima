# Shapes written as code

A figure or a room can be a program that builds its surfaces. It is written in
[Blood](https://github.com/anomalyco/blood), a young language, with the geometry of
[bloodshot](https://github.com/anomalyco/bloodshot). `studio/src/clay.blood` adds what a figure needs: limbs, bands,
boxes, painted pictures, joints and lamps.

```sh
bun run studio:setup                                  # once: brings the compiler into .studio/, about 600 MB
bun tools/make.ts shapes/lamp.blood lamp.mila --quick # rough light, for looking at
bun tools/make.ts shapes/lamp.blood lamp.mila         # the real thing
```

Blood is at version 0.0.23, so expect sharp edges. `studio/blood.sh` runs the compiler and the programs it makes without
a network, unable to read your home folder or to write outside this repository.

This works on Macs with Apple silicon only for now.

## A small one

A file `shapes/lamp.blood` with the namespace `lamp`:

```
namespace lamp

priv fn lamp() -> clay.Clay {
    let c = clay.start("Lamp")
    c.joint("root", "", clay.v(0.0, 0.0, 0.0))
    c.finish("tin", clay.LIT, clay.CASTS | clay.RECEIVES, "", clay.Look { gloss: 0.6, shine: 0.4 })
    c.part("shade", "tin", "root", clay.stack([
        clay.Ring { at: clay.v(0.0, 0.30, 0.0), side: 0.20, front: 0.20 }
        clay.Ring { at: clay.v(0.0, 0.50, 0.0), side: 0.08, front: 0.08 }
    ], 24), { s => clay.rgb(196.0, 62.0, 62.0) })
    c
}

pub fn main() -> u8 {
    provide { std.sys.Host } {
        try {
            std.sys.Fs.write(std.os.args()[0], lamp().bytes())?
            0u8
        } catch { e => 1u8 }
    }
}
```

Lengths are metres, y is up, and a figure faces +z with its own left at +x.

## What parts hang on

The third thing `part` asks for says which joints move it.

| | |
| --- | --- |
| `head` | All of it goes with one joint. |
| `chain upper_arm.L forearm.L hand.L 0.05` | A limb: each piece goes with its bone, and they blend over 5 cm round each joint. |
| `near hips chest 0.05` | Each corner goes with the bone it is closest to, softly. |

## Notes

`c.note(key, value)` tells forge how to finish the figure.

| Note | |
| --- | --- |
| `moves`, `looks`, `skull` | As in [PICTURES.md](PICTURES.md). `moves` may also have `blink` and `glance`, for figures with eyelids or eyes that move. |
| `crease`, `crease-strength` | How far away something darkens a fold, in metres, and how much. |
| `slim` | Parts with more corners than they need, and how far their surface may move: `hand.L hand.R 0.0004`. |
| `quality` | Of the pictures, from 0 to 100. |

## Rooms

What has lamps is a room. Its light is traced once and kept in a picture, so that it costs the page nothing.

```
c.finish("wood", clay.BAKED, clay.RECEIVES, "planks", clay.Look {})
c.lamp(corner, across, up, brightness)   // shines the way across × up points
c.note("stand", "0 0 0")                 // where a figure stands: the light there is kept for it
c.note("rays", "360")                    // more is smoother and slower
```

The first lamp is the one that casts the shadows of figures. The binding of a part may be `detail 2` for light twice as
fine, or `detail 0.5` for half. A finish with `clay.FLAT` keeps its own colour and takes no part in the light: use it
for a window's sky or a bulb.
