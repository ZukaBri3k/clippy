import type { ClipMeasure } from "@/lib/engine";
import { stepNames } from "@/lib/generation-texts";
import { formatElapsed } from "@/lib/project-texts";

/** How long the last generation of a clip took, in total and step by step. */
export function ClipTime({ measure }: { measure: ClipMeasure }) {
  const steps = measure.steps.map(
    ({ step, seconds }) => `${stepNames[step]}\u00a0: ${formatElapsed(seconds)}`,
  );
  return (
    <div className="text-sm text-muted-foreground tabular-nums">
      <p>Dernière génération : {formatElapsed(measure.seconds)}</p>
      <p>{steps.join(" · ")}</p>
    </div>
  );
}
