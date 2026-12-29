import type { Player } from "@/hooks/use-player";
import type { Clip } from "@/lib/engine";

/** In seconds. Closer to its end, the clip is played from its start. */
const END_MARGIN = 0.05;

/** The same player, which stays within a clip while it plays. */
export function clipPlayer(player: Player, clip: Clip): Player {
  const { controls, playing } = player;
  const playFrom = (position: number) =>
    controls.playExtract(`edited-${clip.id}`, position, clip.end);
  return {
    ...player,
    controls: {
      ...controls,
      toggle() {
        if (playing) {
          controls.toggle();
          return;
        }
        const position = controls.position();
        const isInside =
          position >= clip.start && position < clip.end - END_MARGIN;
        playFrom(isInside ? position : clip.start);
      },
      move(seconds) {
        if (playing) playFrom(seconds);
        else controls.move(seconds);
      },
    },
  };
}
