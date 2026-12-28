import { open } from "@tauri-apps/plugin-dialog";

import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { useProject } from "@/hooks/use-project";
import { setDestination, type Project } from "@/lib/engine";
import { describeProjectError } from "@/lib/project-texts";

export function DestinationCard({
  project,
  change,
  setError,
}: {
  project: Project;
} & Pick<ReturnType<typeof useProject>, "change" | "setError">) {
  const { destination } = project.renderSettings;

  async function choose() {
    try {
      const path = await open({
        title: "Choisir le dossier de destination",
        directory: true,
        defaultPath: destination ?? undefined,
      });
      if (path) await change(() => setDestination(project.id, path));
    } catch (reason) {
      setError(describeProjectError(reason));
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Dossier de destination</CardTitle>
        <CardDescription className={destination ? "font-mono text-xs break-all" : ""}>
          {destination ?? "Choisissez où enregistrer les clips pour pouvoir les générer."}
        </CardDescription>
        <CardAction>
          <Button
            variant={destination ? "outline" : "default"}
            size="sm"
            onClick={() => void choose()}
          >
            {destination ? "Modifier…" : "Choisir…"}
          </Button>
        </CardAction>
      </CardHeader>
    </Card>
  );
}
