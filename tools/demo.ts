/** Opens the example pages on this machine: a viewer for .mila files, and the page for placing joints. */

import { existsSync } from "node:fs";
import { join } from "node:path";
import { assets } from "./assets";
import { build } from "./build";
import { serve } from "./serve";

const root = join(import.meta.dir, "..");
if (!existsSync(join(root, "player/dist/index.js"))) await build();
if (!existsSync(join(root, "assets/build/pip.mila"))) await assets();
const pip = {
  "/pip.mila": "assets/build/pip.mila",
  "/pip.png": "assets/pip/pip.png",
  "/pip.txt": "assets/pip/pip.txt",
};
const files = Object.fromEntries(Object.entries(pip).map(([at, path]) => [at, join(root, path)]));
const server = serve(files, join(root, "pages"), Number(process.env.PORT ?? 4321));
console.log(`A viewer:        ${server.url}
Placing joints:  ${server.url}joints.html`);
