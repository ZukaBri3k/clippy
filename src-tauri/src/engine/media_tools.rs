use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

/// A query such as `-version` answers in milliseconds. The margin covers the first
/// launch after an installation, which macOS slows down while it checks the binary.
const QUERY_TIMEOUT: Duration = Duration::from_secs(15);

/// Reading the structure of a large file can take a while on an external or network disk.
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

const MINIMUM_VERSION: u32 = 8;
/// The libavutil version released with FFmpeg 8.0.
const MINIMUM_LIBAVUTIL_VERSION: u32 = 60;

/// Where FFmpeg, FFprobe and the Whisper model are searched when the user has not chosen a location.
#[derive(Debug, Clone, Default)]
pub struct SearchPaths {
    /// Homebrew directories, searched first: an application started from the Finder does
    /// not inherit the terminal's `PATH`, and `ffmpeg-full` is never added to it.
    pub known_dirs: Vec<PathBuf>,
    /// Directories of the `PATH` variable, searched last.
    pub path_dirs: Vec<PathBuf>,
    /// Whisper model to use when this file exists.
    pub default_whisper_model: Option<PathBuf>,
}

impl SearchPaths {
    /// The locations to use on a real machine.
    pub fn system() -> Self {
        Self {
            known_dirs: vec![
                "/opt/homebrew/opt/ffmpeg-full/bin".into(),
                "/opt/homebrew/bin".into(),
            ],
            path_dirs: std::env::var_os("PATH")
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
            // The application is built and used on the same Mac, so the project folder
            // known at build time is also there for the installed version.
            default_whisper_model: Some(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .with_file_name("models")
                    .join("ggml-large-v3-turbo-q5_0.bin"),
            ),
        }
    }

    fn candidates<'a>(&'a self, name: &'a str) -> impl Iterator<Item = PathBuf> + 'a {
        self.known_dirs
            .iter()
            .chain(&self.path_dirs)
            .map(move |dir| dir.join(name))
    }
}

/// An executable that answered to `-version`.
#[derive(Debug, Clone)]
pub(super) struct Tool {
    pub path: PathBuf,
    pub version: String,
    /// Whether this is version 8 or later.
    pub supported: bool,
}

/// Returns the first FFmpeg that runs: the preferred path, then the search locations.
pub(super) async fn find_ffmpeg(search: &SearchPaths, preferred: Option<&Path>) -> Option<Tool> {
    find("ffmpeg", search, preferred.map(Path::to_owned)).await
}

/// Returns the first FFprobe that runs, starting next to the FFmpeg in use so that both
/// normally come from the same installation.
pub(super) async fn find_ffprobe(search: &SearchPaths, ffmpeg: Option<&Path>) -> Option<Tool> {
    let neighbour = ffmpeg.map(|path| path.with_file_name("ffprobe"));
    find("ffprobe", search, neighbour).await
}

async fn find(name: &str, search: &SearchPaths, preferred: Option<PathBuf>) -> Option<Tool> {
    for path in preferred.into_iter().chain(search.candidates(name)) {
        let Some(output) = query(&path, &["-version"]).await else {
            continue;
        };
        if let Some(version) = read_version(&output, name) {
            return Some(Tool {
                supported: is_supported(&version, &output),
                path,
                version,
            });
        }
    }
    None
}

/// Reads `9.1` from `ffmpeg version 9.1 Copyright (c) …`.
fn read_version(output: &str, name: &str) -> Option<String> {
    let rest = output.strip_prefix(name)?.strip_prefix(" version ")?;
    rest.split_whitespace().next().map(str::to_owned)
}

/// Reads the major version of `9.1`, or of `n9.1` as some builds write it. Development
/// builds are named after a commit or a date (`2026-12-01-git-…`), so they are judged by
/// their libavutil version.
fn is_supported(version: &str, output: &str) -> bool {
    match leading_number(version.trim_start_matches('n')) {
        Some(major) if major < 1000 => major >= MINIMUM_VERSION,
        _ => output
            .lines()
            .find_map(|line| line.strip_prefix("libavutil"))
            .and_then(|versions| leading_number(versions.trim_start()))
            .is_some_and(|major| major >= MINIMUM_LIBAVUTIL_VERSION),
    }
}

/// Reads the number before the first dot. A commit such as `2024abc` is not one.
fn leading_number(text: &str) -> Option<u32> {
    text.split(['.', '-']).next()?.parse().ok()
}

/// Lists the names printed by `-encoders` or `-filters`: the second column of each line.
/// `None` means that FFmpeg did not answer, which says nothing about its capabilities.
pub(super) async fn list_names(path: &Path, listing: &str) -> Option<Vec<String>> {
    let output = query(path, &["-hide_banner", listing]).await?;
    Some(
        output
            .lines()
            .filter_map(|line| line.split_whitespace().nth(1))
            .map(str::to_owned)
            .collect(),
    )
}

/// Returns the FFprobe report on a media file, or `None` when it cannot be read.
pub(super) async fn probe(ffprobe: &Path, media: &Path) -> Option<String> {
    let mut command = Command::new(ffprobe);
    command
        .args([
            "-v",
            "error",
            "-of",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(media);
    run(command, PROBE_TIMEOUT).await
}

async fn query(path: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new(path);
    command.args(args);
    run(command, QUERY_TIMEOUT).await
}

/// Returns what the command prints, or `None` when it fails or takes too long.
async fn run(mut command: Command, timeout: Duration) -> Option<String> {
    let output = command.stdin(Stdio::null()).kill_on_drop(true).output();
    let output = tokio::time::timeout(timeout, output).await.ok()?.ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
