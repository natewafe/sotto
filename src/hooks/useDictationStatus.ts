import { useEffect, useState } from "react";
import { events } from "@/bindings";
import { nextPhase, type DictationPhase } from "@/lib/dictationStatus";

/** Ready, listening or working: follows the same events the practice screen uses. */
export const useDictationStatus = (): DictationPhase => {
  const [phase, setPhase] = useState<DictationPhase>("ready");
  useEffect(() => {
    const offState = events.recordingStateEvent.listen(({ payload }) =>
      setPhase((p) =>
        nextPhase(p, { kind: "recording", phase: payload.phase }),
      ),
    );
    const offDone = events.transcriptionCompleteEvent.listen(() =>
      setPhase((p) => nextPhase(p, { kind: "complete" })),
    );
    return () => {
      offState.then((off) => off());
      offDone.then((off) => off());
    };
  }, []);
  return phase;
};
