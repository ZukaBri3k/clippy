import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { useExportedImage } from "@/hooks/use-exported-image";
import { SAVE_DELAY } from "@/hooks/use-framing";
import type { Preview } from "@/hooks/use-framing-preview";
import type { Player } from "@/hooks/use-player";
import type { useProject } from "@/hooks/use-project";
import {
  cancelCorrection,
  correctFraming,
  resetFraming,
  type Clip,
  type CorrectedView,
  type FramingCorrection,
  type Project,
} from "@/lib/engine";
import {
  bestImageToChoose,
  CENTRED,
  exportedImage,
  findPassage,
  imageTime,
  passageStart,
} from "@/lib/framing";

/** A position being chosen for a part of a clip, until the preview shows it. */
type Draft = { clipId: string; start: number; end: number; position: number };

export type Correction = ReturnType<typeof useCorrection>;

/** Corrects the passage of the selected clip that is on screen. */
export function useCorrection(
  project: Project,
  clip: Clip | null,
  { result }: Preview,
  player: Player,
  change: ReturnType<typeof useProject>["change"],
) {
  const preview = result ?? null;
  const onScreen = useExportedImage(
    { source: project.source, clip, preview, player },
    (image, preview) => findPassage(preview, image)?.index ?? null,
  );
  /** Chosen in the list when the video cannot be played. */
  const [selected, setSelected] = useState<{
    clipId: string;
    index: number;
  } | null>(null);
  const current = player.playable
    ? onScreen
    : selected !== null && selected.clipId === clip?.id
      ? selected.index
      : null;
  const passage =
    preview && current !== null ? (preview.passages[current] ?? null) : null;
  /** The clip for which a person is being chosen in the player. */
  const [pickingFor, setPickingFor] = useState<string | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const unsaved = useRef<Draft | null>(null);
  const saveTimer = useRef<number | undefined>(undefined);

  const apply = useCallback(
    (clipId: string, correction: FramingCorrection) =>
      change(() => correctFraming(project.id, clipId, correction)),
    [change, project.id],
  );

  const save = useCallback(async () => {
    window.clearTimeout(saveTimer.current);
    const chosen = unsaved.current;
    if (!chosen) return;
    unsaved.current = null;
    const { clipId, start, end, position } = chosen;
    const { saved } = await apply(clipId, {
      start,
      end,
      shown: { kind: "position", position },
    });
    // The zone goes back to the one of the export.
    if (!saved) setDraft((current) => (current === chosen ? null : current));
  }, [apply]);

  // The new preview shows the position that was saved, unless another gesture has started.
  useEffect(() => {
    if (!unsaved.current) setDraft(null);
  }, [preview]);

  const hasPeople = useMemo(
    () =>
      preview !== null &&
      current !== null &&
      bestImageToChoose(preview, current, 0) !== null,
    [preview, current],
  );

  const clipId = clip?.id;
  // A correction that goes beyond the clip, or beyond this passage, is changed as a whole.
  const limits = passage?.correction ?? passage;

  const imageOnScreen = () =>
    clip &&
    preview &&
    exportedImage(
      preview,
      clip,
      project.source,
      player.frameStore.get(),
      player.positionStore.get(),
    );

  const choose = async (shown: CorrectedView) => {
    if (clipId === undefined || !limits) return;
    setPickingFor(null);
    // The position being chosen may be the one of another passage.
    await save();
    await apply(clipId, { start: limits.start, end: limits.end, shown });
  };

  const move = (position: number) => {
    if (clipId === undefined || !limits) return;
    // The gesture belongs to this passage: the next one must not come on screen meanwhile.
    if (player.playing) player.controls.goTo(player.controls.position());
    const { start, end } = limits;
    const previous = unsaved.current;
    // Another passage came on screen before the end of the delay.
    if (previous && (previous.clipId !== clipId || previous.start !== start)) {
      void save();
    }
    const chosen = {
      clipId,
      start,
      end,
      position: Math.min(Math.max(position, 0), 1),
    };
    unsaved.current = chosen;
    setDraft(chosen);
    window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => void save(), SAVE_DELAY);
  };

  const shown = passage?.correction?.shown;
  const isDrafted =
    draft !== null && draft.clipId === clipId && draft.start === limits?.start;

  return {
    /** Saves the position being chosen, if any. */
    save,
    /** The place of the passage on screen in the list, `null` outside the clip. */
    current,
    passage,
    /** Goes to a passage of the list. */
    select: (index: number) => {
      if (!clip || !preview) return;
      if (player.playable) player.controls.goTo(passageStart(preview, index));
      else setSelected({ clipId: clip.id, index });
    },
    /** Someone can be chosen in this passage. */
    hasPeople: hasPeople && player.playable,
    /** The user is choosing a person in the player. */
    picking: pickingFor !== null && pickingFor === clipId && passage !== null,
    /** Stops the player where the most people can be chosen in this passage. */
    pick: () => {
      if (!clip || !preview || current === null) return;
      const image = imageOnScreen();
      if (image === null) return;
      const best = bestImageToChoose(preview, current, image);
      // Nothing moves when this image suits.
      player.controls.goTo(
        best === null || best === image
          ? player.controls.position()
          : imageTime(preview, clip, best),
      );
      setPickingFor(clip.id);
    },
    stopPicking: () => setPickingFor(null),
    choose,
    /** The zone starts from where it is. */
    fixPosition: () => {
      if (!passage) return;
      const image = player.playable ? imageOnScreen() : null;
      const offset =
        preview && image !== null
          ? (findPassage(preview, image)?.offset ?? 0)
          : 0;
      const [{ width, corners }] = passage.zones;
      const [left] = corners[offset] ?? corners[0];
      const position =
        passage.zones.length === 1 ? left / (1 - width) : CENTRED;
      return choose({ kind: "position", position });
    },
    /** Lets the analysis choose what the passage shows. Its limits do not move. */
    reset: async (start: number) => {
      if (clipId === undefined) return;
      setPickingFor(null);
      await save();
      await change(() => resetFraming(project.id, clipId, start));
    },
    cancel: async () => {
      const start = passage?.correction?.start;
      if (clipId === undefined || start === undefined) return;
      setPickingFor(null);
      await save();
      await change(() => cancelCorrection(project.id, clipId, start));
    },
    /** The zone of a passage at a fixed position, `null` for the others. */
    zone:
      shown?.kind === "position"
        ? {
            /** Another passage is another gesture. */
            key: limits?.start,
            position: isDrafted ? draft.position : shown.position,
            adjustable: true,
            move,
            save,
          }
        : null,
  };
}
