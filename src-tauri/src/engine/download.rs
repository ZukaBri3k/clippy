//! Turns the address of a video into a local file. Once the project is created, nothing
//! distinguishes its source from a file that was already on the disk.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use percent_encoding::percent_decode_str;
use reqwest::header::CONTENT_TYPE;
use reqwest::redirect::{Attempt, Policy};
use reqwest::{Client, Response, Url};
use serde::Serialize;
use tokio::io::AsyncWriteExt;

use super::not_saved;
use super::project::ProjectError;
use super::youtube;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest silence of the server. The whole download can last as long as it needs.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_REDIRECTS: usize = 10;
pub(super) const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
/// Without the extension. macOS refuses names longer than 255 bytes.
const MAX_STEM_BYTES: usize = 200;

/// Holds the unfinished downloads, each in its own directory.
const UNFINISHED_DIR: &str = "downloading";
/// Holds the downloaded sources, each in its own directory so that they keep their name.
const SOURCES_DIR: &str = "sources";

/// What an import from an address is doing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "step", rename_all = "camelCase")]
pub enum ImportProgress {
    /// In bytes. Some servers do not announce the total.
    Downloading {
        received: u64,
        total: Option<u64>,
    },
    Analysing,
}

/// A downloaded file, deleted with its directory unless it is kept.
pub(super) struct Download {
    dir: PathBuf,
    name: OsString,
    kept: bool,
}

impl Download {
    /// Creates the directory that receives the file.
    pub(super) fn create(data_dir: &Path) -> io::Result<Self> {
        let dir = data_dir
            .join(UNFINISHED_DIR)
            .join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir)?;
        Ok(Self {
            dir,
            name: OsString::new(),
            kept: false,
        })
    }

    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Finds the file when another program has named it. Returns whether there is one.
    pub(super) fn take_name_of_only_file(&mut self) -> io::Result<bool> {
        let entry = fs::read_dir(&self.dir)?.next().transpose()?;
        self.name = entry
            .as_ref()
            .map(fs::DirEntry::file_name)
            .unwrap_or_default();
        Ok(entry.is_some())
    }

    pub(super) fn path(&self) -> PathBuf {
        self.dir.join(&self.name)
    }

    /// Moves the file among the sources. It is still deleted unless [`Download::keep`] is
    /// called.
    pub(super) fn move_to_sources(&mut self, data_dir: &Path) -> io::Result<()> {
        let sources = data_dir.join(SOURCES_DIR);
        fs::create_dir_all(&sources)?;
        let dir = sources.join(self.dir.file_name().expect("named at its creation"));
        fs::rename(&self.dir, &dir)?;
        self.dir = dir;
        Ok(())
    }

    pub(super) fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        if !self.kept {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

/// Returns the directory that only holds this video, or `None` when the application did not
/// download it: the file then belongs to the user.
pub(super) fn source_dir(data_dir: &Path, video: &Path) -> Option<PathBuf> {
    let dir = video.parent()?;
    (dir.parent()? == data_dir.join(SOURCES_DIR)).then(|| dir.to_owned())
}

/// Deletes what an application closed during a download has left.
pub(super) fn delete_unfinished(data_dir: &Path) {
    let _ = fs::remove_dir_all(data_dir.join(UNFINISHED_DIR));
}

fn parse(address: &str) -> Option<Url> {
    let address = address.trim();
    match Url::parse(address) {
        Err(url::ParseError::RelativeUrlWithoutBase) if !address.starts_with('/') => {
            Url::parse(&format!("https://{address}")).ok()
        }
        result => result.ok(),
    }
}

/// Nobody can read or change the file on its way. This includes a server of this computer,
/// which the tests rely on.
fn is_protected(url: &Url) -> bool {
    url.scheme() == "https" || is_local(url)
}

fn is_local(url: &Url) -> bool {
    url.scheme() == "http" && url.host_str() == Some("127.0.0.1")
}

/// Only what cannot be a video is refused here, since many servers announce a vague type:
/// the analysis of the file has the last word.
fn announces_something_else(response: &Response) -> bool {
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let kind = content_type.split(';').next().unwrap_or_default().trim();
    kind.starts_with("image/")
        || kind.ends_with("mpegurl")
        || matches!(
            kind,
            "text/html"
                | "application/xhtml+xml"
                | "application/json"
                | "application/xml"
                | "text/xml"
                | "application/pdf"
                | "application/zip"
        )
}

/// What an address leads to.
pub(super) enum Address {
    File(Url),
    /// The link to one video.
    Youtube(String),
}

/// Reads an address typed by the user, before anything is downloaded.
pub(super) fn read_address(text: &str) -> Result<Address, ProjectError> {
    let url = parse(text).ok_or(ProjectError::InvalidUrl)?;
    if youtube::is_youtube(&url) {
        youtube::video_link(&url)
            .map(Address::Youtube)
            .ok_or(ProjectError::NotAYoutubeVideo)
    } else if is_protected(&url) {
        Ok(Address::File(url))
    } else {
        Err(ProjectError::InvalidUrl)
    }
}

/// Downloads the file at this address into the application data.
pub(super) async fn fetch(
    url: Url,
    data_dir: &Path,
    on_progress: &impl Fn(ImportProgress),
) -> Result<Download, ProjectError> {
    let response = request(url).await?;
    if announces_something_else(&response) {
        return Err(ProjectError::NotAVideoUrl);
    }

    let name = file_name(response.url());
    save(response, &name, data_dir, on_progress).await
}

/// Downloads the file at this address into the application data, whatever it is, under the
/// given name.
pub(super) async fn fetch_as(
    name: &str,
    url: Url,
    data_dir: &Path,
    on_progress: &impl Fn(ImportProgress),
) -> Result<Download, ProjectError> {
    save(request(url).await?, name, data_dir, on_progress).await
}

async fn request(url: Url) -> Result<Response, ProjectError> {
    let client = client().map_err(failed)?;
    let response = client.get(url).send().await.map_err(failed)?;
    let status = response.status();
    if !status.is_success() {
        return Err(ProjectError::DownloadRefused {
            status: status.as_u16(),
        });
    }
    Ok(response)
}

async fn save(
    response: Response,
    name: &str,
    data_dir: &Path,
    on_progress: &impl Fn(ImportProgress),
) -> Result<Download, ProjectError> {
    let mut download = Download::create(data_dir).map_err(not_saved)?;
    download.name = name.into();
    write(response, &download.path(), on_progress).await?;
    Ok(download)
}

fn client() -> reqwest::Result<Client> {
    Client::builder()
        .user_agent(concat!("clippy/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        // The address can hold a private access token.
        .referer(false)
        .redirect(Policy::custom(follow))
        .build()
}

#[derive(Debug)]
struct UnprotectedRedirect;

impl std::fmt::Display for UnprotectedRedirect {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("redirect to an address without HTTPS")
    }
}

impl std::error::Error for UnprotectedRedirect {}

fn follow(attempt: Attempt) -> reqwest::redirect::Action {
    if attempt.previous().len() > MAX_REDIRECTS {
        return attempt.error("too many redirects");
    }
    // A website must not send to a server of this computer.
    let from_here = attempt.previous().iter().all(is_local);
    if attempt.url().scheme() == "https" || (from_here && is_local(attempt.url())) {
        attempt.follow()
    } else {
        attempt.error(UnprotectedRedirect)
    }
}

async fn write(
    mut response: Response,
    path: &Path,
    on_progress: &impl Fn(ImportProgress),
) -> Result<(), ProjectError> {
    let total = response.content_length();
    let mut received = 0;
    let mut file = tokio::fs::File::create(path).await.map_err(not_saved)?;
    on_progress(ImportProgress::Downloading { received, total });
    let mut last_report = Instant::now();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        file.write_all(&chunk).await.map_err(not_saved)?;
        received += chunk.len() as u64;
        if last_report.elapsed() >= PROGRESS_INTERVAL {
            on_progress(ImportProgress::Downloading { received, total });
            last_report = Instant::now();
        }
    }
    // Reports a failure of the last write, which `sync_all` would hide.
    file.flush().await.map_err(not_saved)?;
    file.sync_all().await.map_err(not_saved)?;
    on_progress(ImportProgress::Downloading { received, total });
    Ok(())
}

/// The name at the end of the address, which the user recognises, made safe for the disk.
fn file_name(url: &Url) -> String {
    let last_segment = url.path().rsplit('/').next().unwrap_or_default();
    let decoded = percent_decode_str(last_segment).decode_utf8_lossy();
    let name: String = decoded
        .chars()
        .map(|c| {
            if c == '/' || c == ':' || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let name = Path::new(name.trim_start_matches('.'));
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let stem = if stem.is_empty() {
        "video".into()
    } else {
        stem
    };
    let extension = name
        .extension()
        .map(|extension| extension.to_string_lossy())
        .filter(|extension| extension.len() <= 5)
        .unwrap_or("mp4".into());
    let end = stem.floor_char_boundary(MAX_STEM_BYTES);
    format!("{}.{extension}", &stem[..end])
}

/// The address is left out: it can hold a private access token.
fn failed(error: reqwest::Error) -> ProjectError {
    let error = error.without_url();
    let mut reason = error.to_string();
    let mut cause = std::error::Error::source(&error);
    while let Some(error) = cause {
        if error.is::<UnprotectedRedirect>() {
            return ProjectError::UnprotectedRedirect;
        }
        reason = format!("{reason}: {error}");
        cause = error.source();
    }
    ProjectError::DownloadFailed { reason }
}
