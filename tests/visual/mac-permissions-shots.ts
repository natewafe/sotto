// Takes pictures of the Mac permissions step in its states.
//   bun run dev   (in another terminal)
//   bun tests/visual/mac-permissions-shots.ts <output-folder>
// Uses Playwright's Chromium (bunx playwright install chromium).
import { chromium } from "@playwright/test";

const out = process.argv[2] ?? "mac-permissions-shots";
const base = process.env.BASE_URL ?? "http://localhost:1420";

const run = async () => {
  const browser = await chromium.launch(
    process.env.PW_CHANNEL ? { channel: process.env.PW_CHANNEL } : {},
  );
  const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
  await page.addInitScript(() => {
    const state = { accessibility: false, microphone: false };
    (window as any).__perms = state;
    (window as any).__TAURI_OS_PLUGIN_INTERNALS__ = {
      os_type: "macos",
      platform: "macos",
      family: "unix",
      version: "15.0",
      arch: "aarch64",
      eol: "\n",
      exe_extension: "",
    };
    (window as any).__TAURI_INTERNALS__ = {
      metadata: {
        currentWindow: { label: "main" },
        currentWebview: { windowLabel: "main", label: "main" },
      },
      transformCallback: () => 0,
      convertFileSrc: (p: string) => p,
      invoke: async (cmd: string) => {
        if (cmd.endsWith("check_accessibility_permission"))
          return state.accessibility;
        if (cmd.endsWith("check_microphone_permission"))
          return state.microphone;
        return null;
      },
    };
  });
  const shot = (name: string) =>
    page.screenshot({ path: `${out}/${name}.png` });
  const set = (p: Partial<Record<"accessibility" | "microphone", boolean>>) =>
    page.evaluate((v) => Object.assign((window as any).__perms, v), p);

  await page.goto(`${base}/tests/visual/mac-permissions.html?flow=1`);
  await page.getByText("Two permissions, then you're set").waitFor();
  await shot("1-first-run-nothing-allowed");

  await page.getByText("Sotto isn't in the list?").click();
  await shot("2-help-open");

  await set({ microphone: true });
  await page.getByText("Allowed").first().waitFor();
  await shot("3-microphone-allowed");

  await set({ accessibility: true });
  await page.getByText("Allowed").nth(1).waitFor();
  await shot("4-both-allowed-continue-enabled");

  await page.goto(`${base}/tests/visual/mac-permissions.html?lost=1`);
  await page.getByText("Sotto needs a permission back").waitFor();
  await shot("5-permission-lost");

  await browser.close();
};
run().catch((e) => {
  console.error(e);
  process.exit(1);
});
