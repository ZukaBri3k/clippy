import { useEffect, useState } from "react";

import { ErrorAlert } from "@/components/error-alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { useProject } from "@/hooks/use-project";
import { listProjects, type ProjectList as List } from "@/lib/engine";
import {
  describeProjectError,
  fileName,
  formatDate,
  type ErrorText,
} from "@/lib/project-texts";

/** Every existing project. Opening one replaces the project that is open. */
export function ProjectList({
  project,
  error,
  activity,
  openExisting,
  onOpened,
}: Pick<
  ReturnType<typeof useProject>,
  "project" | "error" | "activity" | "openExisting"
> & { onOpened: () => void }) {
  const [list, setList] = useState<List | null>(null);
  const [listError, setListError] = useState<ErrorText | null>(null);

  // Read again when a project is created meanwhile.
  useEffect(() => {
    listProjects().then(setList, (reason) =>
      setListError(describeProjectError(reason)),
    );
  }, [project]);

  return (
    <>
      {error && <ErrorAlert error={error} />}
      {listError && <ErrorAlert error={listError} />}
      {(activity === "creating" || activity === "replacing") && (
        <p className="text-sm text-muted-foreground" role="status">
          Une vidéo est en cours d'import ou d'analyse. Attendez la fin pour
          ouvrir un autre projet.
        </p>
      )}
      <Card>
        <CardHeader>
          <CardTitle>Mes projets</CardTitle>
          <CardDescription>
            {list?.projects.length === 0
              ? "Aucun projet pour l'instant. Choisissez une vidéo dans l'onglet « Projet » pour en créer un."
              : "Un seul projet est ouvert à la fois. Chacun est enregistré au fur et à mesure."}
          </CardDescription>
        </CardHeader>
        {list && list.projects.length > 0 && (
          <CardContent>
            <ul className="divide-y rounded-lg border">
              {list.projects.map(({ id, source, clipCount, modified }) => {
                const name = fileName(source);
                const isOpen = id === project?.id;
                return (
                  <li key={id} className="flex items-center gap-3 px-3 py-2">
                    <div className="min-w-0 flex-1">
                      <p className="font-medium break-all">{name}</p>
                      <p className="font-mono text-xs break-all text-muted-foreground">
                        {source}
                      </p>
                      <p className="text-xs text-muted-foreground">
                        {clipCount === 0
                          ? "Aucun clip"
                          : `${clipCount} clip${clipCount > 1 ? "s" : ""}`}{" "}
                        · Modifié le {formatDate(modified)}
                      </p>
                    </div>
                    {isOpen && (
                      <span className="text-sm text-muted-foreground">
                        Ouvert
                      </span>
                    )}
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={activity !== null}
                      aria-label={
                        isOpen
                          ? `Afficher le projet « ${name} »`
                          : `Ouvrir le projet « ${name} », modifié le ${formatDate(modified)}`
                      }
                      onClick={async () => {
                        if (isOpen || (await openExisting(id))) onOpened();
                      }}
                    >
                      {isOpen ? "Afficher" : "Ouvrir"}
                    </Button>
                  </li>
                );
              })}
            </ul>
          </CardContent>
        )}
      </Card>
      {list?.unreadable.map((reason, index) => (
        <ErrorAlert key={index} error={describeProjectError(reason)} />
      ))}
    </>
  );
}
