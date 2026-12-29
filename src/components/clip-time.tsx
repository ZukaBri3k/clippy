import type { ClipMeasure } from "@/lib/engine";
import { stepNames } from "@/lib/generation-texts";
import { formatElapsed } from "@/lib/project-texts";

/** How long the last generation of a clip took. The detail of the steps can be opened. */
export function ClipTime({ measure }: { measure: ClipMeasure }) {
  const steps = measure.steps.map(
    ({ step, seconds }) => `${stepNames[step]}\u00a0: ${formatElapsed(seconds)}`,
  );
  return (
    <details className="text-xs text-muted-foreground tabular-nums">
      <summary className="w-fit cursor-pointer">
        Dernière génération : {formatElapsed(measure.seconds)}
      </summary>
      <p className="mt-1">{steps.join(" · ")}</p>
    </details>
  );
}
