import { useImage, type Player } from "@/hooks/use-player";
import type { Clip, FramingPreview, Source } from "@/lib/engine";
import { exportedImage } from "@/lib/framing";

/** The preview of a clip, over what the player shows. */
export type Shown = {
  source: Source;
  clip: Clip;
  preview: FramingPreview;
  player: Player;
};

/** Follows what `select` returns for the image of the export on screen. The result is `null`
 * when the player is outside the clip, or when there is no preview. */
export const useExportedImage = (
  {
    source,
    clip,
    preview,
    player,
  }: Omit<Shown, "clip" | "preview"> & {
    clip: Clip | null;
    preview: FramingPreview | null;
  },
  select: (image: number, preview: FramingPreview) => number | null,
) =>
  useImage(player, (frameTime, position) => {
    if (!clip || !preview) return null;
    const image = exportedImage(preview, clip, source, frameTime, position);
    return image === null ? null : select(image, preview);
  });
