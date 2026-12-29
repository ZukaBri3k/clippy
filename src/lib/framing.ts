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

/** Returns which image of the export shows this image of the source, from 0, or -1 when the
 * clip does not show it. All the times are in seconds. */
export function exportedImage(
  { passages, frameRate }: FramingPreview,
  { start, end }: Clip,
  source: Source,
  frameTime: number,
  position: number,
) {
  const image = (time: number) => Math.round((time - start) * frameRate);
  // An image of the source may be shown several times in a row. As in the export, it is shown
  // until the next one.
  const first = image(frameTime);
  const last = Math.max(image(frameTime + 1 / source.frameRate) - 1, first);
  // The clip may begin in the middle of an image that lasts for long.
  const started = last >= 0 || (position >= start && position <= end);
  if (!started || frameTime > end + TIME_TOLERANCE) return -1;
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

/** Where to send the player to see the beginning of a passage. A cut of the source can be up
 * to half an image after the one of the export: a bit less keeps the same image. */
export const passageStart = (preview: FramingPreview, index: number) => {
  const { start, end } = preview.passages[index];
  return index === 0 ? start : Math.min(start + 0.49 / preview.frameRate, end);
};
