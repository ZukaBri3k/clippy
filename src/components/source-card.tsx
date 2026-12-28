import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { CircleAlert, LoaderCircle, TriangleAlert } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { useProject } from "@/hooks/use-project";
import { chooseVideo } from "@/lib/dialogs";
import { replaceSource, type Project } from "@/lib/engine";
import {
  describeProjectError,
  formatDuration,
  formatFrameRate,
} from "@/lib/project-texts";

export function SourceCard({
  project,
  found,
  change,
  setError,
}: {
  project: Project;
  found: boolean;
} & Pick<ReturnType<typeof useProject>, "change" | "setError">) {
  const { source, reference } = project;
  const [replacing, setReplacing] = useState(false);

  async function replace() {
    try {
      const path = await chooseVideo(
        found ? "Remplacer la vidéo" : "Retrouver la vidéo",
      );
      if (!path) return;
      setReplacing(true);
      await change(() => replaceSource(project.id, path));
    } catch (reason) {
      setError(describeProjectError(reason));
    } finally {
      setReplacing(false);
    }
  }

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
        <CardAction>
          <Button
            variant={found ? "outline" : "default"}
            size="sm"
            disabled={replacing}
            onClick={() => void replace()}
          >
            {replacing && <LoaderCircle className="animate-spin" />}
            {replacing
              ? "Analyse…"
              : found
                ? "Remplacer…"
                : "Retrouver la vidéo…"}
          </Button>
        </CardAction>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        {!found && (
          <Alert variant="destructive">
            <CircleAlert />
            <AlertTitle>La vidéo source est introuvable</AlertTitle>
            <AlertDescription>
              Elle a été déplacée, renommée ou supprimée, ou son disque n'est
              pas branché. Indiquez où elle se trouve, ou choisissez un autre
              fichier : vos clips sont conservés. En attendant, aucun clip ne
              peut être généré.
            </AlertDescription>
          </Alert>
        )}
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
