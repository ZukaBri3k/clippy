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
import { Label } from "@/components/ui/label";
import type { useProject } from "@/hooks/use-project";
import {
  setSubtitles,
  type Capabilities,
  type Language,
  type Project,
  type SubtitleSettings,
  type SubtitleStyle,
} from "@/lib/engine";

const languages: Record<Language, string> = { fr: "Français", en: "Anglais" };
const styles: Record<SubtitleStyle, string> = {
  wordGroups: "Groupes de mots",
  highlightedWord: "Mot surligné",
};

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

  // When the voice cannot be transcribed at all, the problem above says so.
  const highlightingUnavailable = Boolean(
    capabilities?.transcription && !capabilities.highlighting,
  );
  const explainsHighlighting =
    subtitles.enabled && !problem && highlightingUnavailable;

  const update = (changed: Partial<SubtitleSettings>) =>
    void change(() => setSubtitles(project.id, { ...subtitles, ...changed }));

  return (
    <Card>
      <CardHeader>
        <CardTitle>Sous-titres</CardTitle>
        <CardDescription>
          La voix est transcrite sur votre Mac, puis le texte est incrusté dans
          les clips.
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
            <Label htmlFor={`${id}-style`}>Style</Label>
            <select
              id={`${id}-style`}
              className="h-8 rounded-lg border bg-background px-2 text-sm disabled:opacity-50"
              disabled={!subtitles.enabled}
              value={subtitles.style}
              aria-describedby={
                explainsHighlighting ? `${id}-highlighting` : undefined
              }
              onChange={(event) =>
                update({ style: event.target.value as SubtitleStyle })
              }
            >
              {(Object.keys(styles) as SubtitleStyle[]).map((style) => (
                <option
                  key={style}
                  value={style}
                  disabled={
                    style === "highlightedWord" && highlightingUnavailable
                  }
                >
                  {styles[style]}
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
      {(problem || explainsHighlighting) && (
        <CardContent className="space-y-2">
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
          {explainsHighlighting && (
            <p
              id={`${id}-highlighting`}
              className="text-sm text-muted-foreground"
            >
              Le surlignage du mot prononcé est indisponible : le modèle Whisper
              choisi ne situe pas chaque mot dans le temps. Choisissez un autre
              modèle dans l'onglet « Dépendances ». Le style par groupes de mots
              reste utilisable.
            </p>
          )}
        </CardContent>
      )}
    </Card>
  );
}

/** Why the subtitles cannot be made for now, or `null` when they can. */
function describeUnavailable(
  project: Project,
  capabilities: Capabilities | null,
): string | null {
  if (!project.source.hasAudio) {
    return "Cette vidéo n'a pas de son à transcrire.";
  }
  // Without FFmpeg nothing can be generated, which is explained elsewhere.
  if (!capabilities?.generation || capabilities.transcription) return null;
  return "Les sous-titres sont indisponibles : l'onglet « Dépendances » explique ce qui manque.";
}
