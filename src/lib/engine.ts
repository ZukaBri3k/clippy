import { invoke } from "@tauri-apps/api/core";

// These types mirror the ones the Rust engine serializes (src-tauri/src/engine).

export type Dependency =
  | "ffmpeg"
  | "ffprobe"
  | "libx264"
  | "aac"
  | "assFilter"
  | "whisperFilter"
  | "whisperModel";

export type Impact =
  | "generationBlocked"
  | "subtitlesUnavailable"
  | "transcriptRequired";

export type Problem =
  | { kind: "notFound" }
  | { kind: "ffmpegNotFound" }
  | { kind: "notIncluded" }
  | { kind: "queryFailed" }
  | { kind: "unsupportedVersion"; path: string; version: string }
  | { kind: "notChosen" }
  | { kind: "fileNotFound" }
  | { kind: "fileUnreadable" }
  | { kind: "notAWhisperModel" }
  | { kind: "incompleteModel" }
  | { kind: "englishOnlyModel" };

export type Status =
  | { state: "available"; path: string | null; version: string | null }
  | { state: "unavailable"; problem: Problem };

export type Check = { dependency: Dependency; impact: Impact; status: Status };

export type Capabilities = {
  generation: boolean;
  subtitles: boolean;
  transcription: boolean;
};

export type Diagnostic = {
  checks: Check[];
  capabilities: Capabilities;
  settings: { ffmpegPath: string | null; whisperModelPath: string | null };
  chosenFfmpegIgnored: boolean;
};

export const diagnose = () => invoke<Diagnostic>("diagnose");

export const setFfmpegPath = (path: string | null) =>
  invoke<Diagnostic>("set_ffmpeg_path", { path });

export const setWhisperModelPath = (path: string | null) =>
  invoke<Diagnostic>("set_whisper_model_path", { path });
