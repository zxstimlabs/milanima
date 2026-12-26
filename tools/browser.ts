/** A browser without a window, driven over its own debugging protocol. Used to take pictures and to test. */

import { existsSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";

export interface PageOptions {
  width?: number;
  height?: number;
  scale?: number;
  phone?: boolean;
  still?: boolean;
}

/** `CHROME` in the environment, or a Chrome or Chromium in one of its usual places. */
function find(): string {
  const cache = join(
    homedir(),
    process.platform === "darwin" ? "Library/Caches/ms-playwright" : ".cache/ms-playwright",
  );
  const kept = existsSync(cache) ? readdirSync(cache).filter((name) => name.startsWith("chromium_headless_shell")) : [];
  const shells = kept
    .sort()
    .reverse()
    .flatMap((name) =>
      readdirSync(join(cache, name)).flatMap((folder) =>
        ["chrome-headless-shell", "headless_shell"].map((program) => join(cache, name, folder, program)),
      ),
    );
  const usual = [
    process.env.CHROME ?? "",
    ...shells,
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
  ];
  const found = usual.find((path) => path && existsSync(path));
  if (!found) throw new Error("No Chrome found. Set CHROME to the path of one.");
  return found;
}

export class Browser {
  private next = 1;
  private readonly waiting = new Map<number, { done: (value: any) => void; fail: (error: Error) => void }>();
  private readonly heard: ((method: string, params: any, session?: string) => void)[] = [];

  private constructor(
    private readonly socket: WebSocket,
    private readonly program: Bun.Subprocess,
    private readonly folder: string,
  ) {
    socket.onmessage = ({ data }) => {
      const { id, result, error, method, params, sessionId } = JSON.parse(String(data));
      if (!id) return this.heard.forEach((hear) => hear(method, params, sessionId));
      const { done, fail } = this.waiting.get(id)!;
      this.waiting.delete(id);
      if (error) fail(new Error(error.message));
      else done(result);
    };
  }

  static async open(): Promise<Browser> {
    const folder = mkdtempSync(join(tmpdir(), "milanima-"));
    const program = Bun.spawn(
      // prettier-ignore
      [find(), "--headless", "--remote-debugging-port=0", `--user-data-dir=${folder}`, "--no-first-run", "--hide-scrollbars",
        "--use-angle=" + (process.platform === "darwin" ? "metal" : "swiftshader"), "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist",
        "--disable-background-networking", "--disable-component-update", "about:blank"],
      { stderr: "pipe", stdout: "ignore" },
    );
    let said = "";
    const words = new TextDecoder();
    for await (const part of program.stderr) {
      said += words.decode(part, { stream: true });
      const address = /DevTools listening on (\S+)/.exec(said)?.[1];
      if (!address) continue;
      const socket = new WebSocket(address);
      await new Promise((done, fail) => ((socket.onopen = done), (socket.onerror = fail)));
      return new Browser(socket, program, folder);
    }
    throw new Error(`The browser did not start:\n${said}`);
  }

  send(method: string, params: object = {}, sessionId?: string): Promise<any> {
    const id = this.next++;
    this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    return new Promise((done, fail) => this.waiting.set(id, { done, fail }));
  }

  async page(url: string, options: PageOptions = {}): Promise<Page> {
    const { targetId } = await this.send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await this.send("Target.attachToTarget", { targetId, flatten: true });
    const page = new Page(this, sessionId, targetId);
    this.heard.push((method, params, session) => session === sessionId && page.hear(method, params));
    await page.send("Page.enable");
    await page.send("Runtime.enable");
    await page.send("Network.enable");
    await page.send("Log.enable");
    await page.shape(options);
    await page.go(url);
    return page;
  }

  async close(): Promise<void> {
    this.socket.close();
    this.program.kill();
    await this.program.exited;
    rmSync(this.folder, { recursive: true, force: true });
  }
}

export class Page {
  /** What went wrong on the page: errors, warnings and files that did not load. */
  readonly trouble: string[] = [];
  /** How many bytes each file took on the way here. */
  readonly weights = new Map<string, number>();
  private readonly names = new Map<string, string>();
  private loaded: () => void = () => {};

  constructor(
    private readonly browser: Browser,
    private readonly session: string,
    private readonly target: string,
  ) {}

  send(method: string, params: object = {}): Promise<any> {
    return this.browser.send(method, params, this.session);
  }

  /** @internal */
  hear(method: string, params: any): void {
    if (method === "Page.loadEventFired") this.loaded();
    if (method === "Runtime.exceptionThrown") {
      const { exception, text } = params.exceptionDetails;
      this.trouble.push(exception?.description ?? text);
    }
    if (method === "Runtime.consoleAPICalled" && ["error", "warning", "assert"].includes(params.type))
      this.trouble.push(params.args.map((a: any) => a.value ?? a.description).join(" "));
    if (method === "Log.entryAdded" && params.entry.level === "error")
      this.trouble.push(`${params.entry.text} ${params.entry.url ?? ""}`);
    if (method === "Network.responseReceived") this.names.set(params.requestId, params.response.url);
    if (method === "Network.loadingFinished")
      this.weights.set(this.names.get(params.requestId) ?? "?", params.encodedDataLength);
  }

  async shape({ width = 1000, height = 1000, scale = 1, phone = false, still = false }: PageOptions): Promise<void> {
    await this.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: phone });
    await this.send("Emulation.setTouchEmulationEnabled", { enabled: phone });
    const features = [{ name: "prefers-reduced-motion", value: still ? "reduce" : "no-preference" }];
    await this.send("Emulation.setEmulatedMedia", { features });
  }

  async go(url: string): Promise<void> {
    const loaded = new Promise<void>((done) => (this.loaded = done));
    const { errorText } = await this.send("Page.navigate", { url });
    if (errorText) throw new Error(`${url}: ${errorText}`);
    await loaded;
  }

  /** Runs a script on the page and waits for what it gives. */
  async run<T = unknown>(script: string): Promise<T> {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", {
      expression: `(async () => { ${script} })()`,
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  }

  /** What the page looks like now, as the bytes of a picture. The same page gives the same bytes. */
  async look(kind: "png" | "jpeg" = "png", whole = false): Promise<Buffer> {
    const format = kind === "jpeg" ? { format: kind, quality: 84 } : { format: kind };
    const { data } = await this.send("Page.captureScreenshot", { ...format, captureBeyondViewport: whole });
    return Buffer.from(data, "base64");
  }

  async picture(path: string, options: { clear?: boolean; whole?: boolean } = {}): Promise<void> {
    if (options.clear) {
      const color = { r: 0, g: 0, b: 0, a: 0 };
      await this.send("Emulation.setDefaultBackgroundColorOverride", { color });
    }
    await Bun.write(path, await this.look(path.endsWith(".jpg") ? "jpeg" : "png", options.whole));
  }

  async close(): Promise<void> {
    await this.browser.send("Target.closeTarget", { targetId: this.target });
  }
}
