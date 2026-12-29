import { useState, type FormEvent } from "react";
import { FileVideo, LoaderCircle } from "lucide-react";

import { ErrorAlert } from "@/components/error-alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import type { useProject } from "@/hooks/use-project";
import { chooseVideo } from "@/lib/dialogs";
import type { ImportProgress } from "@/lib/engine";
import { describeProjectError, formatSize } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

type ProjectState = ReturnType<typeof useProject>;

/** Creates a project from a file or an address. It can be closed during an import, which goes
 * on. */
export function NewProjectDialog({
  open,
  onOpenChange,
  dragging,
  onCreated,
  error,
  activity,
  progress,
  create,
  createFromUrl,
  cancel,
  setError,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** A file is held over the window. */
  dragging: boolean;
  onCreated: () => void;
} & Pick<
  ProjectState,
  | "error"
  | "activity"
  | "progress"
  | "create"
  | "createFromUrl"
  | "cancel"
  | "setError"
>) {
  // Kept when the dialog is closed: the address is still there if the import fails.
  const [address, setAddress] = useState("");

  async function choose() {
    try {
      const path = await chooseVideo("Choisir une vidéo");
      if (path && (await create(path))) onCreated();
    } catch (reason) {
      setError(describeProjectError(reason));
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (await createFromUrl(address)) {
      setAddress("");
      onCreated();
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogTitle>Nouveau projet</DialogTitle>
        {error && <ErrorAlert error={error} />}
        {activity === "creating" ? (
          <>
            <DialogDescription>
              Vous pouvez fermer cette fenêtre : l'import continue.
            </DialogDescription>
            <ImportStatus progress={progress} cancel={cancel} />
          </>
        ) : (
          <>
            <div
              className={cn(
                "flex flex-col items-center gap-3 rounded-xl border-2 border-dashed px-6 py-10 transition-colors",
                dragging && "border-primary bg-primary/5",
              )}
            >
              <FileVideo className="size-8 text-muted-foreground" />
              <DialogDescription>Déposez une vidéo ici</DialogDescription>
              <Button disabled={activity !== null} onClick={() => void choose()}>
                Choisir une vidéo…
              </Button>
            </div>
            <form
              className="flex gap-2"
              onSubmit={(event) => void submit(event)}
            >
              <Input
                value={address}
                aria-label="Lien YouTube ou adresse d'un fichier vidéo"
                placeholder="Ou collez un lien YouTube ou l'adresse d'une vidéo"
                inputMode="url"
                spellCheck={false}
                autoCorrect="off"
                autoCapitalize="off"
                onChange={(event) => setAddress(event.target.value)}
              />
              <Button
                type="submit"
                variant="outline"
                disabled={activity !== null || address.trim() === ""}
              >
                Importer
              </Button>
            </form>
            <p className="text-xs text-muted-foreground">
              N'importez que des vidéos que vous avez le droit d'utiliser.
            </p>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}

/** How far the import is. Only a download, which has a progress, can be cancelled. */
export function ImportStatus({
  progress,
  cancel,
}: Pick<ProjectState, "progress" | "cancel">) {
  return (
    <div className="flex items-center gap-3 text-sm" role="status">
      <LoaderCircle className="size-5 shrink-0 animate-spin text-muted-foreground" />
      <div className="min-w-0 flex-1">
        {progress?.step === "downloading" ? (
          <Download {...progress} />
        ) : (
          "Analyse de la vidéo…"
        )}
      </div>
      {progress && (
        <Button variant="outline" size="sm" onClick={cancel}>
          Annuler
        </Button>
      )}
    </div>
  );
}

function Download({
  received,
  total,
}: Extract<ImportProgress, { step: "downloading" }>) {
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex justify-between gap-3">
        <span>Téléchargement…</span>
        <span className="text-muted-foreground tabular-nums">
          {total === null
            ? formatSize(received)
            : `${formatSize(received)} sur ${formatSize(total)}`}
        </span>
      </div>
      <progress
        className="h-1.5 w-full accent-primary"
        aria-label="Téléchargement de la vidéo"
        value={total ? received / total : undefined}
      />
    </div>
  );
}
