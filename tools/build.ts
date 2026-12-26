/** Builds the engine and the player into `player/dist`. */

import { $ } from "bun";
import { copyFileSync, existsSync, mkdirSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

const root = join(import.meta.dir, "..");
const player = join(root, "player");
const dist = join(player, "dist");

export async function build(): Promise<void> {
  // Rust writes into its messages where each source file was. On a page that is nobody's business.
  const flags = [`--remap-path-prefix=${homedir()}=~`, `--remap-path-prefix=${root}=milanima`].join("\x1f");
  await $`cargo build --quiet -p milanima-core --profile web --target wasm32-unknown-unknown`
    .cwd(root)
    .env({ ...process.env, CARGO_ENCODED_RUSTFLAGS: flags });
  if (existsSync(dist)) rmSync(dist, { recursive: true });
  mkdirSync(dist, { recursive: true });
  copyFileSync(join(root, "target/wasm32-unknown-unknown/web/milanima.wasm"), join(dist, "milanima.wasm"));
  const made = await Bun.build({
    entrypoints: ["index.ts", "react.tsx"].map((name) => join(player, "src", name)).filter(existsSync),
    outdir: dist,
    target: "browser",
    minify: true,
    splitting: true,
    external: ["react", "react/jsx-runtime"],
  });
  if (!made.success) throw new AggregateError(made.logs, "the player does not build");
  await $`bunx --bun tsc -p player`.cwd(root);
}

if (import.meta.main) {
  await build();
  for (const name of ["index.js", "react.js", "milanima.wasm"]) {
    const file = Bun.file(join(dist, name));
    if (!(await file.exists())) continue;
    const bytes = new Uint8Array(await file.arrayBuffer());
    const zipped = gzipSync(bytes, { level: 9 }).length;
    console.log(`${name} ${(bytes.length / 1024).toFixed(1)} KB, ${(zipped / 1024).toFixed(1)} KB zipped`);
  }
}
