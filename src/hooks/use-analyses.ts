import { useState } from "react";

import {
  analyseClip,
  cancelAnalysis,
  type GenerationError,
} from "@/lib/engine";
import { describeGenerationError } from "@/lib/generation-texts";
import type { ErrorText } from "@/lib/project-texts";

/** `log` holds the technical details, if any. */
export type AnalysisState =
  | { status: "running"; ratio: number }
  | {
      status: "failed";
      /** What was analysed: the failure means nothing once it has changed. */
      key: string;
      error: ErrorText;
      log: string | null;
    };

/** The analyses launched without any generation, by clip. They belong to the whole
 * application, so that changing view does not lose them. */
export function useAnalyses() {
  const [states, setStates] = useState<Record<string, AnalysisState>>({});
  /** How many are over: there may be something new to show. */
  const [overCount, setOverCount] = useState(0);

  const set = (clipId: string, state: AnalysisState | null) =>
    setStates(({ [clipId]: _, ...others }) =>
      state ? { ...others, [clipId]: state } : others,
    );

  const launch = async (projectId: string, clipId: string, key: string) => {
    let over = false;
    set(clipId, { status: "running", ratio: 0 });
    try {
      await analyseClip(projectId, clipId, (ratio) => {
        // The last messages can arrive after the response.
        if (!over) set(clipId, { status: "running", ratio });
      });
      over = true;
      set(clipId, null);
    } catch (reason) {
      over = true;
      const error = reason as GenerationError;
      set(
        clipId,
        // The user asked for it, or changed the clip.
        error?.kind === "analysisCancelled"
          ? null
          : {
              status: "failed",
              key,
              error: describeGenerationError(reason),
              log: error?.kind === "analysisFailed" ? error.log : null,
            },
      );
    } finally {
      setOverCount((count) => count + 1);
    }
  };

  return {
    stateOf: (clipId: string): AnalysisState | undefined => states[clipId],
    overCount,
    launch,
    /** The analysis itself tells when it has stopped. */
    cancel: (clipId: string) => void cancelAnalysis(clipId).catch(() => {}),
  };
}

export type Analyses = ReturnType<typeof useAnalyses>;
