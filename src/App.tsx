import { useCallback, useState } from "react";
import { ArrowLeft, Download, Settings } from "lucide-react";

import { ClipsHelp } from "@/components/clips-help";
import { NewProjectDialog } from "@/components/new-project-dialog";
import { ProjectList } from "@/components/project-list";
import { ProjectView } from "@/components/project-view";
import { SettingsView } from "@/components/settings-view";
import { Button } from "@/components/ui/button";
import { useAnalyses } from "@/hooks/use-analyses";
import { useDiagnostic } from "@/hooks/use-diagnostic";
import { useGeneration } from "@/hooks/use-generation";
import { useModelDownload } from "@/hooks/use-model-download";
import { useProject } from "@/hooks/use-project";
import { useProjectCheck } from "@/hooks/use-project-check";
import { useUpdate } from "@/hooks/use-update";
import { useVideoDrop } from "@/hooks/use-video-drop";
import { projectName } from "@/lib/project-texts";

type View = "projects" | "project" | "settings";

function App() {
  /** `null` until the user goes somewhere: the first page depends on what is missing. */
  const [chosenView, setView] = useState<View | null>(null);
  /** Where the settings were opened from. */
  const [previousView, setPreviousView] = useState<View>("projects");
  const [creating, setCreating] = useState(false);
  const dependencies = useDiagnostic();
  const modelDownload = useModelDownload(dependencies.setDiagnostic);
  const project = useProject();
  const generation = useGeneration();
  const analyses = useAnalyses();
  const update = useUpdate(
    generation.running ||
      modelDownload.running ||
      project.activity === "creating",
  );
  const { check, refresh } = useProjectCheck(
    project.project,
    generation.running,
  );

  const { create, setError } = project;
  const showProject = useCallback(() => {
    setCreating(false);
    setView("project");
  }, []);
  const dragging = useVideoDrop(
    useCallback(
      async (paths) => {
        setView("projects");
        setCreating(true);
        if (paths.length !== 1) {
          setError({
            title: "Un projet n'utilise qu'une seule vidéo",
            text: "Déposez un seul fichier à la fois.",
          });
        } else if (await create(paths[0])) {
          showProject();
        }
      },
      [create, setError, showProject],
    ),
  );

  // yt-dlp is left out: it is optional, and its absence is explained when it is needed.
  const isMissing =
    dependencies.error !== null ||
    (dependencies.diagnostic?.checks ?? []).some(
      ({ status, impact }) =>
        status.state === "unavailable" && impact !== "youtubeUnavailable",
    );
  const view = chosenView ?? (isMissing ? "settings" : "projects");
  const opened = view === "project" ? project.project : null;

  /** An error belongs to the page where it happened. */
  function go(next: View) {
    setError(null);
    setView(next);
  }

  function openSettings() {
    setPreviousView(view);
    go("settings");
  }

  return (
    <div className="flex h-screen flex-col">
      <header className="flex h-14 shrink-0 items-center gap-2 border-b px-6">
        {view === "projects" ? (
          <h1 className="font-heading text-lg font-semibold">clippy</h1>
        ) : (
          <>
            <Button
              variant="ghost"
              size="icon"
              className="-ml-2"
              title="Retour"
              aria-label="Retour"
              onClick={() => go(view === "settings" ? previousView : "projects")}
            >
              <ArrowLeft />
            </Button>
            <h1 className="min-w-0 truncate font-heading text-lg font-semibold">
              {opened
                ? projectName(opened.title, opened.source.path)
                : "Réglages"}
            </h1>
          </>
        )}
        {view !== "settings" && (
          <div className="ml-auto flex items-center gap-2">
            {update.state.step === "available" && (
              // The settings show the progress, or why it has to wait.
              <Button
                size="sm"
                onClick={() => {
                  openSettings();
                  update.install();
                }}
              >
                <Download />
                Mettre à jour
              </Button>
            )}
            {opened && <ClipsHelp key={opened.id} project={opened} />}
            <Button
              variant="ghost"
              size="icon"
              className="relative"
              title="Réglages"
              aria-label={
                isMissing ? "Réglages, une dépendance manque" : "Réglages"
              }
              onClick={openSettings}
            >
              <Settings />
              {isMissing && (
                <span className="absolute top-1 right-1 size-2 rounded-full bg-destructive" />
              )}
            </Button>
          </div>
        )}
      </header>

      <main className="flex-1 overflow-y-auto bg-muted/40 p-6 dark:bg-background">
        <div className="mx-auto flex max-w-6xl flex-col gap-6">
          {view === "projects" && (
            <ProjectList
              {...project}
              creating={creating}
              onNew={() => {
                setError(null);
                setCreating(true);
              }}
              onOpened={() => go("project")}
            />
          )}
          {opened && (
            <ProjectView
              {...project}
              project={opened}
              projectCheck={check}
              recheck={refresh}
              generation={generation}
              analyses={analyses}
              capabilities={dependencies.diagnostic?.capabilities ?? null}
            />
          )}
          {view === "settings" && (
            <SettingsView
              {...dependencies}
              modelDownload={modelDownload}
              update={update}
            />
          )}
        </div>
      </main>

      <NewProjectDialog
        {...project}
        open={creating}
        onOpenChange={(open) => {
          // The import goes on, and its failure must not go unnoticed.
          if (project.activity !== "creating") setError(null);
          setCreating(open);
        }}
        dragging={dragging}
        onCreated={showProject}
      />
    </div>
  );
}

export default App;
