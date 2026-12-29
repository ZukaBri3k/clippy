import { useState } from "react";

import { describeModelDownloadError } from "@/lib/diagnostic-texts";
import {
  cancelModelDownload,
  downloadWhisperModel,
  type Diagnostic,
  type ImportProgress,
  type ProjectError,
} from "@/lib/engine";
import type { ErrorText } from "@/lib/project-texts";

/** The download of the Whisper model, which goes on when the settings are closed. */
export function useModelDownload(onDiagnostic: (diagnostic: Diagnostic) => void) {
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const [error, setError] = useState<ErrorText | null>(null);

  async function start() {
    setRunning(true);
    setProgress(null);
    setError(null);
    try {
      onDiagnostic(await downloadWhisperModel(setProgress));
    } catch (reason) {
      // The user asked for it: there is nothing to explain.
      if ((reason as ProjectError)?.kind !== "importCancelled") {
        setError(describeModelDownloadError(reason));
      }
    } finally {
      setRunning(false);
    }
  }

  return {
    running,
    progress,
    error,
    start: () => void start(),
    cancel: () => void cancelModelDownload(),
  };
}

export type ModelDownload = ReturnType<typeof useModelDownload>;
