/**
 * Takes pictures of a figure from all sides and in the middle of its gestures.
 *
 *   bun tools/look.ts <file.mila> <folder> [--in <room.mila>] [--size 700] [--at front,left,wave@0.9]
 */

import { basename, join } from "node:path";
import { Browser } from "./browser";
import { serve } from "./serve";

const TURNS: Record<string, [number, number]> = {
  front: [0, 0],
  quarter: [0.65, 0.05],
  side: [Math.PI / 2, 0],
  back: [Math.PI, 0],
  other: [-0.65, 0.05],
  above: [0.4, 0.7],
};

const words = process.argv.slice(2);
const option = (name: string, other: string) => {
  const at = words.indexOf(`--${name}`);
  return at < 0 ? other : words.splice(at, 2)[1]!;
};
const size = Number(option("size", "700"));
const shots = option("at", "front,quarter,side,back,wave@0.5,wave@0.9,wave@1.2,wave@1.5").split(",");
const room = option("in", "");
const view = option("view", "");
const zoom = Number(option("zoom", "1"));
const [file, folder] = words;
if (!file || !folder) throw new Error("bun tools/look.ts <file.mila> <folder>");

const server = serve({ "/figure.mila": file, ...(room && { "/room.mila": room }) });
const browser = await Browser.open();
try {
  const page = await browser.page(`${server.url}blank.html`, { width: size, height: size });
  await page.run(`
    const { Stage } = await import("/player/index.js");
    const canvas = document.querySelector("canvas");
    const stage = await Stage.create(canvas, { background: ${room ? '"light"' : "[0.8, 0.79, 0.76]"}, follow: false });
    const room = ${room ? 'await stage.add("/room.mila")' : "null"};
    const figure = await stage.add("/figure.mila", room?.stand ? { position: room.stand } : {});
    if (${JSON.stringify(view)}) stage.see(room ?? figure, ${JSON.stringify(view)});
    window.on = { stage, figure, room };
  `);
  for (const shot of shots) {
    const [name, time = "0"] = shot.split("@");
    const turn = TURNS[name!] ?? TURNS.front!;
    await page.run(`
      const { stage, figure } = window.on;
      const camera = stage.camera;
      stage.orbit(${turn[0]}, ${turn[1]});
      if (${zoom} !== 1) { window.on.keep ??= camera.keep; camera.keep = window.on.keep.map((k) => k / ${zoom}); }
      figure.actor.stop();
      for (let i = 0; i < 60; i++) figure.update(0.05);
      if (${!(name! in TURNS)}) figure.play(${JSON.stringify(name)});
      for (let left = ${Number(time)}; left > 0; left -= 1 / 60) figure.update(Math.min(left, 1 / 60));
      stage.step(0);
    `);
    const path = join(folder, `${basename(file, ".mila")}-${shot.replace("@", "-")}.png`);
    await page.picture(path);
  }
  if (page.trouble.length) console.log(page.trouble.join("\n"));
} finally {
  await browser.close();
  server.stop();
}
