/** Every check there is: formatting, lints, tests, types, and the player in a real browser. */

import { $, type BunPlugin } from "bun";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { assets } from "./assets";
import { Browser } from "./browser";
import { build } from "./build";
import { serve } from "./serve";

const root = join(import.meta.dir, "..");
let failed = 0;
const check = (what: string, right: boolean, seen: unknown = "") => {
  if (!right) failed++;
  console.log(`${right ? "ok  " : "FAIL"} ${what}${right || seen === "" ? "" : `: ${JSON.stringify(seen)}`}`);
};
const command = async (what: string, run: ReturnType<typeof $>) => {
  const done = await run.cwd(root).nothrow().quiet();
  check(what, done.exitCode === 0);
  if (done.exitCode) console.log(done.stdout.toString() + done.stderr.toString());
};

await command("the Rust is formatted", $`cargo fmt --all --check`);
await command("the Rust has no lints", $`cargo clippy --quiet --workspace --all-targets -- -D warnings`);
await command("the Rust tests pass", $`cargo test --quiet --release --workspace`);
await command("the TypeScript is formatted", $`bunx --bun prettier --check player/src tools pages`);
await build();
check("the player builds and its types are right", true);
const engine = Buffer.from(await Bun.file(join(root, "player/dist/milanima.wasm")).arrayBuffer());
check("the engine does not say where it was built", !engine.includes(homedir()) && !engine.includes(root));
await assets();
check("Pip can be made", true);

/** A page that shows the component with one version of React. */
async function reactPage(version: string, folder: string): Promise<string> {
  const name = version === "18" ? "-18" : "";
  const chosen: BunPlugin = {
    name: "react-version",
    setup(b) {
      b.onResolve({ filter: /^react(-dom)?(\/.*)?$/ }, ({ path }) => ({
        path: Bun.resolveSync(
          path.replace(/^react(-dom)?/, (all) => all + name),
          root,
        ),
      }));
    },
  };
  const entry = join(folder, `react-${version}.tsx`);
  await Bun.write(
    entry,
    `import { createRef, StrictMode, version } from "react";
     import { createRoot } from "react-dom/client";
     import { Milanima } from "${join(root, "player/dist/react.js")}";
     const box = document.createElement("div");
     box.style.cssText = "width:400px;height:400px";
     document.body.replaceChildren(box);
     const ref = createRef();
     const root = createRoot(box);
     let ready = 0;
     window.show = (label) => root.render(
       <StrictMode><Milanima ref={ref} src="/pip.mila" wasm="/player/milanima.wasm" label={label} onReady={() => ready++} /></StrictMode>);
     window.seen = () => ({ version, ready, canvases: document.querySelectorAll("canvas").length, label: box.firstChild?.getAttribute("aria-label") });
     window.play = (name) => ref.current.play(name);
     window.leave = () => (root.unmount(), document.querySelectorAll("canvas").length);
     window.show("Pip");`,
  );
  const made = await Bun.build({
    entrypoints: [entry],
    target: "browser",
    plugins: [chosen],
    define: { "process.env.NODE_ENV": '"development"' },
  });
  if (!made.success) throw new AggregateError(made.logs, "the React page does not build");
  const path = join(folder, `react-${version}.js`);
  await Bun.write(path, made.outputs[0]!);
  return path;
}

const folder = mkdtempSync(join(tmpdir(), "milanima-"));
mkdirSync(folder, { recursive: true });
const pip = join(root, "assets/build/pip.mila");
const whole = new Uint8Array(await Bun.file(pip).arrayBuffer());
await Bun.write(join(folder, "cut.mila"), whole.slice(0, whole.length / 2));
await Bun.write(join(folder, "other.mila"), "this is not a figure");
const server = serve(
  {
    "/pip.mila": pip,
    "/pip.png": join(root, "assets/pip/pip.png"),
    "/pip.txt": join(root, "assets/pip/pip.txt"),
    "/cut.mila": join(folder, "cut.mila"),
    "/other.mila": join(folder, "other.mila"),
    "/react-18.js": await reactPage("18", folder),
    "/react-19.js": await reactPage("19", folder),
  },
  join(root, "pages"),
);
const browser = await Browser.open();

const HELP = `
  const { Stage } = await import("/player/index.js");
  const wait = (ms) => new Promise((done) => setTimeout(done, ms));
  const canvas = document.querySelector("canvas");
  const look = () => new Promise((done) => requestAnimationFrame(() => {
    const small = new OffscreenCanvas(48, 48).getContext("2d");
    small.drawImage(canvas, 0, 0, 48, 48);
    done(small.getImageData(0, 0, 48, 48).data);
  }));
  const apart = (a, b) => a.reduce((n, v, i) => n + (Math.abs(v - b[i]) > 8 ? 1 : 0), 0);`;

try {
  {
    const page = await browser.page(`${server.url}blank.html`, { width: 500, height: 500 });
    const seen = await page.run<Record<string, any>>(`${HELP}
      const stage = await Stage.create(canvas, { follow: false });
      const pip = await stage.add("/pip.mila");
      const filled = (await look()).filter((v, i) => i % 4 === 3 && v > 200).length / (48 * 48);
      const played = {};
      for (const name of pip.gestures) {
        const over = pip.play(name);
        await wait(500);
        const during = await look();
        played[name] = (await over) && pip.current === null;
      }
      const rest = await look();
      const wave = pip.play("wave");
      await wait(700);
      const moved = apart(rest, await look());
      const cut = pip.play("nod");
      let unknown = "";
      try { pip.play("fly"); } catch (error) { unknown = error.message; }
      const broken = [];
      for (const file of ["/cut.mila", "/other.mila", "/nothing.mila"]) await stage.add(file).then(() => broken.push("loaded"), (e) => broken.push(e.message));
      const answers = [await wave, await cut];
      stage.close();
      return { name: pip.name, filled, played, moved, unknown, broken, answers };`);
    check("Pip is on the page", seen.name === "Pip" && seen.filled > 0.15 && seen.filled < 0.7, seen.filled);
    check(
      "every gesture plays to its end",
      Object.values(seen.played).length === 4 && Object.values(seen.played).every(Boolean),
      seen.played,
    );
    check("a wave can be seen", seen.moved > 40, seen.moved);
    check(
      "a new gesture cuts the last one short, and says so",
      seen.answers[0] === false && seen.answers[1] === true,
      seen.answers,
    );
    check("an unknown gesture is named", seen.unknown.includes('"fly"'), seen.unknown);
    check(
      "broken files are refused with a reason",
      seen.broken.every((m: string) => m !== "loaded" && m.length > 5),
      seen.broken,
    );
    const trouble = page.trouble.filter((line) => !line.includes("nothing.mila"));
    check("nothing else went wrong on the page", trouble.length === 0, trouble);
    await page.close();
  }
  {
    // Real pictures of the page: a canvas that is not being drawn on reads as empty from inside.
    const page = await browser.page(`${server.url}blank.html`, { width: 500, height: 500, still: true });
    await page.run(`
      const { Stage } = await import("/player/index.js");
      window.pip = await (await Stage.create(document.querySelector("canvas"), {})).add("/pip.mila");`);
    await Bun.sleep(400);
    const rest = await page.look();
    await Bun.sleep(1200);
    check("with less motion nothing moves by itself", rest.equals(await page.look()));
    await page.run(`window.over = pip.play("wave").then(() => (window.ended = true));`);
    await Bun.sleep(300);
    const wave = await page.look();
    await Bun.sleep(300);
    check("a gesture is then shown as one moment", !wave.equals(rest) && wave.equals(await page.look()));
    const ended = await page.run(
      "return Promise.race([over.then(() => true), new Promise((done) => setTimeout(done, 9000))]);",
    );
    await Bun.sleep(200);
    check("and goes again", ended === true && rest.equals(await page.look()));
    check("nothing went wrong on the still page", page.trouble.length === 0, page.trouble);
    await page.close();
  }
  {
    const page = await browser.page(`${server.url}blank.html`, { width: 200, height: 200 });
    const left = await page.run(`${HELP}
      for (let i = 0; i < 24; i++) {
        const canvas = document.createElement("canvas");
        document.body.append(canvas);
        const stage = await Stage.create(canvas, {});
        await stage.add("/pip.mila");
        stage.close();
        canvas.remove();
      }
      return document.querySelectorAll("canvas").length;`);
    check("stages can come and go", left === 1 && page.trouble.length === 0, page.trouble);
    await page.close();
  }
  for (const version of ["18", "19"]) {
    const page = await browser.page(`${server.url}blank.html`, { width: 400, height: 400 });
    const seen = await page.run<Record<string, any>>(`
      await import("/react-${version}.js");
      const wait = (ms) => new Promise((done) => setTimeout(done, ms));
      for (let i = 0; i < 100 && !seen().ready; i++) await wait(50);
      await wait(200);
      show("Pip, again");
      await wait(200);
      const before = seen();
      return { ...before, played: await play("nod"), left: leave() };`);
    const right =
      seen.version.startsWith(`${version}.`) &&
      seen.ready === 1 &&
      seen.canvases === 1 &&
      seen.label === "Pip, again" &&
      seen.played &&
      seen.left === 0;
    check(`the component works with React ${version}`, right && page.trouble.length === 0, {
      ...seen,
      trouble: page.trouble,
    });
    await page.close();
  }
  {
    const page = await browser.page(String(server.url), { width: 1000, height: 700 });
    const buttons = await page.run(`
      for (let i = 0; i < 100 && !document.querySelector("[data-move]"); i++) await new Promise((r) => setTimeout(r, 50));
      return [...document.querySelectorAll("[data-move]")].map((b) => b.textContent).join(" ");`);
    check("the viewer shows Pip and what they can do", buttons === "wave nod cheer bow" && page.trouble.length === 0, [
      buttons,
      page.trouble,
    ]);
    await page.go(`${server.url}joints.html`);
    const list = await page.run<string>(`
      for (let i = 0; i < 100 && !document.querySelector("#list").value.includes("toe.R"); i++) await new Promise((r) => setTimeout(r, 50));
      return document.querySelector("#list").value;`);
    const plain = (text: string) =>
      text
        .split("\n")
        .map((line) => line.split("#")[0]!.trim().replace(/\s+/g, " "))
        .filter(Boolean)
        .sort()
        .join("\n");
    check(
      "the joints page gives back the list it was given",
      plain(list) === plain(await Bun.file(join(root, "assets/pip/pip.txt")).text()),
      list,
    );
    check("and nothing went wrong on it", page.trouble.length === 0, page.trouble);
    await page.close();
  }
} finally {
  await browser.close();
  server.stop();
  rmSync(folder, { recursive: true, force: true });
}
console.log(failed ? `${failed} checks failed` : "all checks passed");
process.exit(failed ? 1 : 0);
