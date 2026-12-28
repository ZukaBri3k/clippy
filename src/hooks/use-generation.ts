import { useCallback, useEffect, useState } from "react";

import { followJobs, generateClips, type Job } from "@/lib/engine";
import { describeGenerationError } from "@/lib/generation-texts";
import type { ErrorText } from "@/lib/project-texts";

export const isActive = (job: Job | undefined) =>
  job?.state.status === "waiting" || job?.state.status === "running";

/** The clips being generated and the ones to generate. It belongs to the whole
 * application, so that changing view does not lose it. The engine keeps the jobs: they are
 * all found again when the interface is reloaded. */
export function useGeneration() {
  const [jobs, setJobs] = useState<Job[]>([]);
  /** Why the last batch was refused. */
  const [error, setError] = useState<ErrorText | null>(null);
  /** Every clip is selected until the user leaves it out, new ones included. */
  const [leftOut, setLeftOut] = useState<ReadonlySet<string>>(new Set());

  useEffect(() => {
    followJobs(setJobs).catch((reason) =>
      setError(describeGenerationError(reason)),
    );
  }, []);

  const generate = useCallback(async (projectId: string, clipIds: string[]) => {
    setError(null);
    try {
      await generateClips(projectId, clipIds);
    } catch (reason) {
      setError(describeGenerationError(reason));
    }
  }, []);

  const select = useCallback((clipIds: string[], selected: boolean) => {
    setLeftOut((current) => {
      const next = new Set(current);
      for (const id of clipIds) {
        if (selected) next.delete(id);
        else next.add(id);
      }
      return next;
    });
  }, []);

  return {
    /** The last job of a clip, if it was launched since the application started. */
    jobOf: (clipId: string) => jobs.find((job) => job.clip.id === clipId),
    /** How many clips are not over, whatever their project. */
    remaining: jobs.filter(isActive).length,
    error,
    generate,
    isSelected: (clipId: string) => !leftOut.has(clipId),
    select,
  };
}

export type Generation = ReturnType<typeof useGeneration>;
