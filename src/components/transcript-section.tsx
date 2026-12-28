import { useId, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { CircleAlert, FileText, TriangleAlert } from "lucide-react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import type { ChangeResult, useProject } from "@/hooks/use-project";
import {
  importTranscript,
  readTranscriptFile,
  removeTranscript,
  type IgnoredLine,
  type Project,
  type Transcript,
} from "@/lib/engine";
import {
  describeProjectError,
  formatDuration,
  type ErrorText,
} from "@/lib/project-texts";

const example = `0:00 Bonjour à tous
0:04 Aujourd'hui, on parle des baleines

ou le contenu d'un fichier SRT`;

/** The transcript of the project, and the form that gives or replaces it. */
export function TranscriptSection({
  project,
  change,
}: { project: Project } & Pick<ReturnType<typeof useProject>, "change">) {
  const [importing, setImporting] = useState(false);
  const [removing, setRemoving] = useState(false);
  const { transcript } = project;

  return (
    <section aria-label="Transcript" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <FileText className="size-4 shrink-0 text-muted-foreground" />
        <p className="min-w-60 flex-1 text-sm">
          {transcript
            ? describeTranscript(transcript)
            : "Aucun transcript. Si vous avez déjà le texte de la vidéo, importez-le."}
        </p>
        <Button
          variant="outline"
          size="sm"
          disabled={importing}
          onClick={() => setImporting(true)}
        >
          {transcript ? "Remplacer…" : "Importer un transcript…"}
        </Button>
        {transcript && (
          <Button
            variant="outline"
            size="sm"
            disabled={removing}
            onClick={async () => {
              setRemoving(true);
              await change(() => removeTranscript(project.id));
              setRemoving(false);
            }}
          >
            Retirer
          </Button>
        )}
      </div>
      {importing && (
        <TranscriptImport
          save={(text) => change(() => importTranscript(project.id, text))}
          onClose={() => setImporting(false)}
        />
      )}
      {transcript && transcript.ignored.length > 0 && (
        <Alert>
          <TriangleAlert />
          <AlertTitle>
            {transcript.ignored.length === 1
              ? "1 ligne n'a pas été comprise"
              : `${transcript.ignored.length} lignes n'ont pas été comprises`}
          </AlertTitle>
          <AlertDescription className="min-w-0 break-words">
            <p>
              Leur texte n'apparaîtra pas dans les sous-titres. Pour les
              corriger, modifiez le transcript puis remplacez-le.
            </p>
            <IgnoredLines lines={transcript.ignored} />
          </AlertDescription>
        </Alert>
      )}
    </section>
  );
}

/** A file is shown before it is imported, so that it can be corrected on the spot. */
function TranscriptImport({
  save,
  onClose,
}: {
  save: (text: string) => Promise<ChangeResult>;
  onClose: () => void;
}) {
  const id = useId();
  const [text, setText] = useState("");
  const [error, setError] = useState<
    (ErrorText & { lines?: IgnoredLine[] }) | null
  >(null);
  const [busy, setBusy] = useState(false);

  async function chooseFile() {
    setBusy(true);
    try {
      const path = await open({
        title: "Choisir un transcript",
        multiple: false,
        directory: false,
        filters: [{ name: "Transcript", extensions: ["srt", "txt"] }],
      });
      if (path) {
        setText(await readTranscriptFile(path));
        setError(null);
      }
    } catch (reason) {
      setError(describeProjectError(reason));
    } finally {
      setBusy(false);
    }
  }

  async function submit() {
    setBusy(true);
    setError(null);
    const result = await save(text);
    setBusy(false);
    if (result.saved) {
      onClose();
    } else if (result.refusal) {
      setError({
        ...describeProjectError(result.refusal),
        lines:
          result.refusal.kind === "noTranscriptEntry"
            ? result.refusal.ignored
            : undefined,
      });
    }
  }

  return (
    <div className="flex flex-col gap-3 rounded-lg border p-3">
      <div className="flex items-end justify-between gap-3">
        <Label htmlFor={`${id}-text`}>
          Collez un transcript avec ses repères temporels, ou choisissez un
          fichier SRT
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
            {error.lines && <IgnoredLines lines={error.lines} />}
          </AlertDescription>
        </Alert>
      )}
      <div className="flex flex-wrap gap-2">
        <Button
          disabled={busy || text.trim() === ""}
          onClick={() => void submit()}
        >
          Importer
        </Button>
        <Button variant="ghost" disabled={busy} onClick={onClose}>
          Annuler
        </Button>
      </div>
    </div>
  );
}

/** A long text without any time would fill the page. */
const MAX_LINES = 200;

function IgnoredLines({ lines }: { lines: IgnoredLine[] }) {
  const hidden = lines.length - MAX_LINES;
  return (
    <ul className="max-h-48 overflow-y-auto">
      {lines.slice(0, MAX_LINES).map(({ line, text }) => (
        <li key={line}>
          Ligne {line} : « {text} »
        </li>
      ))}
      {hidden > 0 && <li>Et {hidden} de plus.</li>}
    </ul>
  );
}

function describeTranscript({ format, entries }: Transcript): string {
  const count =
    entries.length === 1 ? "1 passage" : `${entries.length} passages`;
  const first = formatDuration(entries[0].start);
  const last = entries[entries.length - 1];
  const end = formatDuration(last.end ?? last.start);
  return format === "srt"
    ? `Transcript SRT : ${count}, de ${first} à ${end}. Il remplace la transcription dans les clips qu'il couvre.`
    : `Transcript collé : ${count}, de ${first} à ${end}. Précis à la seconde, il ne sert que si la transcription est indisponible.`;
}
