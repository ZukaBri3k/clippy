import { useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import {
  Clapperboard,
  Download,
  Pencil,
  Trash2,
  TriangleAlert,
  Upload,
} from "lucide-react";

import { ClipForm } from "@/components/clip-form";
import { ClipsImport } from "@/components/clips-import";
import { ExtractButton } from "@/components/extract-button";
import { GenerationStatus } from "@/components/generation-status";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { Player } from "@/hooks/use-player";
import type { useGeneration } from "@/hooks/use-generation";
import type { useProject } from "@/hooks/use-project";
import {
  addClip,
  checkClip,
  deleteClip,
  exportClips,
  importClips,
  updateClip,
  type Clip,
  type ClipFieldError,
  type Project,
  type ProjectCheck,
} from "@/lib/engine";
import {
  describeClipFieldError,
  describeProjectError,
  fileName,
  formatSeconds,
} from "@/lib/project-texts";

type Change = ReturnType<typeof useProject>["change"];
type SetError = ReturnType<typeof useProject>["setError"];
type Generation = ReturnType<typeof useGeneration>;

export function ClipsCard({
  project,
  projectCheck,
  change,
  setError,
  player,
  generation,
}: {
  project: Project;
  projectCheck: ProjectCheck;
  change: Change;
  setError: SetError;
  player: Player;
  generation: Generation;
}) {
  const [importing, setImporting] = useState(false);
  const [exporting, setExporting] = useState(false);
  const hasClips = project.clips.length > 0;

  async function exportList() {
    setExporting(true);
    setError(null);
    try {
      const video = fileName(project.source.path);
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
            disabled={importing}
            onClick={() => setImporting(true)}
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
                errors={
                  projectCheck.invalidClips.find(
                    ({ clipId }) => clipId === clip.id,
                  )?.errors
                }
                project={project}
                sourceFound={projectCheck.sourceFound}
                change={change}
                player={player}
                generation={generation}
              />
            ))}
          </ul>
        )}
        <ClipForm
          submitLabel="Ajouter"
          player={player}
          check={(draft) => checkClip(project.id, draft)}
          save={(draft) => change(() => addClip(project.id, draft))}
        />
      </CardContent>
    </Card>
  );
}

function ClipRow({
  clip,
  errors,
  project,
  sourceFound,
  change,
  player,
  generation,
}: {
  clip: Clip;
  /** The rules that the clip breaks since the source was replaced. */
  errors: ClipFieldError[] | undefined;
  project: Project;
  sourceFound: boolean;
  change: Change;
  player: Player;
  generation: Generation;
}) {
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const state = generation.states[clip.id];
  // The problem was solved since: the clip can be generated again.
  const solved =
    state?.status === "failed" && state.sourceMissing && sourceFound;

  if (editing) {
    return (
      <li className="p-3">
        <ClipForm
          clip={clip}
          submitLabel="Enregistrer"
          player={player}
          check={(draft) => checkClip(project.id, draft)}
          save={(draft) => change(() => updateClip(project.id, clip.id, draft))}
          onSaved={() => setEditing(false)}
          onCancel={() => setEditing(false)}
        />
      </li>
    );
  }

  const { controls, playable } = player;
  return (
    <li className="flex flex-col gap-2 px-3 py-2">
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <p className="font-medium break-words">{clip.title}</p>
          <div className="flex flex-wrap items-center gap-x-1 text-muted-foreground tabular-nums">
            <Button
              variant="link"
              size="sm"
              className="px-0"
              disabled={!playable}
              title="Aller au début"
              aria-label={`Aller au début de « ${clip.title} », ${formatSeconds(clip.start)}`}
              onClick={() => controls.goTo(clip.start)}
            >
              {formatSeconds(clip.start)}
            </Button>
            à
            <Button
              variant="link"
              size="sm"
              className="px-0"
              disabled={!playable}
              title="Aller à la fin"
              aria-label={`Aller à la fin de « ${clip.title} », ${formatSeconds(clip.end)}`}
              onClick={() => controls.goTo(clip.end)}
            >
              {formatSeconds(clip.end)}
            </Button>
            <span>· Durée : {formatSeconds(clip.end - clip.start)}</span>
          </div>
        </div>
        <div className="flex gap-1">
          <ExtractButton
            player={player}
            start={clip.start}
            end={clip.end}
            clipTitle={clip.title}
          />
          <Button
            variant="outline"
            size="sm"
            disabled={
              generation.running ||
              !sourceFound ||
              errors !== undefined ||
              project.renderSettings.destination === null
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
      {errors && (
        <Alert>
          <TriangleAlert />
          <AlertTitle>Ce clip ne correspond plus à la vidéo</AlertTitle>
          <AlertDescription>
            {errors.map(describeClipFieldError).join(" ")} Modifiez-le pour
            pouvoir le générer.
          </AlertDescription>
        </Alert>
      )}
      {state && !solved && <GenerationStatus state={state} />}
    </li>
  );
}
