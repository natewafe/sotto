// Drives the Dictionary page and the Style card in an ISOLATED copy of the
// Sotto student app (a folder under the temp folder, portable: nothing is written to %APPDATA%).
//
//   bun tests/ui/dict_style.ts <scenario> --shots <folder>
//
// Scenarios:
//   ask     Prompt model not on disk: choosing Prompt asks first (size, licence)
//   main    model on disk: Dictionary page, "Try it", Style card switches
//   extras  History "Always spell it this way" and the offer-to-remember toast
//
// It talks to the app window over WebView2's debugging port (9342).
import { mkdirSync, writeFileSync, existsSync, renameSync } from "node:fs";
import { join } from "node:path";

const SANDBOX = process.env.UX_SANDBOX ?? "";
if (!SANDBOX) throw new Error("Set UX_SANDBOX to the sandbox folder.");
const EXE = join(SANDBOX, "sotto.exe");
const MODEL = join(SANDBOX, "Data/ai_cleanup/Qwen3.5-2B-Q4_K_M.gguf");
const PORT = 9342;
const scenario = process.argv[2];
const shots = process.argv.includes("--shots")
  ? process.argv[process.argv.indexOf("--shots") + 1]
  : "";
if (!shots) throw new Error("Pass --shots <folder>.");
mkdirSync(shots, { recursive: true });

let failures = 0;
const check = (ok: boolean, what: string) => {
  console.log(`${ok ? "PASS" : "FAIL"}  ${what}`);
  if (!ok) failures++;
};
let proc: ReturnType<typeof Bun.spawn> | null = null;
let ws: WebSocket | null = null;
let nextId = 1;
const pending = new Map<
  number,
  { resolve: (v: any) => void; reject: (e: Error) => void }
>();

function cdp(
  method: string,
  params: Record<string, unknown> = {},
): Promise<any> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    ws!.send(JSON.stringify({ id, method, params }));
  });
}
async function js<T = any>(expression: string): Promise<T> {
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
const text = () => js<string>('document.body ? document.body.innerText : ""');
async function waitText(t: string, ms = 20_000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if ((await text()).includes(t)) return true;
    await Bun.sleep(250);
  }
  return false;
}
async function shot(name: string) {
  const r = await cdp("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(shots, `${name}.png`), Buffer.from(r.data, "base64"));
  console.log(`      shot ${name}.png`);
}
async function clickText(
  label: string,
  selector = "button, a, [role=button], [role=radio]",
) {
  return js<boolean>(
    `(() => { const els=[...document.querySelectorAll(${JSON.stringify(selector)})]; const el=els.find(e=>e.innerText && e.innerText.includes(${JSON.stringify(label)})); if(!el) return false; el.click(); return true; })()`,
  );
}
/** Clicks the smallest element whose whole text is exactly `label`. */
async function clickExact(label: string) {
  return js<boolean>(
    `(() => { const els=[...document.querySelectorAll('*')].filter(e=>e.children.length<=2 && (e.innerText||'').trim()===${JSON.stringify(label)}); const el=els[0]; if(!el) return false; el.click(); return true; })()`,
  );
}
/** Types into a React input by placeholder or label text. */
async function typeInto(match: string, value: string) {
  return js<boolean>(
    `(() => { const inputs=[...document.querySelectorAll('input')]; const el=inputs.find(i=>(i.placeholder||'').includes(${JSON.stringify(match)})); if(!el) return false; const set=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set; set.call(el,${JSON.stringify(value)}); el.dispatchEvent(new Event('input',{bubbles:true})); return true; })()`,
  );
}

async function launch() {
  const env: Record<string, string> = {};
  for (const [k, v] of Object.entries(process.env))
    if (v !== undefined) env[k] = v;
  env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = `--remote-debugging-port=${PORT}`;
  proc = Bun.spawn([EXE], {
    cwd: SANDBOX,
    env,
    stdout: "ignore",
    stderr: "ignore",
  });
  const end = Date.now() + 60_000;
  let target: any = null;
  while (Date.now() < end && !target) {
    try {
      const list: any[] = await (
        await fetch(`http://127.0.0.1:${PORT}/json`)
      ).json();
      target = list.find(
        (t) => t.type === "page" && !String(t.url).includes("overlay"),
      );
    } catch {}
    if (!target) await Bun.sleep(300);
  }
  if (!target) throw new Error("the app window never appeared");
  ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise<void>((ok, bad) => {
    ws!.onopen = () => ok();
    ws!.onerror = () => bad(new Error("cannot attach"));
  });
  ws.onmessage = (e) => {
    const m = JSON.parse(String(e.data));
    const w = pending.get(m.id);
    if (!w) return;
    pending.delete(m.id);
    m.error ? w.reject(new Error(m.error.message)) : w.resolve(m.result);
  };
  await cdp("Emulation.setFocusEmulationEnabled", { enabled: true });
  await cdp("Emulation.setDeviceMetricsOverride", {
    width: 1000,
    height: 1400,
    deviceScaleFactor: 1,
    mobile: false,
  });
}
async function quit() {
  try {
    ws?.close();
  } catch {}
  if (proc) {
    proc.kill();
    await proc.exited;
    proc = null;
  }
}

try {
  if (scenario === "ask" && existsSync(MODEL))
    renameSync(MODEL, MODEL + ".held");
  await launch();
  await Bun.sleep(2500);
  const settingsReady = await waitText(
    "Fillers and take-backs removed",
    25_000,
  );
  check(settingsReady, "General page shows the Style card");
  if (scenario === "ask") {
    await js("window.scrollTo(0,0)");
    await shot("1-style-card-as-spoken");
    check(
      await clickText("Prompt", "[role=radio]"),
      "clicked the Prompt style",
    );
    check(
      await waitText("language model on your computer", 8000),
      "asks before downloading (size + licence shown)",
    );
    const t = await text();
    check(t.includes("Apache-2.0"), "shows the licence");
    check(/\d+\.\d GB/.test(t), "shows the size");
    await shot("2-prompt-asks-before-download");
    check(await clickText("Cancel"), "Cancel closes the question");
  } else {
    check(await clickExact("Dictionary"), "opened the Dictionary page");
    check(
      await waitText("Spell my words my way"),
      "Dictionary page is showing",
    );
    await shot("3-dictionary-page");
    check(await typeInto("Claude", "Claude"), "typed the right spelling");
    check(
      await typeInto("clawed", "clawed, claud, clod"),
      "typed the sounds-like forms",
    );
    await shot("4-dictionary-add-form-with-warning-check");
    check(await clickText("Add word"), "pressed Add word");
    await Bun.sleep(800);
    check(
      (await text()).toLowerCase().includes("your words"),
      "list shows the new word",
    );
    check(
      await typeInto(
        "Type something",
        "I asked clawed to review it. The cloud provider is fine.",
      ),
      "typed a Try-it sentence",
    );
    await Bun.sleep(600);
    const tried = await js<string>(
      'document.querySelector("[data-testid=dictionary-try-result]")?.innerText ?? ""',
    );
    check(
      tried.includes("Claude") && tried.includes("cloud provider"),
      `Try it keeps "cloud provider" and fixes the rest: ${tried}`,
    );
    await shot("5-dictionary-after-add-and-try");
    check(await clickExact("General"), "back to General");
    await Bun.sleep(800);
    check(
      await clickText("Prompt", "[role=radio]"),
      "chose Prompt (model is on disk)",
    );
    await Bun.sleep(2500);
    const radio = await js<string>(
      'document.querySelector("[data-testid=style-prompt]")?.getAttribute("aria-checked") ?? ""',
    );
    check(radio === "true", "Prompt is selected");
    await js("window.scrollTo(0,0)");
    await shot("6-style-prompt-on");
    check(await clickText("As spoken", "[role=radio]"), "back to As spoken");
    await Bun.sleep(1500);
    await shot("7-style-as-spoken-again");
  }

  if (scenario === "extras") {
    // 1. History: one seeded entry; use "Always spell it this way".
    check(await clickExact("History"), "opened History");
    check(
      await waitText("Kooper Netties", 8000),
      "history shows the seeded entry",
    );
    check(
      await clickText("Always spell it this way"),
      "pressed Always spell it this way",
    );
    await Bun.sleep(400);
    await shot("8-history-always-spell-form");

    const filled = await js<boolean>(
      `(() => { const inputs=[...document.querySelectorAll('input')].filter(i=>i.maxLength===80); if(inputs.length<2) return false; const set=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set; set.call(inputs[0],'Kooper Netties'); inputs[0].dispatchEvent(new Event('input',{bubbles:true})); set.call(inputs[1],'Kubernetes'); inputs[1].dispatchEvent(new Event('input',{bubbles:true})); return true; })()`,
    );
    check(filled, "filled the wrong and right spellings");
    await Bun.sleep(300);
    check(await clickExact("Add word"), "saved it");
    await Bun.sleep(1200);
    await shot("9-history-always-spell-saved");
    // 2. The offer toast (the app was started with one waiting suggestion).
    await js(
      `window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'dictionary-suggestion', payload: { word: 'Kubernetes', heard: 'Kooper Netties' } })`,
    );
    check(await waitText("Kubernetes", 5000), "the offer toast appeared");
    await Bun.sleep(600);
    await shot("10-offer-toast");
    check(
      (await clickExact("Add")) || (await clickText("Add")),
      "pressed Add on the toast",
    );
    await Bun.sleep(800);
    check(await clickExact("Dictionary"), "opened the Dictionary page");
    check(
      await waitText("Kubernetes", 5000),
      "Kubernetes is in the dictionary",
    );
    await shot("11-dictionary-has-kubernetes");
  }
} catch (e) {
  console.log("ERROR", String(e));
  failures++;
} finally {
  await quit();
  if (existsSync(MODEL + ".held")) renameSync(MODEL + ".held", MODEL);
}
console.log(failures === 0 ? "\nALL PASSED" : `\n${failures} FAILED`);
process.exit(failures === 0 ? 0 : 1);
