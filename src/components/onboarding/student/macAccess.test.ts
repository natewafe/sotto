import {
  allAllowed,
  isChecked,
  lostSince,
  missing,
  withAnswer,
  type MacAccess,
} from "./macAccess";

let failed = 0;
const check = (name: string, ok: boolean) => {
  if (!ok) {
    failed++;
    console.error(`FAIL: ${name}`);
  } else console.log(`ok: ${name}`);
};

const both: MacAccess = { microphone: "granted", accessibility: "granted" };
const noAcc: MacAccess = { microphone: "granted", accessibility: "needed" };
const none: MacAccess = { microphone: "needed", accessibility: "needed" };
const loading: MacAccess = {
  microphone: "checking",
  accessibility: "checking",
};

check("both granted is allowed", allAllowed(both));
check("one missing is not allowed", !allAllowed(noAcc));
check("checking is not allowed", !allAllowed(loading));
check("checked once both answered", isChecked(none) && !isChecked(loading));

check(
  "a grant shows as granted",
  withAnswer("needed", true, false) === "granted",
);
check(
  "a grant while waiting shows as granted",
  withAnswer("waiting", true, true) === "granted",
);
check(
  "not asked yet stays needed",
  withAnswer("needed", false, false) === "needed",
);
check(
  "asked and not yet granted is waiting",
  withAnswer("needed", false, true) === "waiting",
);
check(
  "waiting stays waiting",
  withAnswer("waiting", false, true) === "waiting",
);
check(
  "a switched-off permission goes back to needed",
  withAnswer("granted", false, true) === "needed",
);

check(
  "missing lists in screen order",
  missing(none).join() === "microphone,accessibility",
);
check(
  "missing lists only what is missing",
  missing(noAcc).join() === "accessibility",
);
check("nothing missing", missing(both).length === 0);

check("losing Accessibility is noticed", lostSince(both, noAcc));
check("losing both is noticed", lostSince(both, none));
check("no change is not a loss", !lostSince(both, both));
check("never-granted is not a loss", !lostSince(none, none));
check("a still-checking answer is not a loss", !lostSince(both, loading));

if (failed) {
  console.error(`${failed} failed`);
  process.exit(1);
}
console.log("all macAccess checks passed");
