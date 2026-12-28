import { TextImport } from "@/components/text-import";
import type { ChangeResult } from "@/hooks/use-project";
import { readClipsFile, type ImportMode } from "@/lib/engine";
import { describeImportError } from "@/lib/project-texts";

const example = `{
  "clips": [
    { "title": "L'accroche", "start": 12.5, "end": 48 }
  ]
}`;

/** Imports clips from a JSON text. */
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
  const append = (json: string) => save(json, "append");
  const replace = (json: string) => save(json, "replace");
  return (
    <section aria-label="Importer des clips">
      <TextImport
        label="Collez une liste de clips en JSON, ou choisissez un fichier"
        example={example}
        file={{
          title: "Choisir une liste de clips",
          filter: { name: "JSON", extensions: ["json", "txt"] },
          read: readClipsFile,
        }}
        describeDetails={(refusal) =>
          refusal.kind === "invalidImport" && (
            <ul className="max-h-64 list-disc overflow-y-auto pl-4">
              {refusal.errors.map((error, index) => (
                <li key={index}>{describeImportError(error)}</li>
              ))}
            </ul>
          )
        }
        actions={
          hasClips
            ? [
                { label: "Ajouter à la liste", save: append },
                {
                  label: "Remplacer la liste",
                  destructive: true,
                  save: replace,
                },
              ]
            : [{ label: "Importer", save: append }]
        }
        onClose={onClose}
      />
    </section>
  );
}
