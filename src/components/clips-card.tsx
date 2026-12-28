import { useState } from "react";
import { Clapperboard, Pencil, Trash2 } from "lucide-react";

import { ClipForm } from "@/components/clip-form";
import { GenerationStatus } from "@/components/generation-status";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { useGeneration } from "@/hooks/use-generation";
import type { useProject } from "@/hooks/use-project";
import {
  addClip,
  deleteClip,
  updateClip,
  type Clip,
  type Project,
} from "@/lib/engine";
import { formatSeconds } from "@/lib/project-texts";

type Change = ReturnType<typeof useProject>["change"];
type Generation = ReturnType<typeof useGeneration>;

export function ClipsCard({
  project,
  change,
  generation,
}: {
  project: Project;
  change: Change;
  generation: Generation;
}) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>Clips</CardTitle>
        <CardDescription>
          Le début et la fin sont en secondes, entre 0 et{" "}
          {formatSeconds(project.source.duration)}. Les clips peuvent se
          chevaucher.
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        {project.clips.length > 0 && (
          <ul className="divide-y rounded-lg border">
            {project.clips.map((clip) => (
              <ClipRow
                key={clip.id}
                clip={clip}
                project={project}
                change={change}
                generation={generation}
              />
            ))}
          </ul>
        )}
        <ClipForm
          submitLabel="Ajouter"
          save={(draft) => change(() => addClip(project.id, draft))}
        />
      </CardContent>
    </Card>
  );
}

function ClipRow({
  clip,
  project,
  change,
  generation,
}: {
  clip: Clip;
  project: Project;
  change: Change;
  generation: Generation;
}) {
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const state = generation.states[clip.id];

  if (editing) {
    return (
      <li className="p-3">
        <ClipForm
          clip={clip}
          submitLabel="Enregistrer"
          save={(draft) => change(() => updateClip(project.id, clip.id, draft))}
          onSaved={() => setEditing(false)}
          onCancel={() => setEditing(false)}
        />
      </li>
    );
  }

  return (
    <li className="flex flex-col gap-2 px-3 py-2">
      <div className="flex items-center gap-4">
        <span className="min-w-0 flex-1 font-medium break-words">
          {clip.title}
        </span>
        <span className="text-muted-foreground tabular-nums">
          {formatSeconds(clip.start)} à {formatSeconds(clip.end)}
        </span>
        <span className="w-24 text-right tabular-nums">
          <span className="sr-only">Durée : </span>
          {formatSeconds(clip.end - clip.start)}
        </span>
        <div className="flex gap-1">
          <Button
            variant="outline"
            size="sm"
            disabled={
              generation.running || project.renderSettings.destination === null
            }
            aria-label={`Générer « ${clip.title} »`}
            onClick={() => void generation.generate(project.id, clip.id)}
          >
            <Clapperboard />
            Générer
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={`Modifier « ${clip.title} »`}
            onClick={() => setEditing(true)}
          >
            <Pencil />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={deleting}
            aria-label={`Supprimer « ${clip.title} »`}
            onClick={async () => {
              setDeleting(true);
              await change(() => deleteClip(project.id, clip.id));
              setDeleting(false);
            }}
          >
            <Trash2 />
          </Button>
        </div>
      </div>
      {state && <GenerationStatus state={state} />}
    </li>
  );
}
