import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { CircleAlert, LoaderCircle, RefreshCw } from "lucide-react";

import { CapabilitySummary } from "@/components/capability-summary";
import { CheckList } from "@/components/check-list";
import { LocationField } from "@/components/location-field";
import { ThemeChoice } from "@/components/theme-choice";
import { UpdateCard } from "@/components/update-card";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { useDiagnostic } from "@/hooks/use-diagnostic";
import type { ModelDownload } from "@/hooks/use-model-download";
import type { AppUpdate } from "@/hooks/use-update";
import { diagnose, setFfmpegPath, setWhisperModelPath } from "@/lib/engine";
import type { Diagnostic } from "@/lib/engine";

export function SettingsView({
  diagnostic,
  error,
  checking,
  run,
  modelDownload,
  update,
}: ReturnType<typeof useDiagnostic> & {
  modelDownload: ModelDownload;
  update: AppUpdate;
}) {
  const [dialogError, setDialogError] = useState<string | null>(null);
  const shownError = error ?? dialogError;

  const modelFound = diagnostic?.checks.some(
    ({ dependency, status }) =>
      dependency === "whisperModel" && status.state === "available",
  );

  async function choose(
    title: string,
    save: (path: string) => Promise<Diagnostic>,
  ) {
    setDialogError(null);
    try {
      const path = await open({ title, multiple: false, directory: false });
      if (path) await run(() => save(path));
    } catch (reason) {
      setDialogError(String(reason));
    }
  }

  return (
    <div className="grid grid-cols-[1fr_20rem] items-start gap-6">
      <Card>
        <CardHeader>
          <CardTitle>Dépendances</CardTitle>
          <CardAction>
            <Button
              variant="outline"
              size="sm"
              disabled={checking}
              onClick={() => void run(diagnose)}
            >
              {checking ? (
                <LoaderCircle className="animate-spin" />
              ) : (
                <RefreshCw />
              )}
              {checking ? "Vérification…" : "Vérifier"}
            </Button>
          </CardAction>
        </CardHeader>
        <CardContent className="flex flex-col gap-4">
          {shownError && (
            <Alert variant="destructive">
              <CircleAlert />
              <AlertTitle>L'opération a échoué</AlertTitle>
              <AlertDescription>{shownError}</AlertDescription>
            </Alert>
          )}
          {diagnostic && (
            <CheckList
              checks={diagnostic.checks}
              modelDownload={modelDownload}
            />
          )}
        </CardContent>
      </Card>

      <div className="flex flex-col gap-6">
        <UpdateCard {...update} />

        <Card>
          <CardHeader>
            <CardTitle>Apparence</CardTitle>
          </CardHeader>
          <CardContent>
            <ThemeChoice />
          </CardContent>
        </Card>

        {diagnostic && (
          <>
            <Card>
              <CardHeader>
                <CardTitle>Ce que vous pouvez faire</CardTitle>
              </CardHeader>
              <CardContent>
                <CapabilitySummary capabilities={diagnostic.capabilities} />
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>Emplacements</CardTitle>
              </CardHeader>
              <CardContent className="flex flex-col gap-5">
                <LocationField
                  label="FFmpeg"
                  path={diagnostic.settings.ffmpegPath}
                  placeholder="Recherche automatique"
                  resetLabel="Recherche automatique"
                  warning={
                    diagnostic.chosenFfmpegIgnored
                      ? "Ce fichier n'est pas un FFmpeg utilisable : il est ignoré au profit de la recherche automatique."
                      : undefined
                  }
                  disabled={checking}
                  onChoose={() =>
                    void choose("Choisir le programme ffmpeg", setFfmpegPath)
                  }
                  onReset={() => void run(() => setFfmpegPath(null))}
                />
                <LocationField
                  label="Modèle Whisper"
                  path={diagnostic.settings.whisperModelPath}
                  placeholder={
                    modelFound ? "Modèle du projet" : "Aucun modèle choisi"
                  }
                  resetLabel="Retirer mon choix"
                  disabled={checking || modelDownload.running}
                  onChoose={() =>
                    void choose(
                      "Choisir le modèle Whisper",
                      setWhisperModelPath,
                    )
                  }
                  onReset={() => void run(() => setWhisperModelPath(null))}
                />
              </CardContent>
            </Card>
          </>
        )}
      </div>
    </div>
  );
}
