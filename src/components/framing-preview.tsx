import { useId } from "react";
import { ScanFace, X } from "lucide-react";

import { FailureAlert, StepProgress } from "@/components/generation-status";
import { Button } from "@/components/ui/button";
import type { Preview } from "@/hooks/use-framing-preview";
import { useImage, type Player } from "@/hooks/use-player";
import type { Clip, FramingPreview, Source } from "@/lib/engine";
import {
  exportedImage,
  findPassage,
  framingLayouts,
  passageStart,
} from "@/lib/framing";
import { formatPosition } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

type Shown = {
  source: Source;
  clip: Clip;
  preview: FramingPreview;
  player: Player;
};

/** The two halves of a split screen, in the order of the zones. */
const halves = [
  { name: "Haut", border: "border-sky-400", label: "bg-sky-400" },
  { name: "Bas", border: "border-amber-400", label: "bg-amber-400" },
];

/** Follows what `select` returns for the image of the export on screen, `null` when the player
 * is outside the clip. */
const useExportedImage = (
  { source, clip, preview, player }: Shown,
  select: (image: number | null) => number | null,
) =>
  useImage(player, (frameTime, position) =>
    select(exportedImage(preview, clip, source, frameTime, position)),
  );

/** Shows what the export keeps of the image on screen, which it must cover exactly. Nothing
 * is shown when the player is outside the clip. */
export function PreviewZones(shown: Shown) {
  const { preview } = shown;
  const maskId = useId();
  const image = useExportedImage(shown, (image) => image);
  const found = image === null ? null : findPassage(preview, image);
  if (!found) return null;
  const zones = preview.passages[found.index].zones.map((zone) => {
    const [left, top] = zone.corners[found.offset];
    const percent = (fraction: number) => `${fraction * 100}%`;
    return {
      size: { width: percent(zone.width), height: percent(zone.height) },
      left: percent(left),
      top: percent(top),
    };
  });
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      {/* Darkens everything that is left out. The two zones may overlap. */}
      <svg className="absolute size-full" aria-hidden>
        <mask id={maskId}>
          <rect width="100%" height="100%" fill="white" />
          {zones.map(({ size, left, top }, index) => (
            <rect key={index} x={left} y={top} {...size} fill="black" />
          ))}
        </mask>
        <rect
          width="100%"
          height="100%"
          fill="rgb(0 0 0 / 0.6)"
          mask={`url(#${maskId})`}
        />
      </svg>
      {zones.map(({ size, left, top }, index) => {
        const half = zones.length > 1 ? halves[index] : null;
        return (
          <div
            key={index}
            className={cn("absolute border-2", half?.border ?? "border-white/90")}
            style={{ ...size, left, top }}
          >
            {half && (
              <span
                className={cn(
                  "absolute top-1 rounded px-1.5 text-xs font-medium text-black",
                  // The zones may overlap: each name stays on its own side.
                  index === 0 ? "left-1" : "right-1",
                  half.label,
                )}
              >
                {half.name}
              </span>
            )}
          </div>
        );
      })}
    </div>
  );
}

/** Launches the analysis of an automatic clip, then lists its passages. */
export function AnalysisPanel({
  source,
  clip,
  preview,
  player,
}: Omit<Shown, "preview"> & { preview: Preview }) {
  const { result, analysis } = preview;
  if (result) {
    return (
      <Passages source={source} clip={clip} preview={result} player={player} />
    );
  }
  if (analysis?.status === "running") {
    return (
      <StepProgress progress={{ step: "analysis", ratio: analysis.ratio }}>
        <Button variant="outline" size="sm" onClick={preview.cancel}>
          <X />
          Annuler
        </Button>
      </StepProgress>
    );
  }
  return (
    <>
      {analysis && <FailureAlert error={analysis.error} log={analysis.log} />}
      <Button
        variant="outline"
        size="sm"
        className="self-start"
        // Not known yet: the clip may already be analysed.
        disabled={result === undefined || !preview.canLaunch}
        onClick={preview.launch}
      >
        <ScanFace />
        Analyser ce clip
      </Button>
    </>
  );
}

/** Each passage of the clip, to go to it. */
function Passages(shown: Shown) {
  const { preview, player } = shown;
  const { passages } = preview;
  const current = useExportedImage(shown, (image) =>
    image === null ? null : (findPassage(preview, image)?.index ?? null),
  );
  return (
    <div className="flex flex-col gap-1">
      <p className="text-sm font-medium">
        {passages.length === 1
          ? "Un seul passage"
          : `${passages.length} passages`}
      </p>
      <ol className="max-h-56 divide-y overflow-y-auto rounded-lg border text-sm">
        {passages.map(({ start, end, layout }, index) => (
          <li key={index}>
            <button
              type="button"
              className={cn(
                "flex w-full cursor-pointer flex-wrap justify-between gap-x-3 px-3 py-1.5 text-left hover:bg-muted disabled:pointer-events-none disabled:opacity-50",
                index === current && "bg-muted font-medium",
              )}
              aria-current={index === current ? "true" : undefined}
              title="Aller à ce passage"
              disabled={!player.playable}
              onClick={() => player.controls.goTo(passageStart(preview, index))}
            >
              <span className="tabular-nums">
                {formatPosition(start)} à {formatPosition(end)}
              </span>
              <span className="text-muted-foreground">
                {framingLayouts[layout]}
              </span>
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}
