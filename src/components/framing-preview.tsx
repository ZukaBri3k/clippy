import { useId } from "react";
import { CircleAlert, ScanFace, X } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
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
import { describeProgress } from "@/lib/generation-texts";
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

/** Shows what the export keeps of the image on screen, which it must cover exactly. Nothing
 * is shown when the player is outside the clip. */
export function PreviewZones({ source, clip, preview, player }: Shown) {
  const maskId = useId();
  const image = useImage(player, (frameTime, position) =>
    exportedImage(preview, clip, source, frameTime, position),
  );
  const found = image < 0 ? null : findPassage(preview, image);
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
export function FramingAnalysis({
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
    const { ratio } = analysis;
    return (
      <div className="flex items-center gap-3 text-sm text-muted-foreground">
        <span className="w-28 tabular-nums">
          {describeProgress({ step: "analysis", ratio })}
        </span>
        <progress
          className="h-1.5 flex-1 accent-primary"
          aria-label="Progression de l'analyse"
          value={ratio}
        />
        <Button variant="outline" size="sm" onClick={preview.cancel}>
          <X />
          Annuler
        </Button>
      </div>
    );
  }
  return (
    <>
      {analysis && (
        <Alert variant="destructive">
          <CircleAlert />
          <AlertTitle>{analysis.error.title}</AlertTitle>
          <AlertDescription className="min-w-0 break-words whitespace-pre-line">
            {analysis.error.text}
            {analysis.log && (
              <details className="mt-1 w-full">
                <summary className="cursor-pointer">Journal technique</summary>
                <pre className="mt-1 max-h-60 overflow-auto rounded-md border p-2 font-mono text-xs break-words whitespace-pre-wrap select-text">
                  {analysis.log}
                </pre>
              </details>
            )}
          </AlertDescription>
        </Alert>
      )}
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
function Passages({ source, clip, preview, player }: Shown) {
  const { passages } = preview;
  const current = useImage(player, (frameTime, position) => {
    const image = exportedImage(preview, clip, source, frameTime, position);
    return image < 0 ? -1 : (findPassage(preview, image)?.index ?? -1);
  });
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
