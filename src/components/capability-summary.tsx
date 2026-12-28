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
              {describe(key, capabilities)}
            </span>
          </span>
        </li>
      ))}
    </ul>
  );
}

function describe(key: keyof Capabilities, capabilities: Capabilities) {
  if (capabilities[key]) return "Possible";
  // Nothing is missing: only the model has to be replaced.
  if (key === "highlighting" && capabilities.transcription) {
    return "Impossible avec ce modèle Whisper. Choisissez-en un autre, par exemple ggml-large-v3-turbo-q5_0.bin.";
  }
  return "Impossible pour l'instant";
}
