/** Makes the example figure, Pip, from one flat picture and a list of places. */

import { $ } from "bun";
import { join } from "node:path";

const root = join(import.meta.dir, "..");
const pip = (name: string) => join(root, "assets/pip", name);

export async function assets(...rest: string[]): Promise<void> {
  const out = join(root, "assets/build/pip.mila");
  await $`cargo run --quiet --release -p milanima-forge -- puff ${pip("pip.png")} ${pip("pip.txt")} ${out} ${rest}`.cwd(
    root,
  );
}

if (import.meta.main) await assets(...process.argv.slice(2));
