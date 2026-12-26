/** Serves the player and a few files to a page on this machine. */

import { join, normalize } from "node:path";

const root = join(import.meta.dir, "..");

const BLANK = `<!doctype html><meta charset="utf-8"><link rel="icon" href="data:,">
<style>html,body{margin:0;height:100%}canvas{width:100%;height:100%;display:block}</style><canvas></canvas>`;

export function serve(files: Record<string, string> = {}, folder?: string, port = 0) {
  return Bun.serve({
    port,
    hostname: "127.0.0.1",
    async fetch(request) {
      const path = decodeURIComponent(new URL(request.url).pathname);
      if (path === "/blank.html") return new Response(BLANK, { headers: { "content-type": "text/html" } });
      let from = files[path];
      if (!from && path.startsWith("/player/")) from = join(root, "player/dist", normalize(path.slice(7)));
      if (!from && folder) from = join(folder, normalize(path.endsWith("/") ? `${path}index.html` : path));
      const file = from ? Bun.file(from) : null;
      if (!file || !(await file.exists())) return new Response("not here", { status: 404 });
      return new Response(file);
    },
  });
}
