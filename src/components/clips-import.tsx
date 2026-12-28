import { useId, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { CircleAlert } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import type { ChangeResult } from "@/hooks/use-project";
import { readClipsFile, type ImportMode } from "@/lib/engine";
import {
  describeImportError,
  describeProjectError,
  type ErrorText,
} from "@/lib/project-texts";

const example = `{
  "clips": [
    { "title": "L'accroche", "start": 12.5, "end": 48 }
  ]
}`;

/** Imports a JSON text, pasted or read from a file. A file is shown before it is
 * imported, so that its errors can be corrected on the spot. */
export function ClipsImport({
  hasClips,
  save,
  onClose,
}: {
  /** The user then chooses between adding and replacing. */
  hasClips: boolean;
  save: (json: string, mode: ImportMode) => Promise<ChangeResult>;
  onClose: () => void;
}) {
  const id = useId();
  const [json, setJson] = useState("");
  const [error, setError] = useState<(ErrorText & { list?: string[] }) | null>(
    null,
  );
  const [busy, setBusy] = useState(false);

  async function chooseFile() {
    setBusy(true);
    try {
      const path = await open({
        title: "Choisir une liste de clips",
        multiple: false,
        directory: false,
        filters: [{ name: "JSON", extensions: ["json", "txt"] }],
      });
      if (path) {
        setJson(await readClipsFile(path));
        setError(null);
      }
    } catch (reason) {
      setError(describeProjectError(reason));
    } finally {
      setBusy(false);
    }
  }

  async function submit(mode: ImportMode) {
    setBusy(true);
    setError(null);
    const result = await save(json, mode);
    setBusy(false);
    if (result.saved) {
      onClose();
    } else if (result.refusal) {
      setError({
        ...describeProjectError(result.refusal),
        list:
          result.refusal.kind === "invalidImport"
            ? result.refusal.errors.map(describeImportError)
            : undefined,
      });
    }
  }

  const disabled = busy || json.trim() === "";
  return (
    <section
      aria-label="Importer des clips"
      className="flex flex-col gap-3 rounded-lg border p-3"
    >
      <div className="flex items-end justify-between gap-3">
        <Label htmlFor={`${id}-json`}>
          Collez une liste de clips en JSON, ou choisissez un fichier
        </Label>
        <Button
          variant="outline"
          size="sm"
          disabled={busy}
          onClick={() => void chooseFile()}
        >
          Choisir un fichier…
        </Button>
      </div>
      <Textarea
        id={`${id}-json`}
        className="h-48 resize-y font-mono"
        value={json}
        placeholder={example}
        spellCheck={false}
        autoCorrect="off"
        autoCapitalize="off"
        autoFocus
        readOnly={busy}
        aria-invalid={error !== null}
        aria-describedby={error ? `${id}-error` : undefined}
        onChange={(event) => setJson(event.target.value)}
      />
      {error && (
        <Alert id={`${id}-error`} variant="destructive">
          <CircleAlert />
          <AlertTitle>{error.title}</AlertTitle>
          <AlertDescription className="min-w-0 break-words">
            <p>{error.text}</p>
            {error.list && (
              <ul className="max-h-64 list-disc overflow-y-auto pl-4">
                {error.list.map((text, index) => (
                  <li key={index}>{text}</li>
                ))}
              </ul>
            )}
          </AlertDescription>
        </Alert>
      )}
      <div className="flex flex-wrap gap-2">
        <Button disabled={disabled} onClick={() => void submit("append")}>
          {hasClips ? "Ajouter à la liste" : "Importer"}
        </Button>
        {hasClips && (
          <Button
            variant="destructive"
            disabled={disabled}
            onClick={() => void submit("replace")}
          >
            Remplacer la liste
          </Button>
        )}
        <Button variant="ghost" disabled={busy} onClick={onClose}>
          Annuler
        </Button>
      </div>
    </section>
  );
}
