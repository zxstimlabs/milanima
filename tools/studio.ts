/**
 * Brings the Blood compiler and bloodshot into .studio/, for shaping figures and rooms as code. Nothing outside
 * this folder is touched. Pip and the player do not need it.
 */

import { $ } from "bun";
import { existsSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const VERSION = "0.1.1";
const SHA256 = "07a71dce12b05cf6eaecdfd7b53761c0291294b045ffbea80108f553305e95ff";
const NAME = `bloodshot-source-${VERSION}.tar.gz`;
const FROM = `https://github.com/anomalyco/bloodshot/releases/download/v${VERSION}/${NAME}`;

const studio = join(import.meta.dir, "../.studio");
const [archive, kit] = [join(studio, "download", NAME), join(studio, "bloodshot")];
const hash = async () => new Bun.CryptoHasher("sha256").update(await Bun.file(archive).arrayBuffer()).digest("hex");

if (process.platform !== "darwin") {
  console.error(
    "studio/blood.sh shuts the compiler in with a tool that only macOS has, so this works on macOS only for now.",
  );
  process.exit(1);
}

mkdirSync(join(studio, "download"), { recursive: true });
if (!existsSync(archive)) {
  console.log(`fetching ${FROM}`);
  const answer = await fetch(FROM);
  if (!answer.ok) throw new Error(`${FROM} answered ${answer.status}`);
  await Bun.write(archive, answer);
}
const found = await hash();
if (found !== SHA256) throw new Error(`${archive} is not the file this was written for: its SHA-256 is ${found}`);

if (!existsSync(join(kit, "workspace.blood"))) {
  mkdirSync(kit, { recursive: true });
  await $`tar -xzf ${archive} -C ${kit} --strip-components 1`;
}

// Blood takes the nearest git repository for its sources and wants its cache outside of it. Without this it would
// find ours, which has the cache in it.
if (!existsSync(join(kit, ".git"))) await $`git init --quiet ${kit}`;

// studio/blood.sh copies our own package into the workspace, which has to know about it.
const workspace = join(kit, "workspace.blood");
const list = await Bun.file(workspace).text();
if (!list.includes('"studio"')) await Bun.write(workspace, list.replace(/(\n\s*)"tools",/, '$1"tools",$1"studio",'));

// Fetches the compiler that this version of bloodshot asks for, and checks it against the hash bloodshot gives.
if (!(await $`ls ${kit}/.toolchain`.nothrow().quiet().text()).includes("blood-"))
  await $`${join(kit, "scripts/install-toolchain.sh")}`.env({ ...process.env, HOME: join(studio, "home") });

await $`${join(import.meta.dir, "../studio/blood.sh")} check studio/clay.blood`;
console.log("the studio is ready");
