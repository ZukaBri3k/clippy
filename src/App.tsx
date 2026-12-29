import { useCallback, useState } from "react";
import { TriangleAlert } from "lucide-react";

import { DiagnosticView } from "@/components/diagnostic-view";
import { ProjectList } from "@/components/project-list";
import { ProjectView } from "@/components/project-view";
import {
  Alert,
  AlertAction,
  AlertDescription,
  AlertTitle,
} from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useAnalyses } from "@/hooks/use-analyses";
import { useDiagnostic } from "@/hooks/use-diagnostic";
import { useGeneration } from "@/hooks/use-generation";
import { useProject } from "@/hooks/use-project";
import { useProjectCheck } from "@/hooks/use-project-check";
import { useVideoDrop } from "@/hooks/use-video-drop";
import { dependencyTexts } from "@/lib/diagnostic-texts";

const views = {
  project: "Projet",
  projects: "Mes projets",
  dependencies: "Dépendances",
};
type View = keyof typeof views;

function App() {
  const [view, setView] = useState<View>("project");
  const dependencies = useDiagnostic();
  const project = useProject();
  const generation = useGeneration();
  const analyses = useAnalyses();
  const { check, refresh } = useProjectCheck(
    project.project,
    generation.running,
  );

  const { create, setError } = project;
  const dragging = useVideoDrop(
    useCallback(
      (paths) => {
        setView("project");
        if (paths.length === 1) {
          void create(paths[0]);
        } else {
          setError({
            title: "Un projet n'utilise qu'une seule vidéo",
            text: "Déposez un seul fichier à la fois.",
          });
        }
      },
      [create, setError],
    ),
  );

  // yt-dlp is left out: it is optional, and its absence is explained when it is needed.
  const missing = (dependencies.diagnostic?.checks ?? [])
    .filter(
      ({ status, impact }) =>
        status.state === "unavailable" && impact !== "youtubeUnavailable",
    )
    .map(({ dependency }) => dependencyTexts[dependency].name);

  return (
    <div className="flex h-screen flex-col">
      <header className="flex items-center gap-6 border-b px-6 py-3">
        <h1 className="font-heading text-lg font-semibold">clippy</h1>
        <nav className="flex gap-1">
          {(Object.keys(views) as View[]).map((key) => (
            <Button
              key={key}
              variant={key === view ? "secondary" : "ghost"}
              aria-current={key === view ? "page" : undefined}
              onClick={() => setView(key)}
            >
              {views[key]}
            </Button>
          ))}
        </nav>
      </header>

      <main className="flex-1 overflow-y-auto bg-muted/40 p-6">
        <div className="mx-auto flex max-w-6xl flex-col gap-6">
          {view === "project" && (dependencies.error || missing.length > 0) && (
            <Alert>
              <TriangleAlert />
              <AlertTitle>
                {dependencies.error
                  ? "Les dépendances n'ont pas pu être vérifiées"
                  : "Certaines fonctions sont indisponibles"}
              </AlertTitle>
              <AlertDescription>
                {dependencies.error ?? `À compléter : ${missing.join(", ")}.`}
              </AlertDescription>
              <AlertAction>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => setView("dependencies")}
                >
                  Voir
                </Button>
              </AlertAction>
            </Alert>
          )}
          {view === "project" && (
            <ProjectView
              {...project}
              projectCheck={check}
              recheck={refresh}
              generation={generation}
              analyses={analyses}
              capabilities={dependencies.diagnostic?.capabilities ?? null}
              dragging={dragging}
            />
          )}
          {view === "projects" && (
            <ProjectList {...project} onOpened={() => setView("project")} />
          )}
          {view === "dependencies" && <DiagnosticView {...dependencies} />}
        </div>
      </main>
    </div>
  );
}

export default App;
