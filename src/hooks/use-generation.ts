import { useEffect, useState } from "react";

import {
  cancelAllClips,
  cancelClip,
  followJobs,
  generateClips,
  type Clip,
  type Job,
  type Project,
  type SubtitleSettings,
} from "@/lib/engine";
import { isSameFraming } from "@/lib/framing";
import { describeGenerationError } from "@/lib/generation-texts";
import type { ErrorText } from "@/lib/project-texts";

export const isActive = (job: Job | undefined) =>
  job?.state.status === "waiting" || job?.state.status === "running";

/** Whether this clip would give the same export now. The destination does not matter, nor
 * does the transcript without subtitles. */
export const isSameDefinition = (job: Job, clip: Clip, project: Project) =>
  job.clip.title === clip.title &&
  job.clip.start === clip.start &&
  job.clip.end === clip.end &&
  isSameFraming(job.clip.framing, clip.framing) &&
  haveSameSubtitles(job.settings.subtitles, project.renderSettings.subtitles) &&
  (!job.settings.subtitles.enabled ||
    job.transcriptId === (project.transcript?.id ?? null));

/** The language and the style only matter when there are subtitles. */
const haveSameSubtitles = (a: SubtitleSettings, b: SubtitleSettings) =>
  a.enabled === b.enabled &&
  (!a.enabled || (a.language === b.language && a.style === b.style));

/** The clips being generated and the ones to generate. It belongs to the whole
 * application, so that changing view does not lose it. The engine keeps the jobs: they are
 * all found again when the interface is reloaded. */
export function useGeneration() {
  const [jobs, setJobs] = useState<Job[]>([]);
  /** Why the last batch was refused. */
  const [error, setError] = useState<ErrorText | null>(null);
  /** The clips just launched, until the engine has checked them. */
  const [launching, setLaunching] = useState<string[]>([]);
  /** What the user ticked or unticked. The other clips follow a default. */
  const [choices, setChoices] = useState<Record<string, boolean>>({});
  /** The jobs that were waiting or running since the application started. The other ones
   * were found again with their project. */
  const [seen, setSeen] = useState<string[]>([]);
  /** The jobs of removed clips that the user does not want to see any more. */
  const [hidden, setHidden] = useState<string[]>([]);

  useEffect(() => {
    followJobs((jobs) => {
      setJobs(jobs);
      const active = jobs.filter(isActive);
      const clipIds = active.map((job) => job.clip.id);
      setLaunching((ids) => ids.filter((id) => !clipIds.includes(id)));
      setSeen((ids) => {
        const added = active.map((job) => job.id).filter((id) => !ids.includes(id));
        return added.length === 0 ? ids : [...ids, ...added];
      });
    }).catch((reason) => setError(describeGenerationError(reason)));
  }, []);

  const jobOf = (clipId: string) => jobs.find((job) => job.clip.id === clipId);

  const generate = async (projectId: string, clipIds: string[]) => {
    setError(null);
    setLaunching((ids) => [...ids, ...clipIds]);
    try {
      await generateClips(projectId, clipIds);
    } catch (reason) {
      setError(describeGenerationError(reason));
    } finally {
      setLaunching((ids) => ids.filter((id) => !clipIds.includes(id)));
    }
  };

  const cancel = async (request: () => Promise<void>) => {
    try {
      await request();
    } catch (reason) {
      setError({ title: "L'annulation a échoué", text: String(reason) });
    }
  };

  const select = (clipIds: string[], selected: boolean) =>
    setChoices((current) => ({
      ...current,
      ...Object.fromEntries(clipIds.map((id) => [id, selected])),
    }));

  /** By default, everything is selected except the clips whose export is up to date. */
  const isSelected = (project: Project, clip: Clip) => {
    const job = jobOf(clip.id);
    const upToDate =
      job?.state.status === "finished" && isSameDefinition(job, clip, project);
    return choices[clip.id] ?? !upToDate;
  };

  return {
    /** The last job of each clip of the projects opened since the application started. */
    jobs: jobs.filter((job) => !hidden.includes(job.clip.id)),
    /** Whether the user launched this job since the application started. */
    isRecent: (job: Job) => seen.includes(job.id),
    jobOf,
    running: jobs.some(isActive),
    /** Whether a clip is in the queue: it cannot be launched again yet. */
    isBusy: (clipId: string) =>
      launching.includes(clipId) || isActive(jobOf(clipId)),
    error,
    /** Launches these clips, which then go back to the default selection. */
    generate: (projectId: string, clipIds: string[]) => {
      setChoices((current) =>
        Object.fromEntries(
          Object.entries(current).filter(([id]) => !clipIds.includes(id)),
        ),
      );
      return generate(projectId, clipIds);
    },
    cancel: (clipId: string) => cancel(() => cancelClip(clipId)),
    cancelAll: () => cancel(cancelAllClips),
    isSelected,
    select,
    hide: (clipId: string) => setHidden((ids) => [...ids, clipId]),
  };
}

export type Generation = ReturnType<typeof useGeneration>;
