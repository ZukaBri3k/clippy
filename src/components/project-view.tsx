import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { FileVideo, LoaderCircle } from "lucide-react";

import { ClipsCard } from "@/components/clips-card";
import { DestinationCard } from "@/components/destination-card";
import { ErrorAlert } from "@/components/error-alert";
import { PassageEditor } from "@/components/framing-preview";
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
import type { Capabilities, Clip, Project, ProjectCheck } from "@/lib/engine";
import { canMoveZone } from "@/lib/framing";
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

  /** The clip whose passages are edited, in place of the list of clips. */
  const [editedId, setEditedId] = useState<string | null>(null);
  // Only an automatic framing has passages: the list comes back in manual.
  const edited =
    selectedClip?.id === editedId &&
    selectedClip?.framing.mode === "automatic" &&
    canMoveZone(project.source)
      ? selectedClip
      : null;
  const editing = edited !== null;
  // It does not open again by itself, once the clip is automatic or selected again.
  if (editedId !== null && !editing) setEditedId(null);

  /** Holds the player and what is next to it. */
  const columns = useRef<HTMLDivElement>(null);
  /** How far the page was scrolled when the editor was opened. */
  const listScroll = useRef<number | null>(null);

  function editPassages(clip: Clip) {
    // Now: the page is already shorter, thus scrolled back, when the effect runs.
    listScroll.current = columns.current?.closest("main")?.scrollTop ?? 0;
    setSelectedId(clip.id);
    setEditedId(clip.id);
    const position = player.controls.position();
    // Shows the first passage, unless one is already on screen.
    if (player.playable && (position < clip.start || position > clip.end)) {
      player.controls.goTo(clip.start);
    }
  }

  function closeEditor() {
    correction.stopPicking();
    setEditedId(null);
  }

  // The editor is much shorter than the list, which comes back where it was.
  useLayoutEffect(() => {
    const page = columns.current?.closest("main");
    if (!page) return;
    if (editing) {
      columns.current?.scrollIntoView({ block: "start" });
    } else if (listScroll.current !== null) {
      page.scrollTop = listScroll.current;
      listScroll.current = null;
    }
  }, [editing]);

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
      <div
        ref={columns}
        className={cn(
          "grid items-start gap-6 lg:grid-cols-2",
          // Side by side whatever the width of the window is.
          editing && "grid-cols-2",
        )}
      >
        {/* Stays in view while the limits of the clips are adjusted. */}
        <div className="min-w-0 lg:sticky lg:top-0">
          <PlayerCard
            source={project.source}
            found={sourceFound}
            player={player}
            framing={framing}
            preview={preview}
            correction={correction}
            editing={editing}
            onEdit={() => {
              if (selectedClip) editPassages(selectedClip);
            }}
          />
        </div>
        {edited && (
          <div className="min-w-0 lg:sticky lg:top-0">
            <PassageEditor
              source={project.source}
              clip={edited}
              preview={preview}
              player={player}
              correction={correction}
              onClose={closeEditor}
            />
          </div>
        )}
        {/* Only hidden: what is being entered is still there afterwards. */}
        <div className={cn("min-w-0", editing && "hidden")}>
          <ClipsCard
            project={project}
            projectCheck={projectCheck}
            change={change}
            setError={setError}
            player={player}
            generation={generation}
            framedClipId={selectedClip?.id}
            onFrame={setSelectedId}
            onEditPassages={editPassages}
          />
        </div>
      </div>
    </>
  );
}
