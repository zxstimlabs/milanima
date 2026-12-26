# Findings

What was hard in making Milanima, and what was measured. Times are from a MacBook with an M2 Pro chip, in headless
Chrome where a browser was involved. **Nothing has been measured on a phone.**

## Sizes

| | Zipped |
| --- | --- |
| Engine, as WebAssembly | 30 KB |
| Player | 10 KB |
| Pip: 4,732 vertices, five movements | 62 KB |
| The Milady: 13,690 vertices, seven movements, three pictures | 120 KB |
| The bookshop: 28,742 vertices and all its light | 244 KB |

- **Movement is cheap if it is fitted.** All seven movements of the Milady take 9 KB. forge plays each one out at full
  detail and then keeps only the keys that a smooth curve needs.
- **Surfaces are the weight.** They are 102 of the Milady's 120 KB. Storing neighbours as differences, each number split
  into low and high bytes, does most of what a mesh compressor does, and needs no decoder.
- **Shapes from a grid have far too many corners.** Hands and shorts that came out of a distance field had about twice
  what they needed. Joining corners that lie within 0.4 mm of the surface brought the whole figure from 146 to 118 KB.
- **Noise in light costs bytes.** The same room is 441 KB with 12 rays for each point of light, and 244 KB with 360: a
  smooth picture packs better than a grainy one.

## Speed

- Moving the Milady for one frame takes the engine 0.008 ms. The skin is then bent on the graphics chip.
- From nothing to drawn, once the files are there: 9 ms for the engine, 32 ms for the room, 24 ms for the Milady.
- Tracing the bookshop's light takes 2 minutes 20 seconds in full, and 10 seconds as a rough version.

## What was hard

- **Keeping hands out of heads.** These figures have heads wider than their arms are long, so an ordinary wave goes
  through the face. The movements now know how big the head is and lead the arm outwards only as far as it takes.
- **A flat picture has no depth.** Blowing it up from its outline works for round characters. Glasses, a fringe or a
  collar need shapes of their own, which is why there are two ways to make a figure.
- **Joints need placing by hand.** A click for each on the picture was the quickest way found. Everything after that
  is automatic.
- **Lamps got in each other's way.** The sheet of light in the window hid the sun behind it, and the room had no
  sunlight until lamps stopped casting shadows.
- **Small bright lamps leave specks.** Asking every lamp at the start of each path, and capping what one bounce may
  bring, took the specks away with no more rays.
- **Small things glitter.** The narrow bevel of the glasses, less than a pixel wide on the page, flickered as a dashed
  line. A duller material fixed it.
- **A canvas at rest reads as empty.** A test that compared a still canvas with itself passed because both were blank.
  The checks now compare pictures of the page.
- **Less motion still needs a clock.** With nothing moving, the player stopped drawing, and so a gesture shown as one
  still moment never ended.

## Blood and bloodshot

The Milady and the bookshop are about 1,100 lines of Blood 0.0.23, a language that is still being invented.

- It is quick to work in: from a changed line to a finished figure takes about 10 seconds, most of it compiling.
- Its error messages were good enough to learn the language from.
- It is not finished: some closures cannot be stored, and names change between versions. The version is therefore
  pinned, by its hash.
- It is new and unproven software, so it runs shut in: no network, no reading of the home folder, no writing outside the
  repository.

## Open questions

- How it runs on phones, old ones above all: frame rate, heat and memory.
- Safari and Firefox. The player uses nothing special, but nobody has looked.
- Whether `forge puff` holds up with pictures by other people. It has been used on Pip only.
