import { Download, LoaderCircle, RefreshCw } from "lucide-react";

import { DownloadProgress } from "@/components/download-progress";
import { ErrorAlert } from "@/components/error-alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { AppUpdate } from "@/hooks/use-update";

/** The version of the application, and the button that installs the next one. */
export function UpdateCard({
  version,
  newVersion,
  state,
  error,
  look,
  install,
  busy,
}: AppUpdate) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>Version</CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-3" role="status">
        {version && <p>clippy {version}</p>}
        {error && <ErrorAlert error={error} />}

        {state.step === "available" && (
          <>
            <p className="text-muted-foreground">
              {busy
                ? `La version ${newVersion} est disponible. Attendez la fin du traitement en cours pour l'installer.`
                : `La version ${newVersion} est disponible. clippy redémarrera à la fin de l'installation.`}
            </p>
            <Button
              size="sm"
              className="w-fit"
              disabled={busy}
              onClick={install}
            >
              <Download />
              Mettre à jour
            </Button>
          </>
        )}
        {state.step === "downloading" && (
          <DownloadProgress label="Téléchargement de la mise à jour" {...state} />
        )}
        {state.step === "installing" && (
          <p className="flex items-center gap-2">
            <LoaderCircle className="size-4 animate-spin" />
            Installation…
          </p>
        )}
        {state.step === "installed" && (
          <p>
            La version {newVersion} est installée. Pour l'utiliser, quittez
            clippy puis ouvrez-le à nouveau.
          </p>
        )}
        {(state.step === "unknown" ||
          state.step === "checking" ||
          state.step === "upToDate") && (
          <>
            {state.step === "upToDate" && (
              <p className="text-muted-foreground">
                Vous avez la dernière version.
              </p>
            )}
            <Button
              variant="outline"
              size="sm"
              className="w-fit"
              disabled={state.step === "checking"}
              onClick={look}
            >
              {state.step === "checking" ? (
                <LoaderCircle className="animate-spin" />
              ) : (
                <RefreshCw />
              )}
              {state.step === "checking"
                ? "Recherche…"
                : "Rechercher une mise à jour"}
            </Button>
          </>
        )}
      </CardContent>
    </Card>
  );
}
