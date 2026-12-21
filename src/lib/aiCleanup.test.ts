import assert from "node:assert/strict";
import type { AiCleanupStatus } from "@/bindings";
import {
  activeModelInfo,
  downloadPercent,
  formatDownloadSize,
} from "./aiCleanup";

const status: AiCleanupStatus = {
  enabled: false,
  uses_local_model: true,
  runtime_available: true,
  choice: "auto",
  recommended_model: "openwhispr-text-edit-0.8b",
  active_model: "openwhispr-text-edit-0.8b",
  models: [
    {
      id: "openwhispr-text-edit-0.8b",
      size_bytes: 811_843_616,
      downloaded: false,
      partial_bytes: 405_921_808,
    },
    {
      id: "qwen3.5-2b",
      size_bytes: 1_280_835_840,
      downloaded: true,
      partial_bytes: 0,
    },
  ],
  server: "off",
  server_error: null,
  downloading: null,
};

const active = activeModelInfo(status);
assert.equal(active?.id, "openwhispr-text-edit-0.8b");
// Before the first progress event, a resumed download starts where it stopped.
assert.equal(downloadPercent(null, active), 50);
assert.equal(
  downloadPercent(
    {
      model_id: "openwhispr-text-edit-0.8b",
      downloaded: 811_843_616,
      total: 811_843_616,
    },
    active,
  ),
  100,
);
assert.equal(downloadPercent(null, undefined), 0);
assert.equal(formatDownloadSize(1_280_835_840), "1.3 GB");
assert.equal(formatDownloadSize(811_843_616), "812 MB");
assert.equal(formatDownloadSize(532_517_120), "533 MB");
console.log("aiCleanup tests passed");
