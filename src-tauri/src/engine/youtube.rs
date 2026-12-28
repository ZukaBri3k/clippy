//! Downloads a YouTube video with yt-dlp, a separate program like FFmpeg.

use std::path::Path;
use std::process::Stdio;
use std::time::Instant;

use reqwest::Url;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;

use super::download::{Download, ImportProgress, PROGRESS_INTERVAL};
use super::media_tools::{self, SearchPaths, Tool};
use super::not_saved;
use super::project::ProjectError;

/// Starts the lines that yt-dlp is asked to print, among others that are ignored.
const TOTAL: &str = "clippy-total ";
const PROGRESS: &str = "clippy-progress ";

pub(super) async fn find_yt_dlp(search: &SearchPaths) -> Option<Tool> {
    for path in search.candidates("yt-dlp") {
        if let Some(output) = media_tools::query(&path, &["--version"]).await {
            return Some(Tool {
                path,
                version: output.trim().to_owned(),
                supported: true,
            });
        }
    }
    None
}

pub(super) fn is_youtube(url: &Url) -> bool {
    matches!(url.scheme(), "https" | "http")
        && url.host_str().is_some_and(|host| {
            ["youtube.com", "youtu.be", "youtube-nocookie.com"]
                .iter()
                .any(|site| {
                    host.strip_suffix(site)
                        .is_some_and(|start| start.is_empty() || start.ends_with('.'))
                })
        })
}

/// The shortest link to the video a YouTube address leads to, without the time or the
/// playlist it can hold. `None` for a channel or a whole playlist.
pub(super) fn video_link(url: &Url) -> Option<String> {
    let mut path = url.path_segments()?;
    let first = path.next()?;
    let id = if url.host_str()?.ends_with("youtu.be") {
        first.to_owned()
    } else if first == "watch" {
        let (_, id) = url.query_pairs().find(|(name, _)| name == "v")?;
        id.into_owned()
    } else if matches!(first, "shorts" | "embed" | "live") {
        path.next()?.to_owned()
    } else {
        return None;
    };
    let is_id = id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'));
    is_id.then(|| format!("https://www.youtube.com/watch?v={id}"))
}

/// Downloads the video at this link, given by [`video_link`], into the application data.
pub(super) async fn fetch(
    yt_dlp: &Path,
    ffmpeg_dir: &Path,
    search: &SearchPaths,
    link: &str,
    data_dir: &Path,
    on_progress: &impl Fn(ImportProgress),
) -> Result<Download, ProjectError> {
    let mut download = Download::create(data_dir).map_err(not_saved)?;
    let mut command = Command::new(yt_dlp);
    command
        .args([
            "--ignore-config",
            "--no-playlist",
            "--quiet",
            "--no-simulate",
        ])
        // A live broadcast has no end.
        .args(["--match-filters", "!is_live"])
        // H.264 is the format that both the player and FFmpeg read everywhere. YouTube
        // offers it up to 1080p.
        .args(["--format-sort", "vcodec:h264,res,acodec:aac"])
        .args(["--merge-output-format", "mp4"])
        .arg("--ffmpeg-location")
        .arg(ffmpeg_dir)
        .args(["--output", "%(title).150B.%(ext)s"])
        .args(["--progress", "--newline", "--progress-template"])
        .arg(format!(
            "download:{PROGRESS}%(progress.downloaded_bytes)s \
             %(progress.total_bytes,progress.total_bytes_estimate)s"
        ))
        .arg("--print")
        .arg(format!("before_dl:{TOTAL}%(filesize,filesize_approx)s"))
        .args(["--", link])
        .current_dir(download.dir())
        // yt-dlp runs other programs, such as deno, which it searches in the `PATH`.
        .env("PATH", search.as_path_variable())
        .env("PYTHONUTF8", "1");

    on_progress(ImportProgress::Downloading {
        received: 0,
        total: None,
    });
    run(command, on_progress)
        .await
        .map_err(|reason| ProjectError::YoutubeRefused { reason })?;
    // yt-dlp succeeds without a file when the filter leaves the video out.
    if !download.take_name_of_only_file().map_err(not_saved)? {
        return Err(ProjectError::LiveVideo);
    }
    Ok(download)
}

/// Runs yt-dlp until its end. The error is the last one it reported.
async fn run(mut command: Command, on_progress: &impl Fn(ImportProgress)) -> Result<(), String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| error.to_string())?;
    let group = ProcessGroup(child.id());

    let mut tally = Tally::default();
    let mut last_report = Instant::now();
    let mut last_error = None;
    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    // Both are read together: yt-dlp would wait if one of the pipes were full.
    tokio::join!(
        for_each_line(stdout, |line| {
            if tally.read(line) && last_report.elapsed() >= PROGRESS_INTERVAL {
                on_progress(tally.progress());
                last_report = Instant::now();
            }
        }),
        for_each_line(stderr, |line| {
            if let Some(error) = line.strip_prefix("ERROR: ") {
                last_error = Some(error.to_owned());
            }
        })
    );
    let status = child.wait().await.map_err(|error| error.to_string())?;
    group.has_ended();
    if !status.success() {
        return Err(last_error.unwrap_or_else(|| status.to_string()));
    }
    on_progress(tally.progress());
    Ok(())
}

async fn for_each_line(stream: impl AsyncRead + Unpin, mut read: impl FnMut(&str)) {
    let mut stream = BufReader::new(stream);
    let mut line = Vec::new();
    while stream
        .read_until(b'\n', &mut line)
        .await
        .is_ok_and(|count| count > 0)
    {
        read(String::from_utf8_lossy(&line).trim());
        line.clear();
    }
}

/// Adds up the files of a video: YouTube gives the image, then the sound.
#[derive(Default)]
struct Tally {
    /// Size of the files that are complete.
    complete: u64,
    /// What is received of the current file.
    current: u64,
    /// Size of all the files, when it is known.
    total: Option<u64>,
}

impl Tally {
    /// Returns whether this line of yt-dlp gave a progress.
    fn read(&mut self, line: &str) -> bool {
        // An unknown value is written `NA`, and an estimate has decimals.
        let bytes = |text: &str| text.parse::<f64>().ok().map(|bytes| bytes as u64);
        if let Some(total) = line.strip_prefix(TOTAL) {
            self.total = bytes(total);
            return false;
        }
        let Some(received) = line
            .strip_prefix(PROGRESS)
            .and_then(|values| values.split(' ').next())
            .and_then(bytes)
        else {
            return false;
        };
        if received < self.current {
            self.complete += self.current;
        }
        self.current = received;
        true
    }

    fn progress(&self) -> ImportProgress {
        let received = self.complete + self.current;
        ImportProgress::Downloading {
            received,
            // The total can be an estimate, lower than what is received in the end.
            total: self.total.map(|total| total.max(received)),
        }
    }
}

/// Kills a program with everything it has started, unless it has ended.
struct ProcessGroup(Option<u32>);

impl ProcessGroup {
    fn has_ended(mut self) {
        self.0 = None;
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        if let Some(id) = self.0.and_then(|id| i32::try_from(id).ok()) {
            // SAFETY: only sends a signal. The group exists: its first process has not been
            // waited for.
            unsafe { libc::kill(-id, libc::SIGKILL) };
        }
    }
}
