import { open } from "@tauri-apps/plugin-dialog";
import { CircleAlert, FileVideo, LoaderCircle } from "lucide-react";

import { ClipsCard } from "@/components/clips-card";
import { SourceCard } from "@/components/source-card";
import {
  DownloadProgress,
  PendingReference,
  UrlImport,
} from "@/components/url-import";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import type { useProject } from "@/hooks/use-project";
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
  dragging,
}: ReturnType<typeof useProject> & {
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
        <>
          <SourceCard source={project.source} reference={project.reference} />
          <ClipsCard
            key={project.id}
            project={project}
            change={change}
            setError={setError}
          />
        </>
      )}

      {pendingReference !== null && (
        <PendingReference
          link={pendingReference}
          disabled={creating}
          attach={
            project
              ? () => void attachReference(project.id, pendingReference)
              : undefined
          }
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
