import { useCallback, useRef, useState } from "react";

import {
  generateClip,
  type Export,
  type GenerationError,
  type Progress,
} from "@/lib/engine";
import { describeGenerationError } from "@/lib/generation-texts";
import type { ErrorText } from "@/lib/project-texts";

export type GenerationState =
  | { status: "running"; progress: Progress }
  | { status: "done"; export: Export }
  | { status: "failed"; error: ErrorText; sourceMissing: boolean };

/** The last generation of each clip since the application started. It belongs to the
 * whole application, so that changing view does not lose it. */
export function useGeneration() {
  const [states, setStates] = useState<Record<string, GenerationState>>({});
  const [running, setRunning] = useState(false);
  const busy = useRef(false);

  const generate = useCallback(async (projectId: string, clipId: string) => {
    // Only one clip is generated at a time.
    if (busy.current) return;
    busy.current = true;
    setRunning(true);
    const set = (state: GenerationState) =>
      setStates((states) => ({ ...states, [clipId]: state }));
    set({ status: "running", progress: { step: "preparation" } });
    try {
      const result = await generateClip(projectId, clipId, (progress) => {
        // A message can arrive after the result.
        if (busy.current) set({ status: "running", progress });
      });
      busy.current = false;
      set({ status: "done", export: result });
    } catch (reason) {
      busy.current = false;
      set({
        status: "failed",
        error: describeGenerationError(reason),
        sourceMissing: (reason as GenerationError)?.kind === "sourceNotFound",
      });
    } finally {
      setRunning(false);
    }
  }, []);

  return { states, running, generate };
}
