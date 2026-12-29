import { useEffect, useRef, useState } from "react";

import type { Analyses } from "@/hooks/use-analyses";
import type { Generation } from "@/hooks/use-generation";
import {
  framingPreview,
  type Clip,
  type FramingPreview,
  type Project,
  type ProjectCheck,
} from "@/lib/engine";
import { canMoveZone } from "@/lib/framing";

/** What the export of the selected clip will show, and the analysis that tells it. */
export function useFramingPreview(
  project: Project,
  clip: Clip | null,
  check: ProjectCheck,
  generation: Generation,
  analyses: Analyses,
) {
  const [known, setKnown] = useState<{
    analysed: string;
    result: FramingPreview | null;
  } | null>(null);
  const lastRequest = useRef(0);
  const { id: projectId, source } = project;
  const clipId =
    clip?.framing.mode === "automatic" && canMoveZone(source)
      ? clip.id
      : undefined;
  // What the analysis depends on. The title does not matter. The result of something else is
  // never shown.
  const analysed = JSON.stringify([clipId, clip?.start, clip?.end, source]);
  // When only this changes, the previous result stays until the new one is there.
  const framing = JSON.stringify(clip?.framing);
  // A generation makes the analysis too. Its progress in a step does not matter.
  const state = clipId ? generation.jobOf(clipId)?.state : undefined;
  const step = state?.status === "running" ? state.progress.step : state?.status;

  // `check` changes when the user comes back to the window: the file may have been replaced.
  useEffect(() => {
    const request = ++lastRequest.current;
    if (clipId === undefined) return;
    const receive = (result: FramingPreview | null) => {
      if (request === lastRequest.current) setKnown({ analysed, result });
    };
    framingPreview(projectId, clipId).then(receive, () => receive(null));
  }, [projectId, clipId, analysed, framing, step, check, analyses.overCount]);

  const analysis = clipId ? analyses.stateOf(clipId) : undefined;
  const outdated = analysis?.status === "failed" && analysis.key !== analysed;

  return {
    /** `null` when the clip must be analysed, and `undefined` until it is known. */
    result: known?.analysed === analysed ? known.result : undefined,
    analysis: outdated ? undefined : analysis,
    /** The video is there, and the clip suits it. */
    canLaunch:
      check.sourceFound &&
      !check.invalidClips.some((invalid) => invalid.clipId === clipId),
    launch: () => {
      if (clipId) void analyses.launch(projectId, clipId, analysed);
    },
    cancel: () => {
      if (clipId) analyses.cancel(clipId);
    },
  };
}

export type Preview = ReturnType<typeof useFramingPreview>;
