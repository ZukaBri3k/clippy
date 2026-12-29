import { useId } from "react";
import { Check, ScanFace, X } from "lucide-react";

import { CorrectionPanel } from "@/components/framing-correction";
import { FailureAlert, StepProgress } from "@/components/generation-status";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { Preview } from "@/hooks/use-framing-preview";
import type { Correction } from "@/hooks/use-correction";
import { useExportedImage, type Shown } from "@/hooks/use-exported-image";
import type { Rectangle } from "@/lib/engine";
import {
  describePassage,
  findPassage,
  percent,
  shownZones,
  zoneStyle,
} from "@/lib/framing";
import { formatPosition } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

/** The two halves of a split screen, in the order of the zones. */
const halves = [
  { name: "Haut", border: "border-sky-400", label: "bg-sky-400" },
  { name: "Bas", border: "border-amber-400", label: "bg-amber-400" },
];

/** Darkens the image, except these zones, which may overlap. They are in fractions of it. */
export function Shade({ zones }: { zones: Rectangle[] }) {
  const maskId = useId();
  return (
    <svg className="absolute size-full" aria-hidden>
      <mask id={maskId}>
        <rect width="100%" height="100%" fill="white" />
        {zones.map(([left, top, width, height], index) => (
          <rect
            key={index}
            x={percent(left)}
            y={percent(top)}
            width={percent(width)}
            height={percent(height)}
            fill="black"
          />
        ))}
      </mask>
      <rect
        width="100%"
        height="100%"
        fill="rgb(0 0 0 / 0.6)"
        mask={`url(#${maskId})`}
      />
    </svg>
  );
}

/** Shows what the export keeps of the image on screen, which it must cover exactly. Nothing
 * is shown when the player is outside the clip. */
export function PreviewZones(shown: Shown) {
  const { preview } = shown;
  const image = useExportedImage(shown, (image) => image);
  const found = image === null ? null : findPassage(preview, image);
  if (!found) return null;
  const zones = shownZones(preview.passages[found.index], found.offset);
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      <Shade zones={zones} />
      {zones.map((zone, index) => {
        const half = zones.length > 1 ? halves[index] : null;
        return (
          <div
            key={index}
            className={cn("absolute border-2", half?.border ?? "border-white/90")}
            style={zoneStyle(zone)}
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

/** Launches the analysis of an automatic clip that is not analysed yet. */
export function AnalysisPanel({
  preview: { result, analysis, canLaunch, launch, cancel },
}: {
  preview: Preview;
}) {
  if (analysis?.status === "running") {
    return (
      <StepProgress progress={{ step: "analysis", ratio: analysis.ratio }}>
        <Button variant="outline" size="sm" onClick={cancel}>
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
        disabled={result === undefined || !canLaunch}
        onClick={launch}
      >
        <ScanFace />
        Analyser ce clip
      </Button>
    </>
  );
}

/** Takes the place of the list of clips, next to the player, to correct the passages of one of
 * them. Each change is saved at once. */
export function PassageEditor({
  source,
  clip,
  preview,
  player,
  correction,
  onClose,
}: Omit<Shown, "preview"> & {
  preview: Preview;
  correction: Correction;
  onClose: () => void;
}) {
  const { result } = preview;
  return (
    <Card>
      <CardHeader>
        <CardTitle>Édition des passages</CardTitle>
        <CardDescription className="break-words">{clip.title}</CardDescription>
        <CardAction>
          <Button size="sm" title="Revenir à la liste des clips" onClick={onClose}>
            <Check />
            Terminer
          </Button>
        </CardAction>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        {result ? (
          <>
            {/* First, and with a steady height: the buttons stay at the same place. */}
            <div className="min-h-36">
              <CorrectionPanel
                source={source}
                clip={clip}
                preview={result}
                player={player}
                correction={correction}
              />
            </div>
            <Passages preview={result} correction={correction} />
          </>
        ) : (
          <>
            <p className="text-sm text-muted-foreground">
              L'analyse trouve les passages du clip, que vous pourrez ensuite
              corriger un par un.
            </p>
            <AnalysisPanel preview={preview} />
          </>
        )}
      </CardContent>
    </Card>
  );
}

/** Each passage of the clip, to go to it. */
function Passages({
  preview,
  correction: { current, select },
}: Pick<Shown, "preview"> & { correction: Correction }) {
  const { passages } = preview;
  return (
    <div className="flex flex-col gap-1">
      <p className="text-sm font-medium">
        {passages.length === 1
          ? "Un seul passage"
          : `${passages.length} passages`}
      </p>
      <ol className="max-h-[45vh] divide-y overflow-y-auto rounded-lg border text-sm">
        {passages.map((passage, index) => (
          <li key={index}>
            <button
              type="button"
              className={cn(
                "flex w-full cursor-pointer flex-wrap justify-between gap-x-3 px-3 py-1.5 text-left hover:bg-muted",
                index === current && "bg-muted font-medium",
              )}
              aria-current={index === current ? "true" : undefined}
              title="Aller à ce passage"
              onClick={() => select(index)}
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
