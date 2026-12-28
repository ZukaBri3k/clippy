import { useState } from "react";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { CircleAlert, CircleCheck, Clock, TriangleAlert } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import type { Clip, Export, Job } from "@/lib/engine";
import {
  describeGenerationError,
  describeProgress,
} from "@/lib/generation-texts";

/** What happened to the last generation of a clip. `clip` is its current definition. */
export function GenerationStatus({ job, clip }: { job: Job; clip: Clip }) {
  const { state } = job;
  const changed =
    job.clip.title !== clip.title ||
    job.clip.start !== clip.start ||
    job.clip.end !== clip.end;
  return (
    <div className="flex flex-col gap-1">
      <State state={state} />
      {changed && state.status !== "failed" && (
        <p className="flex items-start gap-2 text-sm text-amber-700 dark:text-amber-500">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" />
          {state.status === "finished"
            ? "Le clip a été modifié depuis : cet export ne correspond plus à sa définition actuelle."
            : "Le clip a été modifié depuis le lancement : l'export suivra l'ancienne définition."}
        </p>
      )}
    </div>
  );
}

function State({ state }: { state: Job["state"] }) {
  switch (state.status) {
    case "waiting":
      return (
        <p className="flex items-center gap-2 text-sm text-muted-foreground">
          <Clock className="size-4 shrink-0" />
          En attente
        </p>
      );
    case "running": {
      const { progress } = state;
      return (
        <div className="flex items-center gap-3 text-sm text-muted-foreground">
          <span className="w-28 tabular-nums">{describeProgress(progress)}</span>
          <progress
            className="h-1.5 flex-1 accent-primary"
            aria-label="Progression du rendu"
            // Without a value, the bar shows that the duration of the step is unknown.
            value={progress.step === "rendering" ? progress.ratio : undefined}
          />
        </div>
      );
    }
    case "failed": {
      const error = describeGenerationError(state.error);
      return (
        <Alert variant="destructive">
          <CircleAlert />
          <AlertTitle>{error.title}</AlertTitle>
          <AlertDescription className="min-w-0 break-words">
            {error.text}
            <details className="mt-1 w-full">
              <summary className="cursor-pointer">Journal technique</summary>
              <pre className="mt-1 max-h-60 overflow-auto rounded-md border p-2 font-mono text-xs break-words whitespace-pre-wrap select-text">
                {state.log}
              </pre>
            </details>
          </AlertDescription>
        </Alert>
      );
    }
    case "finished":
      return <FinishedExport result={state.export} />;
  }
}

function FinishedExport({ result }: { result: Export }) {
  const [failed, setFailed] = useState(false);
  const name = result.path.split("/").pop();

  async function run(action: (path: string) => Promise<void>) {
    try {
      await action(result.path);
      setFailed(false);
    } catch {
      setFailed(true);
    }
  }

  return (
    <div className="flex flex-col gap-1 text-sm" role="status">
      <div className="flex flex-wrap items-center gap-2">
        <CircleCheck className="size-4 shrink-0 text-green-600" />
        <span className="min-w-40 flex-1 break-all">Terminé : {name}</span>
        <Button variant="outline" size="sm" onClick={() => void run(openPath)}>
          Ouvrir
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={() => void run(revealItemInDir)}
        >
          Afficher dans le Finder
        </Button>
      </div>
      {result.renamedFrom && (
        <p className="text-muted-foreground">
          « {result.renamedFrom} » existait déjà et a été conservé. Ce clip est
          enregistré sous « {name} ».
        </p>
      )}
      {failed && (
        <p className="text-destructive">
          Ce fichier ne peut pas être ouvert. Il a peut-être été déplacé ou
          supprimé.
        </p>
      )}
    </div>
  );
}
