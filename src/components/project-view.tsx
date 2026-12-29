import { useEffect, useState } from "react";
import { FileVideo, LoaderCircle } from "lucide-react";

import { ClipsCard } from "@/components/clips-card";
import { DestinationCard } from "@/components/destination-card";
import { ErrorAlert } from "@/components/error-alert";
import { PlayerCard } from "@/components/player-card";
import { SourceCard } from "@/components/source-card";
import { DownloadProgress, UrlImport } from "@/components/url-import";
import { SubtitlesCard } from "@/components/subtitles-card";
import { Button } from "@/components/ui/button";
import type { Analyses } from "@/hooks/use-analyses";
import { useCorrection } from "@/hooks/use-correction";
import { useFraming } from "@/hooks/use-framing";
import { useFramingPreview } from "@/hooks/use-framing-preview";
import type { Generation } from "@/hooks/use-generation";
import { usePlayer } from "@/hooks/use-player";
import type { useProject } from "@/hooks/use-project";
import { chooseVideo } from "@/lib/dialogs";
import type { Capabilities, Project, ProjectCheck } from "@/lib/engine";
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
  replace,
  setError,
  generation,
  analyses,
  projectCheck,
  recheck,
  capabilities,
  dragging,
}: ReturnType<typeof useProject> & {
  generation: Generation;
  analyses: Analyses;
  projectCheck: ProjectCheck;
  recheck: () => void;
  /** `null` until the dependencies are checked. */
  capabilities: Capabilities | null;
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
  return (
    <>
      {error && <ErrorAlert error={error} />}

      {project && (
        <Workspace
          key={project.id}
          project={project}
          activity={activity}
          change={change}
          replace={replace}
          projectCheck={projectCheck}
          recheck={recheck}
          setError={setError}
          generation={generation}
          analyses={analyses}
          capabilities={capabilities}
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
            disabled={activity !== null}
            onClick={() => void choose()}
          >
            Choisir une vidéo…
          </Button>
          <UrlImport disabled={activity !== null} submit={createFromUrl} />
        </div>
      </div>
    </>
  );
}

function Workspace({
  project,
  activity,
  change,
  replace,
  setError,
  projectCheck,
  recheck,
  generation,
  analyses,
  capabilities,
}: {
  project: Project;
  projectCheck: ProjectCheck;
  recheck: () => void;
  generation: Generation;
  analyses: Analyses;
  capabilities: Capabilities | null;
} & Pick<
  ReturnType<typeof useProject>,
  "activity" | "change" | "replace" | "setError"
>) {
  const { sourceFound } = projectCheck;
  const player = usePlayer(project.source, sourceFound);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  // The first clip takes the place of a selected one that was removed.
  const selectedClip =
    project.clips.find(({ id }) => id === selectedId) ??
    project.clips[0] ??
    null;
  const framing = useFraming(project, selectedClip, change);
  const preview = useFramingPreview(
    project,
    selectedClip,
    projectCheck,
    generation,
    analyses,
  );
  const correction = useCorrection(
    project,
    selectedClip,
    preview,
    player,
    change,
  );

  // The file may be the reason, for instance when its disk was disconnected.
  const unplayable = player.status === "unplayable";
  useEffect(() => {
    if (unplayable) recheck();
  }, [unplayable, recheck]);

  return (
    <>
      <SourceCard
        project={project}
        found={sourceFound}
        activity={activity}
        replace={replace}
        setError={setError}
      />
      <DestinationCard project={project} change={change} setError={setError} />
      <SubtitlesCard
        project={project}
        change={change}
        capabilities={capabilities}
      />
      <div className="grid items-start gap-6 lg:grid-cols-2">
        {/* Stays in view while the limits of the clips are adjusted. */}
        <div className="min-w-0 lg:sticky lg:top-0">
          <PlayerCard
            source={project.source}
            found={sourceFound}
            player={player}
            framing={framing}
            preview={preview}
            correction={correction}
          />
        </div>
        <div className="min-w-0">
          <ClipsCard
            project={project}
            projectCheck={projectCheck}
            change={change}
            setError={setError}
            player={player}
            generation={generation}
            framedClipId={selectedClip?.id}
            onFrame={setSelectedId}
          />
        </div>
      </div>
    </>
  );
}
