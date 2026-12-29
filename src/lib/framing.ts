import type {
  Clip,
  ClipFraming,
  FramingLayout,
  FramingMode,
  FramingPreview,
  Source,
} from "@/lib/engine";

const RATIO = 9 / 16;

export const CENTRED = 0.5;

/** In seconds, and shorter than any image: the times are rounded. */
const TIME_TOLERANCE = 0.001;

export const framingModes: Record<FramingMode, string> = {
  manual: "Manuel",
  automatic: "Automatique",
};

export const framingLayouts: Record<FramingLayout, string> = {
  full: "Plein écran",
  split: "Écran partagé",
  withoutFace: "Sans visage, position du mode manuel",
};

/** The zone kept by the export, in fractions of the displayed image. The engine applies the
 * same rule: the largest 9:16 zone, centred vertically when the image is narrower. */
export function keptZone({ width, height }: Source, position: number) {
  const zone = {
    width: Math.min(1, (height * RATIO) / width),
    height: Math.min(1, width / RATIO / height),
  };
  return {
    ...zone,
    left: (1 - zone.width) * position,
    top: (1 - zone.height) / 2,
  };
}

export const describeFraming = ({ mode, splitScreen }: ClipFraming) =>
  mode === "automatic" && splitScreen
    ? "automatique, avec écran partagé"
    : framingModes[mode].toLowerCase();

/** The choice of a split screen only matters in automatic. */
export const isSameMode = (a: ClipFraming, b: ClipFraming) =>
  a.mode === b.mode &&
  (a.mode === "manual" || a.splitScreen === b.splitScreen);

export const isSameFraming = (a: ClipFraming, b: ClipFraming) =>
  isSameMode(a, b) && a.position === b.position;

/** Some vertical videos are a fraction of a pixel wider than 9:16: nothing can move. */
export const canMoveZone = ({ width, height }: Source) =>
  width - height * RATIO >= 1;

/** Returns which image of the export shows this image of the source, from 0, or `null` when
 * the clip does not show it. All the times are in seconds. The engine applies the same rule with
 * the `fps` filter of FFmpeg: each image of the source goes to the closest one of the export. */
export function exportedImage(
  { passages, frameRate }: FramingPreview,
  { start, end }: Clip,
  source: Source,
  frameTime: number,
  position: number,
) {
  // Halfway between two images, the later one is chosen, whatever the rounding of the times is.
  const image = (time: number) =>
    Math.round((time - start + TIME_TOLERANCE / 10) * frameRate);
  // An image of the source may be shown several times in a row, until the next one. The export
  // may also leave it out: it then goes with the previous one, which is in the same shot.
  const last = image(frameTime + 1 / source.frameRate) - 1;
  const first = Math.min(image(frameTime), last);
  // The clip may begin in the middle of an image that lasts for long.
  const started = last >= 0 || (position >= start && position <= end);
  // The player stops on the image that follows the clip: the last zone stays on it.
  if (!started || frameTime > end + TIME_TOLERANCE) return null;
  const count = passages.reduce(
    (total, { zones }) => total + zones[0].corners.length,
    0,
  );
  const shown = Math.min(Math.max(image(position), first), last);
  return Math.min(Math.max(shown, 0), count - 1);
}

/** Returns the position of the passage that holds this image of the export, and the place of
 * the image in it. */
export function findPassage({ passages }: FramingPreview, image: number) {
  let offset = image;
  for (const [index, { zones }] of passages.entries()) {
    const { length } = zones[0].corners;
    if (offset < length) return { index, offset };
    offset -= length;
  }
  return null;
}

/** Where to send the player to see the beginning of a passage. Its first image in the source can
 * be up to half an image of the export later: a bit less keeps the same image. */
export const passageStart = (preview: FramingPreview, index: number) => {
  const { start, end } = preview.passages[index];
  return Math.min(start + 0.49 / preview.frameRate, end);
};
