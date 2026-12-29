import { dependencyTexts, describeProblem } from "@/lib/diagnostic-texts";
import type {
  BatchMeasure,
  GenerationError,
  Progress,
  Step,
} from "@/lib/engine";
import {
  describeClipFieldError,
  describeProjectError,
  formatElapsed,
  type ErrorText,
} from "@/lib/project-texts";

export const stepNames: Record<Step, string> = {
  preparation: "Préparation",
  analysis: "Analyse",
  transcription: "Transcription",
  rendering: "Rendu",
  verification: "Vérification",
};

export function describeProgress(progress: Progress): string {
  switch (progress.step) {
    case "preparation":
      return `${stepNames.preparation}…`;
    case "analysis":
      return `${stepNames.analysis} : ${Math.floor(progress.ratio * 100)}\u00a0%`;
    case "transcription":
      return `${stepNames.transcription}…`;
    case "rendering":
      return `${stepNames.rendering} : ${Math.floor(progress.ratio * 100)}\u00a0%`;
    case "verification":
      return `${stepNames.verification}…`;
  }
}

export function describeBatch(batch: BatchMeasure): string {
  const { launched, over, failed, seconds } = batch;
  const clips =
    over < launched
      ? `${over} clip${over > 1 ? "s" : ""} sur ${launched}`
      : `${over} clips`;
  const failures = failed > 0 ? `, dont ${failed} en erreur` : "";
  return `Dernier lot : ${clips}${failures}, en ${formatElapsed(seconds)}`;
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
    case "nothingToGenerate":
      return {
        title: "Aucun clip n'est sélectionné",
        text: "Cochez au moins un clip à générer.",
      };
    case "alreadyLaunched":
      return {
        title: "Un de ces clips est déjà en cours de génération",
        text: "Attendez qu'il soit terminé, ou annulez-le. Aucun autre clip n'a été lancé.",
      };
    case "invalidClips":
      return {
        title:
          error.clips.length === 1
            ? "Un clip doit être corrigé"
            : `${error.clips.length} clips doivent être corrigés`,
        text: [
          "Aucun clip n'a été lancé. Corrigez les clips suivants, ou décochez-les :",
          ...error.clips.map(
            ({ position, title, errors }) =>
              `${position}. « ${title} » : ${errors.map(describeClipFieldError).join(" ")}`,
          ),
        ].join("\n"),
      };
    case "ffmpegUnavailable":
      return {
        title: "FFmpeg est indisponible",
        text: "Rien ne peut être généré sans FFmpeg et FFprobe, en version 8 ou plus, avec les encodeurs libx264 et AAC. La page « Réglages » explique comment les installer.",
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
    case "subtitlesUnavailable":
      if (error.problem.kind === "noWordTimes") {
        return {
          title: "Le mot prononcé ne peut pas être surligné",
          text: "Le modèle Whisper choisi ne situe pas chaque mot dans le temps. Choisissez le style par groupes de mots, ou un autre modèle dans les réglages.",
        };
      }
      return {
        title: "Les sous-titres sont indisponibles",
        text: `${dependencyTexts[error.dependency].name} : ${describeProblem(error.problem).title.toLowerCase()}. La page « Réglages » explique comment y remédier. Vous pouvez aussi importer un transcript qui couvre tous ces clips et choisir le style par groupes de mots, ou désactiver les sous-titres pour les générer sans texte.`,
      };
    case "fontNotFound":
      return {
        title: "Une police est introuvable",
        text: "Choisissez-en une autre pour l'intro ou les sous-titres, en haut du projet.",
      };
    case "introUnavailable":
      return {
        title: "L'intro est indisponible",
        text: "Ce FFmpeg ne sait pas écrire de texte. La page « Réglages » explique comment y remédier. Vous pouvez aussi désactiver l'intro.",
      };
    case "sourceWithoutSound":
      return {
        title: "Cette vidéo n'a pas de son",
        text: "Il n'y a rien à transcrire. Importez un transcript qui couvre tous ces clips et choisissez le style par groupes de mots, ou désactivez les sous-titres.",
      };
    case "analysisFailed":
      return {
        title: "Le cadrage automatique n'a pas pu être calculé",
        text: "Aucun fichier n'a été créé. Réessayez, ou choisissez le cadrage manuel pour ce clip.",
      };
    case "analysisCancelled":
      return {
        title: "L'analyse a été annulée",
        text: "Relancez-la pour voir le cadrage de ce clip.",
      };
    case "transcriptionFailed":
      return {
        title: "La voix n'a pas pu être transcrite",
        text: "Aucun fichier n'a été créé. Réessayez, ou désactivez les sous-titres.",
      };
    case "renderFailed":
      return {
        title: "FFmpeg n'a pas pu produire le clip",
        text: "Aucun fichier n'a été créé. Vérifiez l'espace disponible sur votre disque, puis réessayez.",
      };
    case "interrupted":
      return {
        title: "La génération a été interrompue",
        text: "L'application a été fermée avant la fin de ce clip. Relancez-le pour obtenir son fichier.",
      };
    case "invalidExport":
      return {
        title: "Le clip produit n'est pas conforme",
        text: "Il a été supprimé. Réessayez.",
      };
  }
}
