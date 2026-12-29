import type { ClipFraming, FramingMode, Source } from "@/lib/engine";

const RATIO = 9 / 16;

export const CENTRED = 0.5;

export const framingModes: Record<FramingMode, string> = {
  manual: "Manuel",
  automatic: "Automatique",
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
