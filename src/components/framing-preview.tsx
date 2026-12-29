import { useId } from "react";
import { ScanFace, X } from "lucide-react";

import { CorrectionPanel } from "@/components/framing-correction";
import { FailureAlert, StepProgress } from "@/components/generation-status";
import { Button } from "@/components/ui/button";
import type { Preview } from "@/hooks/use-framing-preview";
import type { Correction } from "@/hooks/use-correction";
import { useExportedImage, type Shown } from "@/hooks/use-exported-image";
import { describePassage, findPassage, passageStart } from "@/lib/framing";
import { formatPosition } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

/** The two halves of a split screen, in the order of the zones. */
const halves = [
  { name: "Haut", border: "border-sky-400", label: "bg-sky-400" },
  { name: "Bas", border: "border-amber-400", label: "bg-amber-400" },
];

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
  correction,
}: Omit<Shown, "preview"> & { preview: Preview; correction: Correction }) {
  const { result, analysis } = preview;
  if (result) {
    return (
      <>
        <Passages
          preview={result}
          player={player}
          current={correction.current}
        />
        <CorrectionPanel
          source={source}
          clip={clip}
          preview={result}
          player={player}
          correction={correction}
        />
      </>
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
function Passages({
  preview,
  player,
  current,
}: Pick<Shown, "preview" | "player"> & { current: number | null }) {
  const { passages } = preview;
  return (
    <div className="flex flex-col gap-1">
      <p className="text-sm font-medium">
        {passages.length === 1
          ? "Un seul passage"
          : `${passages.length} passages`}
      </p>
      <ol className="max-h-56 divide-y overflow-y-auto rounded-lg border text-sm">
        {passages.map((passage, index) => (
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
                {formatPosition(passage.start)} à {formatPosition(passage.end)}
              </span>
              <span className="text-muted-foreground">
                {describePassage(passage)}
              </span>
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}
