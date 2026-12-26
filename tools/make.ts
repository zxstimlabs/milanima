/**
 * Makes a .mila file from shapes written in Blood.
 *
 *   bun tools/make.ts <folder/shape.blood> <out.mila> [--quick]
 *
 * `--quick` traces fewer rays, for looking at a shape while working on it.
 */

import { $ } from "bun";
import { basename, dirname, join, resolve } from "node:path";
import { mkdirSync } from "node:fs";

const root = join(import.meta.dir, "..");
const [shape, out, ...rest] = process.argv.slice(2);
if (!shape || !out) throw new Error("bun tools/make.ts <folder/shape.blood> <out.mila> [--quick]");

const name = basename(shape, ".blood");
const made = join(root, ".studio/out");
mkdirSync(made, { recursive: true });
const begun = performance.now();
const since = () => `${((performance.now() - begun) / 1000).toFixed(1)} s`;

const studio = join(root, "studio/blood.sh");
const built = await $`${studio} build ${name}.main -o ${join(made, name)}`
  .env({ ...process.env, SHAPES: dirname(resolve(shape)) })
  .nothrow()
  .quiet();
if (built.exitCode) {
  console.error(built.stdout.toString() + built.stderr.toString());
  process.exit(1);
}
console.log(`built the shapes, ${since()}`);
await $`${studio} exec ${join(made, name)} ${join(made, `${name}.clay`)}`;
console.log(`shaped, ${since()}`);
await $`cargo run --quiet --release -p milanima-forge -- make ${join(made, `${name}.clay`)} ${resolve(out)} ${rest}`.cwd(
  root,
);
console.log(`done, ${since()}`);
