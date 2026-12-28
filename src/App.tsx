import { useCallback, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { CircleAlert, LoaderCircle, RefreshCw } from "lucide-react";

import { CapabilitySummary } from "@/components/capability-summary";
import { CheckList } from "@/components/check-list";
import { LocationField } from "@/components/location-field";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import {
  diagnose,
  setFfmpegPath,
  setWhisperModelPath,
  type Diagnostic,
} from "@/lib/engine";

function App() {
  const [diagnostic, setDiagnostic] = useState<Diagnostic | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [checking, setChecking] = useState(true);

  const run = useCallback(async (request: () => Promise<Diagnostic>) => {
    setChecking(true);
    setError(null);
    try {
      setDiagnostic(await request());
    } catch (reason) {
      setError(String(reason));
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    void run(diagnose);
  }, [run]);

  const modelFound = diagnostic?.checks.some(
    ({ dependency, status }) =>
      dependency === "whisperModel" && status.state === "available",
  );

  async function choose(
    title: string,
    save: (path: string) => Promise<Diagnostic>,
  ) {
    try {
      const path = await open({ title, multiple: false, directory: false });
      if (path) await run(() => save(path));
    } catch (reason) {
      setError(String(reason));
    }
  }

  return (
    <div className="flex h-screen flex-col">
      <header className="flex items-center justify-between border-b px-6 py-3">
        <h1 className="font-heading text-lg font-semibold">clippy</h1>
        <Button
          variant="outline"
          disabled={checking}
          onClick={() => void run(diagnose)}
        >
          {checking ? <LoaderCircle className="animate-spin" /> : <RefreshCw />}
          {checking ? "Vérification…" : "Relancer la vérification"}
        </Button>
      </header>

      <main className="flex-1 overflow-y-auto bg-muted/40 p-6">
        <div className="mx-auto flex max-w-6xl flex-col gap-6">
          {error && (
            <Alert variant="destructive">
              <CircleAlert />
              <AlertTitle>L'opération a échoué</AlertTitle>
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}

          {!diagnostic && checking && (
            <p className="text-muted-foreground">
              Vérification des dépendances…
            </p>
          )}

          {diagnostic && (
            <div className="grid grid-cols-[1fr_20rem] items-start gap-6">
              <Card>
                <CardHeader>
                  <CardTitle>Dépendances</CardTitle>
                  <CardDescription>
                    Les outils que clippy utilise sur votre Mac.
                  </CardDescription>
                </CardHeader>
                <CardContent>
                  <CheckList checks={diagnostic.checks} />
                </CardContent>
              </Card>

              <div className="flex flex-col gap-6">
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
                    <CardDescription>
                      Vos choix sont conservés à la fermeture.
                    </CardDescription>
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
                      disabled={checking}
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
              </div>
            </div>
          )}
        </div>
      </main>
    </div>
  );
}

export default App;
