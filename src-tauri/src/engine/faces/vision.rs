//! The Vision framework of macOS.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::slice;

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{AnyThread, ClassType};
use objc2_core_foundation::CFRetained;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreateWithBytes, kCVPixelFormatType_32BGRA, kCVReturnSuccess,
};
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{
    VNDetectFaceLandmarksRequest, VNFaceObservation, VNImageOption, VNImageRequestHandler,
};

use super::{BYTES_PER_PIXEL, Face, FaceDetector, Image};

pub struct Vision;

impl FaceDetector for Vision {
    fn detect(&self, image: &Image) -> Result<Vec<Face>, String> {
        // Vision leaves temporary objects, which would pile up until the end of the thread.
        autoreleasepool(|_| {
            // SAFETY: the buffer is dropped at the end of this function, before the image.
            let buffer = unsafe { pixel_buffer(image) }?;
            let options = NSDictionary::<VNImageOption, AnyObject>::new();
            // SAFETY: there is no option whose type could be wrong.
            let handler = unsafe {
                VNImageRequestHandler::initWithCVPixelBuffer_options(
                    VNImageRequestHandler::alloc(),
                    &buffer,
                    &options,
                )
            };
            // SAFETY: a plain creation, without any argument.
            let request: Retained<VNDetectFaceLandmarksRequest> =
                unsafe { VNDetectFaceLandmarksRequest::new() };
            let requests = NSArray::from_slice(&[request.as_super().as_super()]);
            handler
                .performRequests_error(&requests)
                .map_err(|error| format!("Vision : {}", error.localizedDescription()))?;
            // SAFETY: the request is over, and nothing else uses it.
            let faces = unsafe { request.results() };
            let faces = faces.iter().flatten().map(|face| {
                // SAFETY: only reads the observation.
                let zone = unsafe { face.boundingBox() };
                Face {
                    left: zone.origin.x,
                    // Vision measures from the bottom of the image.
                    top: 1.0 - zone.origin.y - zone.size.height,
                    width: zone.size.width,
                    height: zone.size.height,
                    mouth: mouth_opening(&face),
                }
            });
            Ok(faces.collect())
        })
    }
}

/// The height of the space between the lips. The landmarks are in fractions of the face.
fn mouth_opening(face: &VNFaceObservation) -> Option<f64> {
    // SAFETY: only reads the observation. The points belong to `lips`, which outlives them,
    // and there are as many as it announces.
    let points = unsafe {
        let lips = face.landmarks()?.innerLips()?;
        let points = lips.normalizedPoints();
        if points.is_null() {
            return None;
        }
        slice::from_raw_parts(points, lips.pointCount())
            .iter()
            .map(|point| point.y)
            .collect::<Vec<f64>>()
    };
    let lowest = points.iter().copied().reduce(f64::min)?;
    let highest = points.iter().copied().reduce(f64::max)?;
    Some(highest - lowest)
}

/// Describes the image to macOS, without copying it.
///
/// # Safety
///
/// The result must not be used once the pixels of the image are gone.
unsafe fn pixel_buffer(image: &Image) -> Result<CFRetained<CVPixelBuffer>, String> {
    let bytes_per_row = image.width * BYTES_PER_PIXEL;
    assert_eq!(image.pixels.len(), bytes_per_row * image.height);
    let pixels = NonNull::from(image.pixels).cast::<c_void>();
    let mut buffer = ptr::null_mut();
    // SAFETY: the pixels have the announced size, which was just checked, and Vision only
    // reads them. `buffer` receives an object that belongs to the caller.
    unsafe {
        let status = CVPixelBufferCreateWithBytes(
            None,
            image.width,
            image.height,
            kCVPixelFormatType_32BGRA,
            pixels,
            bytes_per_row,
            None,
            ptr::null_mut(),
            None,
            NonNull::from(&mut buffer),
        );
        NonNull::new(buffer)
            .filter(|_| status == kCVReturnSuccess)
            .map(|buffer| CFRetained::from_raw(buffer))
            .ok_or_else(|| format!("Core Video : erreur {status}"))
    }
}
