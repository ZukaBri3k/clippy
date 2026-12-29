import { useState, type FormEvent } from "react";

import { ErrorAlert } from "@/components/error-alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import type { useProject } from "@/hooks/use-project";
import type { ProjectSummary } from "@/lib/engine";
import {
  describeProjectError,
  projectName,
  type ErrorText,
} from "@/lib/project-texts";

/** Runs the action of a dialog, which stays open with the reason when it fails. */
function useAction(action: () => Promise<void>, onDone: () => void) {
  const [error, setError] = useState<ErrorText | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      await action();
      onDone();
    } catch (reason) {
      setError(describeProjectError(reason));
      setBusy(false);
    }
  };
  return { error, busy, run };
}

export function RenameProjectDialog({
  project,
  rename,
  onRenamed,
  onClose,
}: {
  project: ProjectSummary;
  onRenamed: () => void;
  onClose: () => void;
} & Pick<ReturnType<typeof useProject>, "rename">) {
  const [title, setTitle] = useState(
    projectName(project.title, project.source),
  );
  const { error, busy, run } = useAction(
    () => rename(project.id, title),
    onRenamed,
  );

  function submit(event: FormEvent) {
    event.preventDefault();
    void run();
  }

  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent aria-describedby={undefined}>
        <DialogTitle>Renommer le projet</DialogTitle>
        {error && <ErrorAlert error={error} />}
        <form className="flex flex-col gap-4" onSubmit={submit}>
          <Input
            aria-label="Nom du projet"
            value={title}
            placeholder={projectName(null, project.source)}
            autoComplete="off"
            onFocus={(event) => event.target.select()}
            onChange={(event) => setTitle(event.target.value)}
          />
          <DialogFooter>
            <Button type="button" variant="ghost" onClick={onClose}>
              Annuler
            </Button>
            <Button type="submit" disabled={busy}>
              Renommer
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

export function DeleteProjectDialog({
  project,
  remove,
  onDeleted,
  onClose,
}: {
  project: ProjectSummary;
  onDeleted: () => void;
  onClose: () => void;
} & Pick<ReturnType<typeof useProject>, "remove">) {
  const { error, busy, run } = useAction(() => remove(project.id), onDeleted);
  return (
    <Dialog open onOpenChange={onClose}>
      <DialogContent>
        <DialogTitle className="break-words">
          Supprimer « {projectName(project.title, project.source)} » ?
        </DialogTitle>
        <DialogDescription>
          Le projet et ses réglages seront supprimés définitivement. Les clips
          déjà générés restent dans leur dossier.{" "}
          {project.downloaded
            ? "La vidéo téléchargée par clippy sera supprimée aussi, sauf si un autre projet l'utilise."
            : "Votre vidéo n'est pas supprimée."}
        </DialogDescription>
        {error && <ErrorAlert error={error} />}
        <DialogFooter>
          <Button variant="ghost" onClick={onClose}>
            Annuler
          </Button>
          <Button
            variant="destructive"
            disabled={busy}
            onClick={() => void run()}
          >
            Supprimer
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
