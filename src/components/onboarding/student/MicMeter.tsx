import React, { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import {
  SILENT_LEVEL,
  levelFromBuckets,
  looksDead,
  smoothLevel,
} from "@/lib/micLevel";

const SEGMENTS = 14;

/**
 * A live level bar for the practice screen: it moves while you talk, so you can
 * see the microphone works before the words even appear. Tells the parent when
 * it listened for a few seconds and heard nothing at all.
 */
export const MicMeter: React.FC<{
  /** Sotto is listening right now. */
  listening: boolean;
  onDead: (dead: boolean) => void;
}> = ({ listening, onDead }) => {
  const { t } = useTranslation();
  const [level, setLevel] = useState(0);
  const levelRef = useRef(0);
  const lastLoud = useRef(Date.now());

  useEffect(() => {
    if (!listening) {
      levelRef.current = 0;
      setLevel(0);
      onDead(false);
      return;
    }
    lastLoud.current = Date.now();
    const off = listen<number[]>("mic-level", ({ payload }) => {
      levelRef.current = smoothLevel(
        levelRef.current,
        levelFromBuckets(payload),
      );
      if (levelRef.current > SILENT_LEVEL) lastLoud.current = Date.now();
      setLevel(levelRef.current);
    });
    const timer = setInterval(
      () => onDead(looksDead(Date.now(), lastLoud.current)),
      500,
    );
    return () => {
      off.then((stop) => stop());
      clearInterval(timer);
    };
  }, [listening, onDead]);

  const lit = Math.round(level * SEGMENTS);
  return (
    <div className="mt-[12px] w-full text-start">
      <div className="flex items-center gap-[12px]">
        <span className="shrink-0 text-small text-ink-2">
          {t("student.practice.meterLabel")}
        </span>
        <div
          role="meter"
          aria-label={t("student.practice.meterLabel")}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(level * 100)}
          className="flex h-[14px] flex-1 items-center gap-[3px]"
        >
          {Array.from({ length: SEGMENTS }, (_, i) => (
            <span
              key={i}
              aria-hidden="true"
              className={`h-full flex-1 rounded-[3px] transition-colors duration-100 ${
                i < lit ? "bg-moss" : "bg-line"
              }`}
            />
          ))}
        </div>
      </div>
      {!listening && (
        <p className="m-0 mt-[4px] ps-[2px] text-label text-ink-3">
          {t("student.practice.meterHint")}
        </p>
      )}
    </div>
  );
};
