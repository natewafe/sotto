import {
  classifyUpdateError,
  isNewerVersion,
  shouldShowBanner,
  UPDATE_TEXT,
  CHECK_INTERVAL_MS,
} from "./updates";

let failed = 0;
const eq = (name: string, got: unknown, want: unknown) => {
  if (JSON.stringify(got) !== JSON.stringify(want)) {
    failed++;
    console.error(
      `FAIL ${name}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`,
    );
  }
};

// Never downgrade, never update on a guess.
eq("newer patch", isNewerVersion("0.11.1", "0.11.0"), true);
eq("newer minor", isNewerVersion("0.12.0", "0.11.9"), true);
eq("newer major", isNewerVersion("1.0.0", "0.99.99"), true);
eq("numeric not text", isNewerVersion("0.10.0", "0.9.0"), true);
eq("same", isNewerVersion("0.11.0", "0.11.0"), false);
eq("older patch", isNewerVersion("0.10.9", "0.11.0"), false);
eq("older major", isNewerVersion("0.9.0", "1.0.0"), false);
eq("v prefix", isNewerVersion("v0.11.1", "0.11.0"), true);
eq("garbage remote", isNewerVersion("latest", "0.11.0"), false);
eq("garbage current", isNewerVersion("0.11.1", "dev"), false);
eq("empty", isNewerVersion("", ""), false);

// Plain-words errors.
eq("offline flag", classifyUpdateError("boom", "check", false), "offline");
eq(
  "dns",
  classifyUpdateError(
    "error sending request for url (https://github.com)",
    "check",
  ),
  "offline",
);
eq("check other", classifyUpdateError("status 500", "check"), "check_failed");
eq(
  "download other",
  classifyUpdateError(new Error("status 500"), "download"),
  "download_failed",
);
eq(
  "signature",
  classifyUpdateError("the signature verification failed", "download"),
  "not_verified",
);
eq(
  "signature beats network",
  classifyUpdateError("network signature", "download"),
  "not_verified",
);
eq("undefined", classifyUpdateError(undefined, "check"), "check_failed");

// Banner rules.
const base = {
  phase: "idle",
  version: null,
  dismissedVersion: null,
  problem: null,
  problemFromManualAction: false,
} as const;
eq("idle hidden", shouldShowBanner({ ...base }), false);
eq(
  "available shown",
  shouldShowBanner({ ...base, phase: "available", version: "0.11.1" }),
  true,
);
eq(
  "later hides that version",
  shouldShowBanner({
    ...base,
    phase: "available",
    version: "0.11.1",
    dismissedVersion: "0.11.1",
  }),
  false,
);
eq(
  "a newer one shows again",
  shouldShowBanner({
    ...base,
    phase: "available",
    version: "0.11.2",
    dismissedVersion: "0.11.1",
  }),
  true,
);
eq(
  "downloading shown even if dismissed",
  shouldShowBanner({
    ...base,
    phase: "downloading",
    version: "0.11.1",
    dismissedVersion: "0.11.1",
  }),
  true,
);
eq(
  "background failure silent",
  shouldShowBanner({ ...base, phase: "idle", problem: "offline" }),
  false,
);
eq(
  "install failure shown",
  shouldShowBanner({
    ...base,
    phase: "available",
    version: "0.11.1",
    dismissedVersion: "0.11.1",
    problem: "download_failed",
    problemFromManualAction: true,
  }),
  true,
);

// Wording and schedule.
eq("title", UPDATE_TEXT.ready("0.11.1"), "Sotto 0.11.1 is ready");
eq("every 6h", CHECK_INTERVAL_MS, 21_600_000);
for (const v of Object.values(UPDATE_TEXT.problem)) {
  if (/error|exception|0x|undefined/i.test(v)) {
    failed++;
    console.error("jargon in:", v);
  }
}

if (failed) {
  console.error(`${failed} failed`);
  process.exit(1);
}
console.log("updates: all passed");
