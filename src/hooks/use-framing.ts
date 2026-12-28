import { useCallback, useRef, useState } from "react";

import type { useProject } from "@/hooks/use-project";
import { setFraming, type Project } from "@/lib/engine";
import { canMoveZone } from "@/lib/framing";

/** VoiceOver moves a slider without any event that marks the end of the gesture. In
 * milliseconds. */
const SAVE_DELAY = 500;

export type Framing = ReturnType<typeof useFraming>;

/** The framing of the project. It follows the gesture at once, and is saved at its end. */
export function useFraming(
  project: Project,
  change: ReturnType<typeof useProject>["change"],
) {
  /** The value being chosen, until the project holds it. */
  const [draft, setDraft] = useState<number | null>(null);
  const unsaved = useRef<number | null>(null);
  const saveTimer = useRef<number | undefined>(undefined);

  const save = useCallback(async () => {
    window.clearTimeout(saveTimer.current);
    const value = unsaved.current;
    if (value === null) return;
    unsaved.current = null;
    await change(() => setFraming(project.id, value));
    // Another gesture may have started in the meantime. After a failure, the zone goes
    // back to the saved framing, which is the one of the exports.
    if (unsaved.current === null) {
      setDraft((current) => (current === value ? null : current));
    }
  }, [change, project.id]);

  const move = useCallback(
    (value: number) => {
      const limited = Math.min(Math.max(value, 0), 1);
      unsaved.current = limited;
      setDraft(limited);
      window.clearTimeout(saveTimer.current);
      saveTimer.current = window.setTimeout(() => void save(), SAVE_DELAY);
    },
    [save],
  );

  return {
    value: draft ?? project.renderSettings.framing,
    adjustable: canMoveZone(project.source),
    move,
    save,
  };
}
