# The .mila format, version 1

One file holds a figure or a room: skeleton, pictures, materials, surfaces, movements, light and views. The reader is
`core/src/file.rs` and the writer `forge/src/encode.rs`.

The file is gzipped as a whole. Everything below is about what comes out of that. Numbers are little endian, lengths are
metres, angles radians, y is up, and a figure faces +z with its own left at +x.

## Building blocks

| Name | |
| --- | --- |
| `u8 u16 u32 f32` | Plain numbers. |
| `text` | A `u8` length and that many bytes of UTF-8. |
| `varint` | A `u32`, seven bits to a byte, lowest first. The top bit says that another byte follows. |
| `plane16[n]` | `n` 16-bit numbers. Each is stored as its difference from the one before, wrapped to 16 bits and zigzagged (0, -1, 1, -2 become 0, 1, 2, 3). First come the low bytes of all of them, then the high bytes. |
| `plane8[n]` | `n` bytes, each as its wrapped difference from the one before. |

Neighbours in a mesh are alike, so their differences are small and gzip packs them well. That is the only compression
there is besides rounding.

## The whole

```
"MILA"   u16 version = 1   u16 chunk count
then for each chunk:   4 bytes tag   u32 length   that many bytes
```

Chunks come in the order below. A reader refuses a tag it does not know, unless the tag starts with a small letter: such
a chunk may be skipped.

### HEAD
`text` name, `f32[3]` lowest corner at rest, `f32[3]` highest corner.

### NODE
`u16` count, then for each: `text` name, `u16` parent (0xFFFF for none, otherwise an earlier node), `f32[3]` position,
`f32[4]` rotation as a quaternion x y z w, `f32[3]` scale. All are relative to the parent, at rest.

### IMAG
`u8` count, then for each: `text` name, `u8` kind (1 WebP, 2 PNG), `u8` repeats (0 or 1), `u32` length, the file itself.

### MATL
`u8` count, then for each:

| | |
| --- | --- |
| `text` | name |
| `u8` | how it takes light: 0 its own colour always, 1 lit as it moves, 2 baked |
| `u8` | flags: 1 two-sided, 2 see-through, 4 casts shadows, 8 receives them |
| `u8` | image, 0xFF for none |
| `u8` | light image, 0xFF for none |
| `u8[4]` | tint, sRGB and how solid |
| `u8[4]` | soft, gloss, shine, rim, each out of 255 |
| `f32` | what white in the light image stands for |

The light image holds the square root of the light: `light = (value / 255)² × scale`.

### MESH
`u16` count, then for each:

| | |
| --- | --- |
| `text`, `u16`, `u8` | name, node, material |
| `u8` | what there is: 1 normals, 2 image places, 4 light places, 8 colours, 16 joints |
| `varint`, `varint` | how many vertices (at most 65,536) and indices |
| `f32[3]`, `f32`, 3 × `plane16` | lowest corner, step, then all x, all y, all z: `position = lowest + value × step` |
| 2 × `plane8` | normals, if any: the sphere folded onto a square, as two signed bytes out of 127 |
| `f32[2]`, `f32[2]`, 2 × `plane16` | image places, if any: lowest, size, then all u, all v out of 4095 |
| the same | light places, if any |
| 3 × `plane8` | colours, if any: all red, all green, all blue, in sRGB |
| 4 × `u8[n]`, 3 × `u8[n]` | joints, if any: four node numbers for each vertex, column by column, then the second to fourth weight. The first weight is what is left of 255. |
| `varint` for each index | how far it is below the highest vertex so far, starting at 0. A 0 means the next new vertex, and raises the highest by one. |
| `u8` | how many shapes, then for each the lines below |
| `text`, `varint`, `f32` | name, how many vertices it moves, step |
| `varint` for each | which vertices, as the difference from the one before |
| 3 × `plane16` | how far each moves, as signed numbers times the step |

### CLIP
`u8` count, then for each:

| | |
| --- | --- |
| `text`, `f32`, `f32` | name, seconds, frames a second |
| `u8` | role: 0 what a figure does when asked for nothing, 1 a gesture, 2 plays by itself now and then |
| `u8` | flags: 1 goes round, 2 cannot be interrupted |
| `f32`, `f32` | seconds to fade in and out |
| `f32`, `f32` | for role 2, the shortest and longest wait between two times |
| `f32` | the moment to show when there should be no motion |
| `u16` | how many curves, then for each the lines below |
| `u16`, `u8` | node, or number of the shape; and what moves: 0 rotation, 1 position, 2 scale, 3 shape |
| `varint` | how many keys, then for each a `varint`: frames since the one before |
| values | rotation: 3 × `plane16`. The others: `f32` step, then a `plane16` of signed numbers for each part |

Values are differences from rest: a turn after the node's own, an offset to its position, a change to its scale. Between
keys runs a smooth cubic curve through the neighbouring keys.

A rotation is three 15-bit numbers. The largest part of the quaternion is left out and made positive; the others go from
-1/√2 to 1/√2 over 0 to 32767. Which one is missing is in the top bits of the first number (its lowest bit) and the
second (its highest).

Shapes are numbered by when their name first appears in the meshes.

### LOOK
`u8` count, then for each: `u16` node, `u8` kind, `f32` across, `f32` up, `f32` seconds to catch up. These nodes follow
the pointer. Kind 0 turns by up to `across` and `up` radians. Kind 1 slides by up to that many metres. Kind 2 slides
sideways only: by `across` metres to look all the way left, and by `up` metres to look right.

### LITE
The light of a room, for the figures in it: `f32[3]` towards the main light, `f32[3]` its brightness, `f32[27]` light
from everywhere as nine spherical harmonics of three colours, ready for a matte surface, `f32[3]` the background, `f32`
how much of the baked light a figure's shadow takes away. A file with this chunk is a room.

### VIEW
`u8` count, then for each: `text` name, `f32[3]` eye, `f32[3]` target, `f32` angle from the bottom to the top of the
picture, `f32[2]` half the width and height round the target that always stay in it.

A room may have a node called `stand`, where a figure goes.
