import type { GenerationError, Progress } from "@/lib/engine";
import { describeProjectError, type ErrorText } from "@/lib/project-texts";

export function describeProgress(progress: Progress): string {
  switch (progress.step) {
    case "preparation":
      return "Préparation…";
    case "rendering":
      return `Rendu : ${Math.floor(progress.ratio * 100)}\u00a0%`;
    case "verification":
      return "Vérification…";
  }
}

/** Accepts anything a command can reject with: Tauri itself rejects with a string. */
export function describeGenerationError(reason: unknown): ErrorText {
  if (typeof reason !== "object" || reason === null || !("kind" in reason)) {
    return { title: "La génération a échoué", text: String(reason) };
  }
  const error = reason as GenerationError;
  switch (error.kind) {
    case "project":
      return describeProjectError(error.error);
    case "ffmpegUnavailable":
      return {
        title: "FFmpeg est indisponible",
        text: "Le clip ne peut pas être généré sans FFmpeg et FFprobe, en version 8 ou plus. L'onglet « Dépendances » explique comment les installer.",
      };
    case "sourceNotFound":
      return {
        title: "La vidéo source est introuvable",
        text: `Remettez-la à son emplacement, ou indiquez où elle se trouve en haut du projet : ${error.path}`,
      };
    case "destinationNotChosen":
      return {
        title: "Aucun dossier de destination",
        text: "Choisissez le dossier où enregistrer les clips.",
      };
    case "destinationNotFound":
      return {
        title: "Le dossier de destination est introuvable",
        text: `Il a été déplacé ou supprimé, ou son disque n'est pas branché : ${error.path}`,
      };
    case "destinationNotWritable":
      return {
        title: "Impossible d'écrire dans le dossier de destination",
        text: `Choisissez un autre dossier, ou vérifiez les droits de celui-ci : ${error.path}. Détail : ${error.reason}`,
      };
    case "renderFailed":
      return {
        title: "FFmpeg n'a pas pu produire le clip",
        text: `Aucun fichier n'a été créé. Vérifiez l'espace disponible sur votre disque, puis réessayez. Détail : ${error.log}`,
      };
    case "invalidExport":
      return {
        title: "Le clip produit n'est pas conforme",
        text: `Il a été supprimé. Réessayez. Détail : ${error.log}`,
      };
  }
}
