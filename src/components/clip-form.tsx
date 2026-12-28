import { useId, useRef, useState, type FormEvent } from "react";

import { MapPin } from "lucide-react";

import { ExtractButton } from "@/components/extract-button";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import type { Player } from "@/hooks/use-player";
import type { ChangeResult } from "@/hooks/use-project";
import type {
  Clip,
  ClipDraft,
  ClipField,
  ClipFieldError,
  ProjectError,
} from "@/lib/engine";
import {
  describeClipFieldError,
  describeNotANumber,
  editableSeconds,
  formatSeconds,
  parseSeconds,
} from "@/lib/project-texts";

const timeFields: {
  field: ClipField;
  label: string;
  goTo: string;
  assign: string;
}[] = [
  {
    field: "start",
    label: "Début (s)",
    goTo: "Aller au début",
    assign: "Placer le début à la position du lecteur",
  },
  {
    field: "end",
    label: "Fin (s)",
    goTo: "Aller à la fin",
    assign: "Placer la fin à la position du lecteur",
  },
];

export function ClipForm({
  clip,
  submitLabel,
  player,
  check,
  save,
  onSaved,
  onCancel,
}: {
  /** The clip to modify, or nothing to enter a new one. */
  clip?: Clip;
  submitLabel: string;
  player: Player;
  /** Rejects with a `ProjectError` when the clip breaks a rule. */
  check: (draft: ClipDraft) => Promise<void>;
  save: (draft: ClipDraft) => Promise<ChangeResult>;
  onSaved?: () => void;
  onCancel?: () => void;
}) {
  const id = useId();
  const titleInput = useRef<HTMLInputElement>(null);
  const [title, setTitle] = useState(clip?.title ?? "");
  const [times, setTimes] = useState({
    start: clip ? editableSeconds(clip.start) : "",
    end: clip ? editableSeconds(clip.end) : "",
  });
  const [errors, setErrors] = useState<Partial<Record<ClipField, string>>>({});
  const [saving, setSaving] = useState(false);

  /** Changes with the times, so that a late check of older ones is ignored. */
  const timesVersion = useRef(0);

  const start = parseSeconds(times.start);
  const end = parseSeconds(times.end);
  const limits = { start, end };
  const duration = start !== null && end !== null ? end - start : 0;

  function changeTime(field: ClipField, text: string) {
    timesVersion.current += 1;
    setTimes({ ...times, [field]: text });
    // The end is checked against the start: both errors may be outdated.
    setErrors({});
  }

  function showErrors(fieldErrors: ClipFieldError[]) {
    const describe = (field: ClipField) =>
      fieldErrors
        .filter((error) => error.field === field)
        .map(describeClipFieldError)
        .join(" ") || undefined;
    setErrors({ start: describe("start"), end: describe("end") });
  }

  /** Gives the position of the player to one limit, and checks the clip at once. */
  async function assignPosition(field: ClipField) {
    const position = player.controls.position();
    changeTime(field, editableSeconds(position));
    const updated = { ...limits, [field]: position };
    if (updated.start === null || updated.end === null) return;
    const version = timesVersion.current;
    try {
      await check({ title, start: updated.start, end: updated.end });
    } catch (reason) {
      const error = reason as ProjectError;
      // Any other failure is reported when the clip is saved.
      if (error?.kind === "invalidClip" && version === timesVersion.current) {
        showErrors(error.errors);
      }
    }
  }

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (saving) return;
    if (start === null || end === null) {
      setErrors({
        start: start === null ? describeNotANumber(times.start) : undefined,
        end: end === null ? describeNotANumber(times.end) : undefined,
      });
      return;
    }

    setSaving(true);
    const result = await save({ title, start, end });
    setSaving(false);
    if (!result.saved) {
      showErrors(
        result.refusal?.kind === "invalidClip" ? result.refusal.errors : [],
      );
      return;
    }
    if (!clip) {
      setTitle("");
      setTimes({ start: "", end: "" });
      titleInput.current?.focus();
    }
    onSaved?.();
  }

  return (
    <form
      className="flex flex-wrap items-start gap-3"
      onSubmit={(event) => void submit(event)}
    >
      <div className="flex basis-full flex-col gap-1.5">
        <Label htmlFor={`${id}-title`}>Titre</Label>
        <Input
          ref={titleInput}
          id={`${id}-title`}
          value={title}
          placeholder="Facultatif"
          autoComplete="off"
          autoFocus={clip !== undefined}
          onChange={(event) => setTitle(event.target.value)}
        />
      </div>
      {timeFields.map(({ field, label, goTo, assign }) => (
        <div key={field} className="flex min-w-48 flex-1 flex-col gap-1.5">
          <Label htmlFor={`${id}-${field}`}>{label}</Label>
          <Input
            id={`${id}-${field}`}
            inputMode="decimal"
            autoComplete="off"
            value={times[field]}
            aria-invalid={errors[field] !== undefined}
            aria-describedby={errors[field] && `${id}-${field}-error`}
            onChange={(event) => changeTime(field, event.target.value)}
          />
          <div className="flex gap-1">
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={!player.playable}
              title={assign}
              aria-label={assign}
              onClick={() => void assignPosition(field)}
            >
              <MapPin />
              Placer ici
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              disabled={!player.playable || limits[field] === null}
              title={goTo}
              aria-label={goTo}
              onClick={() => player.controls.goTo(limits[field] ?? 0)}
            >
              Y aller
            </Button>
          </div>
          {errors[field] && (
            <p
              id={`${id}-${field}-error`}
              role="alert"
              className="text-xs text-destructive"
            >
              {errors[field]}
            </p>
          )}
        </div>
      ))}
      <div className="flex basis-full flex-wrap items-center gap-2">
        <span className="font-medium">Durée</span>
        <output className="mr-auto tabular-nums">
          {duration > 0 ? formatSeconds(duration) : "–"}
        </output>
        <Button type="submit" disabled={saving}>
          {submitLabel}
        </Button>
        <ExtractButton player={player} start={start} end={end} />
        {onCancel && (
          <Button
            type="button"
            variant="ghost"
            disabled={saving}
            onClick={onCancel}
          >
            Annuler
          </Button>
        )}
      </div>
    </form>
  );
}
