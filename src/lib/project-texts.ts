import type { ClipFieldError, ProjectError } from "@/lib/engine";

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
        text: "La vidéo ne peut pas être analysée sans FFprobe. L'onglet « Dépendances » explique comment l'installer.",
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
    case "notSaved":
      return {
        title: "Le projet n'a pas pu être enregistré",
        text: `Rien n'a été modifié. Vérifiez l'espace disponible sur votre disque, puis réessayez. Détail : ${error.reason}`,
      };
    case "invalidClip":
      return {
        title: "Ce clip n'est pas valide",
        text: error.errors.map(describeClipFieldError).join(" "),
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
        title: "Votre projet n'a pas pu être ouvert",
        text: `Son fichier est endommagé ou illisible. Il a été laissé tel quel : ${error.path}`,
      };
    case "newerProject":
      return {
        title: "Votre projet vient d'une version plus récente de clippy",
        text: `Mettez l'application à jour pour le rouvrir. Son fichier a été laissé tel quel : ${error.path}`,
      };
  }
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

/** For a text typed in a time field that cannot be sent to the engine. */
export const describeNotANumber = (text: string) =>
  text.trim() === ""
    ? "Indiquez un nombre de secondes."
    : `Indiquez un nombre de secondes, par exemple 12,5. Valeur reçue : « ${text} ».`;

/** Writes 12.5 as `12,5 s`. FFprobe gives durations to the microsecond: a shorter
 * rounding could show a limit that is refused once typed. */
export const formatSeconds = (seconds: number) =>
  `${seconds.toLocaleString("fr-FR", { maximumFractionDigits: 6 })}\u00a0s`;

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
  const pad = (value: number) => String(value).padStart(2, "0");
  return hours > 0
    ? `${hours}:${pad(minutes)}:${pad(total % 60)}`
    : `${minutes}:${pad(total % 60)}`;
}

export const formatFrameRate = (rate: number) =>
  `${rate.toLocaleString("fr-FR", { maximumFractionDigits: 2 })} images/s`;
