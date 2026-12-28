import { CircleCheck, CircleX } from "lucide-react";

import type { Capabilities } from "@/lib/engine";

const labels: Record<keyof Capabilities, string> = {
  generation: "Générer des clips",
  subtitles: "Incruster des sous-titres",
  transcription: "Transcrire la voix",
};

export function CapabilitySummary({
  capabilities,
}: {
  capabilities: Capabilities;
}) {
  return (
    <ul className="flex flex-col gap-3 text-sm">
      {(Object.keys(labels) as (keyof Capabilities)[]).map((key) => (
        <li key={key} className="flex items-start gap-2">
          {capabilities[key] ? (
            <CircleCheck className="mt-0.5 size-4 shrink-0 text-emerald-600" />
          ) : (
            <CircleX className="mt-0.5 size-4 shrink-0 text-destructive" />
          )}
          <span>
            {labels[key]}
            <span className="block text-xs text-muted-foreground">
              {capabilities[key] ? "Possible" : "Impossible pour l'instant"}
            </span>
          </span>
        </li>
      ))}
    </ul>
  );
}
