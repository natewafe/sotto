// Which debugging target the UI scripts attach to. Run: bun tests/ui/harness.test.ts
process.env.UX_RELEASE ??= "unused";
process.env.UX_SANDBOX ??= "unused";
const { isMainWindow } = await import("./harness.ts");

let failed = 0;
const expect = (got: boolean, want: boolean, what: string) => {
  const ok = got === want;
  if (!ok) failed++;
  console.log(`${ok ? "PASS" : "FAIL"}  ${what}`);
};

expect(
  isMainWindow({ type: "page", url: "http://tauri.localhost/" }),
  true,
  "Windows main window",
);
expect(
  isMainWindow({ type: "page", url: "tauri://localhost/" }),
  true,
  "Mac main window",
);
expect(
  isMainWindow({ type: "page", url: "about:blank" }),
  false,
  "a window that has not loaded yet (the start-up race)",
);
expect(
  isMainWindow({
    type: "page",
    url: "http://tauri.localhost/src/overlay/index.html",
  }),
  false,
  "the recording-bar overlay",
);
expect(
  isMainWindow({ type: "service_worker", url: "http://tauri.localhost/" }),
  false,
  "not a page",
);

// The exact list seen 596 ms after start-up, in the order WebView2 gave it.
const startup = [
  { type: "page", url: "about:blank", id: "overlay" },
  { type: "page", url: "http://tauri.localhost/", id: "main" },
];
expect(
  startup.find(isMainWindow)?.id === "main",
  true,
  "picks the main window from the real start-up list",
);

if (failed) process.exit(1);
console.log("all harness target checks passed");
