// Shared helpers for the scripted UI tests: run an ISOLATED copy of the app in
// a sandbox folder and drive its window over WebView2's debugging port.
//
// Settings come from environment variables so several people can run it:
//   UX_RELEASE    folder with the built sotto.exe and its DLLs
//   UX_RESOURCES  the app's resources folder (llama-server, sounds, VAD model)
//   UX_SANDBOX    where the copy runs; everything it stores stays in <sandbox>\Data
//   UX_PORT       the debugging port
//
// The sandbox has a `portable` marker file, so nothing is written to %APPDATA%.

import {
  cpSync,
  existsSync,
  mkdirSync,
  rmSync,
  writeFileSync,
  readdirSync,
} from "node:fs";
import { join } from "node:path";

// Folders come from the UX_* variables (no guessed folder in the shared temp area).
const need = (name: string): string => {
  const v = process.env[name];
  if (!v) throw new Error(`Set ${name} (see the top of this file).`);
  return v;
};
export const SRC_RELEASE = need("UX_RELEASE");
export const SRC_RESOURCES =
  process.env.UX_RESOURCES ??
  join(import.meta.dir, "..", "..", "src-tauri", "resources");
export const SANDBOX = need("UX_SANDBOX");
export const PORT = Number(process.env.UX_PORT ?? 9341);
export const EXE = join(SANDBOX, "sotto.exe");

let proc: ReturnType<typeof Bun.spawn> | null = null;
let ws: WebSocket | null = null;
let overlayWs: WebSocket | null = null;
let nextId = 1;
const pending = new Map<
  number,
  { resolve: (v: any) => void; reject: (e: Error) => void }
>();
let shotsDir: string | null = null;

export let failures = 0;
export const check = (ok: boolean, what: string) => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${what}`);
  if (!ok) failures++;
};
export const note = (what: string) => console.log(`NOTE  ${what}`);
export const step = (title: string) => console.log(`\n== ${title}`);
export const setShotsDir = (dir: string | null) => {
  shotsDir = dir;
  if (dir) mkdirSync(dir, { recursive: true });
};

export function prepareSandbox(fresh: boolean) {
  if (fresh) {
    if (existsSync(SANDBOX)) rmSync(SANDBOX, { recursive: true, force: true });
    mkdirSync(SANDBOX, { recursive: true });
  }
  mkdirSync(SANDBOX, { recursive: true });
  // Always refresh the program files: a newer build is picked up.
  for (const f of readdirSync(SRC_RELEASE)) {
    if (f === "sotto.exe" || f.endsWith(".dll"))
      cpSync(join(SRC_RELEASE, f), join(SANDBOX, f));
  }
  cpSync(SRC_RESOURCES, join(SANDBOX, "resources"), { recursive: true });
  // portable.rs only accepts a marker that starts with this exact text.
  writeFileSync(join(SANDBOX, "portable"), "Handy Portable Mode");
}

function attach(url: string): Promise<WebSocket> {
  return new Promise((ok, bad) => {
    const sock = new WebSocket(url);
    sock.onopen = () => ok(sock);
    sock.onerror = () => bad(new Error("cannot attach to the app window"));
  });
}

/** The app's main window: a page target showing the app itself (not the
 * recording-bar overlay, and not the empty page a window starts with). */
export function isMainWindow(t: { type?: string; url?: string }): boolean {
  const url = String(t.url ?? "");
  return (
    t.type === "page" &&
    /^(https?:\/\/tauri\.localhost|tauri:\/\/localhost)\//.test(url) &&
    !url.includes("overlay")
  );
}

export async function launch(extraEnv: Record<string, string> = {}) {
  const env: Record<string, string> = {};
  for (const [k, v] of Object.entries(process.env))
    if (v !== undefined) env[k] = v;
  Object.assign(env, {
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
    ...extraEnv,
  });
  proc = Bun.spawn([EXE], {
    cwd: SANDBOX,
    env,
    stdout: "ignore",
    stderr: "ignore",
  });
  const deadline = Date.now() + 40_000;
  let target: any = null;
  while (Date.now() < deadline && !target) {
    try {
      const list: any[] = await (
        await fetch(`http://127.0.0.1:${PORT}/json`)
      ).json();
      // Only the main window once it has loaded the app. For a moment at
      // start-up the hidden recording-bar window is listed first with the
      // address "about:blank"; attaching then gave a blank page and a failed
      // walk (the "blank screenshots" seen in some runs).
      target = list.find((t) => isMainWindow(t));
    } catch {
      // not listening yet
    }
    if (!target) await Bun.sleep(300);
  }
  if (!target)
    throw new Error("the app window never appeared on the debugging port");
  ws = await attach(target.webSocketDebuggerUrl);
  ws.onmessage = (event) => {
    const msg = JSON.parse(String(event.data));
    const waiter = pending.get(msg.id);
    if (!waiter) return;
    pending.delete(msg.id);
    if (msg.error) waiter.reject(new Error(msg.error.message));
    else waiter.resolve(msg.result);
  };
  // The window may not be the foreground one: pretend it has focus.
  await cdp("Emulation.setFocusEmulationEnabled", { enabled: true });
}

export async function quit() {
  try {
    ws?.close();
    overlayWs?.close();
  } catch {}
  ws = null;
  overlayWs = null;
  pending.clear();
  if (proc) {
    proc.kill();
    await proc.exited;
    proc = null;
  }
  const deadline = Date.now() + 10_000;
  while (Date.now() < deadline) {
    try {
      await fetch(`http://127.0.0.1:${PORT}/json`);
      await Bun.sleep(250);
    } catch {
      return;
    }
  }
}

export function cdp(
  method: string,
  params: Record<string, unknown> = {},
): Promise<any> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    ws!.send(JSON.stringify({ id, method, params }));
  });
}

export async function js<T = any>(expression: string): Promise<T> {
  const out = await cdp("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (out.exceptionDetails)
    throw new Error(
      out.exceptionDetails.exception?.description ?? "script error",
    );
  return out.result.value as T;
}

export const bodyText = () =>
  js<string>('document.body ? document.body.innerText : ""');

export async function waitText(
  text: string | RegExp,
  ms = 30_000,
): Promise<boolean> {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    const body = await bodyText();
    if (typeof text === "string" ? body.includes(text) : text.test(body))
      return true;
    await Bun.sleep(300);
  }
  return false;
}

export async function waitGone(text: string, ms = 30_000): Promise<boolean> {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (!(await bodyText()).includes(text)) return true;
    await Bun.sleep(300);
  }
  return false;
}

/** Click the first button, link or sidebar entry whose text contains `label`. */
export async function click(label: string): Promise<boolean> {
  return js<boolean>(`(() => {
    const els = [...document.querySelectorAll('button, [role=button], [role=tab], a, div.cursor-pointer')];
    const el = els.find((e) => e.innerText && e.innerText.trim().includes(${JSON.stringify(label)}) && !e.disabled);
    if (!el) return false;
    el.click();
    return true;
  })()`);
}

export async function shot(name: string) {
  await Bun.sleep(400);
  if (!shotsDir) return;
  const out = await cdp("Page.captureScreenshot", { format: "png" });
  await Bun.write(
    join(shotsDir, `${name}.png`),
    Buffer.from(out.data, "base64"),
  );
  console.log(`SHOT  ${name}.png`);
}

/** Make the window taller for one shot so a scrolling page shows in full. */
export async function tallShot(name: string, height = 2600) {
  const m = await js<{ w: number; h: number }>(
    "({ w: innerWidth, h: innerHeight })",
  );
  await cdp("Emulation.setDeviceMetricsOverride", {
    width: m.w,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await shot(name);
  await cdp("Emulation.clearDeviceMetricsOverride");
}

export async function setTheme(theme: "light" | "dark") {
  await cdp("Emulation.setEmulatedMedia", {
    features: [{ name: "prefers-color-scheme", value: theme }],
  });
  await Bun.sleep(300);
}

/** Shot of the little recording pill, which lives in its own window. */
export async function overlayShot(
  name: string,
  payload: { state: string; levels?: number[] },
) {
  const list: any[] = await (
    await fetch(`http://127.0.0.1:${PORT}/json`)
  ).json();
  const target = list.find(
    (t) => t.type === "page" && String(t.url).includes("overlay"),
  );
  if (!target) {
    note("no overlay window found");
    return;
  }
  const sock = await attach(target.webSocketDebuggerUrl);
  const send = (method: string, params: Record<string, unknown> = {}) =>
    new Promise<any>((resolve) => {
      const id = nextId++;
      const handler = (event: MessageEvent) => {
        const msg = JSON.parse(String(event.data));
        if (msg.id === id) {
          sock.removeEventListener("message", handler);
          resolve(msg.result);
        }
      };
      sock.addEventListener("message", handler);
      sock.send(JSON.stringify({ id, method, params }));
    });
  await send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await send("Runtime.evaluate", {
    expression: `(async () => {
      const emit = (event, payload) => window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event, payload });
      await emit("show-overlay", ${JSON.stringify(payload.state)});
      await new Promise((r) => setTimeout(r, 300));
      await emit("recording-ready", null);
      for (let i = 0; i < 6; i++) {
        await emit("mic-level", ${JSON.stringify(payload.levels ?? [0.2, 0.5, 0.8, 0.6, 0.4, 0.7, 0.5, 0.3, 0.2, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1, 0.1])});
        await new Promise((r) => setTimeout(r, 60));
      }
    })()`,
    awaitPromise: true,
  });
  await Bun.sleep(500);
  if (shotsDir) {
    const out = await send("Page.captureScreenshot", { format: "png" });
    await Bun.write(
      join(shotsDir, `${name}.png`),
      Buffer.from(out.data, "base64"),
    );
    console.log(`SHOT  ${name}.png`);
  }
  sock.close();
}

export async function sidebarLabels(): Promise<string[]> {
  return js<string[]>(
    `[...document.querySelectorAll('nav [data-section], div.cursor-pointer p.text-sm')].map((p) => p.innerText.trim())`,
  );
}

/** Pretend the app finished one dictation take (same events the real app sends). */
export async function fakeTake(audio: number, wait: number, outcome = "typed") {
  // Give a screen that has just opened time to start listening for these
  // events; sent too early they are missed and the take never registers.
  await Bun.sleep(1_000);
  await js(`(async () => {
    const emit = (event, payload) =>
      window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event, payload });
    const box = document.querySelector("textarea");
    if (box) box.focus();
    await emit("recording-state-event", { phase: "started" });
    await new Promise((r) => setTimeout(r, 150));
    await emit("recording-state-event", { phase: "stopped" });
    await new Promise((r) => setTimeout(r, 150));
    if (box && ${JSON.stringify(outcome)} === "typed") box.value = ${JSON.stringify("I can write a whole paragraph just by talking, and the words appear when I let go of the key.")};
    await emit("transcription-complete-event", { outcome: ${JSON.stringify(outcome)}, audio_seconds: ${audio}, wait_seconds: ${wait} });
  })()`);
  await Bun.sleep(500);
}

export const finish = () => {
  console.log(failures ? `\n${failures} FAILED` : "\nALL PASSED");
  process.exit(failures ? 1 : 0);
};
