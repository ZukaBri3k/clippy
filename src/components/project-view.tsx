import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { ClipsCard } from "@/components/clips-card";
import { ErrorAlert } from "@/components/error-alert";
import { PassageEditor } from "@/components/passage-editor";
import { PlayerCard } from "@/components/player-card";
import { ProjectSettings } from "@/components/project-settings";
import type { Analyses } from "@/hooks/use-analyses";
import { useChanges } from "@/hooks/use-changes";
import { useCorrection } from "@/hooks/use-correction";
import { useFraming } from "@/hooks/use-framing";
import { useFramingPreview } from "@/hooks/use-framing-preview";
import { useGaming } from "@/hooks/use-gaming";
import type { Generation } from "@/hooks/use-generation";
import { usePlayer } from "@/hooks/use-player";
import type { useProject } from "@/hooks/use-project";
import type { Capabilities, Clip, Project, ProjectCheck } from "@/lib/engine";
import { canMoveZone } from "@/lib/framing";
import type { ErrorText } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

export function ProjectView({
  project,
  error,
  ...workspace
}: { error: ErrorText | null } & Parameters<typeof Workspace>[0]) {
  return (
    <>
      {error && <ErrorAlert error={error} />}
      <Workspace key={project.id} project={project} {...workspace} />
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
  /** `null` until the dependencies are checked. */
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

  const changes = useChanges(
    project,
    selectedClip,
    preview,
    player,
    change,
    correction.save,
  );

  const gaming = useGaming(project, selectedClip, preview, change);

  /** The clip whose passages are edited. The player takes the place of the list of clips. */
  const [editedId, setEditedId] = useState<string | null>(null);
  // Only an automatic framing has passages: the list comes back in manual.
  const edited =
    selectedClip?.id === editedId &&
    selectedClip?.framing.mode === "automatic" &&
    canMoveZone(project.source)
      ? selectedClip
      : null;
  const editing = edited !== null;
  /** The settings of the passage on screen are open, next to the player. */
  const [passageOpen, setPassageOpen] = useState(false);
  const openPassage =
    edited && preview.result && passageOpen
      ? { clip: edited, preview: preview.result }
      : null;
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
    setPassageOpen(false);
    const position = player.controls.position();
    // Shows the first passage, unless one is already on screen.
    if (player.playable && (position < clip.start || position > clip.end)) {
      player.controls.goTo(clip.start);
    }
  }

  function closePassage() {
    correction.stopPicking();
    setPassageOpen(false);
  }

  function closeEditor() {
    closePassage();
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
      <ProjectSettings
        project={project}
        found={sourceFound}
        activity={activity}
        change={change}
        replace={replace}
        capabilities={capabilities}
        setError={setError}
      />
      <div
        ref={columns}
        className={cn(
          "grid items-start gap-6",
          !editing && "lg:grid-cols-2",
          // Side by side whatever the width of the window is.
          openPassage && "grid-cols-[minmax(0,1fr)_minmax(16rem,20rem)]",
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
            changes={changes}
            gaming={gaming}
            editing={editing}
            onEdit={() => {
              if (selectedClip) editPassages(selectedClip);
            }}
            onOpenPassage={() => setPassageOpen(true)}
            onFinish={closeEditor}
          />
        </div>
        {openPassage && (
          <div className="min-w-0 lg:sticky lg:top-0">
            <PassageEditor
              {...openPassage}
              source={project.source}
              player={player}
              correction={correction}
              gaming={gaming}
              onClose={closePassage}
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
