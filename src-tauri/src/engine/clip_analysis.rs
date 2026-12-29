//! Analyses the framing of the clips, for their export or for their preview. Both use the same
//! analysis, which is only made once.

use std::path::Path;
use std::sync::Arc;

use tokio::sync::Mutex;

use super::clip::Clip;
use super::faces::FaceDetector;
use super::framing_analysis::{self, FramingAnalysis, SavedAnalyses, Subject};
use super::generation::{GenerationError, check_source, frame_count};
use super::source::Source;

pub(super) struct ClipAnalyser {
    detector: Arc<dyn FaceDetector>,
    saved: SavedAnalyses,
    /// Held during an analysis: the export and the preview of a clip may both need it.
    turn: Mutex<()>,
}

impl ClipAnalyser {
    pub(super) fn new(detector: Arc<dyn FaceDetector>, saved: SavedAnalyses) -> Self {
        Self {
            detector,
            saved,
            turn: Mutex::new(()),
        }
    }

    /// Returns the analysis saved for this clip, or makes it. `dir` receives temporary files.
    /// `on_progress` receives a ratio from 0 to 1, and is not called for a saved analysis.
    /// Dropping the future stops the tools.
    pub(super) async fn analyse(
        &self,
        ffmpeg: &Path,
        source: &Source,
        clip: &Clip,
        dir: &Path,
        on_progress: impl Fn(f64),
    ) -> Result<FramingAnalysis, GenerationError> {
        if let Some(saved) = self.find(source, clip) {
            return Ok(saved);
        }
        on_progress(0.0);
        let _turn = self.turn.lock().await;
        // It may have been made while this one was waiting.
        if let Some(saved) = self.find(source, clip) {
            return Ok(saved);
        }
        // Read first: the source could be replaced during the analysis.
        let subject = Subject::new(source, clip);
        let analysis = framing_analysis::analyse(
            ffmpeg,
            &self.detector,
            source,
            clip.start,
            frame_count(clip),
            dir,
            on_progress,
        )
        .await;
        // An unreadable source explains more than the report of FFmpeg.
        check_source(source)?;
        let analysis = analysis.map_err(|log| GenerationError::AnalysisFailed { log })?;
        self.saved.save(&clip.id, subject, &analysis);
        Ok(analysis)
    }

    /// Returns the saved analysis of this clip, unless the source or the limits have changed.
    pub(super) fn find(&self, source: &Source, clip: &Clip) -> Option<FramingAnalysis> {
        self.saved.find(&clip.id, &Subject::new(source, clip))
    }

    pub(super) fn forget(&self, clip_id: &str) {
        self.saved.forget(clip_id);
    }

    /// Returns once no analysis is in progress.
    pub(super) async fn until_idle(&self) {
        drop(self.turn.lock().await);
    }
}
