import React, { useCallback, useEffect, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { relaunch } from "@tauri-apps/plugin-process";
import { Keyboard, Mic } from "lucide-react";
import { commands } from "@/bindings";
import { notify } from "@/stores/noticeStore";
import { useSettingsStore } from "@/stores/settingsStore";
import { Button } from "../../ui/Button";
import { Spinner } from "../../ui/Spinner";
import { TextLink } from "../../ui/TextLink";
import { DoneMark } from "../../shared/DoneMark";
import { OnboardingShell, ScreenHeader, ScreenMain } from "../OnboardingShell";
import { useOnboardingStore } from "../onboardingStore";
import {
  PERMISSIONS,
  allAllowed,
  isChecked,
  withAnswer,
  type Access,
  type MacAccess,
  type MacPermission,
} from "./macAccess";
import { askMac, openPane, readMacAccess } from "./macAccessApi";

const ICONS: Record<MacPermission, React.ReactNode> = {
  microphone: <Mic size={20} aria-hidden="true" />,
  accessibility: <Keyboard size={20} aria-hidden="true" />,
};

interface RowProps {
  permission: MacPermission;
  status: Access;
  onAllow: () => void;
  onOpenSettings: () => void;
}

/** One permission: what it is for, then its button, or the tick once allowed. */
const Row: React.FC<RowProps> = ({
  permission,
  status,
  onAllow,
  onOpenSettings,
}) => {
  const { t } = useTranslation();
  const waiting = status === "waiting";
  return (
    <div className="grid grid-cols-[46px_1fr_minmax(112px,auto)] items-center gap-[18px] py-[18px] [&+&]:border-t [&+&]:border-line">
      <span className="grid size-[46px] place-items-center rounded-[11px] bg-wash text-ink-2">
        {ICONS[permission]}
      </span>
      <div>
        <b className="block font-display text-row font-[650] leading-[1.3]">
          {t(`onboarding.macSetup.${permission}.name`)}
        </b>
        <p
          className={`mt-[2px] mb-0 text-small leading-[1.45] text-pretty ${
            waiting ? "text-text" : "text-ink-2"
          }`}
        >
          {t(
            waiting
              ? `onboarding.macSetup.${permission}.steps`
              : `onboarding.macSetup.${permission}.why`,
          )}
        </p>
        {status !== "granted" && (
          <TextLink onClick={onOpenSettings}>
            {t("onboarding.macSetup.openSettings")}
          </TextLink>
        )}
      </div>
      {status === "granted" ? (
        <span className="inline-flex items-center justify-self-end gap-[6px] text-small font-semibold text-moss">
          <DoneMark />
          {t("onboarding.macSetup.allowed")}
        </span>
      ) : waiting ? (
        <span className="inline-flex items-center justify-self-end gap-[6px] text-small text-ink-3">
          <Spinner className="shrink-0" />
          {t("onboarding.macSetup.waiting")}
        </span>
      ) : (
        <Button
          variant="primary"
          size="md"
          onClick={onAllow}
          className="justify-self-end"
        >
          {t("onboarding.macSetup.allow")}
        </Button>
      )}
    </div>
  );
};

interface MacPermissionsProps {
  /** In the flow: its place and Back. Standalone ("lost"): neither. */
  progress?: { index: number; count: number };
  onBack?: () => void;
  onContinue: () => void;
  /** Shown because something that was allowed has been switched off. */
  lost?: boolean;
}

/**
 * The Mac permissions step: Microphone and Accessibility, each with its own
 * buttons, ticks that appear by themselves when macOS says yes, and help for
 * when Sotto is missing from the System Settings list. Shown only on macOS
 * (first run, or again when a permission is lost, e.g. after an update).
 */
export const MacPermissions: React.FC<MacPermissionsProps> = ({
  progress,
  onBack,
  onContinue,
  lost = false,
}) => {
  const { t } = useTranslation();
  const { set } = useOnboardingStore();
  const refreshAudioDevices = useSettingsStore((s) => s.refreshAudioDevices);
  const refreshOutputDevices = useSettingsStore((s) => s.refreshOutputDevices);
  const [access, setAccess] = useState<MacAccess>({
    microphone: "checking",
    accessibility: "checking",
  });
  const asked = useRef<Record<MacPermission, boolean>>({
    microphone: false,
    accessibility: false,
  });
  const [helpOpen, setHelpOpen] = useState(false);

  // Live ticks: ask macOS every second while this screen is up.
  useEffect(() => {
    let stopped = false;
    const poll = async () => {
      try {
        const answer = await readMacAccess();
        if (stopped) return;
        setAccess((prev) => {
          const next = {} as MacAccess;
          for (const p of PERMISSIONS)
            next[p] = withAnswer(prev[p], answer[p], asked.current[p]);
          if (
            next.accessibility === "granted" &&
            prev.accessibility !== "granted"
          )
            // Typing and the talk key start working the moment it is allowed.
            Promise.all([
              commands.initializeEnigo(),
              commands.initializeShortcuts(),
            ]).catch((e) => console.warn("Could not start input:", e));
          if (next.microphone === "granted" && prev.microphone !== "granted")
            Promise.all([refreshAudioDevices(), refreshOutputDevices()]).catch(
              (e) => console.warn("Could not refresh devices:", e),
            );
          return next;
        });
      } catch (error) {
        console.warn("Could not check macOS permissions:", error);
      }
    };
    poll();
    const timer = setInterval(poll, 1000);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  }, [refreshAudioDevices, refreshOutputDevices]);

  const markAsked = useCallback((permission: MacPermission) => {
    asked.current[permission] = true;
    setAccess((prev) =>
      prev[permission] === "needed"
        ? { ...prev, [permission]: "waiting" }
        : prev,
    );
  }, []);

  const failed = () =>
    notify({ title: t("onboarding.permissions.errors.requestFailed") });

  const allow = async (permission: MacPermission) => {
    try {
      await askMac(permission);
      markAsked(permission);
      if (permission === "microphone") {
        // macOS asks about the microphone only once. If no question appeared
        // (this window is still in front a moment later), it was answered
        // before, so go straight to the page where it can be changed.
        setTimeout(() => {
          if (document.hasFocus()) openPane("microphone").catch(failed);
        }, 1000);
      }
    } catch (error) {
      console.error("Could not ask for", permission, error);
      failed();
    }
  };

  const openSettings = async (permission: MacPermission) => {
    try {
      // Asking first puts Sotto in the System Settings list, so there is
      // something to switch on when the page opens.
      if (!asked.current[permission] && permission === "accessibility")
        await askMac(permission);
      await openPane(permission);
      markAsked(permission);
    } catch (error) {
      console.error("Could not open System Settings:", error);
      failed();
    }
  };

  const relaunchSotto = async () => {
    set({ step: "permissions", welcomeBack: true });
    await relaunch();
  };

  const everything = allAllowed(access);
  if (!isChecked(access)) return null;

  return (
    <OnboardingShell
      progress={progress}
      onBack={onBack}
      hint={everything ? "" : t("onboarding.macSetup.hint")}
      primary={
        <Button
          variant="primary"
          size="lg"
          disabled={!everything}
          onClick={onContinue}
        >
          {t("onboarding.shell.continue")}
        </Button>
      }
    >
      <ScreenMain
        header={
          <ScreenHeader
            title={t(
              lost
                ? "onboarding.macSetup.lostTitle"
                : "onboarding.macSetup.title",
            )}
            // The help needs the room: the window has a fixed height.
            sub={
              helpOpen
                ? undefined
                : t(
                    lost
                      ? "onboarding.macSetup.lostSubtitle"
                      : "onboarding.macSetup.subtitle",
                  )
            }
          />
        }
      >
        <div className="flex w-full flex-col rounded-panel border border-line-strong px-[22px] py-[4px] text-start">
          {PERMISSIONS.map((permission) => (
            <Row
              key={permission}
              permission={permission}
              status={access[permission]}
              onAllow={() => allow(permission)}
              onOpenSettings={() => openSettings(permission)}
            />
          ))}
        </div>
        {!everything && (
          <div className="mt-[14px] w-full text-start">
            <TextLink onClick={() => setHelpOpen((open) => !open)}>
              {t("onboarding.macSetup.notInList")}
            </TextLink>
            {helpOpen && (
              <div className="mt-[6px] rounded-panel border border-line px-[18px] py-[14px] text-small leading-[1.5] text-ink-2">
                <b className="block text-text">
                  {t("onboarding.macSetup.help.title")}
                </b>
                <ol className="mt-[6px] mb-0 list-decimal ps-[18px]">
                  <li>{t("onboarding.macSetup.help.add")}</li>
                  <li>{t("onboarding.macSetup.help.reset")}</li>
                  <li>{t("onboarding.macSetup.help.quit")}</li>
                </ol>
              </div>
            )}
          </div>
        )}
        <p
          className={`mt-[18px] mb-0 text-small text-ink-3 ${
            access.accessibility === "granted" ? "visible" : "invisible"
          }`}
        >
          <Trans
            i18nKey="onboarding.macSetup.relaunch"
            components={{ relaunch: <TextLink onClick={relaunchSotto} /> }}
          />
        </p>
      </ScreenMain>
    </OnboardingShell>
  );
};
