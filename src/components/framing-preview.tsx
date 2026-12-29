import { useId } from "react";
import { ScanFace, X } from "lucide-react";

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
  findFramings,
  findPassage,
  framingOf,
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

/** Opens next to the player, to choose what the passage on screen shows. Each change is saved at
 * once. */
export function PassageEditor({
  correction,
  onClose,
  ...shown
}: Shown & { correction: Correction; onClose: () => void }) {
  const { current, passage } = correction;
  const framings = findFramings(shown.preview);
  const number = framingOf(framings, current);
  const framing = framings[number];
  return (
    <Card>
      <CardHeader>
        <CardTitle>
          {framing ? `Plan ${number + 1}` : "Plan"}
        </CardTitle>
        {passage && framing && (
          <CardDescription>
            <span className="tabular-nums">
              {formatPosition(framing.start)} à {formatPosition(framing.end)}
            </span>
            <br />
            {describePassage(passage)}
          </CardDescription>
        )}
        <CardAction>
          <Button
            variant="ghost"
            size="icon"
            title="Fermer"
            aria-label="Fermer les réglages du plan"
            onClick={onClose}
          >
            <X />
          </Button>
        </CardAction>
      </CardHeader>
      <CardContent>
        <CorrectionPanel {...shown} correction={correction} />
      </CardContent>
    </Card>
  );
}
