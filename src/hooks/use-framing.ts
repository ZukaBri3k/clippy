import { useCallback, useRef, useState } from "react";

import type { useProject } from "@/hooks/use-project";
import {
  setFraming,
  setFramingMode,
  setGaming,
  type Clip,
  type ClipFraming,
  type FramingMode,
  type Project,
} from "@/lib/engine";
import { canMoveZone, CENTRED, isSameFraming, isSameMode } from "@/lib/framing";

/** VoiceOver moves a slider without any event that marks the end of the gesture. In
 * milliseconds. */
export const SAVE_DELAY = 500;

/** A position being chosen for a clip, until the project holds it. */
type Draft = { clipId: string; position: number };

export type Framing = ReturnType<typeof useFraming>;

const manual = (position: number): ClipFraming => ({
  mode: "manual",
  position,
  // The engine leaves the choice and the corrections of each clip as they are.
  splitScreen: false,
  corrections: [],
  gaming: { enabled: null, webcam: null, game: null },
});

/** The framing of the selected clip, `null` when the project has none. It follows the
 * gesture at once, and is saved at its end. */
export function useFraming(
  project: Project,
  clip: Clip | null,
  change: ReturnType<typeof useProject>["change"],
) {
  const [draft, setDraft] = useState<Draft | null>(null);
  const unsaved = useRef<Draft | null>(null);
  const saveTimer = useRef<number | undefined>(undefined);

  /** Gives the position of the draft to these clips. */
  const apply = useCallback(
    async (chosen: Draft, clipIds: string[]) => {
      window.clearTimeout(saveTimer.current);
      unsaved.current = null;
      await change(() =>
        setFraming(project.id, clipIds, manual(chosen.position)),
      );
      // Another gesture may have started in the meantime. After a failure, the zone goes
      // back to the saved framing, which is the one of the export.
      setDraft((current) => (current === chosen ? null : current));
    },
    [change, project.id],
  );

  const save = useCallback(async () => {
    const chosen = unsaved.current;
    if (chosen) await apply(chosen, [chosen.clipId]);
  }, [apply]);

  const clipId = clip?.id;
  const move = useCallback(
    (position: number) => {
      if (clipId === undefined) return;
      // Another clip was selected before the end of the delay.
      if (unsaved.current && unsaved.current.clipId !== clipId) void save();
      const chosen = { clipId, position: Math.min(Math.max(position, 0), 1) };
      unsaved.current = chosen;
      setDraft(chosen);
      window.clearTimeout(saveTimer.current);
      saveTimer.current = window.setTimeout(() => void save(), SAVE_DELAY);
    },
    [clipId, save],
  );

  const saved = clip?.framing.position ?? CENTRED;
  const position = draft && draft.clipId === clipId ? draft.position : saved;
  const framing = clip?.framing ?? manual(CENTRED);
  const { mode, splitScreen } = framing;
  const wideEnough = canMoveZone(project.source);

  const applyMode = async (
    chosen: FramingMode,
    split: boolean,
    clipIds: string[],
  ) => {
    // The position being chosen belongs to the clip whatever its mode is.
    await save();
    await change(() => setFramingMode(project.id, clipIds, chosen, split));
  };

  return {
    clip,
    mode,
    /** Two people are shown one above the other in automatic. */
    splitScreen,
    position,
    /** The image is wider than the zone. */
    wideEnough,
    adjustable: wideEnough && clip !== null,
    /** Every clip of the project already has this mode, and this choice of a split screen. */
    isCommonMode: project.clips.every((other) =>
      isSameMode(other.framing, framing),
    ),
    setMode: async (chosen: FramingMode) => {
      if (clipId !== undefined) await applyMode(chosen, splitScreen, [clipId]);
    },
    setSplitScreen: async (chosen: boolean) => {
      if (clipId !== undefined) await applyMode(mode, chosen, [clipId]);
    },
    /** Gives this mode to every clip of the project, without changing their positions. */
    applyModeToAll: async () => {
      const clipIds = project.clips.map(({ id }) => id);
      await applyMode(mode, splitScreen, clipIds);
      if (mode === "automatic") {
        await change(() => setGaming(project.id, clipIds, framing.gaming));
      }
    },
    /** Every clip of the project is already manual, at this position. */
    isCommonPosition: project.clips.every((other) =>
      isSameFraming(other.framing, manual(position)),
    ),
    move,
    save,
    /** Makes every clip of the project manual, at this position. */
    applyPositionToAll: async () => {
      if (clipId === undefined) return;
      const chosen = { clipId, position };
      setDraft(chosen);
      await apply(
        chosen,
        project.clips.map(({ id }) => id),
      );
    },
  };
}
