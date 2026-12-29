import { useState, type ReactNode } from "react";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import {
  Ban,
  CircleAlert,
  CircleCheck,
  Clock,
  TriangleAlert,
} from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { isActive, isSameDefinition } from "@/hooks/use-generation";
import type { Clip, Export, Job, Progress, Project } from "@/lib/engine";
import {
  describeGenerationError,
  describeProgress,
} from "@/lib/generation-texts";
import { fileName, type ErrorText } from "@/lib/project-texts";

/** What happened to the last generation of a clip. `clip` is its current definition,
 * absent when it was removed from the project. */
export function GenerationStatus({
  job,
  clip,
  project,
}: { job: Job } & (
  { clip: Clip; project: Project } | { clip?: undefined; project?: undefined }
)) {
  const { state } = job;
  const changed =
    clip !== undefined &&
    (state.status === "finished" || isActive(job)) &&
    !isSameDefinition(job, clip, project);
  return (
    <div className="flex flex-col gap-1">
      <JobStatus state={state} />
      {changed && (
        <p className="flex items-start gap-2 text-sm text-amber-700 dark:text-amber-500">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" />
          {state.status === "finished"
            ? "Le clip ou les réglages ont changé depuis : cet export ne leur correspond plus."
            : "Le clip ou les réglages ont changé depuis le lancement : l'export suivra les anciens réglages."}
        </p>
      )}
    </div>
  );
}

/** How far a step is, with an optional button at its end. */
export function StepProgress({
  progress,
  children,
}: {
  progress: Progress;
  children?: ReactNode;
}) {
  return (
    <div className="flex items-center gap-3 text-sm text-muted-foreground">
      <span className="w-28 tabular-nums">{describeProgress(progress)}</span>
      <progress
        className="h-1.5 flex-1 accent-primary"
        aria-label="Progression de l'étape"
        // Without a value, the bar shows that the duration of the step is unknown.
        value={"ratio" in progress ? progress.ratio : undefined}
      />
      {children}
    </div>
  );
}

/** `log` holds the technical details, if any. */
export function FailureAlert({
  error,
  log,
}: {
  error: ErrorText;
  log: string | null;
}) {
  return (
    <Alert variant="destructive">
      <CircleAlert />
      <AlertTitle>{error.title}</AlertTitle>
      <AlertDescription className="min-w-0 break-words">
        {error.text}
        {log && (
          <details className="mt-1 w-full">
            <summary className="cursor-pointer">Journal technique</summary>
            <pre className="mt-1 max-h-60 overflow-auto rounded-md border p-2 font-mono text-xs break-words whitespace-pre-wrap select-text">
              {log}
            </pre>
          </details>
        )}
      </AlertDescription>
    </Alert>
  );
}

function JobStatus({ state }: { state: Job["state"] }) {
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
        <StepProgress progress={progress} />
      );
    }
    case "failed": {
      const error = describeGenerationError(state.error);
      return <FailureAlert error={error} log={state.log} />;
    }
    case "cancelled":
      return (
        <p className="flex items-center gap-2 text-sm text-muted-foreground">
          <Ban className="size-4 shrink-0" />
          Annulé
        </p>
      );
    case "finished":
      return <FinishedExport result={state.export} />;
  }
}

function FinishedExport({ result }: { result: Export }) {
  const [failed, setFailed] = useState(false);
  const name = fileName(result.path);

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
          title="Afficher dans le Finder"
          aria-label="Afficher dans le Finder"
          onClick={() => void run(revealItemInDir)}
        >
          Finder
        </Button>
      </div>
      {result.renamedFrom && (
        <p className="text-muted-foreground">
          « {result.renamedFrom} » existait déjà et a été conservé. Ce clip est
          enregistré sous « {name} ».
        </p>
      )}
      {result.withoutSpeech && (
        <p className="flex items-start gap-2 text-muted-foreground">
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-amber-600" />
          Aucune parole n'a été reconnue : ce clip est enregistré sans
          sous-titres.
        </p>
      )}
      {result.approximateSubtitles && (
        <p className="flex items-start gap-2 text-muted-foreground">
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-amber-600" />
          Les sous-titres viennent du transcript collé, précis à la seconde :
          ils peuvent être décalés par rapport à la voix.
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
