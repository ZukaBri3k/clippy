import { StatusIcon } from "@/components/status-icon";
import type { Capabilities } from "@/lib/engine";

const labels: Record<keyof Capabilities, string> = {
  generation: "Générer des clips",
  subtitles: "Incruster des sous-titres",
  transcription: "Transcrire la voix",
  highlighting: "Surligner le mot prononcé",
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
          <StatusIcon ok={capabilities[key]} />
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
