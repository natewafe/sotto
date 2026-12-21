import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { commands, type ChineseScript } from "@/bindings";
import { modelMatchesLanguage } from "@handy-computer/models";
import { useSettings } from "@/hooks/useSettings";
import { useOsType } from "@/hooks/useOsType";
import { useModelStore } from "@/stores/modelStore";
import { isChinese } from "@/lib/utils/languageSuggestions";
import type { ChineseScriptChoice } from "@/lib/utils/languageSuggestions";
import { LIGHT_MODEL_REPO, STANDARD_MODEL_REPO } from "@/lib/studentModels";
import {
  STUDENT_STEP_ORDER,
  clearOnboardingProgress,
  useOnboardingStore,
  type OnboardingStep,
} from "../onboardingStore";
import { usePermissions } from "../usePermissions";
import { useOnboardingModels } from "../useOnboardingModels";
import { downloadPick } from "../downloadPick";
import { DownloadStatus } from "../DownloadStatus";
import { Welcome } from "../screens/Welcome";
import { Permissions } from "../screens/Permissions";
import { Demo } from "../screens/Demo";
import { StudentWelcome } from "./StudentWelcome";
import { MacPermissions } from "./MacPermissions";
import { StudentDownloadStatus } from "./StudentDownloadStatus";
import { Practice, type LightOffer } from "./Practice";
import { showAllSetCard } from "../../settings/general/AllSetCard";

const SCRIPT_SETTING: Record<ChineseScriptChoice, ChineseScript> = {
  "zh-Hans": "simplified",
  "zh-Hant": "traditional_tw",
  "zh-HK": "traditional_hk",
};

/**
 * First run for the student edition: three screens, no Model screen, no
 * account. 1) Welcome, which starts the Standard download. 2) Learn the key
 * while it downloads. 3) Read one sentence; if the laptop is slow, offer Light
 * in one click. Then the normal General page, with an "all set" card on top.
 * (The microphone screen sits between 1 and 2 only when Windows blocks it.)
 */
export const StudentOnboardingFlow: React.FC<{ onComplete: () => void }> = ({
  onComplete,
}) => {
  const store = useOnboardingStore();
  const { settings, updateSetting } = useSettings();
  const permissions = usePermissions(false);
  const osType = useOsType();
  const models = useOnboardingModels(store.languages);
  const currentModel = useModelStore((s) => s.currentModel);
  const selectModel = useModelStore((s) => s.selectModel);
  // The language list is a side trip from Welcome, not a screen of its own.
  const [pickingLanguage, setPickingLanguage] = useState(false);

  const standard = models.offered.find(
    (m) => m.repository === STANDARD_MODEL_REPO,
  );
  const lightModel = models.offered.find(
    (m) => m.repository === LIGHT_MODEL_REPO,
  );

  // Once models load: start from an on-disk model if there is one, or flag a
  // download that a quit or a lost connection cut off.
  useEffect(() => {
    if (!models.offered.length) return;
    const { downloadId } = useOnboardingStore.getState();
    if (downloadId) {
      const model = models.offered.find((m) => m.id === downloadId);
      if (model && models.downloadState(model).state === "none")
        store.set({ downloadFailed: true });
      return;
    }
    const onDisk = [standard, lightModel].find(
      (m) => m && models.infoFor(m)?.is_downloaded,
    );
    if (onDisk) store.set({ downloadId: onDisk.id });
  }, [models.offered.length]);

  // Select the model as soon as it is on disk, so the practice uses it.
  const downloaded = models.offered.find((m) => m.id === store.downloadId);
  const downloadedInfo = downloaded && models.infoFor(downloaded);
  useEffect(() => {
    if (!downloadedInfo?.is_downloaded) return;
    if (currentModel !== downloadedInfo.id) selectModel(downloadedInfo.id);
  }, [
    downloadedInfo?.id,
    downloadedInfo?.is_downloaded,
    currentModel,
    selectModel,
  ]);

  // The lessons use hold and tap, which only hold_or_toggle supports.
  const activationSet = useRef(false);
  const activation = settings?.shortcut_activation;
  useEffect(() => {
    if (!activation || activationSet.current) return;
    activationSet.current = true;
    if (activation !== "hold_or_toggle")
      updateSetting("shortcut_activation", "hold_or_toggle");
  }, [activation]);

  // Before first paint, so the saved step shows at once after a relaunch.
  useLayoutEffect(() => {
    store.reset(false);
  }, []);

  if (!permissions.checked) return null;

  const steps = STUDENT_STEP_ORDER.filter(
    (s) => s !== "permissions" || permissions.needed || store.welcomeBack,
  );
  const step = steps.includes(store.step) ? store.step : steps[0];
  const progress = { index: steps.indexOf(step), count: steps.length };
  const go = (to: OnboardingStep) => store.set({ step: to });
  const next = () => {
    const i = steps.indexOf(step);
    if (i < steps.length - 1) go(steps[i + 1]);
    else finish();
  };
  const back = () => {
    const i = steps.indexOf(step);
    if (i > 0) go(steps[i - 1]);
  };

  const finish = async () => {
    // The card on the General page carries the start-at-login switch.
    await updateSetting("autostart_enabled", store.atLogin);
    await commands.completeOnboarding();
    showAllSetCard();
    onComplete();
    // After Settings replaces the flow, so Welcome doesn't flash.
    clearOnboardingProgress();
  };

  const startModel = (id: string) => {
    downloadPick(models, id, store.downloadId);
    store.set({ modelId: id, downloadId: id });
  };

  const saveLanguages = () => {
    const { languages, script } = useOnboardingStore.getState();
    updateSetting("spoken_languages", languages);
    if (languages.some(isChinese))
      updateSetting("chinese_script", SCRIPT_SETTING[script]);
  };

  const downloadNow = models.downloadState(downloaded);
  const unsupported = standard
    ? store.languages.filter((l) => !modelMatchesLanguage(standard, l))
    : [];

  if (pickingLanguage)
    return (
      <Welcome
        progress={progress}
        onContinue={() => {
          saveLanguages();
          setPickingLanguage(false);
        }}
      />
    );

  switch (step) {
    case "welcome":
      return (
        <StudentWelcome
          progress={progress}
          languages={store.languages}
          unsupported={unsupported}
          sizeMb={standard && models.infoFor(standard)?.size_mb}
          ready={!!standard}
          onPickLanguage={() => setPickingLanguage(true)}
          onContinue={() => {
            saveLanguages();
            if (standard) startModel(standard.id);
            next();
          }}
        />
      );
    case "permissions":
      // On a Mac the step has its own buttons, live ticks and help.
      if (permissions.platform === "macos")
        return (
          <MacPermissions
            progress={progress}
            onBack={back}
            onContinue={() => {
              store.set({ welcomeBack: false });
              next();
            }}
          />
        );
      return (
        <Permissions
          permissions={permissions}
          progress={progress}
          onBack={back}
          onContinue={next}
        />
      );
    case "demo":
      return (
        <Demo
          progress={progress}
          os={osType}
          ready={downloadNow.state === "ready"}
          downloadFailed={downloadNow.state === "failed"}
          download={
            <StudentDownloadStatus models={models} model={downloaded} />
          }
          onRetry={() => downloaded && startModel(downloaded.id)}
          onBack={back}
          onContinue={next}
        />
      );
    default: {
      // Light is English only: never offer it to someone who speaks another
      // language, and never when it is already the model in use.
      const lightInfo = lightModel && models.infoFor(lightModel);
      const onLight = !!lightInfo && lightInfo.id === currentModel;
      const lightFits =
        !!lightModel &&
        store.languages.every((l) => modelMatchesLanguage(lightModel, l));
      const lightState = lightModel
        ? models.downloadState(lightModel)
        : ({ state: "none" } as const);
      const light: LightOffer | null =
        lightModel && lightFits && !onLight
          ? {
              sizeMb: lightInfo?.size_mb,
              busy:
                lightState.state === "downloading" ||
                lightState.state === "checking",
              failed: lightState.state === "failed",
              progress: <DownloadStatus models={models} model={lightModel} />,
              onSwitch: () => startModel(lightModel.id),
            }
          : null;
      return (
        <Practice
          progress={progress}
          os={osType}
          modelKey={currentModel}
          onLight={onLight}
          light={light}
          onBack={back}
          onFinish={finish}
        />
      );
    }
  }
};
