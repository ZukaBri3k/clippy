//! The engine holds every rule of the application and knows nothing about Tauri.
//! The Tauri commands and the automated tests both go through [`Engine`].

mod batch;
mod clip;
mod clip_analysis;
mod clips_prompt;
mod color;
mod diagnostic;
mod download;
mod exchange;
mod export;
mod faces;
mod fonts;
mod framing;
mod framing_analysis;
mod framing_change;
mod framing_correction;
mod framing_preview;
mod gaming;
mod generation;
mod intro;
mod measures;
mod media_tools;
mod model_download;
mod project;
mod project_list;
mod settings;
mod source;
mod split_screen;
mod storage;
mod subtitles;
mod transcript;
mod transcription;
mod webcam;
mod whisper_model;
mod youtube;

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tokio::sync::{oneshot, watch};

use batch::Queue;
pub use batch::{Job, JobState};
pub use clip::{Clip, ClipDraft, ClipField, ClipFieldError, ClipRule};
use clip_analysis::ClipAnalyser;
pub use clips_prompt::{Platform, clips_prompt};
pub use color::Color;
pub use diagnostic::{Capabilities, Check, Dependency, Diagnostic, Impact, Problem, Status};
pub use download::ImportProgress;
use download::{Address, Download};
use exchange::ClipList;
pub use exchange::{ImportError, ImportField, ImportMode, ImportRule};
pub use export::Export;
pub use faces::{Face, FaceDetector, Image};
pub use fonts::FontChoice;
pub use framing::{Framing, FramingMode};
use framing_analysis::SavedAnalyses;
pub use framing_correction::{CorrectedView, FramingCorrection};
pub use framing_preview::{
    FramingLayout, FramingPassage, FramingPreview, MovingZone, VisiblePerson,
};
pub use gaming::{GamingSettings, GamingZone};
use generation::Generator;
pub use generation::{GenerationError, Progress, RefusedClip};
pub use intro::IntroSettings;
pub use measures::{BatchMeasure, ClipMeasure, Measures, Step, StepMeasure};
pub use media_tools::SearchPaths;
use media_tools::Tools;
pub use project::{InvalidClip, Project, ProjectCheck, ProjectError, RenderSettings};
use project::{LastProject, ProjectFile};
pub use project_list::{ProjectList, ProjectSummary};
pub use settings::Settings;
pub use source::Source;
pub use subtitles::{SubtitleSettings, SubtitleStyle};
pub use transcript::{IgnoredLine, Transcript, TranscriptEntry, TranscriptFormat};
use transcription::WhisperCli;
pub use transcription::{Language, Transcriber, Transcription, Word};

pub struct Engine {
    data_dir: PathBuf,
    search: SearchPaths,
    settings: Mutex<Settings>,
    /// Held while a project file is read, changed and written back.
    project_changes: Mutex<()>,
    /// Stops the import in progress as soon as it is dropped.
    current_import: Mutex<Option<oneshot::Sender<()>>>,
    /// Same for the download of the Whisper model.
    current_model_download: Mutex<Option<oneshot::Sender<()>>>,
    model_address: String,
    queue: Queue,
    /// Used instead of whisper.cpp.
    transcriber: Option<Arc<dyn Transcriber>>,
    analyser: Arc<ClipAnalyser>,
    /// By clip. Stops an analysis launched on its own as soon as it is dropped.
    analyses: Mutex<HashMap<String, oneshot::Sender<()>>>,
}

impl Engine {
    /// Opens the engine on its data directory, which is created on the first write.
    pub fn open(data_dir: impl Into<PathBuf>, search: SearchPaths) -> Self {
        let data_dir = data_dir.into();
        download::delete_unfinished(&data_dir);
        Self {
            settings: Mutex::new(Settings::load(&data_dir)),
            analyser: analyser(faces::system_detector(), &data_dir),
            data_dir,
            search,
            project_changes: Mutex::new(()),
            current_import: Mutex::new(None),
            current_model_download: Mutex::new(None),
            model_address: model_download::ADDRESS.to_owned(),
            queue: Queue::new(),
            transcriber: None,
            analyses: Mutex::new(HashMap::new()),
        }
    }

    /// Replaces whisper.cpp, which is used by default.
    pub fn with_transcriber(mut self, transcriber: impl Transcriber + 'static) -> Self {
        self.transcriber = Some(Arc::new(transcriber));
        self
    }

    /// Replaces the detector of the system, which is used by default.
    pub fn with_face_detector(mut self, detector: impl FaceDetector + 'static) -> Self {
        self.analyser = analyser(Arc::new(detector), &self.data_dir);
        self
    }

    /// Replaces the address the Whisper model is downloaded from.
    pub fn with_model_address(mut self, address: &str) -> Self {
        self.model_address = address.to_owned();
        self
    }

    /// Checks everything the application depends on, as it is right now.
    pub async fn diagnose(&self) -> Diagnostic {
        let settings = self.settings.lock().unwrap().clone();
        diagnostic::run(&self.search, settings).await
    }

    /// Chooses the FFmpeg to try first. `None` goes back to the default search.
    pub fn set_ffmpeg_path(&self, path: Option<PathBuf>) -> io::Result<()> {
        self.update_settings(|settings| settings.ffmpeg_path = path)
    }

    /// Chooses the Whisper model. `None` forgets it.
    pub fn set_whisper_model_path(&self, path: Option<PathBuf>) -> io::Result<()> {
        self.update_settings(|settings| settings.whisper_model_path = path)
    }

    /// Downloads the recommended Whisper model into the application data, then chooses it. A
    /// download in progress is cancelled.
    pub async fn download_whisper_model(
        &self,
        on_progress: impl Fn(ImportProgress),
    ) -> Result<(), ProjectError> {
        let (current, cancelled) = oneshot::channel();
        *self.current_model_download.lock().unwrap() = Some(current);

        // Dropping a download that is not finished deletes its file.
        let path = tokio::select! {
            biased;
            _ = cancelled => return Err(ProjectError::ImportCancelled),
            path = model_download::install(&self.model_address, &self.data_dir, &on_progress) => path?,
        };
        self.set_whisper_model_path(Some(path)).map_err(not_saved)
    }

    /// Stops the download of the Whisper model, if any, which then fails with
    /// [`ProjectError::ImportCancelled`].
    pub fn cancel_model_download(&self) {
        self.current_model_download.lock().unwrap().take();
    }

    /// Creates a project from a local video, saves it and makes it the one to restore.
    pub async fn create_project(&self, video: &Path) -> Result<Project, ProjectError> {
        let project = Project::new(self.analyse(video).await?);
        let project = self.save_new_project(project).map_err(not_saved)?;
        Ok(project)
    }

    async fn analyse(&self, video: &Path) -> Result<Source, ProjectError> {
        let ffprobe = self.find_tools().await.ffprobe;
        let ffprobe = ffprobe.ok_or(ProjectError::FfprobeNotFound)?.path;
        let video = std::path::absolute(video).map_err(|_| ProjectError::FileNotFound)?;
        source::analyse(&ffprobe, &video).await
    }

    /// Downloads a video into the application data, then creates a project from it like
    /// [`Engine::create_project`] does. The address is the one of a file or of a YouTube
    /// video. An import in progress is cancelled.
    pub async fn create_project_from_url(
        &self,
        address: &str,
        on_progress: impl Fn(ImportProgress),
    ) -> Result<Project, ProjectError> {
        let (current, cancelled) = oneshot::channel();
        *self.current_import.lock().unwrap() = Some(current);

        // Dropping an import that is not finished deletes its file.
        let (mut download, mut source, reference) = tokio::select! {
            biased;
            _ = cancelled => return Err(ProjectError::ImportCancelled),
            imported = self.import(address, on_progress) => imported?,
        };
        download
            .move_to_sources(&self.data_dir)
            .map_err(not_saved)?;
        source.path = download.path();
        let mut project = Project::new(source);
        project.reference = reference;
        let project = self.save_new_project(project).map_err(not_saved)?;
        download.keep();
        Ok(project)
    }

    /// Returns the downloaded file, its characteristics and the reference to keep.
    async fn import(
        &self,
        address: &str,
        on_progress: impl Fn(ImportProgress),
    ) -> Result<(Download, Source, Option<String>), ProjectError> {
        let address = download::read_address(address)?;
        let tools = self.find_tools().await;
        let ffprobe = tools.ffprobe.ok_or(ProjectError::FfprobeNotFound)?.path;
        let (download, reference) = match address {
            Address::File(url) => {
                let download = download::fetch(url, &self.data_dir, &on_progress).await?;
                (download, None)
            }
            Address::Youtube(link) => {
                let yt_dlp = youtube::find_yt_dlp(&self.search)
                    .await
                    .ok_or(ProjectError::YtDlpNotFound)?;
                let ffmpeg = tools.ffmpeg.ok_or(ProjectError::FfmpegNotFound)?;
                let download = youtube::fetch(
                    &yt_dlp.path,
                    &ffmpeg.path,
                    &self.search,
                    &link,
                    &self.data_dir,
                    &on_progress,
                )
                .await?;
                (download, Some(link))
            }
        };
        on_progress(ImportProgress::Analysing);
        let source = source::analyse(&ffprobe, &download.path()).await?;
        Ok((download, source, reference))
    }

    /// Stops the import in progress, if any, which then fails with
    /// [`ProjectError::ImportCancelled`]. Returns whether there was one.
    pub fn cancel_import(&self) -> bool {
        let current = self.current_import.lock().unwrap().take();
        current.is_some_and(|import| !import.is_closed())
    }
    async fn find_tools(&self) -> Tools {
        let ffmpeg_path = self.settings.lock().unwrap().ffmpeg_path.clone();
        media_tools::find_tools(&self.search, ffmpeg_path.as_deref()).await
    }

    fn save_new_project(&self, project: Project) -> io::Result<Project> {
        let file = ProjectFile::new(project);
        file.save(&self.data_dir)?;
        LastProject {
            id: file.project.id.clone(),
        }
        .save(&self.data_dir)
        .inspect_err(|_| {
            // Nothing refers to this project: it must not be left behind.
            let _ = file.delete(&self.data_dir);
        })?;
        Ok(file.project)
    }

    /// Opens the last project again, or returns `None` when there is none to restore.
    pub fn last_project(&self) -> Result<Option<Project>, ProjectError> {
        match LastProject::load(&self.data_dir) {
            Some(last) => {
                let file = ProjectFile::load(&self.data_dir, &last.id)?;
                Ok(file.map(|file| self.restore_jobs(file)))
            }
            None => Ok(None),
        }
    }

    /// Makes the jobs of a project known again, and deletes what the interrupted ones left
    /// in their destination.
    fn restore_jobs(&self, file: ProjectFile) -> Project {
        for job in self.queue.restore(&file.project, file.jobs) {
            generation::delete_unfinished(&job);
        }
        file.project
    }

    /// Lists every existing project, including those whose video was moved.
    pub fn projects(&self) -> Result<ProjectList, ProjectError> {
        project_list::read(&self.data_dir)
    }

    /// Opens a project of the list, which becomes the one to restore. It can be opened even
    /// when its video was moved.
    pub fn open_project(&self, id: &str) -> Result<Project, ProjectError> {
        let file = self.load_file(id)?;
        LastProject { id: id.to_owned() }
            .save(&self.data_dir)
            .map_err(not_saved)?;
        Ok(self.restore_jobs(file))
    }

    /// Names the project. An empty title names it after its video again.
    pub fn rename_project(&self, id: &str, title: &str) -> Result<Project, ProjectError> {
        let title = title.trim();
        self.update_project(id, |project| {
            project.title = (!title.is_empty()).then(|| title.to_owned());
            Ok(())
        })
    }

    /// Deletes a project for good, and stops what it is generating. The exports stay, and so
    /// does the video, unless the application downloaded it and no other project uses it.
    pub fn delete_project(&self, id: &str) -> Result<(), ProjectError> {
        let project = {
            let _changing = self.project_changes.lock().unwrap();
            let file = self.load_file(id)?;
            file.delete(&self.data_dir)
                .map_err(|error| ProjectError::NotDeleted {
                    reason: error.to_string(),
                })?;
            LastProject::forget(&self.data_dir, id);
            file.project
        };
        // Afterwards: nothing can be launched any more for this project.
        self.queue.forget_project(id);
        for clip in &project.clips {
            self.cancel_analysis(&clip.id);
            self.analyser.forget(&clip.id);
        }
        self.delete_download(&project.source.path);
        Ok(())
    }

    /// Deletes a video that the application downloaded, once no project uses it.
    fn delete_download(&self, video: &Path) {
        let Some(dir) = download::source_dir(&self.data_dir, video) else {
            return;
        };
        // A project that cannot be read may use it.
        let unused = self.projects().is_ok_and(|list| {
            let mut others = list.projects.iter();
            list.unreadable.is_empty() && !others.any(|other| other.source == video)
        });
        if unused {
            // The project is deleted all the same: only disk space is lost.
            let _ = fs::remove_dir_all(dir);
        }
    }

    /// Tells whether the source of the project is still there, and which clips it no longer
    /// suits.
    pub fn check_project(&self, id: &str) -> Result<ProjectCheck, ProjectError> {
        let project = self.load_project(id)?;
        Ok(ProjectCheck {
            source_found: project.source.is_found(),
            invalid_clips: project.invalid_clips(),
        })
    }

    /// Makes the project work on another file, for instance when its source was moved. The
    /// file is analysed first. Every clip is kept, even those that end after the new source:
    /// [`Engine::check_project`] reports them.
    pub async fn replace_source(&self, id: &str, video: &Path) -> Result<Project, ProjectError> {
        let source = self.analyse(video).await?;
        self.update_project(id, |project| {
            project.source = source;
            Ok(())
        })
    }

    /// Checks a clip against the rules of [`Engine::add_clip`], without saving anything.
    pub fn check_clip(&self, project_id: &str, draft: &ClipDraft) -> Result<(), ProjectError> {
        self.load_project(project_id)?.check(draft)
    }

    /// Adds a clip at the end of the list. Like every change of a project, it is saved at
    /// once and the updated project is returned.
    pub fn add_clip(&self, project_id: &str, draft: ClipDraft) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| project.add_clip(draft))
    }

    pub fn update_clip(
        &self,
        project_id: &str,
        clip_id: &str,
        draft: ClipDraft,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| project.update_clip(clip_id, draft))
    }

    pub fn delete_clip(&self, project_id: &str, clip_id: &str) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| project.delete_clip(clip_id))
    }

    /// Reads the text of a file, to be given to [`Engine::import_clips`].
    pub fn read_clips_file(&self, path: &Path) -> Result<String, ProjectError> {
        fs::read_to_string(path).map_err(|_| ProjectError::UnreadableClipsFile)
    }

    /// Imports every clip of a text in the exchange format, or none if there is any error.
    pub fn import_clips(
        &self,
        project_id: &str,
        json: &str,
        mode: ImportMode,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| project.import_clips(json, mode))
    }

    /// Writes the clips in the exchange format. An existing file is replaced.
    pub fn export_clips(&self, project_id: &str, path: &Path) -> Result<(), ProjectError> {
        let project = self.load_project(project_id)?;
        storage::write_json(path, &ClipList::new(&project.clips)).map_err(|error| {
            ProjectError::NotExported {
                reason: error.to_string(),
            }
        })
    }

    /// Chooses the folder that receives the exports of the project.
    pub fn set_destination(
        &self,
        project_id: &str,
        destination: &Path,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| {
            project.render_settings.destination = Some(destination.to_owned());
            Ok(())
        })
    }

    /// Chooses which part of the image is kept by the exports of these clips. The position
    /// goes from 0 (left) to 1 (right): beyond, the zone stops at the edge of the image. Each
    /// clip keeps its corrections: those of `framing` are ignored. Nothing changes when one of
    /// the clips does not exist.
    pub fn set_framing(
        &self,
        project_id: &str,
        clip_ids: &[String],
        framing: Framing,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| project.set_framing(clip_ids, framing))
    }

    /// Chooses how these clips are framed. Each one keeps its own position, which an automatic
    /// framing uses when there is no face. `split_screen` tells whether an automatic framing
    /// shows two people one above the other; the choice does not change in manual. Nothing
    /// changes when one of the clips does not exist.
    pub fn set_framing_mode(
        &self,
        project_id: &str,
        clip_ids: &[String],
        mode: FramingMode,
        split_screen: bool,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| {
            project.set_framing_mode(clip_ids, mode, split_screen)
        })
    }

    /// Chooses whether these clips show a player above the game, and which parts of the image.
    /// It only has an effect in automatic. Nothing changes when one of the clips does not exist.
    pub fn set_gaming(
        &self,
        project_id: &str,
        clip_ids: &[String],
        gaming: GamingSettings,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| project.set_gaming(clip_ids, gaming))
    }

    /// Chooses what a clip shows during a part of it, whatever its analysis finds. The rest of the
    /// clip does not change. The correction takes the place of the previous ones where they
    /// overlap, and an empty one changes nothing. It only has an effect in automatic, and within
    /// the limits of the clip. A person or a split screen that is not possible has none either.
    pub fn correct_framing(
        &self,
        project_id: &str,
        clip_id: &str,
        correction: FramingCorrection,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| {
            project.correct_framing(clip_id, correction)
        })
    }

    /// Moves the beginning of a passage of [`Engine::framing_preview`] to another time, both in
    /// seconds from the beginning of the source. The passage and the previous one keep what they
    /// show: one of them becomes longer, and the other one shorter. The change stops within the
    /// limits given by the preview. Nothing changes when no passage begins there, when it cannot
    /// move, or when the clip is not analysed.
    pub fn move_framing_change(
        &self,
        project_id: &str,
        clip_id: &str,
        from: f64,
        to: f64,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| {
            let index = project.clip_index(clip_id)?;
            let clip = &project.clips[index];
            if !clip.framing.needs_analysis(&project.source) {
                return Ok(());
            }
            let Some(analysis) = self.analyser.find(&project.source, clip) else {
                return Ok(());
            };
            let plan = analysis.plan(clip, project.source.ratio());
            if let Some(corrections) = framing_change::move_change(clip, &plan, from, to) {
                project.clips[index].framing.corrections = corrections;
            }
            Ok(())
        })
    }

    /// Lets the analysis choose again what the passage of [`Engine::framing_preview`] that begins at
    /// this time shows, in seconds from the beginning of the source. Its limits do not move.
    /// Nothing changes when it is not corrected, or when the clip is not analysed.
    pub fn reset_framing(
        &self,
        project_id: &str,
        clip_id: &str,
        start: f64,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| {
            let index = project.clip_index(clip_id)?;
            let clip = &project.clips[index];
            if !clip.framing.needs_analysis(&project.source) {
                return Ok(());
            }
            let Some(analysis) = self.analyser.find(&project.source, clip) else {
                return Ok(());
            };
            let ratio = project.source.ratio();
            let plan = |clip: &Clip| analysis.plan(clip, ratio);
            if let Some(corrections) = framing_change::reset(clip, plan, start) {
                project.clips[index].framing.corrections = corrections;
            }
            Ok(())
        })
    }

    /// Goes back to the result of the analysis in place of the correction that begins at this
    /// time, in seconds from the beginning of the source. Nothing changes when there is none.
    pub fn cancel_correction(
        &self,
        project_id: &str,
        clip_id: &str,
        start: f64,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| {
            project.cancel_correction(clip_id, start)
        })
    }

    /// Chooses whether the clips have subtitles, the language spoken in them and the
    /// style of the text.
    pub fn set_subtitles(
        &self,
        project_id: &str,
        subtitles: SubtitleSettings,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| {
            project.render_settings.subtitles = subtitles;
            Ok(())
        })
    }

    /// Chooses whether the clips begin with their title, and how it looks.
    pub fn set_intro(
        &self,
        project_id: &str,
        intro: IntroSettings,
    ) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| {
            project.render_settings.intro = intro;
            Ok(())
        })
    }

    /// Lists the fonts that every project can use.
    pub fn fonts(&self) -> Vec<FontChoice> {
        fonts::list(&self.data_dir)
    }

    /// Adds a font to the list, for all the projects. Its file is copied.
    pub fn import_font(&self, path: &Path) -> Result<FontChoice, ProjectError> {
        fonts::import(&self.data_dir, path)
    }

    /// Gives a transcript to the project, in place of the previous one if any: the content of
    /// an SRT file, or a text with its times. Nothing changes when no line is understood.
    pub fn import_transcript(&self, project_id: &str, text: &str) -> Result<Project, ProjectError> {
        let transcript = transcript::read(text)
            .map_err(|ignored| ProjectError::NoTranscriptEntry { ignored })?;
        self.update_project(project_id, |project| {
            project.transcript = Some(transcript);
            Ok(())
        })
    }

    pub fn remove_transcript(&self, project_id: &str) -> Result<Project, ProjectError> {
        self.update_project(project_id, |project| {
            project.transcript = None;
            Ok(())
        })
    }

    /// Reads the text of a file, to be given to [`Engine::import_transcript`].
    pub fn read_transcript_file(&self, path: &Path) -> Result<String, ProjectError> {
        let bytes = fs::read(path).map_err(|_| ProjectError::UnreadableTranscriptFile)?;
        transcript::decode(&bytes).ok_or(ProjectError::UnreadableTranscriptFile)
    }

    /// Searches what the export of an automatic clip will show, without generating it.
    /// [`Engine::framing_preview`] then tells the result, which the generation uses too.
    /// `on_progress` receives a ratio from 0 to 1. A framing that does not depend on the faces
    /// has nothing to analyse. A previous analysis of the same clip is cancelled.
    pub async fn analyse_clip(
        &self,
        project_id: &str,
        clip_id: &str,
        on_progress: impl Fn(f64),
    ) -> Result<(), GenerationError> {
        let (current, cancelled) = oneshot::channel();
        {
            let mut analyses = self.analyses.lock().unwrap();
            // Those that are over.
            analyses.retain(|_, analysis| !analysis.is_closed());
            analyses.insert(clip_id.to_owned(), current);
        }
        tokio::select! {
            biased;
            // Dropping an analysis stops its tools, then deletes its files.
            _ = cancelled => Err(GenerationError::AnalysisCancelled),
            result = self.analyse_framing(project_id, clip_id, on_progress) => result,
        }
    }

    async fn analyse_framing(
        &self,
        project_id: &str,
        clip_id: &str,
        on_progress: impl Fn(f64),
    ) -> Result<(), GenerationError> {
        let project = self.load_project(project_id)?;
        let position = project.clip_index(clip_id)?;
        let clip = &project.clips[position];
        if !clip.framing.needs_analysis(&project.source) {
            return Ok(());
        }
        generation::check_source(&project.source)?;
        generation::check_clips(&project, &[position])?;
        let ffmpeg = self.find_tools().await.ffmpeg;
        let ffmpeg = ffmpeg
            .filter(|ffmpeg| ffmpeg.supported)
            .ok_or(GenerationError::FfmpegUnavailable)?;
        // Deleted with its content when this function ends, whatever the result.
        let dir = tempfile::tempdir().map_err(|error| GenerationError::AnalysisFailed {
            log: error.to_string(),
        })?;
        self.analyser
            .analyse(&ffmpeg.path, &project.source, clip, dir.path(), on_progress)
            .await?;
        // Its analysis may have been saved just after the clip was removed.
        if self.load_project(project_id)?.clip_index(clip_id).is_err() {
            self.analyser.forget(clip_id);
            return Err(GenerationError::AnalysisCancelled);
        }
        Ok(())
    }

    /// Stops the analysis of this clip launched by [`Engine::analyse_clip`], if any, which then
    /// fails with [`GenerationError::AnalysisCancelled`]. Its generation goes on. Removing the
    /// clip, or changing its limits or the source, does the same.
    pub fn cancel_analysis(&self, clip_id: &str) {
        self.analyses.lock().unwrap().remove(clip_id);
    }

    /// Returns what the export of an automatic clip would show now, or `None` when it is not
    /// known: the clip was not analysed, or the source or the limits have changed since.
    /// There is nothing to tell either about a framing that does not depend on the faces.
    pub fn framing_preview(
        &self,
        project_id: &str,
        clip_id: &str,
    ) -> Result<Option<FramingPreview>, ProjectError> {
        let project = self.load_project(project_id)?;
        let clip = &project.clips[project.clip_index(clip_id)?];
        if !clip.framing.needs_analysis(&project.source) {
            return Ok(None);
        }
        let analysis = self.analyser.find(&project.source, clip);
        Ok(analysis.map(|analysis| FramingPreview::new(&analysis, &project.source, clip)))
    }

    /// Generates the vertical videos of these clips in the destination of the project, one
    /// after the other in the order of the list, and returns when all of them are over.
    /// What becomes of each clip is told by [`Engine::jobs`].
    ///
    /// Everything is checked first: an error means that no clip was launched.
    pub async fn generate_clips(
        &self,
        project_id: &str,
        clip_ids: &[String],
    ) -> Result<(), GenerationError> {
        let project = self.load_project(project_id)?;
        let mut positions = clip_ids
            .iter()
            .map(|id| project.clip_index(id))
            .collect::<Result<Vec<_>, _>>()?;
        positions.sort_unstable();
        positions.dedup();
        if positions.is_empty() {
            return Err(GenerationError::NothingToGenerate);
        }
        generation::check(&project, &positions)?;
        let mut generator = Generator::new(self.find_tools().await, self.analyser.clone()).await?;
        let settings = &project.render_settings;
        let font = |id| fonts::load(&self.data_dir, id).ok_or(GenerationError::FontNotFound);
        if settings.intro.enabled {
            diagnostic::require_ass_filter(&generator.ffmpeg.path)
                .await
                .map_err(|_| GenerationError::IntroUnavailable)?;
            generator.intro_font = Some(font(&settings.intro.font)?);
        }
        if settings.subtitles.enabled {
            generator.subtitle_font = Some(font(&settings.subtitles.font)?);
            generator.transcriber = self
                .transcriber(&generator.ffmpeg.path, &project, &positions)
                .await?;
        }
        self.queue
            .run(
                &generator,
                &project,
                &positions,
                |jobs| self.record(jobs),
                |clip, batch| {
                    // The export matters more than its measure: a failure here is not reported.
                    let _ = self.update_project(project_id, |project| {
                        project.record_measure(clip, batch);
                        Ok(())
                    });
                },
            )
            .await
    }

    /// Tells how long the last generation of each clip and the last batch of the project
    /// took, including before a restart. A generation is measured before [`Engine::jobs`]
    /// tells that it is over.
    pub fn measures(&self, project_id: &str) -> Result<Measures, ProjectError> {
        Ok(self.load_project(project_id)?.measures)
    }

    /// Stops the generation of this clip, or takes it out of the queue. The other clips
    /// go on. Nothing happens when it is already over.
    pub fn cancel_clip(&self, clip_id: &str) {
        self.queue
            .cancel(|job| job.clip.id == clip_id, |jobs| self.record(jobs));
    }

    /// Stops the current generation and empties the queue, whatever the project. The
    /// exports that are finished stay.
    pub fn cancel_all_clips(&self) {
        self.queue.cancel(|_| true, |jobs| self.record(jobs));
    }

    /// To be called before the application is closed: nothing can be generated afterwards.
    /// Every generation that is not over is stopped, and fails with
    /// [`GenerationError::Interrupted`]. The analyses are cancelled. Returns once the tools are
    /// stopped and their files deleted.
    pub async fn interrupt_generation(&self) {
        self.analyses.lock().unwrap().clear();
        self.queue.interrupt(|jobs| self.record(jobs)).await;
        self.analyser.until_idle().await;
    }

    /// Saves the state of these jobs in the files of their projects.
    fn record(&self, jobs: &[Job]) -> Result<(), ProjectError> {
        let mut by_project: HashMap<&str, Vec<Job>> = HashMap::new();
        for job in jobs {
            let jobs = by_project.entry(&job.project_id).or_default();
            jobs.push(job.clone());
        }
        let mut result = Ok(());
        for (id, jobs) in by_project {
            let recorded = self.update_file(id, |file| {
                file.record(&jobs);
                Ok(())
            });
            // The other projects are saved all the same.
            result = result.and(recorded.map(drop));
        }
        result
    }

    /// The last job of each clip, in all the projects opened since the engine was. The
    /// receiver always gives the current state and tells when it changes.
    pub fn jobs(&self) -> watch::Receiver<Vec<Job>> {
        self.queue.jobs()
    }

    /// Returns what transcribes the voice in these clips, or `None` when it is unavailable
    /// but the transcript covers all of them. Fails when a clip cannot have subtitles.
    async fn transcriber(
        &self,
        ffmpeg: &Path,
        project: &Project,
        positions: &[usize],
    ) -> Result<Option<Arc<dyn Transcriber>>, GenerationError> {
        diagnostic::require_ass_filter(ffmpeg)
            .await
            .map_err(|problem| subtitles_unavailable(Dependency::AssFilter, problem))?;
        let covered = |&position: &usize| {
            generation::given_words(project, &project.clips[position]).is_some()
        };
        match self.find_transcriber(project).await {
            Ok(transcriber) => Ok(Some(transcriber)),
            Err(_) if positions.iter().all(covered) => Ok(None),
            Err(error) => Err(error),
        }
    }

    async fn find_transcriber(
        &self,
        project: &Project,
    ) -> Result<Arc<dyn Transcriber>, GenerationError> {
        if !project.source.has_audio {
            return Err(GenerationError::SourceWithoutSound);
        }
        if let Some(transcriber) = &self.transcriber {
            return Ok(transcriber.clone());
        }
        let settings = self.settings.lock().unwrap().clone();
        let model = diagnostic::chosen_model(&self.search, &settings)
            .map_err(|problem| subtitles_unavailable(Dependency::WhisperModel, problem))?;
        let style = project.render_settings.subtitles.style;
        if style == SubtitleStyle::HighlightedWord && !model.times_words() {
            return Err(subtitles_unavailable(
                Dependency::WhisperModel,
                Problem::NoWordTimes,
            ));
        }
        let program = diagnostic::find_whisper_cli(&self.search)
            .await
            .ok_or_else(|| {
                subtitles_unavailable(Dependency::WhisperCli, Problem::WhisperCliNotFound)
            })?
            .path;
        Ok(Arc::new(WhisperCli { program, model }))
    }

    fn load_project(&self, id: &str) -> Result<Project, ProjectError> {
        Ok(self.load_file(id)?.project)
    }

    fn load_file(&self, id: &str) -> Result<ProjectFile, ProjectError> {
        ProjectFile::load(&self.data_dir, id)?.ok_or(ProjectError::ProjectNotFound)
    }

    fn update_project(
        &self,
        id: &str,
        change: impl FnOnce(&mut Project) -> Result<(), ProjectError>,
    ) -> Result<Project, ProjectError> {
        let mut removed = Vec::new();
        let mut outdated = Vec::new();
        let file = self.update_file(id, |file| {
            let source = file.project.source.clone();
            let before = file.project.clips.clone();
            change(&mut file.project)?;
            let project = &file.project;
            for clip in before {
                match project.clip_index(&clip.id) {
                    Err(_) => removed.push(clip),
                    Ok(index) => {
                        let current = &project.clips[index];
                        let limits = (current.start, current.end);
                        if limits != (clip.start, clip.end) || project.source != source {
                            outdated.push(clip);
                        }
                    }
                }
            }
            Ok(())
        })?;
        for clip in outdated {
            self.cancel_analysis(&clip.id);
        }
        // Several changes can remove clips: their analyses are never used again.
        for clip in removed {
            self.cancel_analysis(&clip.id);
            self.analyser.forget(&clip.id);
        }
        Ok(file.project)
    }

    fn update_file(
        &self,
        id: &str,
        change: impl FnOnce(&mut ProjectFile) -> Result<(), ProjectError>,
    ) -> Result<ProjectFile, ProjectError> {
        let _changing = self.project_changes.lock().unwrap();
        let mut file = self.load_file(id)?;
        change(&mut file)?;
        file.save(&self.data_dir).map_err(not_saved)?;
        Ok(file)
    }

    fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut current = self.settings.lock().unwrap();
        let mut updated = current.clone();
        change(&mut updated);
        updated.save(&self.data_dir)?;
        *current = updated;
        Ok(())
    }
}

fn analyser(detector: Arc<dyn FaceDetector>, data_dir: &Path) -> Arc<ClipAnalyser> {
    Arc::new(ClipAnalyser::new(detector, SavedAnalyses::new(data_dir)))
}

fn not_saved(error: io::Error) -> ProjectError {
    ProjectError::NotSaved {
        reason: error.to_string(),
    }
}

fn subtitles_unavailable(dependency: Dependency, problem: Problem) -> GenerationError {
    GenerationError::SubtitlesUnavailable {
        dependency,
        problem,
    }
}
