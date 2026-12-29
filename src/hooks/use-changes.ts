import { useCallback, useEffect, useRef, useState } from "react";

import type { Preview } from "@/hooks/use-framing-preview";
import { SAVE_DELAY } from "@/hooks/use-framing";
import type { Player } from "@/hooks/use-player";
import type { useProject } from "@/hooks/use-project";
import { moveFramingChange, type Clip, type Project } from "@/lib/engine";
import { imageTime, nearestImage } from "@/lib/framing";

/** The start of a passage that is being moved, until the preview shows it. */
type Draft = { clipId: string; index: number; from: number; to: number };

export type Changes = ReturnType<typeof useChanges>;

/** Moves the times at which the selected clip goes from a passage to the next one. */
export function useChanges(
  project: Project,
  clip: Clip | null,
  { result }: Preview,
  player: Player,
  change: ReturnType<typeof useProject>["change"],
  /** Saves what is being chosen for a passage, whose limits may move. */
  saveCorrection: () => Promise<void>,
) {
  const preview = result ?? null;
  const [draft, setDraft] = useState<Draft | null>(null);
  const unsaved = useRef<Draft | null>(null);
  const saveTimer = useRef<number | undefined>(undefined);
  /** The preview does not show the last move yet: the limits it gives are outdated. */
  const outdated = useRef(false);

  useEffect(() => {
    outdated.current = false;
    // Unless another gesture has started.
    if (!unsaved.current) setDraft(null);
  }, [preview]);

  const save = useCallback(async () => {
    window.clearTimeout(saveTimer.current);
    const chosen = unsaved.current;
    if (!chosen) return;
    unsaved.current = null;
    const { clipId, from, to } = chosen;
    let moved = false;
    if (from !== to) {
      outdated.current = true;
      await saveCorrection();
      await change(async () => {
        const updated = await moveFramingChange(project.id, clipId, from, to);
        moved = true;
        return updated;
      });
    }
    // The pin goes back to where the change is.
    if (!moved) {
      outdated.current = false;
      setDraft((current) => (current === chosen ? null : current));
    }
  }, [change, project.id, saveCorrection]);

  const startOf = (index: number) =>
    draft !== null && draft.clipId === clip?.id && draft.index === index
      ? draft.to
      : (preview?.passages[index]?.start ?? 0);

  return {
    /** When this passage begins, which follows the gesture. */
    startOf,
    /** Moves the start of a passage as close to this time as possible. The player shows the image
     * where the change would be. */
    move: (index: number, time: number) => {
      const passage = preview?.passages[index];
      if (!clip || !preview || !passage?.startRange || outdated.current) return;
      const pending = unsaved.current;
      if (pending && (pending.clipId !== clip.id || pending.index !== index)) {
        // Another pin was moved just before: its place comes first.
        void save();
        return;
      }
      const [first, last] = passage.startRange;
      const image = nearestImage(
        preview,
        clip,
        Math.min(Math.max(time, first), last),
      );
      const chosen = {
        clipId: clip.id,
        index,
        from: passage.start,
        to: clip.start + image / preview.frameRate,
      };
      // The same image, whatever the rounding is.
      if (image === nearestImage(preview, clip, passage.start)) {
        chosen.to = passage.start;
      }
      unsaved.current = chosen;
      setDraft(chosen);
      if (player.playable) {
        player.controls.goTo(imageTime(preview, clip, image));
      }
      window.clearTimeout(saveTimer.current);
    },
    save,
    /** For the gestures without any event that marks their end. */
    saveSoon: () => {
      window.clearTimeout(saveTimer.current);
      saveTimer.current = window.setTimeout(() => void save(), SAVE_DELAY);
    },
  };
}
