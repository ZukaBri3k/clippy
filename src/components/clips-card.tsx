import { useState } from "react";
import { Pencil, Trash2 } from "lucide-react";

import { ClipForm } from "@/components/clip-form";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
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

export function ClipsCard({
  project,
  change,
}: {
  project: Project;
  change: Change;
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
                projectId={project.id}
                change={change}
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
  projectId,
  change,
}: {
  clip: Clip;
  projectId: string;
  change: Change;
}) {
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);

  if (editing) {
    return (
      <li className="p-3">
        <ClipForm
          clip={clip}
          submitLabel="Enregistrer"
          save={(draft) => change(() => updateClip(projectId, clip.id, draft))}
          onSaved={() => setEditing(false)}
          onCancel={() => setEditing(false)}
        />
      </li>
    );
  }

  return (
    <li className="flex items-center gap-4 px-3 py-2">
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
            await change(() => deleteClip(projectId, clip.id));
            setDeleting(false);
          }}
        >
          <Trash2 />
        </Button>
      </div>
    </li>
  );
}
