import { useCallback, useEffect, useRef, useState } from "react";

import type { Preview } from "@/hooks/use-framing-preview";
import type { useProject } from "@/hooks/use-project";
import {
  setGaming,
  type Clip,
  type GamingSettings,
  type GamingZone,
  type Project,
} from "@/lib/engine";

export type GamingPart = "webcam" | "game";

/** A zone being chosen, until the preview shows it. */
type Draft = { clipId: string; part: GamingPart; zone: GamingZone };

export type Gaming = ReturnType<typeof useGaming>;

/** Shows the player of the selected clip above the game. */
export function useGaming(
  project: Project,
  clip: Clip | null,
  { result }: Preview,
  change: ReturnType<typeof useProject>["change"],
) {
  const [draft, setDraft] = useState<Draft | null>(null);
  const unsaved = useRef<Draft | null>(null);
  const settings = clip?.framing.gaming;
  const clipId = clip?.id;

  const apply = useCallback(
    async (chosen: Partial<GamingSettings>) => {
      if (clipId === undefined || !settings) return { saved: false };
      return change(() =>
        setGaming(project.id, [clipId], { ...settings, ...chosen }),
      );
    },
    [change, project.id, clipId, settings],
  );

  // The new preview shows the zone that was saved, unless another gesture has started.
  useEffect(() => {
    if (!unsaved.current) setDraft(null);
  }, [result]);

  return {
    /** The player is shown above the game. Until the analysis, only the choice of the user is
     * known. */
    enabled: settings?.enabled ?? result?.gaming ?? false,
    /** The engine found the webcam by itself. */
    found: settings?.enabled === null && result?.gaming === true,
    refused: settings?.enabled === false,
    available: clip !== null,
    setEnabled: (enabled: boolean) => apply({ enabled }),
    hasChosenZones: Boolean(settings?.webcam || settings?.game),
    /** Goes back to the zones found by the engine. */
    resetZones: () => apply({ webcam: null, game: null }),
    draftOf: (part: GamingPart) =>
      draft && draft.clipId === clipId && draft.part === part
        ? draft.zone
        : null,
    move: (part: GamingPart, zone: GamingZone) => {
      if (clipId === undefined) return;
      const chosen = { clipId, part, zone };
      unsaved.current = chosen;
      setDraft(chosen);
    },
    save: async () => {
      const chosen = unsaved.current;
      if (!chosen || chosen.clipId !== clipId) return;
      unsaved.current = null;
      const { saved } = await apply({
        // A single passage may show the game, unlike the rest of the clip.
        enabled: settings?.enabled ?? (result?.gaming ? true : null),
        [chosen.part]: chosen.zone,
      });
      // The zone goes back to the one of the export.
      if (!saved) setDraft((current) => (current === chosen ? null : current));
    },
  };
}
