// Renders the Mac permissions step on its own, with the macOS calls faked by
// tests/visual/mac-permissions-shots.ts, so its looks can be checked on any
// computer (the real thing needs a Mac with System Settings).
import React from "react";
import ReactDOM from "react-dom/client";
import "../../src/App.css";
import "../../src/i18n";
import { MacPermissions } from "../../src/components/onboarding/student/MacPermissions";

const params = new URLSearchParams(window.location.search);

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <MacPermissions
    lost={params.get("lost") === "1"}
    progress={params.get("flow") === "1" ? { index: 1, count: 3 } : undefined}
    onBack={params.get("flow") === "1" ? () => {} : undefined}
    onContinue={() => {}}
  />,
);
