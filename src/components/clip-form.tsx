import { useId, useRef, useState, type FormEvent } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import type { ChangeResult } from "@/hooks/use-project";
import type { Clip, ClipDraft, ClipField } from "@/lib/engine";
import {
  describeClipFieldError,
  describeNotANumber,
  editableSeconds,
  formatSeconds,
  parseSeconds,
} from "@/lib/project-texts";

const timeFields: { field: ClipField; label: string }[] = [
  { field: "start", label: "Début (s)" },
  { field: "end", label: "Fin (s)" },
];

export function ClipForm({
  clip,
  submitLabel,
  save,
  onSaved,
  onCancel,
}: {
  /** The clip to modify, or nothing to enter a new one. */
  clip?: Clip;
  submitLabel: string;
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

  const start = parseSeconds(times.start);
  const end = parseSeconds(times.end);
  const duration = start !== null && end !== null ? end - start : 0;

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
      const fieldErrors =
        result.refusal?.kind === "invalidClip" ? result.refusal.errors : [];
      const describe = (field: ClipField) =>
        fieldErrors
          .filter((error) => error.field === field)
          .map(describeClipFieldError)
          .join(" ") || undefined;
      setErrors({ start: describe("start"), end: describe("end") });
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
      <div className="flex min-w-48 flex-1 flex-col gap-1.5">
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
      {timeFields.map(({ field, label }) => (
        <div key={field} className="flex w-44 flex-col gap-1.5">
          <Label htmlFor={`${id}-${field}`}>{label}</Label>
          <Input
            id={`${id}-${field}`}
            inputMode="decimal"
            autoComplete="off"
            value={times[field]}
            aria-invalid={errors[field] !== undefined}
            aria-describedby={errors[field] && `${id}-${field}-error`}
            onChange={(event) => {
              setTimes({ ...times, [field]: event.target.value });
              // The end is checked against the start: both errors may be outdated.
              setErrors({});
            }}
          />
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
      <div className="flex w-24 flex-col gap-1.5">
        <span className="leading-none font-medium">Durée</span>
        <output className="flex h-8 items-center tabular-nums">
          {duration > 0 ? formatSeconds(duration) : "–"}
        </output>
      </div>
      <div className="flex gap-2 pt-5">
        <Button type="submit" disabled={saving}>
          {submitLabel}
        </Button>
        {onCancel && (
          <Button type="button" variant="ghost" disabled={saving} onClick={onCancel}>
            Annuler
          </Button>
        )}
      </div>
    </form>
  );
}
