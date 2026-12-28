use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

/// A query such as `-version` answers in milliseconds. The margin covers the first
/// launch after an installation, which macOS slows down while it checks the binary.
const QUERY_TIMEOUT: Duration = Duration::from_secs(15);

/// Where FFmpeg and FFprobe are searched when the user has not chosen a location.
#[derive(Debug, Clone, Default)]
pub struct SearchPaths {
    /// Homebrew directories, searched first: an application started from the Finder does
    /// not inherit the terminal's `PATH`, and `ffmpeg-full` is never added to it.
    pub known_dirs: Vec<PathBuf>,
    /// Directories of the `PATH` variable, searched last.
    pub path_dirs: Vec<PathBuf>,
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
        if let Some(version) = read_version(&path, name).await {
            return Some(Tool { path, version });
        }
    }
    None
}

/// Reads `9.1` from `ffmpeg version 9.1 Copyright (c) …`.
async fn read_version(path: &Path, name: &str) -> Option<String> {
    let output = query(path, &["-version"]).await?;
    let rest = output.strip_prefix(name)?.strip_prefix(" version ")?;
    rest.split_whitespace().next().map(str::to_owned)
}

/// Lists the names printed by `-encoders` or `-filters`: the second column of each line.
pub(super) async fn list_names(path: &Path, listing: &str) -> Vec<String> {
    query(path, &["-hide_banner", listing])
        .await
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .map(str::to_owned)
        .collect()
}

async fn query(path: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(QUERY_TIMEOUT, output)
        .await
        .ok()?
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
