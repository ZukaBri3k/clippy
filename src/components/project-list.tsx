import { useEffect, useState } from "react";
import { FileVideo, Pencil, Plus, Trash2 } from "lucide-react";
import { convertFileSrc } from "@tauri-apps/api/core";

import { ErrorAlert } from "@/components/error-alert";
import { ImportStatus } from "@/components/new-project-dialog";
import {
  DeleteProjectDialog,
  RenameProjectDialog,
} from "@/components/project-dialogs";
import { Button } from "@/components/ui/button";
import type { useProject } from "@/hooks/use-project";
import {
  listProjects,
  type ProjectList as List,
  type ProjectSummary,
} from "@/lib/engine";
import {
  describeProjectError,
  formatDay,
  formatDuration,
  projectName,
  type ErrorText,
} from "@/lib/project-texts";

/** The home page: every existing project. */
export function ProjectList({
  project,
  error,
  activity,
  progress,
  cancel,
  openExisting,
  rename,
  remove,
  creating,
  onNew,
  onOpened,
}: Pick<
  ReturnType<typeof useProject>,
  | "project"
  | "error"
  | "activity"
  | "progress"
  | "cancel"
  | "openExisting"
  | "rename"
  | "remove"
> & {
  /** The dialog that creates a project is open, and shows its progress and its errors. */
  creating: boolean;
  onNew: () => void;
  onOpened: () => void;
}) {
  const [list, setList] = useState<List | null>(null);
  const [listError, setListError] = useState<ErrorText | null>(null);
  const [changes, setChanges] = useState(0);
  const [dialog, setDialog] = useState<{
    kind: "rename" | "delete";
    project: ProjectSummary;
  } | null>(null);

  // Read again when a project is created, renamed or deleted.
  useEffect(() => {
    listProjects().then(
      (list) => {
        setList(list);
        setListError(null);
      },
      (reason) => setListError(describeProjectError(reason)),
    );
  }, [project, changes]);

  const closeDialog = () => setDialog(null);
  const onChanged = () => {
    closeDialog();
    setChanges((count) => count + 1);
  };

  return (
    <>
      <div className="flex items-center justify-between gap-3">
        <h2 className="font-heading text-2xl font-semibold">Mes projets</h2>
        <Button size="lg" onClick={onNew}>
          <Plus />
          Nouveau projet
        </Button>
      </div>
      {error && !creating && <ErrorAlert error={error} />}
      {listError && <ErrorAlert error={listError} />}
      {activity === "creating" && !creating && (
        <div className="rounded-xl bg-card p-4 ring-1 ring-foreground/10">
          <ImportStatus progress={progress} cancel={cancel} />
        </div>
      )}
      {list?.projects.length === 0 && activity !== "creating" && (
        <button
          type="button"
          className="flex cursor-pointer flex-col items-center gap-3 rounded-xl border-2 border-dashed py-24 text-muted-foreground transition-colors hover:border-primary/40 hover:text-foreground"
          onClick={onNew}
        >
          <FileVideo className="size-10" />
          Déposez une vidéo pour créer votre premier projet
        </button>
      )}
      {list && list.projects.length > 0 && (
        <ul className="grid grid-cols-2 gap-5 lg:grid-cols-3">
          {list.projects.map((summary) => {
            const isOpen = summary.id === project?.id;
            return (
              <ProjectTile
                key={summary.id}
                summary={summary}
                // The open project can be shown again, whatever is in progress.
                disabled={!isOpen && activity !== null}
                locked={activity !== null}
                onOpen={async () => {
                  if (isOpen || (await openExisting(summary.id))) onOpened();
                }}
                onRename={() => setDialog({ kind: "rename", project: summary })}
                onDelete={() => setDialog({ kind: "delete", project: summary })}
              />
            );
          })}
        </ul>
      )}
      {list?.unreadable.map((reason, index) => (
        <ErrorAlert key={index} error={describeProjectError(reason)} />
      ))}
      {dialog?.kind === "rename" && (
        <RenameProjectDialog
          project={dialog.project}
          rename={rename}
          onRenamed={onChanged}
          onClose={closeDialog}
        />
      )}
      {dialog?.kind === "delete" && (
        <DeleteProjectDialog
          project={dialog.project}
          remove={remove}
          onDeleted={onChanged}
          onClose={closeDialog}
        />
      )}
    </>
  );
}

function ProjectTile({
  summary,
  disabled,
  locked,
  onOpen,
  onRename,
  onDelete,
}: {
  summary: ProjectSummary;
  disabled: boolean;
  /** Something is in progress: the project cannot be changed. */
  locked: boolean;
  onOpen: () => void;
  onRename: () => void;
  onDelete: () => void;
}) {
  const { clipCount, modified } = summary;
  const name = projectName(summary.title, summary.source);
  return (
    <li className="group relative flex flex-col overflow-hidden rounded-xl bg-card ring-1 ring-foreground/10 transition-shadow focus-within:ring-ring hover:shadow-md hover:ring-foreground/25">
      <Thumbnail {...summary} />
      <div className="flex items-start gap-1 py-3 pr-2 pl-4">
        <div className="min-w-0 flex-1">
          <button
            type="button"
            // Its area covers the whole card, under the other buttons.
            className="line-clamp-2 cursor-pointer text-left font-medium break-words outline-none after:absolute after:inset-0 disabled:cursor-default"
            title={name}
            disabled={disabled}
            onClick={onOpen}
          >
            {name}
          </button>
          <p className="mt-0.5 text-sm text-muted-foreground">
            {clipCount === 0
              ? "Aucun clip"
              : `${clipCount} clip${clipCount > 1 ? "s" : ""}`}{" "}
            · {formatDay(modified)}
          </p>
        </div>
        <div className="relative flex">
          <Button
            variant="ghost"
            size="icon-sm"
            title="Renommer"
            aria-label={`Renommer « ${name} »`}
            disabled={locked}
            onClick={onRename}
          >
            <Pencil />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            title="Supprimer"
            aria-label={`Supprimer « ${name} »`}
            disabled={locked}
            onClick={onDelete}
          >
            <Trash2 />
          </Button>
        </div>
      </div>
    </li>
  );
}

/** An image of the video, unless it was moved or cannot be decoded. */
function Thumbnail({ source, duration }: ProjectSummary) {
  const [failed, setFailed] = useState(false);
  return (
    <div className="relative flex aspect-video items-center justify-center bg-muted">
      {failed ? (
        <FileVideo className="size-8 text-muted-foreground" />
      ) : (
        <video
          // The first image is often black.
          src={`${convertFileSrc(source)}#t=${duration / 10}`}
          className="size-full object-cover"
          preload="metadata"
          muted
          playsInline
          tabIndex={-1}
          aria-hidden
          onError={() => setFailed(true)}
        />
      )}
      <span className="absolute right-2 bottom-2 rounded bg-black/70 px-1.5 py-0.5 text-xs text-white tabular-nums">
        {formatDuration(duration)}
      </span>
    </div>
  );
}
