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

  const highlightingUnavailable =
    !project.source.hasAudio ||
    Boolean(capabilities?.generation && !capabilities.highlighting);
  // When the voice cannot be transcribed at all, the problem above says so.
  const explainsHighlighting =
    subtitles.enabled && !problem && highlightingUnavailable;
  const ignoresTranscript =
    subtitles.enabled &&
    !problem &&
    subtitles.style === "highlightedWord" &&
    project.transcript !== null;

  const update = (changed: Partial<SubtitleSettings>) =>
    void change(() => setSubtitles(project.id, { ...subtitles, ...changed }));

  return (
    <Card>
      <CardHeader>
        <CardTitle>Sous-titres</CardTitle>
        <CardDescription>
          Le texte vient de votre transcript, ou de la voix transcrite sur votre
          Mac, puis il est incrusté dans les clips.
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
        {ignoresTranscript && (
          <p className="text-sm text-muted-foreground">
            Votre transcript n'est pas utilisé avec le style « Mot surligné » :
            il ne donne pas le temps de chaque mot, donc la voix est transcrite
            sur votre Mac.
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
  const { subtitles } = project.renderSettings;
  if (subtitles.enabled && subtitles.style === "highlightedWord") {
    const other = project.transcript
      ? "Choisissez le style par groupes de mots pour utiliser votre transcript."
      : "Avec le style par groupes de mots, un transcript peut la remplacer.";
    return `${reason} Le style « Mot surligné » demande toujours la transcription de la voix. ${other}`;
  }
  switch (project.transcript?.format) {
    case undefined:
      return `${reason} Les sous-titres demandent un transcript.`;
    case "srt":
      return `${reason} Seuls les clips couverts par le transcript peuvent avoir des sous-titres.`;
    case "timedText":
      return `${reason} Seuls les clips couverts par le transcript peuvent avoir des sous-titres, qui seront approximatifs : il n'est précis qu'à la seconde.`;
  }
}
