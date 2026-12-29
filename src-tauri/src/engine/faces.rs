//! Finds the faces in the images of a clip. The rest of the engine only knows
//! [`FaceDetector`], so that the tool behind it can be replaced.

#[cfg(target_os = "macos")]
mod vision;

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// How many bytes describe a pixel: blue, green, red, then one that means nothing.
pub(super) const BYTES_PER_PIXEL: usize = 4;

/// One image of a clip.
pub struct Image<'a> {
    pub width: usize,
    pub height: usize,
    /// Row by row from the top, four bytes per pixel: blue, green, red and an unused one.
    pub pixels: &'a [u8],
    /// In seconds from the beginning of the clip.
    pub time: f64,
}

/// Where a face is, in fractions of the image from its top left corner, and its mouth.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    /// How open the mouth is, in fraction of the height of the face. `None` when the lips
    /// are not seen.
    pub mouth: Option<f64>,
}

pub trait FaceDetector: Send + Sync {
    /// Returns the faces in any order. The error is the technical report of the tool. Called
    /// outside the asynchronous tasks: it can take its time.
    fn detect(&self, image: &Image) -> Result<Vec<Face>, String>;
}

/// The detector of the system the application runs on.
pub(super) fn system_detector() -> Arc<dyn FaceDetector> {
    #[cfg(target_os = "macos")]
    return Arc::new(vision::Vision);
    #[cfg(not(target_os = "macos"))]
    return Arc::new(NoDetector);
}

/// Refuses the automatic framing rather than ignoring the faces without a word.
#[cfg(not(target_os = "macos"))]
struct NoDetector;

#[cfg(not(target_os = "macos"))]
impl FaceDetector for NoDetector {
    fn detect(&self, _: &Image) -> Result<Vec<Face>, String> {
        Err("Le cadrage automatique n'est disponible que sur macOS. \
             Passez ce clip en cadrage manuel."
            .to_owned())
    }
}
