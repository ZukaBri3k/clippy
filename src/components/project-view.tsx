import { FileVideo, LoaderCircle } from "lucide-react";

import { ClipsCard } from "@/components/clips-card";
import { DestinationCard } from "@/components/destination-card";
import { ErrorAlert } from "@/components/error-alert";
import { PlayerCard } from "@/components/player-card";
import { SourceCard } from "@/components/source-card";
import { DownloadProgress, UrlImport } from "@/components/url-import";
import { Button } from "@/components/ui/button";
import type { useGeneration } from "@/hooks/use-generation";
import { usePlayer } from "@/hooks/use-player";
import type { useProject } from "@/hooks/use-project";
import { chooseVideo } from "@/lib/dialogs";
import type { Project, ProjectCheck } from "@/lib/engine";
import { describeProjectError } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

export function ProjectView({
  project,
  error,
  activity,
  progress,
  create,
  createFromUrl,
  cancel,
  change,
  setError,
  generation,
  check,
  dragging,
}: ReturnType<typeof useProject> & {
  generation: ReturnType<typeof useGeneration>;
  check: ProjectCheck | null;
  /** A file is held over the window. */
  dragging: boolean;
}) {
  async function choose() {
    try {
      const path = await chooseVideo("Choisir une vidéo");
      if (path) await create(path);
    } catch (reason) {
      setError(describeProjectError(reason));
    }
  }

  if (activity === "restoring") {
    return <p className="text-muted-foreground">Ouverture du projet…</p>;
  }

  const creating = activity === "creating";
  const sourceFound = check?.sourceFound ?? true;
  return (
    <>
      {error && <ErrorAlert error={error} />}

      {project && (
        <Workspace
          // The player starts again when its file changes or comes back.
          key={JSON.stringify([project.id, project.source, sourceFound])}
          project={project}
          sourceFound={sourceFound}
          invalidClips={check?.invalidClips ?? []}
          change={change}
          setError={setError}
          generation={generation}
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
  sourceFound,
  invalidClips,
  change,
  setError,
  generation,
}: {
  project: Project;
  sourceFound: boolean;
  invalidClips: ProjectCheck["invalidClips"];
  generation: ReturnType<typeof useGeneration>;
} & Pick<ReturnType<typeof useProject>, "change" | "setError">) {
  const player = usePlayer(project.source);
  return (
    <>
      <SourceCard
        project={project}
        found={sourceFound}
        change={change}
        setError={setError}
      />
      <DestinationCard project={project} change={change} setError={setError} />
      <div className="grid items-start gap-6 lg:grid-cols-2">
        {/* Stays in view while the limits of the clips are adjusted. */}
        <div className="min-w-0 lg:sticky lg:top-0">
          <PlayerCard
            source={project.source}
            found={sourceFound}
            player={player}
          />
        </div>
        <div className="min-w-0">
          <ClipsCard
            project={project}
            sourceFound={sourceFound}
            invalidClips={invalidClips}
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
