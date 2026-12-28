import { useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { Download, Pencil, Trash2, Upload } from "lucide-react";

import { ClipForm } from "@/components/clip-form";
import { ClipsImport } from "@/components/clips-import";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { useProject } from "@/hooks/use-project";
import {
  addClip,
  deleteClip,
  exportClips,
  importClips,
  updateClip,
  type Clip,
  type Project,
} from "@/lib/engine";
import { describeProjectError, formatSeconds } from "@/lib/project-texts";

type Change = ReturnType<typeof useProject>["change"];
type SetError = ReturnType<typeof useProject>["setError"];

export function ClipsCard({
  project,
  change,
  setError,
}: {
  project: Project;
  change: Change;
  setError: SetError;
}) {
  const [importing, setImporting] = useState(false);
  const [exporting, setExporting] = useState(false);
  const hasClips = project.clips.length > 0;

  async function exportList() {
    setExporting(true);
    setError(null);
    try {
      const video = project.source.path.split("/").pop() ?? "";
      const path = await save({
        title: "Exporter les clips",
        defaultPath: `${video.replace(/\.[^.]+$/, "")} - clips.json`,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (path) await exportClips(project.id, path);
    } catch (reason) {
      setError(describeProjectError(reason));
    } finally {
      setExporting(false);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Clips</CardTitle>
        <CardDescription>
          Le début et la fin sont en secondes, entre 0 et{" "}
          {formatSeconds(project.source.duration)}. Les clips peuvent se
          chevaucher.
        </CardDescription>
        <CardAction className="flex gap-2">
          <Button
            variant="outline"
            size="sm"
            aria-expanded={importing}
            onClick={() => setImporting(!importing)}
          >
            <Download />
            Importer…
          </Button>
          <Button
            variant="outline"
            size="sm"
            disabled={!hasClips || exporting}
            onClick={() => void exportList()}
          >
            <Upload />
            Exporter…
          </Button>
        </CardAction>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        {importing && (
          <ClipsImport
            hasClips={hasClips}
            save={(json, mode) =>
              change(() => importClips(project.id, json, mode))
            }
            onClose={() => setImporting(false)}
          />
        )}
        {hasClips && (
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
