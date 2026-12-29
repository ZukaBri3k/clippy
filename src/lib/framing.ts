import type {
  Clip,
  ClipFraming,
  CorrectedView,
  FramingLayout,
  FramingMode,
  FramingPassage,
  FramingPreview,
  Rectangle,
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
  split: "Deux personnes",
  gaming: "Cam et jeu",
  withoutFace: "Sans visage, position du mode manuel",
};

const correctedViews: Record<CorrectedView["kind"], string> = {
  person: "une personne",
  split: "deux personnes",
  position: "cadre fixe",
  gaming: "cam et jeu",
  automatic: "durée modifiée",
};

export function describePassage({
  layout,
  correction,
  corrected,
}: FramingPassage) {
  if (!correction) return framingLayouts[layout];
  if (corrected && correction.shown.kind === "automatic") {
    return `${framingLayouts[layout]}, durée modifiée`;
  }
  const chosen = correctedViews[correction.shown.kind];
  return corrected
    ? `Corrigé : ${chosen}`
    : `${framingLayouts[layout]} (correction impossible : ${chosen})`;
}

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

export function describeFraming({ mode, splitScreen, gaming }: ClipFraming) {
  if (mode === "automatic" && gaming.enabled) return "automatique, mode gaming";
  return mode === "automatic" && splitScreen
    ? "automatique, avec écran partagé"
    : framingModes[mode].toLowerCase();
}

/** The choices of a split screen and of a game only matter in automatic. */
export const isSameMode = (a: ClipFraming, b: ClipFraming) =>
  a.mode === b.mode &&
  (a.mode === "manual" ||
    (a.splitScreen === b.splitScreen &&
      JSON.stringify(a.gaming) === JSON.stringify(b.gaming)));

/** Same for the corrections. */
export const isSameFraming = (a: ClipFraming, b: ClipFraming) =>
  isSameMode(a, b) &&
  a.position === b.position &&
  (a.mode === "manual" ||
    JSON.stringify(a.corrections) === JSON.stringify(b.corrections));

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

/** The framings of a clip: the first passage of each one, and its limits. A framing may go over
 * the cuts of the source, which begin other passages. */
export const findFramings = ({ passages }: FramingPreview) =>
  passages.flatMap((passage, index) => {
    if (passage.continues) return [];
    const next = passages.findIndex(
      ({ continues }, other) => other > index && !continues,
    );
    const { end } = passages[next === -1 ? passages.length - 1 : next - 1];
    return [{ index, passage, start: passage.start, end }];
  });

/** The place of the framing that shows this passage, or -1 when there is none on screen. */
export const framingOf = (
  framings: ReturnType<typeof findFramings>,
  passage: number | null,
) =>
  passage === null
    ? -1
    : framings.filter(({ index }) => index <= passage).length - 1;

/** The faces of the people who are in this image of the export, from left to right. */
export const visibleFaces = ({ people }: FramingPreview, image: number) =>
  people
    .flatMap(({ firstImage, faces }) => {
      const face = faces[image - firstImage];
      return face ? [face] : [];
    })
    .sort(([a], [b]) => a - b);

/** Returns the image of a passage where the most people can be chosen, the closest to `image`,
 * or `null` when there is nobody. The images are those of the export. */
export function bestImageToChoose(
  preview: FramingPreview,
  index: number,
  image: number,
) {
  const lengths = preview.passages.map(({ zones }) => zones[0].corners.length);
  const first = lengths.slice(0, index).reduce((a, b) => a + b, 0);
  let best: { image: number; count: number } | null = null;
  for (let other = first; other < first + lengths[index]; other++) {
    const count = visibleFaces(preview, other).length;
    if (count === 0 || count < (best?.count ?? 0)) continue;
    const isCloser =
      !best || Math.abs(other - image) < Math.abs(best.image - image);
    if (count > (best?.count ?? 0) || isCloser) best = { image: other, count };
  }
  return best?.image ?? null;
}

/** Where to send the player to see what begins at this time of the export. The first image in
 * the source can be up to half an image of the export later: a bit less keeps the same image. */
const visibleFrom = (preview: FramingPreview, time: number) =>
  time + 0.49 / preview.frameRate;

export const passageStart = (preview: FramingPreview, index: number) => {
  const { start, end } = preview.passages[index];
  return Math.min(visibleFrom(preview, start), end);
};

export const imageTime = (
  preview: FramingPreview,
  { start, end }: Clip,
  image: number,
) => Math.min(visibleFrom(preview, start + image / preview.frameRate), end);

/** The image of the export that is the closest to this time, from 0. */
export const nearestImage = (
  { frameRate }: FramingPreview,
  { start }: Clip,
  time: number,
) => Math.round((time - start) * frameRate);

export const percent = (fraction: number) => `${fraction * 100}%`;

/** Places an element over the image. */
export const zoneStyle = ([left, top, width, height]: Rectangle) => ({
  left: percent(left),
  top: percent(top),
  width: percent(width),
  height: percent(height),
});

/** What a passage shows in one of its images, counted from its first one. */
export const shownZones = ({ zones }: FramingPassage, offset: number) =>
  zones.map(({ width, height, corners }): Rectangle => {
    const [left, top] = corners[offset];
    return [left, top, width, height];
  });
