import { Download, LoaderCircle } from "lucide-react";

import { DownloadProgress } from "@/components/download-progress";
import { ErrorAlert } from "@/components/error-alert";
import { Button } from "@/components/ui/button";
import type { ModelDownload } from "@/hooks/use-model-download";

/** Downloads the recommended Whisper model. */
export function ModelDownloadButton({
  running,
  progress,
  error,
  start,
  cancel,
}: ModelDownload) {
  if (running) {
    return (
      <div className="flex items-center gap-3" role="status">
        <LoaderCircle className="size-5 shrink-0 animate-spin text-muted-foreground" />
        <div className="min-w-0 flex-1">
          {progress?.step === "downloading" ? (
            <DownloadProgress label="Téléchargement du modèle" {...progress} />
          ) : (
            "Connexion à Hugging Face…"
          )}
        </div>
        <Button variant="outline" size="sm" onClick={cancel}>
          Annuler
        </Button>
      </div>
    );
  }
  return (
    <>
      {error && <ErrorAlert error={error} />}
      <Button size="sm" className="w-fit" onClick={start}>
        <Download />
        Télécharger le modèle
      </Button>
    </>
  );
}
