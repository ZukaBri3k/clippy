import { Channel, invoke } from "@tauri-apps/api/core";

// These types mirror the ones the Rust engine serializes (src-tauri/src/engine).

export type Dependency =
  | "ffmpeg"
  | "ffprobe"
  | "libx264"
  | "aac"
  | "assFilter"
  | "whisperCli"
  | "whisperModel"
  | "ytDlp";

export type Impact =
  | "generationBlocked"
  | "subtitlesUnavailable"
  | "transcriptRequired"
  | "youtubeUnavailable";

export type Problem =
  | { kind: "notFound" }
  | { kind: "ytDlpNotFound" }
  | { kind: "whisperCliNotFound" }
  | { kind: "ffmpegNotFound" }
  | { kind: "notIncluded" }
  | { kind: "queryFailed" }
  | { kind: "unsupportedVersion"; path: string; version: string }
  | { kind: "notChosen" }
  | { kind: "fileNotFound" }
  | { kind: "fileUnreadable" }
  | { kind: "notAWhisperModel" }
  | { kind: "incompleteModel" }
  | { kind: "englishOnlyModel" }
  | { kind: "noWordTimes" };

export type Status =
  | { state: "available"; path: string | null; version: string | null }
  | { state: "unavailable"; problem: Problem };

export type Check = { dependency: Dependency; impact: Impact; status: Status };

export type Capabilities = {
  generation: boolean;
  subtitles: boolean;
  transcription: boolean;
  /** Highlighting the word being spoken. */
  highlighting: boolean;
};

export type Diagnostic = {
  checks: Check[];
  capabilities: Capabilities;
  settings: { ffmpegPath: string | null; whisperModelPath: string | null };
  chosenFfmpegIgnored: boolean;
};

export type Source = {
  path: string;
  /** Duration of the image, in seconds. */
  duration: number;
  width: number;
  height: number;
  frameRate: number;
  hasAudio: boolean;
  hdr: boolean;
};

export type Clip = {
  id: string;
  title: string;
  /** In seconds from the beginning of the source. */
  start: number;
  end: number;
  framing: ClipFraming;
};

/** How a clip is framed: the zone stays at the chosen position, or shows the person who
 * speaks. */
export type FramingMode = "manual" | "automatic";

/** Which part of the image the export keeps. */
export type ClipFraming = {
  mode: FramingMode;
  /** Where the 9:16 zone stands, from 0 (left) to 1 (right). */
  position: number;
  /** In automatic, two people are shown one above the other while they are both in the
   * image. Kept in manual, without any effect. */
  splitScreen: boolean;
  /** Sorted, without any overlap. Kept in manual, without any effect. */
  corrections: FramingCorrection[];
  /** Kept in manual, without any effect. */
  gaming: GamingSettings;
};

/** Whether an automatic clip shows a player above the game, and the parts of the image that are
 * shown. */
export type GamingSettings = {
  /** `null` until the user chooses: only when a webcam is found in the image. */
  enabled: boolean | null;
  /** `null` for the zones found by the engine. */
  webcam: GamingZone | null;
  game: GamingZone | null;
};

/** In fractions of the image, from its top left corner. The engine knows the width. */
export type GamingZone = {
  left: number;
  top: number;
  height: number;
  /** Where the webcam was found in the image on screen when the zone was chosen, which follows
   * it in the others. */
  around: Rectangle | null;
};

export type Rectangle = [
  left: number,
  top: number,
  width: number,
  height: number,
];

/** What the user chose to show during a part of a clip. The times are in seconds from the
 * beginning of the source. What is outside the limits of the clip has no effect. */
export type FramingCorrection = {
  start: number;
  end: number;
  shown: CorrectedView;
};

export type CorrectedView =
  /** The person whose face is the closest to this point at this time. The point is in
   * fractions of the image, from its top left corner. */
  | { kind: "person"; time: number; x: number; y: number }
  | { kind: "split" }
  /** From 0 (left) to 1 (right). */
  | { kind: "position"; position: number }
  /** The player above the game, with the zones of the clip. */
  | { kind: "gaming" }
  /** What the analysis shows at this time, which only lasts longer. */
  | { kind: "automatic"; time: number };

export type ClipDraft = Omit<Clip, "id" | "framing">;

export type ClipField = "start" | "end";

export type ClipFieldError = {
  field: ClipField;
  /** The value received. */
  value: number;
  rule:
    | { kind: "number" }
    | { kind: "notNegative" }
    | { kind: "afterStart" }
    | { kind: "withinSource"; duration: number };
};

/** Where the clips will be published. */
export type Platform = "tikTok" | "instagram" | "youtubeShorts";

export type ImportMode = "append" | "replace";

export type ImportError = {
  /** Position of the clip in the imported list, from 1. */
  clip: number | null;
  field:
    | "document"
    | "version"
    | "source"
    | "clips"
    | "clip"
    | "title"
    | ClipField;
  /** The value received, absent when the field is missing. */
  value?: unknown;
  rule:
    | ClipFieldError["rule"]
    | { kind: "knownVersion"; version: number }
    | { kind: "text" }
    | { kind: "list" }
    | { kind: "object" };
};

/** The language spoken in the source. */
export type Language = "fr" | "en";

/** How the text follows the voice. */
export type SubtitleStyle = "wordGroups" | "highlightedWord";

export type SubtitleSettings = {
  enabled: boolean;
  language: Language;
  style: SubtitleStyle;
  /** The identifier of a `FontChoice`. */
  font: string;
  /** Of the word being spoken, when it is highlighted. Written `#rrggbb`. */
  highlightColor: string;
};

/** The title shown over the whole image, at the beginning of each clip. */
export type IntroSettings = {
  enabled: boolean;
  seconds: number;
  /** The identifier of a `FontChoice`. */
  font: string;
  /** Of the label behind the title. Written `#rrggbb`. */
  color: string;
};

export type FontChoice = {
  id: string;
  name: string;
  /** The user added it. */
  imported: boolean;
};

/** The timed text of the source, given by the user. */
export type Transcript = {
  /** Changes at each import. */
  id: string;
  /** A timed text is only precise to the second. */
  format: "srt" | "timedText";
  /** In the order of the source, in seconds. There is at least one. */
  entries: { start: number; end: number | null; text: string }[];
  ignored: IgnoredLine[];
};

/** A line of a transcript that was not understood. */
export type IgnoredLine = {
  /** Position in the imported text, from 1. */
  line: number;
  text: string;
};

export type Project = {
  id: string;
  /** `null` when the project is named after its video. */
  title: string | null;
  source: Source;
  /** The YouTube link the video comes from. */
  reference: string | null;
  transcript: Transcript | null;
  clips: Clip[];
  renderSettings: {
    /** The folder that receives the exports. */
    destination: string | null;
    subtitles: SubtitleSettings;
    intro: IntroSettings;
  };
  /** As they were when the project was read: `projectMeasures` gives the current ones. */
  measures: Measures;
};

export type ProjectSummary = {
  id: string;
  /** `null` when the project is named after its video. */
  title: string | null;
  /** Path of the video, which may have been moved since. */
  source: string;
  /** In seconds. */
  duration: number;
  /** The application downloaded the video: it is deleted with the project. */
  downloaded: boolean;
  clipCount: number;
  /** In milliseconds since 1970. */
  modified: number;
};

export type ProjectList = {
  /** The last one modified comes first. */
  projects: ProjectSummary[];
  /** Why the other project files cannot be opened. */
  unreadable: ProjectError[];
};

export type ProjectCheck = {
  /** `false` when the video was moved or deleted, or when its disk is not connected. */
  sourceFound: boolean;
  /** The clips that break a rule since the source was replaced. */
  invalidClips: { clipId: string; errors: ClipFieldError[] }[];
};

export type ImportProgress =
  /** In bytes. Some servers do not announce the total. */
  | { step: "downloading"; received: number; total: number | null }
  | { step: "analysing" };

export type ProjectError =
  | { kind: "ffprobeNotFound" }
  | { kind: "ffmpegNotFound" }
  | { kind: "fileNotFound" }
  | { kind: "unreadableVideo" }
  | { kind: "incompleteVideo" }
  | { kind: "noVideoTrack" }
  | { kind: "invalidUrl" }
  | { kind: "notAYoutubeVideo" }
  | { kind: "ytDlpNotFound" }
  | { kind: "youtubeRefused"; reason: string }
  | { kind: "liveVideo" }
  | { kind: "notAVideoUrl" }
  | { kind: "downloadRefused"; status: number }
  | { kind: "unprotectedRedirect" }
  | { kind: "importCancelled" }
  | { kind: "downloadFailed"; reason: string }
  | { kind: "invalidModel" }
  | { kind: "notSaved"; reason: string }
  | { kind: "notDeleted"; reason: string }
  | { kind: "invalidClip"; errors: ClipFieldError[] }
  | { kind: "malformedImport"; line: number; column: number }
  | { kind: "invalidImport"; errors: ImportError[] }
  | { kind: "unreadableClipsFile" }
  | { kind: "unreadableTranscriptFile" }
  | { kind: "unreadableFont" }
  | { kind: "variableFont" }
  | { kind: "noTranscriptEntry"; ignored: IgnoredLine[] }
  | { kind: "notExported"; reason: string }
  | { kind: "clipNotFound" }
  | { kind: "projectNotFound" }
  | { kind: "unreadableProject"; path: string }
  | { kind: "newerProject"; path: string };

export type Progress =
  | { step: "preparation" }
  /** The search for the faces and the cuts, unless it was already made. `ratio` goes from
   * 0 to 1. */
  | { step: "analysis"; ratio: number }
  | { step: "transcription" }
  /** `ratio` goes from 0 to 1. */
  | { step: "rendering"; ratio: number }
  | { step: "verification" };

/** What the export of a clip will show. */
export type FramingPreview = {
  /** How many images of the export there are in a second. */
  frameRate: number;
  /** They follow each other and cover the whole clip. */
  passages: FramingPassage[];
  /** Those who can be chosen for a correction. Someone has another entry in each shot. */
  people: VisiblePerson[];
  /** The clip shows a player above the game. */
  gaming: boolean;
  /** Where the webcam was found in each image of the export. */
  webcams: (Rectangle | null)[];
};

export type VisiblePerson = {
  /** In the export, from 0. */
  firstImage: number;
  /** Where the face is in each image from there, in fractions of the image of the source. */
  faces: Rectangle[];
};

/** `withoutFace`: the zone stands at the position chosen by the user. `gaming`: the player above
 * the game. */
export type FramingLayout = "withoutFace" | "full" | "split" | "gaming";

/** A part of a clip that shows the same people. */
export type FramingPassage = {
  /** In seconds from the beginning of the source. */
  start: number;
  end: number;
  /** It only goes on with the framing of the previous one, after a cut of the source. */
  continues: boolean;
  /** The earliest and the latest times at which its framing can begin instead. `null` for the
   * first one, for those that continue, and when there is no room to move. */
  startRange: [first: number, last: number] | null;
  layout: FramingLayout;
  /** The parts of the source that are shown: a single one, the top half then the bottom one in
   * split screen, or the player then the game. */
  zones: MovingZone[];
  /** The one that applies to this passage. Its limits may be wider. */
  correction: FramingCorrection | null;
  /** The passage shows what the correction asks for. When this is not possible, it shows the
   * result of the analysis. */
  corrected: boolean;
  /** Whether a correction can show two people one above the other. */
  canSplit: boolean;
};

/** A zone that moves but keeps its size, in fractions of the image of the source. */
export type MovingZone = {
  width: number;
  height: number;
  /** Its left and top sides in each image of the export. */
  corners: [left: number, top: number][];
};

export type Export = {
  path: string;
  /** The usual name of this export, when a file already had it. */
  renamedFrom: string | null;
  /** Subtitles were requested, but there was no speech to show. */
  withoutSpeech: boolean;
  /** The subtitles come from a transcript that is only precise to the second. */
  approximateSubtitles: boolean;
};

export type RefusedClip = {
  /** In the list, from 1. */
  position: number;
  title: string;
  errors: ClipFieldError[];
};

export type GenerationError =
  | { kind: "project"; error: ProjectError }
  | { kind: "nothingToGenerate" }
  | { kind: "alreadyLaunched" }
  | { kind: "invalidClips"; clips: RefusedClip[] }
  | { kind: "ffmpegUnavailable" }
  | { kind: "sourceNotFound"; path: string }
  | { kind: "destinationNotChosen" }
  | { kind: "destinationNotFound"; path: string }
  | { kind: "destinationNotWritable"; path: string; reason: string }
  | { kind: "subtitlesUnavailable"; dependency: Dependency; problem: Problem }
  | { kind: "fontNotFound" }
  | { kind: "introUnavailable" }
  | { kind: "sourceWithoutSound" }
  | { kind: "analysisFailed"; log: string }
  | { kind: "analysisCancelled" }
  | { kind: "transcriptionFailed"; log: string }
  | { kind: "renderFailed"; log: string }
  | { kind: "interrupted" }
  | { kind: "invalidExport"; log: string };

/** One generation of a clip. */
export type Job = {
  id: string;
  /** The clip as it was at the launch. */
  clip: Clip;
  /** The settings as they were at the launch. */
  settings: Project["renderSettings"];
  /** The transcript that the project had at the launch. */
  transcriptId: string | null;
  state:
    | { status: "waiting" }
    | { status: "running"; progress: Progress }
    | { status: "finished"; export: Export }
    /** `log` holds the technical details. */
    | { status: "failed"; error: GenerationError; log: string }
    | { status: "cancelled" };
};

export type Step = Progress["step"];

export type ClipMeasure = {
  clipId: string;
  /** The whole generation, without the time spent in the queue. */
  seconds: number;
  /** In the order they were done. A failed generation stops at the step that failed. */
  steps: { step: Step; seconds: number }[];
};

export type BatchMeasure = {
  launched: number;
  /** The clips that are over, including the failed ones. Fewer than `launched` when the
   * batch was cancelled or interrupted. */
  over: number;
  failed: number;
  seconds: number;
};

export type Measures = {
  /** The last generation of each clip, whether it succeeded or not. */
  clips: ClipMeasure[];
  /** The last time several clips were launched together. */
  lastBatch: BatchMeasure | null;
};

export const diagnose = () => invoke<Diagnostic>("diagnose");

export const setFfmpegPath = (path: string | null) =>
  invoke<Diagnostic>("set_ffmpeg_path", { path });

export const setWhisperModelPath = (path: string | null) =>
  invoke<Diagnostic>("set_whisper_model_path", { path });

/** Downloads the recommended model, then uses it. Rejects with a `ProjectError`. */
export const downloadWhisperModel = (
  onProgress: (progress: ImportProgress) => void,
) =>
  invoke<Diagnostic>("download_whisper_model", {
    onProgress: new Channel(onProgress),
  });

/** The download in progress then rejects with `importCancelled`. */
export const cancelModelDownload = () => invoke<void>("cancel_model_download");

/** Rejects with a `ProjectError`. */
export const createProject = (path: string) =>
  invoke<Project>("create_project", { path });

/** Rejects with a `ProjectError`. */
export const createProjectFromUrl = (
  address: string,
  onProgress: (progress: ImportProgress) => void,
) =>
  invoke<Project>("create_project_from_url", {
    address,
    onProgress: new Channel(onProgress),
  });

/** The import in progress then rejects with `importCancelled`. */
export const cancelImport = () => invoke<void>("cancel_import");

/** Rejects with a `ProjectError`. */
export const lastProject = () => invoke<Project | null>("last_project");

/** Rejects with a `ProjectError`. */
export const listProjects = () => invoke<ProjectList>("list_projects");

/** Rejects with a `ProjectError`. */
export const openProject = (projectId: string) =>
  invoke<Project>("open_project", { projectId });

/** An empty title names the project after its video again. Rejects with a `ProjectError`. */
export const renameProject = (projectId: string, title: string) =>
  invoke<Project>("rename_project", { projectId, title });

/** Stops what the project is generating. Rejects with a `ProjectError`. */
export const deleteProject = (projectId: string) =>
  invoke<void>("delete_project", { projectId });

/** Rejects with a `ProjectError`. */
export const checkProject = (projectId: string) =>
  invoke<ProjectCheck>("check_project", { projectId });

/** The file is analysed first. Rejects with a `ProjectError`. */
export const replaceSource = (projectId: string, path: string) =>
  invoke<Project>("replace_source", { projectId, path });

/** Saves nothing. Rejects with a `ProjectError` when the clip breaks a rule. */
export const checkClip = (projectId: string, draft: ClipDraft) =>
  invoke<void>("check_clip", { projectId, draft });

/** Rejects with a `ProjectError`. */
export const addClip = (projectId: string, draft: ClipDraft) =>
  invoke<Project>("add_clip", { projectId, draft });

/** Rejects with a `ProjectError`. */
export const updateClip = (
  projectId: string,
  clipId: string,
  draft: ClipDraft,
) => invoke<Project>("update_clip", { projectId, clipId, draft });

/** Rejects with a `ProjectError`. */
export const deleteClip = (projectId: string, clipId: string) =>
  invoke<Project>("delete_clip", { projectId, clipId });

/** Rejects with a `ProjectError`. */
export const readClipsFile = (path: string) =>
  invoke<string>("read_clips_file", { path });

/** Rejects with a `ProjectError`. */
export const importClips = (
  projectId: string,
  json: string,
  mode: ImportMode,
) => invoke<Project>("import_clips", { projectId, json, mode });

/** What to ask an LLM so that it answers with a list of clips to import, and with the text to
 * publish the best ones on these platforms. Without a link, the prompt says where to put it. */
export const clipsPrompt = (link: string | null, platforms: Platform[]) =>
  invoke<string>("clips_prompt", { link, platforms });

/** Rejects with a `ProjectError`. */
export const exportClips = (projectId: string, path: string) =>
  invoke<void>("export_clips", { projectId, path });

/** Rejects with a `ProjectError`. */
export const setDestination = (projectId: string, path: string) =>
  invoke<Project>("set_destination", { projectId, path });

/** Changes all these clips, or none. Rejects with a `ProjectError`. */
export const setFraming = (
  projectId: string,
  clipIds: string[],
  framing: ClipFraming,
) => invoke<Project>("set_framing", { projectId, clipIds, framing });

/** Each clip keeps its position, and its choice of a split screen in manual. Changes all these clips, or none. Rejects with a
 * `ProjectError`. */
export const setFramingMode = (
  projectId: string,
  clipIds: string[],
  mode: FramingMode,
  splitScreen: boolean,
) =>
  invoke<Project>("set_framing_mode", {
    projectId,
    clipIds,
    mode,
    splitScreen,
  });

/** It only has an effect in automatic. Changes all these clips, or none. Rejects with a
 * `ProjectError`. */
export const setGaming = (
  projectId: string,
  clipIds: string[],
  gaming: GamingSettings,
) => invoke<Project>("set_gaming", { projectId, clipIds, gaming });

/** Takes the place of the previous corrections where they overlap. Rejects with a
 * `ProjectError`. */
export const correctFraming = (
  projectId: string,
  clipId: string,
  correction: FramingCorrection,
) => invoke<Project>("correct_framing", { projectId, clipId, correction });

/** Moves the start of a passage of the preview. The passage and the previous one keep what they
 * show. Rejects with a `ProjectError`. */
export const moveFramingChange = (
  projectId: string,
  clipId: string,
  from: number,
  to: number,
) =>
  invoke<Project>("move_framing_change", { projectId, clipId, from, to });

/** Lets the analysis choose again what the passage that begins at this time shows. Its limits do
 * not move. Rejects with a `ProjectError`. */
export const resetFraming = (
  projectId: string,
  clipId: string,
  start: number,
) => invoke<Project>("reset_framing", { projectId, clipId, start });

/** Goes back to the result of the analysis in place of the correction that begins at this
 * time. Rejects with a `ProjectError`. */
export const cancelCorrection = (
  projectId: string,
  clipId: string,
  start: number,
) => invoke<Project>("cancel_correction", { projectId, clipId, start });

/** Rejects with a `ProjectError`. */
export const setSubtitles = (projectId: string, subtitles: SubtitleSettings) =>
  invoke<Project>("set_subtitles", { projectId, subtitles });

/** Rejects with a `ProjectError`. */
export const setIntro = (projectId: string, intro: IntroSettings) =>
  invoke<Project>("set_intro", { projectId, intro });

export const listFonts = () => invoke<FontChoice[]>("list_fonts");

/** The font is copied: every project can then use it. Rejects with a `ProjectError`. */
export const importFont = (path: string) =>
  invoke<FontChoice>("import_font", { path });

/** Rejects with a `ProjectError`. */
export const readTranscriptFile = (path: string) =>
  invoke<string>("read_transcript_file", { path });

/** Replaces the previous transcript. Rejects with a `ProjectError`. */
export const importTranscript = (projectId: string, text: string) =>
  invoke<Project>("import_transcript", { projectId, text });

/** Rejects with a `ProjectError`. */
export const removeTranscript = (projectId: string) =>
  invoke<Project>("remove_transcript", { projectId });

/** Searches what an automatic clip will show, without generating it: `framingPreview` then
 * tells the result. `onProgress` receives a ratio from 0 to 1. Rejects with a
 * `GenerationError`. */
export const analyseClip = (
  projectId: string,
  clipId: string,
  onProgress: (ratio: number) => void,
) =>
  invoke<void>("analyse_clip", {
    projectId,
    clipId,
    onProgress: new Channel(onProgress),
  });

/** The analysis of this clip then rejects with `analysisCancelled`. */
export const cancelAnalysis = (clipId: string) =>
  invoke<void>("cancel_analysis", { clipId });

/** `null` when the clip must be analysed first, or does not have to be. Rejects with a
 * `ProjectError`. */
export const framingPreview = (projectId: string, clipId: string) =>
  invoke<FramingPreview | null>("framing_preview", { projectId, clipId });

/** Resolves when all the clips are over, whether they succeeded or not. Rejects with a
 * `GenerationError` when the batch is refused: no clip was launched. */
export const generateClips = (projectId: string, clipIds: string[]) =>
  invoke<void>("generate_clips", { projectId, clipIds });

/** Does nothing when the clip is already over. */
export const cancelClip = (clipId: string) =>
  invoke<void>("cancel_clip", { clipId });

/** Cancels every clip that is not over, whatever its project. */
export const cancelAllClips = () => invoke<void>("cancel_all_clips");

/** How long the last generations of the project took. Up to date as soon as a job is over.
 * Rejects with a `ProjectError`. */
export const projectMeasures = (projectId: string) =>
  invoke<Measures>("project_measures", { projectId });

/** Calls `onChange` with the last job of each clip, now and then at each change. Only the
 * last caller is told. */
export const followJobs = (onChange: (jobs: Job[]) => void) =>
  invoke<void>("follow_jobs", { onChange: new Channel<Job[]>(onChange) });
