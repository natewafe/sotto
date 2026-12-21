import React from "react";
import {
  isSectionAvailable,
  isStudentEdition,
  PRODUCT_NAME,
} from "@/lib/edition";
import { useTranslation } from "react-i18next";
import {
  BookA,
  CircleHelp,
  Cog,
  FlaskConical,
  History,
  Info,
  Mic,
  SlidersHorizontal,
  Sparkles,
  Cpu,
} from "lucide-react";
import BrandMark from "./icons/BrandMark";
import { useSettings } from "../hooks/useSettings";
import { HomePage } from "./home/HomePage";
import { HelpPage } from "./help/HelpPage";
import { DictionaryPageSlot, SLOT_READY } from "./slots";
import {
  GeneralSettings,
  AdvancedSettings,
  HistorySettings,
  AboutSettings,
  PostProcessingSettings,
  ModelsSettings,
} from "./settings";
import { VoiceSetup } from "./voice/VoiceSetup";

export type SidebarSection = keyof typeof SECTIONS_CONFIG;

interface IconProps {
  width?: number | string;
  height?: number | string;
  size?: number | string;
  className?: string;
  [key: string]: any;
}

interface SectionConfig {
  labelKey: string;
  icon: React.ComponentType<IconProps>;
  /** `null` when App renders the section itself (Debug, with its handlers). */
  component: React.ComponentType | null;
  enabled: (settings: any) => boolean;
}

export const SECTIONS_CONFIG = {
  home: {
    labelKey: "sidebar.home",
    icon: BrandMark,
    component: HomePage,
    enabled: () => true,
  },
  // "general" keeps its id; the page is the Settings page people see.
  general: {
    labelKey: "sidebar.general",
    icon: SlidersHorizontal,
    component: GeneralSettings,
    enabled: () => true,
  },
  voice: {
    labelKey: "sidebar.voice",
    icon: Mic,
    component: VoiceSetup,
    // Hidden in the student edition: the voice lock is not built yet.
    enabled: () => isSectionAvailable("voice"),
  },
  history: {
    labelKey: "sidebar.history",
    icon: History,
    component: HistorySettings,
    enabled: () => true,
  },
  // The page itself lives in slots/index.tsx (DICT's DictionarySettings).
  dictionary: {
    labelKey: "sidebar.dictionary",
    icon: BookA,
    component: DictionaryPageSlot,
    enabled: () => SLOT_READY.dictionary,
  },
  models: {
    labelKey: "sidebar.models",
    icon: Cpu,
    component: ModelsSettings,
    enabled: () => true,
  },
  advanced: {
    labelKey: "sidebar.advanced",
    icon: Cog,
    component: AdvancedSettings,
    enabled: () => true,
  },
  postprocessing: {
    labelKey: "sidebar.postProcessing",
    icon: Sparkles,
    component: PostProcessingSettings,
    // Students: AI cleanup is the one switch on the General page, local only.
    enabled: (settings) =>
      !isStudentEdition && (settings?.post_process_enabled ?? false),
  },
  debug: {
    labelKey: "sidebar.debug",
    icon: FlaskConical,
    component: null,
    enabled: (settings) =>
      isSectionAvailable("debug") && (settings?.debug_mode ?? false),
  },
  help: {
    labelKey: "sidebar.help",
    icon: CircleHelp,
    component: HelpPage,
    enabled: () => true,
  },
  about: {
    labelKey: "sidebar.about",
    icon: Info,
    component: AboutSettings,
    enabled: () => true,
  },
} as const satisfies Record<string, SectionConfig>;

interface SidebarProps {
  activeSection: SidebarSection;
  onSectionChange: (section: SidebarSection) => void;
}

export const Sidebar: React.FC<SidebarProps> = ({
  activeSection,
  onSectionChange,
}) => {
  const { t } = useTranslation();
  const { settings } = useSettings();

  const availableSections = Object.entries(SECTIONS_CONFIG)
    .filter(([_, config]) => config.enabled(settings))
    .map(([id, config]) => ({ id: id as SidebarSection, ...config }));

  return (
    <div className="flex flex-col w-[11.5rem] h-full border-e border-line items-center px-2">
      <span className="m-4 text-[28px] font-semibold leading-none">
        {PRODUCT_NAME}
      </span>
      <nav
        aria-label={t("sidebar.label")}
        className="flex flex-col w-full items-center gap-1 pt-2 border-t border-line"
      >
        {availableSections.map((section) => {
          const Icon = section.icon;
          const isActive = activeSection === section.id;

          return (
            <button
              type="button"
              key={section.id}
              data-section={section.id}
              aria-current={isActive ? "page" : undefined}
              className={`flex gap-2 items-center p-2 w-full rounded-lg cursor-pointer text-start transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary ${
                isActive
                  ? "bg-logo-primary/80"
                  : "hover:bg-line hover:opacity-100 opacity-85"
              }`}
              onClick={() => onSectionChange(section.id)}
            >
              <Icon
                width={24}
                height={24}
                className="shrink-0"
                aria-hidden="true"
              />
              <span
                className="text-sm font-medium truncate"
                title={t(section.labelKey)}
              >
                {t(section.labelKey)}
              </span>
            </button>
          );
        })}
      </nav>
    </div>
  );
};
