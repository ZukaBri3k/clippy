import { useState } from "react";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { CircleAlert, CircleCheck } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import type { GenerationState } from "@/hooks/use-generation";
import type { Export } from "@/lib/engine";
import { describeProgress } from "@/lib/generation-texts";
import { fileName } from "@/lib/project-texts";

/** What happened to the last generation of a clip. */
export function GenerationStatus({ state }: { state: GenerationState }) {
  switch (state.status) {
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
    case "failed":
      return (
        <Alert variant="destructive">
          <CircleAlert />
          <AlertTitle>{state.error.title}</AlertTitle>
          <AlertDescription className="break-words whitespace-pre-line">
            {state.error.text}
          </AlertDescription>
        </Alert>
      );
    case "done":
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
