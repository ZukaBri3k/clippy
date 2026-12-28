import { useId } from "react";
import { TriangleAlert } from "lucide-react";

import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { TranscriptSection } from "@/components/transcript-section";
import { Label } from "@/components/ui/label";
import type { useProject } from "@/hooks/use-project";
import {
  setSubtitles,
  type Capabilities,
  type Language,
  type Project,
  type SubtitleSettings,
} from "@/lib/engine";

const languages: Record<Language, string> = { fr: "Français", en: "Anglais" };

export function SubtitlesCard({
  project,
  change,
  capabilities,
}: {
  project: Project;
  /** `null` until the dependencies are checked. */
  capabilities: Capabilities | null;
} & Pick<ReturnType<typeof useProject>, "change">) {
  const id = useId();
  const { subtitles } = project.renderSettings;
  const problem = describeUnavailable(project, capabilities);

  const update = (changed: Partial<SubtitleSettings>) =>
    void change(() => setSubtitles(project.id, { ...subtitles, ...changed }));

  return (
    <Card>
      <CardHeader>
        <CardTitle>Sous-titres</CardTitle>
        <CardDescription>
          Le texte est incrusté dans les clips par groupes de mots. Il vient de
          votre transcript, ou de la voix transcrite sur votre Mac.
        </CardDescription>
        <CardAction className="flex flex-wrap items-center justify-end gap-x-6 gap-y-2">
          <div className="flex items-center gap-2">
            <Label htmlFor={`${id}-language`}>Langue parlée</Label>
            <select
              id={`${id}-language`}
              className="h-8 rounded-lg border bg-background px-2 text-sm disabled:opacity-50"
              disabled={!subtitles.enabled}
              value={subtitles.language}
              onChange={(event) =>
                update({ language: event.target.value as Language })
              }
            >
              {(Object.keys(languages) as Language[]).map((language) => (
                <option key={language} value={language}>
                  {languages[language]}
                </option>
              ))}
            </select>
          </div>
          <div className="flex items-center gap-2">
            <input
              id={`${id}-enabled`}
              type="checkbox"
              className="size-4 accent-primary"
              checked={subtitles.enabled}
              aria-describedby={problem ? `${id}-problem` : undefined}
              onChange={(event) => update({ enabled: event.target.checked })}
            />
            <Label htmlFor={`${id}-enabled`}>Activer</Label>
          </div>
        </CardAction>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        {problem && (
          <p id={`${id}-problem`} className="flex items-start gap-2 text-sm">
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-amber-600" />
            <span>
              {problem}{" "}
              {subtitles.enabled
                ? "Désactivez les sous-titres pour générer les clips sans texte."
                : "Les clips peuvent être générés sans sous-titres."}
            </span>
          </p>
        )}
        <TranscriptSection project={project} change={change} />
      </CardContent>
    </Card>
  );
}

/** What limits the subtitles for now, or `null` when they can always be made. */
function describeUnavailable(
  project: Project,
  capabilities: Capabilities | null,
): string | null {
  // Without FFmpeg nothing can be generated, which is explained elsewhere.
  if (!capabilities?.generation) return null;
  if (!capabilities.subtitles) {
    return "Les sous-titres sont indisponibles : l'onglet « Dépendances » explique ce qui manque.";
  }
  if (project.source.hasAudio && capabilities.transcription) return null;
  const reason = project.source.hasAudio
    ? "La voix ne peut pas être transcrite : l'onglet « Dépendances » explique ce qui manque."
    : "Cette vidéo n'a pas de son à transcrire.";
  switch (project.transcript?.format) {
    case undefined:
      return `${reason} Les sous-titres demandent un transcript.`;
    case "srt":
      return `${reason} Seuls les clips couverts par le transcript peuvent avoir des sous-titres.`;
    case "timedText":
      return `${reason} Seuls les clips couverts par le transcript peuvent avoir des sous-titres, qui seront approximatifs : il n'est précis qu'à la seconde.`;
  }
}
