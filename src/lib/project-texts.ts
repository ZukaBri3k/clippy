import type { ProjectError } from "@/lib/engine";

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
        text: `Aucun projet n'a été créé. Vérifiez l'espace disponible sur votre disque, puis réessayez. Détail : ${error.reason}`,
      };
    case "unreadableProject":
      return {
        title: "Votre dernier projet n'a pas pu être rouvert",
        text: `Son fichier est endommagé ou illisible. Il a été laissé tel quel : ${error.path}`,
      };
    case "newerProject":
      return {
        title: "Votre dernier projet vient d'une version plus récente de clippy",
        text: `Mettez l'application à jour pour le rouvrir. Son fichier a été laissé tel quel : ${error.path}`,
      };
  }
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
