import { useState } from "react";
import { FileText, TriangleAlert } from "lucide-react";

import { TextImport } from "@/components/text-import";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import type { useProject } from "@/hooks/use-project";
import {
  importTranscript,
  readTranscriptFile,
  removeTranscript,
  type IgnoredLine,
  type Project,
  type Transcript,
} from "@/lib/engine";
import { formatDuration } from "@/lib/project-texts";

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
        <TextImport
          label="Collez un transcript avec ses repères temporels, ou choisissez un fichier SRT"
          example={example}
          file={{
            title: "Choisir un transcript",
            filter: { name: "Transcript", extensions: ["srt", "txt"] },
            read: readTranscriptFile,
          }}
          describeDetails={(refusal) =>
            refusal.kind === "noTranscriptEntry" && (
              <IgnoredLines lines={refusal.ignored} />
            )
          }
          actions={[
            {
              label: "Importer",
              save: (text) => change(() => importTranscript(project.id, text)),
            },
          ]}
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
