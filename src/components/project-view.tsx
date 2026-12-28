import { open } from "@tauri-apps/plugin-dialog";
import { CircleAlert, FileVideo, LoaderCircle } from "lucide-react";

import { ClipsCard } from "@/components/clips-card";
import { DestinationCard } from "@/components/destination-card";
import { PlayerCard } from "@/components/player-card";
import { SourceCard } from "@/components/source-card";
import {
  DownloadProgress,
  PendingReference,
  UrlImport,
} from "@/components/url-import";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import type { useGeneration } from "@/hooks/use-generation";
import { usePlayer } from "@/hooks/use-player";
import type { useProject } from "@/hooks/use-project";
import type { Project } from "@/lib/engine";
import { describeProjectError } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

export function ProjectView({
  project,
  error,
  activity,
  progress,
  pendingReference,
  create,
  createFromUrl,
  cancel,
  attachReference,
  forgetReference,
  change,
  setError,
  generation,
  dragging,
}: ReturnType<typeof useProject> & {
  generation: ReturnType<typeof useGeneration>;
  /** A file is held over the window. */
  dragging: boolean;
}) {
  async function choose() {
    try {
      const path = await open({
        title: "Choisir une vidéo",
        multiple: false,
        directory: false,
        filters: [
          { name: "Vidéos", extensions: ["mp4", "m4v", "mov", "mkv", "webm"] },
        ],
      });
      if (path) await create(path);
    } catch (reason) {
      setError(describeProjectError(reason));
    }
  }

  if (activity === "restoring") {
    return <p className="text-muted-foreground">Ouverture du projet…</p>;
  }

  const creating = activity === "creating";
  return (
    <>
      {error && (
        <Alert variant="destructive">
          <CircleAlert />
          <AlertTitle>{error.title}</AlertTitle>
          <AlertDescription className="break-words">
            {error.text}
          </AlertDescription>
        </Alert>
      )}

      {project && (
        <Workspace
          key={project.id}
          project={project}
          change={change}
          setError={setError}
          generation={generation}
        />
      )}

      {pendingReference !== null && (
        <PendingReference
          link={pendingReference}
          disabled={creating}
          attach={project ? () => void attachReference(project.id) : undefined}
          forget={forgetReference}
        />
      )}

      <div
        className={cn(
          "flex flex-col items-center gap-3 rounded-xl border-2 border-dashed p-6 text-center text-sm transition-colors",
          !project && "py-20",
          dragging && "border-primary bg-primary/5",
        )}
      >
        {creating ? (
          <LoaderCircle className="size-8 animate-spin text-muted-foreground" />
        ) : (
          <FileVideo className="size-8 text-muted-foreground" />
        )}
        <div>
          <p className="font-medium">
            {progress?.step === "downloading"
              ? "Téléchargement de la vidéo…"
              : creating
                ? "Analyse de la vidéo…"
                : project
                  ? "Déposez une autre vidéo pour créer un nouveau projet"
                  : "Déposez une vidéo MP4 pour créer un projet"}
          </p>
          {!progress && (
            <p className="text-muted-foreground">
              Le fichier reste à son emplacement : il n'est ni copié ni modifié.
            </p>
          )}
        </div>
        {progress && (
          <>
            <DownloadProgress progress={progress} />
            <Button variant="outline" onClick={cancel}>
              Annuler l'import
            </Button>
          </>
        )}
        {/* Only hidden during an import: the address is still there if it fails. */}
        <div className={progress ? "hidden" : "contents"}>
          <Button
            variant={project ? "outline" : "default"}
            disabled={creating}
            onClick={() => void choose()}
          >
            Choisir une vidéo…
          </Button>
          <UrlImport disabled={creating} submit={createFromUrl} />
        </div>
      </div>
    </>
  );
}

function Workspace({
  project,
  change,
  setError,
  generation,
}: {
  project: Project;
  generation: ReturnType<typeof useGeneration>;
} & Pick<ReturnType<typeof useProject>, "change" | "setError">) {
  const player = usePlayer(project.source);
  return (
    <>
      <SourceCard source={project.source} reference={project.reference} />
      <DestinationCard project={project} change={change} setError={setError} />
      <div className="grid items-start gap-6 lg:grid-cols-2">
        {/* Stays in view while the limits of the clips are adjusted. */}
        <div className="min-w-0 lg:sticky lg:top-0">
          <PlayerCard source={project.source} player={player} />
        </div>
        <div className="min-w-0">
          <ClipsCard
            project={project}
            change={change}
            setError={setError}
            player={player}
            generation={generation}
          />
        </div>
      </div>
    </>
  );
}
