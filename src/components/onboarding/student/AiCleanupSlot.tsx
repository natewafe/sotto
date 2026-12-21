import React from "react";
import { AiCleanupSetting } from "../../settings/AiCleanupSetting";

/**
 * The local "AI cleanup" explanation and its on/off switch, drawn inside the
 * "You're all set" card on the General page
 * (src/components/settings/general/AllSetCard.tsx). Off by default; turning it
 * on asks before the one-time model download. It runs on this laptop only:
 * students have no accounts or API keys, and their words never leave it.
 * After the card is closed, General shows the same switch on its own.
 */
export const AiCleanupSlot: React.FC = () => <AiCleanupSetting flat />;
