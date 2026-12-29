import type {
  Dependency,
  Impact,
  Problem,
  ProjectError,
} from "@/lib/engine";
import { describeProjectError, type ErrorText } from "@/lib/project-texts";

export const dependencyTexts: Record<
  Dependency,
  { name: string; role: string }
> = {
  ffmpeg: { name: "FFmpeg", role: "Découpe, recadre et encode les clips." },
  ffprobe: { name: "FFprobe", role: "Lit les caractéristiques des vidéos." },
  libx264: { name: "Encodeur libx264", role: "Produit l'image en H.264." },
  aac: { name: "Encodeur AAC", role: "Produit le son des clips." },
  assFilter: {
    name: "Filtre ass",
    role: "Incruste les sous-titres dans l'image.",
  },
  whisperCli: {
    name: "whisper.cpp",
    role: "Transcrit la voix sur votre Mac.",
  },
  whisperModel: {
    name: "Modèle Whisper",
    role: "Fichier de reconnaissance vocale utilisé par whisper.cpp.",
  },
  ytDlp: { name: "yt-dlp", role: "Télécharge les vidéos YouTube." },
};

export const impactTexts: Record<Impact, string> = {
  generationBlocked: "La génération des clips est bloquée.",
  subtitlesUnavailable:
    "Les sous-titres sont indisponibles. L'export sans sous-titres reste possible.",
  transcriptRequired:
    "Les sous-titres ne sont possibles qu'à partir d'un transcript que vous fournissez.",
  youtubeUnavailable:
    "Les liens YouTube ne peuvent pas être téléchargés. Tout le reste fonctionne.",
};

export type Remedy = {
  text: string;
  /** Command to run in a terminal. */
  command?: string;
  /** Page to open in the browser. */
  link?: { label: string; url: string };
};

const installFfmpeg = "brew install ffmpeg-full";

const chooseModel: Remedy = {
  text: "Téléchargez le modèle conseillé (574 Mo) : l'application l'utilise dès qu'il est arrivé. Pour en utiliser un autre, multilingue, choisissez son fichier dans « Emplacements ».",
  link: {
    label: "Voir les autres modèles",
    url: "https://huggingface.co/ggerganov/whisper.cpp/tree/main",
  },
};

export function describeProblem(problem: Problem): {
  title: string;
  remedy: Remedy;
} {
  switch (problem.kind) {
    case "notFound":
      return {
        title: "Introuvable",
        remedy: {
          text: "Installez ffmpeg-full avec Homebrew, puis relancez la vérification. S'il est déjà installé ailleurs, choisissez le programme ffmpeg dans « Emplacements » : FFprobe est cherché dans le même dossier.",
          command: installFfmpeg,
        },
      };
    case "ytDlpNotFound":
      return {
        title: "Introuvable",
        remedy: {
          text: "Installez yt-dlp avec Homebrew, puis relancez la vérification.",
          command: "brew install yt-dlp",
        },
      };
    case "whisperCliNotFound":
      return {
        title: "Introuvable ou trop ancien",
        remedy: {
          text: "Installez whisper.cpp avec Homebrew, ou mettez-le à jour, puis relancez la vérification. ffmpeg-full l'installe normalement avec lui.",
          command: "brew install whisper.cpp",
        },
      };
    case "ffmpegNotFound":
      return {
        title: "Non vérifiable sans FFmpeg",
        remedy: { text: "Installez d'abord FFmpeg, comme indiqué plus haut." },
      };
    case "notIncluded":
      return {
        title: "Absent de ce FFmpeg",
        remedy: {
          text: "Installez ffmpeg-full, qui contient cet élément. Si vous avez choisi un autre FFmpeg, revenez ensuite à la recherche automatique.",
          command: installFfmpeg,
        },
      };
    case "queryFailed":
      return {
        title: "Vérification impossible",
        remedy: {
          text: "FFmpeg n'a pas répondu correctement. Relancez la vérification ; si le problème persiste, réinstallez ffmpeg-full.",
          command: "brew reinstall ffmpeg-full",
        },
      };
    case "unsupportedVersion":
      return {
        title: `Version ${problem.version} non prise en charge`,
        remedy: {
          text: `La version 8 ou une version plus récente est nécessaire. FFmpeg utilisé : ${problem.path}. Installez ffmpeg-full. Si vous avez choisi ce FFmpeg vous-même, revenez ensuite à la recherche automatique.`,
          command: installFfmpeg,
        },
      };
    case "notChosen":
      return { title: "Aucun modèle choisi", remedy: chooseModel };
    case "fileNotFound":
      return {
        title: "Fichier introuvable",
        remedy: {
          ...chooseModel,
          text: `Le fichier choisi a été déplacé ou supprimé : choisissez-le à nouveau. Si vous ne l'avez plus : ${chooseModel.text}`,
        },
      };
    case "fileUnreadable":
      return {
        title: "Fichier illisible",
        remedy: {
          text: "Vérifiez que vous avez le droit de lire ce fichier, ou choisissez-en un autre.",
        },
      };
    case "notAWhisperModel":
      return {
        title: "Ce fichier n'est pas un modèle Whisper",
        remedy: chooseModel,
      };
    case "incompleteModel":
      return {
        title: "Ce modèle est incomplet",
        remedy: {
          ...chooseModel,
          text: `Son téléchargement a sans doute été interrompu. ${chooseModel.text}`,
        },
      };
    case "englishOnlyModel":
      return {
        title: "Ce modèle ne comprend que l'anglais",
        remedy: {
          ...chooseModel,
          text: `Les modèles dont le nom contient « .en » ne conviennent pas. ${chooseModel.text}`,
        },
      };
    case "noWordTimes":
      return {
        title: "Ce modèle ne permet pas de surligner les mots",
        remedy: chooseModel,
      };
  }
}

/** The texts about the downloads speak of videos and projects. */
export function describeModelDownloadError(reason: unknown): ErrorText {
  const error = reason as ProjectError;
  switch (error?.kind) {
    case "downloadRefused":
      return {
        title: "Hugging Face a refusé le téléchargement",
        text: `Réessayez plus tard, ou choisissez un modèle déjà présent sur votre ordinateur. Erreur HTTP ${error.status}.`,
      };
    case "downloadFailed":
      return {
        title: "Le téléchargement a échoué",
        text: `Aucun fichier n'a été conservé. Vérifiez votre connexion, puis réessayez. Détail : ${error.reason}`,
      };
    case "notSaved":
      return {
        title: "Le modèle n'a pas pu être enregistré",
        text: `Vérifiez l'espace disponible sur votre disque, puis réessayez. Détail : ${error.reason}`,
      };
    default:
      return describeProjectError(reason);
  }
}
