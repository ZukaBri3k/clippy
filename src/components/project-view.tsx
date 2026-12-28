import { useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { CircleAlert, FileVideo, LoaderCircle } from "lucide-react";

import { SourceCard } from "@/components/source-card";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import type { useProject } from "@/hooks/use-project";
import { describeProjectError } from "@/lib/project-texts";
import { cn } from "@/lib/utils";

export function ProjectView({
  project,
  error,
  activity,
  create,
  setError,
}: ReturnType<typeof useProject>) {
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    const listening = getCurrentWebview().onDragDropEvent(({ payload }) => {
      setDragging(payload.type === "enter" || payload.type === "over");
      if (payload.type !== "drop") return;
      const [path, ...others] = payload.paths;
      if (others.length > 0) {
        setError({
          title: "Un projet n'utilise qu'une seule vidéo",
          text: "Déposez un seul fichier à la fois.",
        });
      } else if (path) {
        void create(path);
      }
    });
    listening.catch((reason) => setError(describeProjectError(reason)));
    return () => {
      void listening.then(
        (stop) => stop(),
        () => {},
      );
    };
  }, [create, setError]);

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

      {project && <SourceCard source={project.source} />}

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
            {creating
              ? "Analyse de la vidéo…"
              : project
                ? "Déposez une autre vidéo pour créer un nouveau projet"
                : "Déposez une vidéo MP4 pour créer un projet"}
          </p>
          <p className="text-muted-foreground">
            Le fichier reste à son emplacement : il n'est ni copié ni modifié.
          </p>
        </div>
        <Button
          variant={project ? "outline" : "default"}
          disabled={creating}
          onClick={() => void choose()}
        >
          Choisir une vidéo…
        </Button>
      </div>
    </>
  );
}
