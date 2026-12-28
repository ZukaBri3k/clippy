import { useId, useState, type ReactNode } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { CircleAlert } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import type { ChangeResult, Refusal } from "@/hooks/use-project";
import { describeProjectError, type ErrorText } from "@/lib/project-texts";

/** Imports a text, pasted or read from a file. A file is shown before it is imported, so
 * that its errors can be corrected on the spot. */
export function TextImport({
  label,
  example,
  file,
  describeDetails,
  actions,
  onClose,
}: {
  label: string;
  example: string;
  file: {
    title: string;
    filter: { name: string; extensions: string[] };
    read: (path: string) => Promise<string>;
  };
  /** The list shown under the reason of a refusal. */
  describeDetails: (refusal: Refusal) => ReactNode;
  /** The ways to import the text, the usual one first. */
  actions: {
    label: string;
    destructive?: boolean;
    save: (text: string) => Promise<ChangeResult>;
  }[];
  onClose: () => void;
}) {
  const id = useId();
  const [text, setText] = useState("");
  const [error, setError] = useState<
    (ErrorText & { details?: ReactNode }) | null
  >(null);
  const [busy, setBusy] = useState(false);

  async function chooseFile() {
    setBusy(true);
    try {
      const path = await open({
        title: file.title,
        multiple: false,
        directory: false,
        filters: [file.filter],
      });
      if (path) {
        setText(await file.read(path));
        setError(null);
      }
    } catch (reason) {
      setError(describeProjectError(reason));
    } finally {
      setBusy(false);
    }
  }

  async function submit(save: (text: string) => Promise<ChangeResult>) {
    setBusy(true);
    setError(null);
    const result = await save(text);
    setBusy(false);
    if (result.saved) {
      onClose();
    } else if (result.refusal) {
      setError({
        ...describeProjectError(result.refusal),
        details: describeDetails(result.refusal),
      });
    }
  }

  return (
    <div className="flex flex-col gap-3 rounded-lg border p-3">
      <div className="flex items-end justify-between gap-3">
        <Label htmlFor={`${id}-text`}>{label}</Label>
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
        id={`${id}-text`}
        className="h-48 resize-y font-mono"
        value={text}
        placeholder={example}
        spellCheck={false}
        autoCorrect="off"
        autoCapitalize="off"
        autoFocus
        readOnly={busy}
        aria-invalid={error !== null}
        aria-describedby={error ? `${id}-error` : undefined}
        onChange={(event) => setText(event.target.value)}
      />
      {error && (
        <Alert id={`${id}-error`} variant="destructive">
          <CircleAlert />
          <AlertTitle>{error.title}</AlertTitle>
          <AlertDescription className="min-w-0 break-words">
            <p>{error.text}</p>
            {error.details}
          </AlertDescription>
        </Alert>
      )}
      <div className="flex flex-wrap gap-2">
        {actions.map(({ label, destructive, save }) => (
          <Button
            key={label}
            variant={destructive ? "destructive" : "default"}
            disabled={busy || text.trim() === ""}
            onClick={() => void submit(save)}
          >
            {label}
          </Button>
        ))}
        <Button variant="ghost" disabled={busy} onClick={onClose}>
          Annuler
        </Button>
      </div>
    </div>
  );
}
