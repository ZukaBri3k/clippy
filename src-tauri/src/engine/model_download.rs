//! Installs the recommended Whisper model in the application data.

use std::fs;
use std::path::{Path, PathBuf};

use reqwest::Url;

use super::download::{self, ImportProgress};
use super::not_saved;
use super::project::ProjectError;
use super::whisper_model;

/// A fixed revision: the file cannot change behind this address.
pub(super) const ADDRESS: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/\
                                  5359861c739e955e79d9a303bcbc70fb988958b1/\
                                  ggml-large-v3-turbo-q5_0.bin";
const FILE_NAME: &str = "ggml-large-v3-turbo-q5_0.bin";

/// Returns the path of the model, which is only downloaded when it is not already there. The
/// file is checked before it is installed: a download that fails leaves nothing.
pub(super) async fn install(
    address: &str,
    data_dir: &Path,
    on_progress: &impl Fn(ImportProgress),
) -> Result<PathBuf, ProjectError> {
    let dir = data_dir.join("models");
    let path = dir.join(FILE_NAME);
    if whisper_model::check(&path).is_ok() {
        return Ok(path);
    }
    let url = Url::parse(address).map_err(|_| ProjectError::InvalidUrl)?;
    let download = download::fetch_as(FILE_NAME, url, data_dir, on_progress).await?;
    whisper_model::check(&download.path()).map_err(|_| ProjectError::InvalidModel)?;
    fs::create_dir_all(&dir).map_err(not_saved)?;
    fs::rename(download.path(), &path).map_err(not_saved)?;
    Ok(path)
}
