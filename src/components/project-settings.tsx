import { useId, useState, type ReactNode } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Captions,
  CircleAlert,
  ExternalLink,
  FileVideo,
  Folder,
  LoaderCircle,
  TriangleAlert,
  Type,
  type LucideIcon,
} from "lucide-react";

import { ColorPicker, FontSelect, selectStyle } from "@/components/text-look";
import { TranscriptSection } from "@/components/transcript-section";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useFonts, type Fonts } from "@/hooks/use-fonts";
import type { useProject } from "@/hooks/use-project";
import { useSettings } from "@/hooks/use-settings";
import { chooseVideo } from "@/lib/dialogs";
import {
  setDestination,
  setIntro,
  setSubtitles,
  type Capabilities,
  type Language,
  type Project,
  type SubtitleStyle,
} from "@/lib/engine";
import {
  describeProjectError,
  fileName,
  formatDuration,
} from "@/lib/project-texts";

type ProjectState = ReturnType<typeof useProject>;

const languages: Record<Language, string> = { fr: "Français", en: "Anglais" };
const styles: Record<SubtitleStyle, string> = {
  wordGroups: "Groupes de mots",
  highlightedWord: "Mot surligné",
};

/** What applies to every clip of the project, one line for each subject. */
export function ProjectSettings({
  project,
  found,
  activity,
  change,
  replace,
  capabilities,
  setError,
}: {
  project: Project;
  /** The video is still there. */
  found: boolean;
  /** `null` until the dependencies are checked. */
  capabilities: Capabilities | null;
} & Pick<ProjectState, "activity" | "change" | "replace" | "setError">) {
  const fonts = useFonts(setError);
  return (
    <Card className="gap-0 divide-y py-0">
      <SourceRow
        project={project}
        found={found}
        activity={activity}
        replace={replace}
        setError={setError}
      />
      <DestinationRow project={project} change={change} setError={setError} />
      <IntroRow project={project} change={change} fonts={fonts} />
      <SubtitlesRow
        project={project}
        fonts={fonts}
        change={change}
        capabilities={capabilities}
      />
    </Card>
  );
}

function Row({
  Icon,
  label,
  actions,
  children,
  details,
}: {
  Icon: LucideIcon;
  label: string;
  actions: ReactNode;
  children?: ReactNode;
  /** Shown under the line, when there is something to explain. */
  details?: ReactNode;
}) {
  return (
    <section aria-label={label} className="flex flex-col gap-3 px-4 py-2.5">
      <div className="flex min-h-8 flex-wrap items-center gap-x-3 gap-y-2">
        <Icon className="size-4 shrink-0 text-muted-foreground" />
        <span className="w-24 shrink-0 font-medium">{label}</span>
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">{children}</div>
        <div className="flex flex-wrap items-center gap-2">{actions}</div>
      </div>
      {details}
    </section>
  );
}

function SourceRow({
  project,
  found,
  activity,
  replace,
  setError,
}: { project: Project; found: boolean } & Pick<
  ProjectState,
  "activity" | "replace" | "setError"
>) {
  const { source, reference } = project;
  const replacing = activity === "replacing";

  async function choose() {
    try {
      const path = await chooseVideo(
        found ? "Remplacer la vidéo" : "Retrouver la vidéo",
      );
      if (path) await replace(project.id, path);
    } catch (reason) {
      setError(describeProjectError(reason));
    }
  }

  const warnings = [
    !source.hasAudio && "Cette vidéo n'a pas de son : les clips seront muets.",
    source.hdr &&
      "Cette vidéo est en HDR : les couleurs des clips pourront différer.",
  ].filter((warning) => warning !== false);

  return (
    <Row
      Icon={FileVideo}
      label="Vidéo"
      actions={
        <Button
          variant={found ? "ghost" : "default"}
          size="sm"
          disabled={activity !== null}
          onClick={() => void choose()}
        >
          {replacing && <LoaderCircle className="animate-spin" />}
          {replacing
            ? "Analyse…"
            : found
              ? "Remplacer…"
              : "Retrouver la vidéo…"}
        </Button>
      }
      details={
        <>
          {!found && (
            <Alert variant="destructive">
              <CircleAlert />
              <AlertTitle>La vidéo source est introuvable</AlertTitle>
              <AlertDescription>
                Elle a été déplacée ou supprimée, ou son disque n'est pas
                branché. Vos clips sont conservés, mais ne peuvent pas être
                générés.
              </AlertDescription>
            </Alert>
          )}
          {warnings.map((warning) => (
            <Warning key={warning}>{warning}</Warning>
          ))}
        </>
      }
    >
      <span className="truncate" title={source.path}>
        {fileName(source.path)}
      </span>
      {reference && (
        <Button
          variant="ghost"
          size="icon-xs"
          title="Ouvrir sur YouTube"
          aria-label="Ouvrir sur YouTube"
          onClick={() => void openUrl(reference)}
        >
          <ExternalLink />
        </Button>
      )}
      <span className="shrink-0 text-muted-foreground tabular-nums">
        {formatDuration(source.duration)} · {source.width} × {source.height}
      </span>
    </Row>
  );
}

function DestinationRow({
  project,
  change,
  setError,
}: { project: Project } & Pick<ProjectState, "change" | "setError">) {
  const { destination } = project.renderSettings;

  async function choose() {
    try {
      const path = await open({
        title: "Choisir le dossier de destination",
        directory: true,
        defaultPath: destination ?? undefined,
      });
      if (path) await change(() => setDestination(project.id, path));
    } catch (reason) {
      setError(describeProjectError(reason));
    }
  }

  return (
    <Row
      Icon={Folder}
      label="Destination"
      actions={
        <Button
          variant={destination ? "ghost" : "default"}
          size="sm"
          onClick={() => void choose()}
        >
          {destination ? "Modifier…" : "Choisir…"}
        </Button>
      }
    >
      {destination ? (
        <span className="truncate" title={destination}>
          {fileName(destination)}
        </span>
      ) : (
        <span className="text-muted-foreground">
          Où enregistrer les clips ?
        </span>
      )}
    </Row>
  );
}

const introDurations = [2, 3, 4, 5];

function IntroRow({
  project,
  change,
  fonts,
}: { project: Project; fonts: Fonts } & Pick<ProjectState, "change">) {
  const { intro } = project.renderSettings;
  const update = useSettings(intro, change, (settings) =>
    setIntro(project.id, settings),
  );

  return (
    <Row Icon={Type} label="Intro" actions={null}>
      <input
        type="checkbox"
        className="size-4 accent-primary"
        aria-label="Afficher le titre au début des clips"
        checked={intro.enabled}
        onChange={(event) => void update({ enabled: event.target.checked })}
      />
      {intro.enabled ? (
        <>
          <select
            className={selectStyle}
            aria-label="Durée de l'intro"
            title="Durée de l'intro"
            value={intro.seconds}
            onChange={(event) =>
              void update({ seconds: Number(event.target.value) })
            }
          >
            {introDurations.map((seconds) => (
              <option key={seconds} value={seconds}>
                {seconds} s
              </option>
            ))}
          </select>
          <FontSelect
            label="Police du titre"
            value={intro.font}
            fonts={fonts}
            onChange={(font) => void update({ font })}
          />
          <ColorPicker
            label="Couleur de l'étiquette du titre"
            value={intro.color}
            onChange={(color) => void update({ color })}
          />
        </>
      ) : (
        <span className="text-muted-foreground">
          Afficher le titre au début des clips
        </span>
      )}
    </Row>
  );
}

function SubtitlesRow({
  project,
  fonts,
  change,
  capabilities,
}: {
  project: Project;
  fonts: Fonts;
  capabilities: Capabilities | null;
} & Pick<ProjectState, "change">) {
  const id = useId();
  const [importing, setImporting] = useState(false);
  const { subtitles } = project.renderSettings;
  const problem = describeUnavailable(project, capabilities);

  const highlightingUnavailable =
    !project.source.hasAudio ||
    Boolean(capabilities?.generation && !capabilities.highlighting);
  // When the voice cannot be transcribed at all, the problem already says so.
  const explainsHighlighting =
    subtitles.enabled && !problem && highlightingUnavailable;
  const ignoresTranscript =
    subtitles.enabled &&
    !problem &&
    subtitles.style === "highlightedWord" &&
    project.transcript !== null;

  const update = useSettings(subtitles, change, (settings) =>
    setSubtitles(project.id, settings),
  );

  return (
    <Row
      Icon={Captions}
      label="Sous-titres"
      actions={
        subtitles.enabled &&
        !project.transcript && (
          <Button
            variant="ghost"
            size="sm"
            disabled={importing}
            title="Utiliser un texte que vous avez déjà, au lieu de transcrire la voix"
            onClick={() => setImporting(true)}
          >
            Importer un transcript…
          </Button>
        )
      }
      details={
        <>
          {problem && (
            <Warning id={`${id}-problem`}>
              {problem}{" "}
              {subtitles.enabled &&
                "Désactivez les sous-titres pour générer les clips sans texte."}
            </Warning>
          )}
          {explainsHighlighting && (
            <Warning id={`${id}-highlighting`}>
              Le modèle Whisper choisi ne permet pas de surligner les mots. Vous
              pouvez en choisir un autre dans les réglages.
            </Warning>
          )}
          {ignoresTranscript && (
            <Warning>
              Votre transcript n'est pas utilisé avec le style « Mot surligné ».
            </Warning>
          )}
          {(importing || (subtitles.enabled && project.transcript)) && (
            <TranscriptSection
              project={project}
              change={change}
              importing={importing}
              setImporting={setImporting}
            />
          )}
        </>
      }
    >
      <input
        type="checkbox"
        className="size-4 accent-primary"
        aria-label="Activer les sous-titres"
        aria-describedby={problem ? `${id}-problem` : undefined}
        checked={subtitles.enabled}
        onChange={(event) => void update({ enabled: event.target.checked })}
      />
      {subtitles.enabled ? (
        <>
          <select
            className={selectStyle}
            aria-label="Langue parlée"
            value={subtitles.language}
            onChange={(event) =>
              void update({ language: event.target.value as Language })
            }
          >
            {(Object.keys(languages) as Language[]).map((language) => (
              <option key={language} value={language}>
                {languages[language]}
              </option>
            ))}
          </select>
          <select
            className={selectStyle}
            aria-label="Style des sous-titres"
            aria-describedby={
              explainsHighlighting ? `${id}-highlighting` : undefined
            }
            value={subtitles.style}
            onChange={(event) =>
              void update({ style: event.target.value as SubtitleStyle })
            }
          >
            {(Object.keys(styles) as SubtitleStyle[]).map((style) => (
              <option
                key={style}
                value={style}
                disabled={style === "highlightedWord" && highlightingUnavailable}
              >
                {styles[style]}
              </option>
            ))}
          </select>
          <FontSelect
            label="Police des sous-titres"
            value={subtitles.font}
            fonts={fonts}
            onChange={(font) => void update({ font })}
          />
          {subtitles.style === "highlightedWord" && (
            <ColorPicker
              label="Couleur du surlignage"
              value={subtitles.highlightColor}
              onChange={(highlightColor) => void update({ highlightColor })}
            />
          )}
        </>
      ) : (
        <span className="text-muted-foreground">Désactivés</span>
      )}
    </Row>
  );
}

function Warning({ id, children }: { id?: string; children: ReactNode }) {
  return (
    <p id={id} className="flex items-start gap-2">
      <TriangleAlert className="mt-0.5 size-4 shrink-0 text-amber-600" />
      <span>{children}</span>
    </p>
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
    return "Les sous-titres sont indisponibles : les réglages expliquent ce qui manque.";
  }
  if (project.source.hasAudio && capabilities.transcription) return null;
  const reason = project.source.hasAudio
    ? "La voix ne peut pas être transcrite : les réglages expliquent ce qui manque."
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
