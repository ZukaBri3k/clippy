import type { ClipMeasure } from "@/lib/engine";
import { stepNames } from "@/lib/generation-texts";
import { formatElapsed } from "@/lib/project-texts";

/** How long the last generation of a clip took, in total and step by step. */
export function ClipTime({ measure }: { measure: ClipMeasure }) {
  return (
    <p className="flex flex-wrap gap-x-2 text-sm text-muted-foreground tabular-nums">
      <span>Dernière génération : {formatElapsed(measure.seconds)}</span>
      {measure.steps.map(({ step, seconds }) => (
        <span key={step}>
          · {stepNames[step]} {formatElapsed(seconds)}
        </span>
      ))}
    </p>
  );
}
