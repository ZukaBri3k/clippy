import type { ClipFieldError, ImportError, ProjectError } from "@/lib/engine";

export type ErrorText = { title: string; text: string };

/** Accepts anything a command can reject with: Tauri itself rejects with a string. */
export function describeProjectError(reason: unknown): ErrorText {
  if (typeof reason !== "object" || reason === null || !("kind" in reason)) {
    return { title: "L'opération a échoué", text: String(reason) };
  }
  const error = reason as ProjectError;
  switch (error.kind) {
    case "ffprobeNotFound":
      return {
        title: "FFprobe est introuvable",
        text: "La vidéo ne peut pas être analysée sans FFprobe. La page « Réglages » explique comment l'installer.",
      };
    case "ffmpegNotFound":
      return {
        title: "FFmpeg est introuvable",
        text: "La vidéo YouTube ne peut pas être assemblée sans FFmpeg. La page « Réglages » explique comment l'installer.",
      };
    case "fileNotFound":
      return {
        title: "Fichier introuvable",
        text: "Ce fichier a été déplacé ou supprimé. Choisissez-en un autre.",
      };
    case "unreadableVideo":
      return {
        title: "Ce fichier ne peut pas être lu comme une vidéo",
        text: "Il est peut-être endommagé, incomplet, protégé en lecture ou d'un autre type. Choisissez un autre fichier, de préférence un MP4.",
      };
    case "incompleteVideo":
      return {
        title: "Cette vidéo est incomplète",
        text: "La fin du fichier manque, sans doute à cause d'un téléchargement ou d'une copie interrompus. Récupérez-le à nouveau, ou choisissez-en un autre.",
      };
    case "noVideoTrack":
      return {
        title: "Ce fichier ne contient pas d'image",
        text: "Il n'a pas de piste vidéo. Choisissez un fichier qui contient une vidéo.",
      };
    case "invalidUrl":
      return {
        title: "Cette adresse n'est pas valide",
        text: "Collez un lien YouTube, ou l'adresse complète d'un fichier vidéo. Elle doit commencer par https://.",
      };
    case "notAYoutubeVideo":
      return {
        title: "Ce lien ne mène pas à une vidéo YouTube",
        text: "C'est peut-être une chaîne ou une playlist. Ouvrez la vidéo voulue, puis copiez son lien.",
      };
    case "ytDlpNotFound":
      return {
        title: "yt-dlp est introuvable",
        text: "Ce programme télécharge les vidéos YouTube. La page « Réglages » explique comment l'installer.",
      };
    case "youtubeRefused":
      return {
        title: "Cette vidéo YouTube n'a pas pu être téléchargée",
        text: `Aucun fichier n'a été conservé. Vérifiez votre connexion, et que la vidéo n'est ni privée ni supprimée. Si d'autres vidéos échouent aussi, mettez yt-dlp à jour avec « brew upgrade yt-dlp ». Détail : ${error.reason}`,
      };
    case "liveVideo":
      return {
        title: "Cette vidéo est un direct en cours",
        text: "Attendez la fin du direct, puis collez à nouveau son lien.",
      };
    case "notAVideoUrl":
      return {
        title: "Cette adresse ne mène pas à une vidéo",
        text: "Elle ouvre sans doute une page web. Demandez l'adresse directe du fichier, ou téléchargez-le depuis cette page puis déposez-le ici.",
      };
    case "downloadRefused":
      return describeHttpError(error.status);
    case "unprotectedRedirect":
      return {
        title: "Cette adresse n'est pas sécurisée",
        text: "Elle renvoie vers une autre adresse, qui n'est pas en https://. Téléchargez le fichier avec votre navigateur, puis déposez-le ici.",
      };
    case "importCancelled":
      return {
        title: "Le téléchargement a été annulé",
        text: "Aucun fichier n'a été conservé.",
      };
    case "downloadFailed":
      return {
        title: "Le téléchargement a échoué",
        text: `Aucun fichier n'a été conservé. Vérifiez votre connexion et l'adresse, puis réessayez. Détail : ${error.reason}`,
      };
    case "invalidModel":
      return {
        title: "Le fichier reçu n'est pas un modèle Whisper complet",
        text: "Aucun fichier n'a été conservé. Vérifiez votre connexion, puis réessayez.",
      };
    case "notSaved":
      return {
        title: "Le projet n'a pas pu être enregistré",
        text: `Rien n'a été modifié. Vérifiez l'espace disponible sur votre disque, puis réessayez. Détail : ${error.reason}`,
      };
    case "notDeleted":
      return {
        title: "Le projet n'a pas pu être supprimé",
        text: `Réessayez. Détail : ${error.reason}`,
      };
    case "invalidClip":
      return {
        title: "Ce clip n'est pas valide",
        text: error.errors.map(describeClipFieldError).join(" "),
      };
    case "malformedImport":
      return {
        title: "Ce texte n'est pas un JSON valide",
        text: `La lecture s'arrête à la ligne ${error.line}, caractère ${error.column}. Vérifiez qu'il est complet et qu'aucun texte n'entoure le JSON. La liste n'a pas été modifiée.`,
      };
    case "invalidImport":
      return {
        title:
          error.errors.length === 1
            ? "1 erreur à corriger"
            : `${error.errors.length} erreurs à corriger`,
        text: "Aucun clip n'a été importé et la liste n'a pas été modifiée.",
      };
    case "unreadableClipsFile":
      return {
        title: "Ce fichier ne peut pas être lu",
        text: "Il a été déplacé, est protégé en lecture ou n'est pas un texte. Choisissez un fichier JSON.",
      };
    case "unreadableTranscriptFile":
      return {
        title: "Ce fichier ne peut pas être lu",
        text: "Il a été déplacé, est protégé en lecture ou n'est pas un texte. Choisissez un fichier SRT ou un texte.",
      };
    case "unreadableFont":
      return {
        title: "Cette police ne peut pas être utilisée",
        text: "Choisissez un fichier TTF ou OTF qui contient une police de texte.",
      };
    case "variableFont":
      return {
        title: "Cette police est variable",
        text: "Elle réunit plusieurs graisses dans un seul fichier. Choisissez le fichier d'une seule graisse, souvent rangé dans un dossier « static » à côté.",
      };
    case "noTranscriptEntry":
      return {
        title: "Aucun repère temporel n'a été compris",
        text: "Chaque passage doit être précédé de son temps, par exemple « 1:05 Bonjour », ou suivre le format SRT. Le transcript du projet n'a pas été modifié.",
      };
    case "notExported":
      return {
        title: "Les clips n'ont pas pu être exportés",
        text: `Vérifiez l'espace disponible et le dossier choisi, puis réessayez. Détail : ${error.reason}`,
      };
    case "clipNotFound":
      return {
        title: "Ce clip n'existe plus",
        text: "Il a déjà été supprimé du projet.",
      };
    case "projectNotFound":
      return {
        title: "Ce projet n'existe plus",
        text: "Son fichier a été supprimé ou déplacé. Déposez à nouveau la vidéo pour créer un projet.",
      };
    case "unreadableProject":
      return {
        title: "Ce projet ne peut pas être ouvert",
        text: `Son fichier est endommagé ou illisible. Il a été laissé tel quel : ${error.path}`,
      };
    case "newerProject":
      return {
        title: "Ce projet vient d'une version plus récente de clippy",
        text: `Mettez l'application à jour pour le rouvrir. Son fichier a été laissé tel quel : ${error.path}`,
      };
  }
}

function describeHttpError(status: number): ErrorText {
  if (status === 404 || status === 410) {
    return {
      title: "Il n'y a pas de fichier à cette adresse",
      text: "Le fichier a été déplacé ou supprimé, ou l'adresse est incomplète.",
    };
  }
  if (status === 401 || status === 403) {
    return {
      title: "L'accès à ce fichier est refusé",
      text: "Le lien a peut-être expiré ou demande une connexion. Demandez un nouveau lien, ou téléchargez le fichier avec votre navigateur puis déposez-le ici.",
    };
  }
  return {
    title: "Le serveur n'a pas donné le fichier",
    text: `Réessayez plus tard. Il a répondu avec l'erreur ${status}.`,
  };
}

export function describeClipFieldError({
  field,
  value,
  rule,
}: ClipFieldError): string {
  const name = field === "start" ? "Le début" : "La fin";
  const received = `Valeur reçue : ${formatSeconds(value)}.`;
  switch (rule.kind) {
    case "number":
      return `${name} doit être un nombre de secondes.`;
    case "notNegative":
      return `${name} doit être supérieur ou égal à 0. ${received}`;
    case "afterStart":
      return `${name} doit être après le début. ${received}`;
    case "withinSource":
      return `${name} ne doit pas dépasser la durée de la vidéo, ${formatSeconds(rule.duration)}. ${received}`;
  }
}

const importFieldNames: Record<ImportError["field"], string> = {
  document: "le texte",
  version: "« version »",
  source: "« source »",
  clips: "« clips »",
  clip: "l'élément",
  title: "« title »",
  start: "« start »",
  end: "« end »",
};

/** Uses the names of the JSON fields, since that is the text to correct. */
export function describeImportError(error: ImportError): string {
  const place = error.clip === null ? "" : `Clip ${error.clip}, `;
  const name = importFieldNames[error.field];
  const received =
    error.value === undefined
      ? "Ce champ est absent."
      : `Valeur reçue : ${shorten(JSON.stringify(error.value))}`;
  const text = `${place}${name} ${describeImportRule(error.rule)}. ${received}`;
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function describeImportRule(rule: ImportError["rule"]): string {
  switch (rule.kind) {
    case "knownVersion":
      return `doit être ${rule.version}, la seule version connue`;
    case "text":
      return "doit être un texte entre guillemets";
    case "list":
      return "doit être une liste entre crochets";
    case "object":
      return "doit être un objet entre accolades";
    case "number":
      return "doit être un nombre de secondes, sans guillemets";
    case "notNegative":
      return "doit être supérieur ou égal à 0";
    case "afterStart":
      return "doit être après « start »";
    case "withinSource":
      return `ne doit pas dépasser la durée de la vidéo, ${rule.duration} s`;
  }
}

const shorten = (text: string) =>
  text.length > 80 ? `${text.slice(0, 80)}…` : text;

/** For a text typed in a time field that cannot be sent to the engine. */
export const describeNotANumber = (text: string) =>
  text.trim() === ""
    ? "Indiquez un nombre de secondes."
    : `Indiquez un nombre de secondes, par exemple 12,5. Valeur reçue : « ${text} ».`;

/** Writes 12.5 as `12,5 s`. FFprobe gives durations to the microsecond: a shorter
 * rounding could show a limit that is refused once typed. */
export const formatSeconds = (seconds: number) =>
  `${seconds.toLocaleString("fr-FR", { maximumFractionDigits: 6 })}\u00a0s`;

const pad = (value: number) => String(value).padStart(2, "0");

/** Writes a measured time: `4,2 s`, then `1 min 05 s` from one minute, then `1 h 02 min`. */
export function formatElapsed(seconds: number): string {
  // Rounded first, so that 59.97 seconds are not written `60,0 s`.
  if (Math.round(seconds * 10) < 600) {
    return `${seconds.toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })}\u00a0s`;
  }
  const whole = Math.round(seconds);
  const minutes = Math.floor(whole / 60);
  return minutes < 60
    ? `${minutes}\u00a0min\u00a0${pad(whole % 60)}\u00a0s`
    : `${Math.floor(minutes / 60)}\u00a0h\u00a0${pad(minutes % 60)}\u00a0min`;
}

/** Writes a position that keeps the same width while it changes. */
export const formatPosition = (seconds: number) =>
  `${seconds.toLocaleString("fr-FR", { minimumFractionDigits: 3, maximumFractionDigits: 3 })}\u00a0s`;

/** Writes a value to be edited in a field, with all its decimals. */
export const editableSeconds = (seconds: number) =>
  seconds.toLocaleString("fr-FR", {
    maximumFractionDigits: 20,
    useGrouping: false,
  });

/** Reads `12,5`, `12.5` or `3 725,4`. Returns `null` for anything that is not a number. */
export function parseSeconds(text: string): number | null {
  const normalized = text.replace(/\s/g, "").replace(",", ".");
  if (!/^-?(\d+\.?\d*|\.\d+)$/.test(normalized)) return null;
  const seconds = Number(normalized);
  return Number.isFinite(seconds) ? seconds : null;
}

/** Writes 3725.4 seconds as `1:02:05`, and 65 seconds as `1:05`. */
export function formatDuration(seconds: number): string {
  const total = Math.round(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  return hours > 0
    ? `${hours}:${pad(minutes)}:${pad(total % 60)}`
    : `${minutes}:${pad(total % 60)}`;
}

/** Writes a size as the Finder does: 1 Mo is a million bytes. */
export function formatSize(bytes: number): string {
  const [divisor, unit] = bytes < 1e9 ? [1e6, "Mo"] : [1e9, "Go"];
  const size = (bytes / divisor).toLocaleString("fr-FR", {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  });
  return `${size}\u00a0${unit}`;
}

export const fileName = (path: string) => path.split("/").pop() ?? path;

/** A project without a title is named after its video. */
export const projectName = (title: string | null, source: string) =>
  title ?? fileName(source).replace(/\.[^.]+$/, "");

/** Writes a date as `28 déc. 2026`. */
export const formatDay = (milliseconds: number) =>
  new Date(milliseconds).toLocaleDateString("fr-FR", {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
