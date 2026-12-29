import { useEffect, useId } from "react";
import { Pause, Play } from "lucide-react";

import { Button } from "@/components/ui/button";
import type { Player } from "@/hooks/use-player";

/** Plays the source from `start` to `end` only. */
export function ExtractButton({
  player: { controls, duration, playable, playingExtractId },
  start,
  end,
  clipTitle,
  onPlay,
}: {
  player: Player;
  start: number | null;
  end: number | null;
  /** Names the button when it is reduced to its icon. */
  clipTitle?: string;
  onPlay?: () => void;
}) {
  const id = useId();
  const playing = playingExtractId === id;
  const action = playing ? "Mettre l'extrait en pause" : "Lire l'extrait";
  const { stopExtract } = controls;

  // An extract does not outlive its limits: they were changed, or the clip was deleted.
  useEffect(() => () => stopExtract(id), [stopExtract, id, start, end]);

  return (
    <Button
      type="button"
      variant={clipTitle ? "ghost" : "outline"}
      size={clipTitle ? "icon-sm" : "default"}
      disabled={
        !playable ||
        start === null ||
        end === null ||
        end <= start ||
        end > duration
      }
      title={action}
      aria-label={clipTitle ? `${action} « ${clipTitle} »` : action}
      onClick={() => {
        if (playing) {
          controls.toggle();
        } else {
          onPlay?.();
          controls.playExtract(id, start ?? 0, end ?? 0);
        }
      }}
    >
      {playing ? <Pause /> : <Play />}
      {!clipTitle && "Extrait"}
    </Button>
  );
}
