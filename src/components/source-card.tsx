import { openUrl } from "@tauri-apps/plugin-opener";
import { TriangleAlert } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { Source } from "@/lib/engine";
import { formatDuration, formatFrameRate } from "@/lib/project-texts";

export function SourceCard({
  source,
  reference,
}: {
  source: Source;
  /** The YouTube link the video comes from. */
  reference: string | null;
}) {
  const characteristics = [
    ["Durée", formatDuration(source.duration)],
    ["Résolution", `${source.width} × ${source.height}`],
    ["Cadence", formatFrameRate(source.frameRate)],
    ["Audio", source.hasAudio ? "Présent" : "Absent"],
  ];

  return (
    <Card>
      <CardHeader>
        <CardTitle className="break-all">
          {source.path.split("/").pop()}
        </CardTitle>
        <CardDescription className="font-mono text-xs break-all">
          {source.path}
        </CardDescription>
        {reference && (
          <CardDescription className="text-xs">
            Référence YouTube :{" "}
            <button
              type="button"
              className="break-all underline underline-offset-2"
              onClick={() => void openUrl(reference)}
            >
              {reference}
            </button>
          </CardDescription>
        )}
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        <dl className="grid grid-cols-4 gap-4">
          {characteristics.map(([label, value]) => (
            <div key={label}>
              <dt className="text-xs text-muted-foreground">{label}</dt>
              <dd className="text-base font-medium">{value}</dd>
            </div>
          ))}
        </dl>
        {!source.hasAudio && (
          <Alert>
            <TriangleAlert />
            <AlertTitle>Cette vidéo n'a pas de son</AlertTitle>
            <AlertDescription>
              La transcription est indisponible et les clips seront silencieux.
            </AlertDescription>
          </Alert>
        )}
        {source.hdr && (
          <Alert>
            <TriangleAlert />
            <AlertTitle>Cette vidéo est en HDR</AlertTitle>
            <AlertDescription>
              Les couleurs des clips pourront différer de celles de l'original.
            </AlertDescription>
          </Alert>
        )}
      </CardContent>
    </Card>
  );
}
