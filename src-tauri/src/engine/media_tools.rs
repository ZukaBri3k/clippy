use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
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

    /// All the locations, in the format of the `PATH` variable.
    pub(super) fn as_path_variable(&self) -> OsString {
        // A directory whose name contains `:` cannot be part of it.
        std::env::join_paths(self.known_dirs.iter().chain(&self.path_dirs)).unwrap_or_default()
    }

    pub(super) fn candidates<'a>(&'a self, name: &'a str) -> impl Iterator<Item = PathBuf> + 'a {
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

/// The FFmpeg and FFprobe in use, each `None` when no executable runs.
pub(super) struct Tools {
    pub ffmpeg: Option<Tool>,
    pub ffprobe: Option<Tool>,
}

/// Returns the first FFmpeg that runs: the preferred path, then the search locations.
/// FFprobe is searched next to it first, so that both normally come from the same
/// installation.
pub(super) async fn find_tools(search: &SearchPaths, preferred: Option<&Path>) -> Tools {
    let ffmpeg = find("ffmpeg", search, preferred.map(Path::to_owned)).await;
    let neighbour = ffmpeg
        .as_ref()
        .map(|tool| tool.path.with_file_name("ffprobe"));
    Tools {
        ffprobe: find("ffprobe", search, neighbour).await,
        ffmpeg,
    }
}

/// Returns the first program of this name that answers to `--version`.
pub(super) async fn find_program(name: &str, search: &SearchPaths) -> Option<Tool> {
    for path in search.candidates(name) {
        if let Some(output) = query(&path, &["--version"]).await {
            // whisper.cpp writes `whisper.cpp version: 1.9.6`, yt-dlp only the number.
            let version = output.trim().rsplit(' ').next().unwrap_or_default();
            // An old whisper.cpp does not know this argument, but reports no failure.
            if version.is_empty() {
                continue;
            }
            return Some(Tool {
                version: version.to_owned(),
                supported: true,
                path,
            });
        }
    }
    None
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
    let args = ["-of", "json", "-show_format", "-show_streams"];
    run_ffprobe(ffprobe, media, &args).await
}

/// Whether an image comes out of the beginning of this stream.
pub(super) async fn can_decode(ffprobe: &Path, media: &Path, stream: u32) -> bool {
    // Some codecs need several packets before they give their first image.
    read_stream(ffprobe, media, stream, "%+#30", "frame=width")
        .await
        .is_some_and(|images| !images.trim().is_empty())
}

/// Whether the file stops before the end of this stream, which is read from the given
/// time in seconds. The header of a partial file can still announce all of it.
pub(super) async fn is_cut_short(ffprobe: &Path, media: &Path, stream: u32, from: f64) -> bool {
    // FFprobe flags as corrupt (`C`) the packet interrupted by the end of the file.
    read_stream(ffprobe, media, stream, &format!("{from}%"), "packet=flags")
        .await
        .is_some_and(|flags| flags.contains('C'))
}

/// Prints the requested entries for one interval of a stream, in FFprobe's syntax.
async fn read_stream(
    ffprobe: &Path,
    media: &Path,
    stream: u32,
    interval: &str,
    entries: &str,
) -> Option<String> {
    let stream = stream.to_string();
    let args = [
        "-select_streams",
        &stream,
        "-read_intervals",
        interval,
        "-show_entries",
        entries,
        "-of",
        "csv=p=0",
    ];
    run_ffprobe(ffprobe, media, &args).await
}

async fn run_ffprobe(ffprobe: &Path, media: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new(ffprobe);
    command.args(["-v", "error"]).args(args).arg(media);
    run(command, PROBE_TIMEOUT).await
}

pub(super) async fn query(path: &Path, args: &[&str]) -> Option<String> {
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

/// Runs a program that writes its result in a file. Returns what it reported, which is the
/// error when it fails.
pub(super) async fn run_to_end(program: &Path, arguments: &[OsString]) -> Result<String, String> {
    let output = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    Err(describe_failure(&output.stderr, output.status))
}

pub(super) fn describe_failure(log: &[u8], status: ExitStatus) -> String {
    format!("{}\n{status}", String::from_utf8_lossy(log).trim())
}

/// Writes a path as the value of an option in a filter graph, which gives a meaning to some
/// characters. The graph is read first, then the options of the filter.
pub(super) fn filter_value(path: &Path) -> String {
    let escape = |text: &str, special: &[char]| {
        let mut escaped = String::new();
        for character in text.chars() {
            if special.contains(&character) {
                escaped.push('\\');
            }
            escaped.push(character);
        }
        escaped
    };
    let option = escape(&path.to_string_lossy(), &['\\', '\'', ':']);
    escape(&option, &['\\', '\'', '[', ']', ',', ';'])
}

/// Runs FFmpeg until the output file is complete. `on_progress` receives the duration
/// already written, in seconds. The error is what FFmpeg reported.
pub(super) async fn render(
    ffmpeg: &Path,
    arguments: &[String],
    output: &Path,
    on_progress: impl Fn(f64),
) -> Result<(), String> {
    let mut child = Command::new(ffmpeg)
        .args(["-v", "error", "-nostdin", "-nostats", "-progress", "pipe:1"])
        .args(arguments)
        .arg(output)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| error.to_string())?;

    let mut progress = BufReader::new(child.stdout.take().expect("stdout is piped")).lines();
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let mut log = Vec::new();
    // Both are read together: FFmpeg would wait if one of the pipes were full.
    let (_, read) = tokio::join!(
        async {
            while let Ok(Some(line)) = progress.next_line().await {
                let written = line.strip_prefix("out_time_us=");
                if let Some(microseconds) = written.and_then(|text| text.parse::<f64>().ok()) {
                    on_progress(microseconds / 1e6);
                }
            }
        },
        stderr.read_to_end(&mut log)
    );
    let status = child.wait().await.map_err(|error| error.to_string())?;
    if status.success() && read.is_ok() {
        return Ok(());
    }
    Err(describe_failure(&log, status))
}
