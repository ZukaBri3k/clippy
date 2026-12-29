import { useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import {
  CircleAlert,
  Clapperboard,
  Download,
  Pencil,
  Plus,
  RotateCcw,
  Scissors,
  Trash2,
  TriangleAlert,
  Upload,
  X,
} from "lucide-react";

import { ClipForm } from "@/components/clip-form";
import { ClipTime } from "@/components/clip-time";
import { ClipsImport } from "@/components/clips-import";
import { ExtractButton } from "@/components/extract-button";
import { GenerationStatus } from "@/components/generation-status";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardAction,
  CardContent,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import type { Player } from "@/hooks/use-player";
import { isActive, type Generation } from "@/hooks/use-generation";
import { useMeasures } from "@/hooks/use-measures";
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
  type ClipMeasure,
  type Measures,
  type Project,
  type ProjectCheck,
} from "@/lib/engine";
import { canMoveZone, describeFraming, framingModes } from "@/lib/framing";
import { describeBatch } from "@/lib/generation-texts";
import {
  describeClipFieldError,
  describeProjectError,
  fileName,
  formatSeconds,
} from "@/lib/project-texts";
import { cn } from "@/lib/utils";

type Change = ReturnType<typeof useProject>["change"];
type SetError = ReturnType<typeof useProject>["setError"];

const framedStyle =
  "bg-muted/60 first:rounded-t-lg last:rounded-b-lg shadow-[inset_3px_0_0_var(--color-primary)]";

export function ClipsCard({
  project,
  projectCheck,
  change,
  setError,
  player,
  generation,
  framedClipId,
  onFrame,
  onEditPassages,
}: {
  project: Project;
  projectCheck: ProjectCheck;
  change: Change;
  setError: SetError;
  player: Player;
  generation: Generation;
  /** The clip whose framing is shown by the player. */
  framedClipId: string | undefined;
  onFrame: (clipId: string) => void;
  /** Opens the passages of an automatic clip, in place of this list. */
  onEditPassages: (clip: Clip) => void;
}) {
  const [importing, setImporting] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [adding, setAdding] = useState(false);
  const measures = useMeasures(project, generation.jobs);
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
        <CardAction className="flex gap-1">
          <Button
            variant="ghost"
            size="sm"
            disabled={importing}
            onClick={() => setImporting(true)}
          >
            <Download />
            Importer…
          </Button>
          <Button
            variant="ghost"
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
          <BatchBar
            project={project}
            sourceFound={projectCheck.sourceFound}
            generation={generation}
            lastBatch={measures.lastBatch}
          />
        )}
        <RemainingClips project={project} generation={generation} />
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
                framed={clip.id === framedClipId}
                onFrame={() => onFrame(clip.id)}
                onEditPassages={() => onEditPassages(clip)}
                measure={measures.clips.find(
                  ({ clipId }) => clipId === clip.id,
                )}
              />
            ))}
          </ul>
        )}
        {adding || !hasClips ? (
          <ClipForm
            submitLabel="Ajouter"
            player={player}
            check={(draft) => checkClip(project.id, draft)}
            save={(draft) => change(() => addClip(project.id, draft))}
            // Stays open afterwards, to enter several clips in a row.
            onSaved={() => setAdding(true)}
            onCancel={hasClips ? () => setAdding(false) : undefined}
          />
        ) : (
          <Button
            variant="outline"
            className="border-dashed"
            onClick={() => setAdding(true)}
          >
            <Plus />
            Ajouter un clip
          </Button>
        )}
      </CardContent>
    </Card>
  );
}

/** Selects the clips and launches them together. */
function BatchBar({
  project,
  sourceFound,
  generation,
  lastBatch,
}: {
  project: Project;
  sourceFound: boolean;
  generation: Generation;
  lastBatch: Measures["lastBatch"];
}) {
  const { error } = generation;
  const ids = project.clips.map((clip) => clip.id);
  const selected = project.clips
    .filter((clip) => generation.isSelected(project, clip))
    .map((clip) => clip.id);
  // The clips already in the queue keep their selection, but are not launched twice.
  const ready = selected.filter((id) => !generation.isBusy(id));
  const hasDestination = project.renderSettings.destination !== null;
  const all = selected.length === ids.length;

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-3">
        <label className="flex flex-1 items-center gap-2 text-sm whitespace-nowrap">
          <input
            type="checkbox"
            className="size-4 accent-primary"
            checked={all}
            ref={(box) => {
              if (box) box.indeterminate = !all && selected.length > 0;
            }}
            onChange={() => generation.select(ids, !all)}
          />
          {selected.length} sur {ids.length} sélectionné
          {selected.length > 1 && "s"}
        </label>
        <Button
          disabled={ready.length === 0 || !hasDestination || !sourceFound}
          onClick={() => void generation.generate(project.id, ready)}
        >
          <Clapperboard />
          {ready.length > 1
            ? `Générer ${ready.length} clips`
            : "Générer la sélection"}
        </Button>
      </div>
      {lastBatch && !ids.some((id) => isActive(generation.jobOf(id))) && (
        <p className="text-xs text-muted-foreground tabular-nums">
          {describeBatch(lastBatch)}
        </p>
      )}
      {!hasDestination && (
        <p className="text-sm text-muted-foreground">
          Choisissez d'abord un dossier de destination.
        </p>
      )}
      {error && (
        <Alert variant="destructive">
          <CircleAlert />
          <AlertTitle>{error.title}</AlertTitle>
          <AlertDescription className="break-words whitespace-pre-line">
            {error.text}
          </AlertDescription>
        </Alert>
      )}
    </div>
  );
}

/** What is left to generate, with the clips that were launched, then removed from the list
 * or left in another project. Their generation goes on, and its failure must not go unnoticed. */
function RemainingClips({
  project,
  generation,
}: {
  project: Project;
  generation: Generation;
}) {
  const remaining = generation.jobs.filter(isActive).length;
  const removed = generation.jobs.filter(
    (job) =>
      generation.isRecent(job) &&
      job.state.status !== "finished" &&
      job.state.status !== "cancelled" &&
      !project.clips.some((clip) => clip.id === job.clip.id),
  );
  return (
    <>
      {remaining > 0 && (
        <div className="flex items-center gap-3">
          <p className="flex-1 text-sm text-muted-foreground" role="status">
            {remaining === 1
              ? "Encore 1 clip à terminer."
              : `Encore ${remaining} clips à terminer.`}{" "}
            Vous pouvez continuer à modifier vos clips.
          </p>
          <Button
            variant="outline"
            size="sm"
            onClick={() => void generation.cancelAll()}
          >
            <X />
            Tout annuler
          </Button>
        </div>
      )}
      {removed.length > 0 && (
        <div className="flex flex-col gap-2 rounded-lg border p-3">
          <p className="text-sm text-muted-foreground">
            Clips lancés qui ne sont plus dans cette liste
          </p>
          {removed.map((job) => (
            <div key={job.clip.id} className="flex flex-col gap-2">
              <div className="flex items-center gap-3">
                <p className="min-w-0 flex-1 font-medium break-words">
                  {job.clip.title}
                </p>
                {isActive(job) ? (
                  <CancelButton clip={job.clip} generation={generation} />
                ) : (
                  <Button
                    variant="outline"
                    size="sm"
                    aria-label={`Masquer « ${job.clip.title} »`}
                    onClick={() => generation.hide(job.clip.id)}
                  >
                    Masquer
                  </Button>
                )}
              </div>
              <GenerationStatus job={job} />
            </div>
          ))}
        </div>
      )}
    </>
  );
}

function CancelButton({
  clip,
  generation,
}: {
  clip: Clip;
  generation: Generation;
}) {
  return (
    <Button
      variant="outline"
      size="sm"
      aria-label={`Annuler « ${clip.title} »`}
      onClick={() => void generation.cancel(clip.id)}
    >
      <X />
      Annuler
    </Button>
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
  framed,
  onFrame,
  onEditPassages,
  measure,
}: {
  clip: Clip;
  /** The rules that the clip breaks since the source was replaced. */
  errors: ClipFieldError[] | undefined;
  project: Project;
  sourceFound: boolean;
  change: Change;
  player: Player;
  generation: Generation;
  /** The player shows the framing of this clip. */
  framed: boolean;
  onFrame: () => void;
  onEditPassages: () => void;
  /** Absent when the clip was never generated. */
  measure: ClipMeasure | undefined;
}) {
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const job = generation.jobOf(clip.id);
  // The measure is then the one of an earlier generation.
  const stopped =
    job?.state.status === "cancelled" ||
    (job?.state.status === "failed" && job.state.error.kind === "interrupted");
  // The problem was solved since: the clip can be generated again.
  const solved =
    job?.state.status === "failed" &&
    job.state.error.kind === "sourceNotFound" &&
    sourceFound;

  if (editing) {
    return (
      <li className={cn("p-3", framed && framedStyle)}>
        <ClipForm
          clip={clip}
          submitLabel="Enregistrer"
          player={player}
          check={(draft) => checkClip(project.id, draft)}
          save={(draft) => change(() => updateClip(project.id, clip.id, draft))}
          onSaved={() => setEditing(false)}
          onCancel={() => setEditing(false)}
        />
        {job && (
          <div className="mt-3">
            <GenerationStatus job={job} clip={clip} project={project} />
          </div>
        )}
      </li>
    );
  }

  const { controls, playable } = player;
  /** The player then shows an image of this clip: its framing goes with it. */
  const goTo = (seconds: number) => {
    onFrame();
    controls.goTo(seconds);
  };
  return (
    <li
      className={cn("flex flex-col gap-2 px-3 py-2", framed && framedStyle)}
    >
      <div className="flex items-center gap-3">
        <input
          type="checkbox"
          className="size-4 shrink-0 accent-primary"
          aria-label={`Sélectionner « ${clip.title} »`}
          checked={generation.isSelected(project, clip)}
          onChange={(event) =>
            generation.select([clip.id], event.target.checked)
          }
        />
        <div className="min-w-0 flex-1">
          <button
            type="button"
            className="max-w-full cursor-pointer text-left font-medium break-words hover:underline"
            aria-pressed={framed}
            aria-label={`Régler le cadrage de « ${clip.title} »`}
            title="Régler le cadrage de ce clip"
            onClick={onFrame}
          >
            {clip.title}
          </button>
          <div className="flex flex-wrap items-center gap-x-1 text-muted-foreground tabular-nums">
            <Button
              variant="link"
              size="sm"
              className="px-0"
              disabled={!playable}
              title="Aller au début"
              aria-label={`Aller au début de « ${clip.title} », ${formatSeconds(clip.start)}`}
              onClick={() => goTo(clip.start)}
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
              onClick={() => goTo(clip.end)}
            >
              {formatSeconds(clip.end)}
            </Button>
            <span title="Durée">
              · {formatSeconds(clip.end - clip.start)}
            </span>
            <span title={`Cadrage ${describeFraming(clip.framing)}`}>
              · {framingModes[clip.framing.mode]}
            </span>
          </div>
        </div>
        <div className="flex gap-1">
          {clip.framing.mode === "automatic" && canMoveZone(project.source) && (
            <Button
              variant="ghost"
              size="icon-sm"
              title="Éditer les passages"
              aria-label={`Éditer les passages de « ${clip.title} »`}
              onClick={onEditPassages}
            >
              <Scissors />
            </Button>
          )}
          <ExtractButton
            player={player}
            start={clip.start}
            end={clip.end}
            clipTitle={clip.title}
            onPlay={onFrame}
          />
          {isActive(job) ? (
            <CancelButton clip={clip} generation={generation} />
          ) : (
            <Button
              variant="outline"
              size="sm"
              disabled={
                generation.isBusy(clip.id) ||
                !sourceFound ||
                errors !== undefined ||
                project.renderSettings.destination === null
              }
              aria-label={`${job ? "Relancer" : "Générer"} « ${clip.title} »`}
              onClick={() => void generation.generate(project.id, [clip.id])}
            >
              {job ? <RotateCcw /> : <Clapperboard />}
              {job ? "Relancer" : "Générer"}
            </Button>
          )}
          <Button
            variant="ghost"
            size="icon-sm"
            title="Modifier"
            aria-label={`Modifier « ${clip.title} »`}
            onClick={() => {
              onFrame();
              setEditing(true);
            }}
          >
            <Pencil />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            disabled={deleting}
            title="Supprimer"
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
      {job && !solved && (
        <GenerationStatus job={job} clip={clip} project={project} />
      )}
      {measure && !isActive(job) && !stopped && <ClipTime measure={measure} />}
    </li>
  );
}
