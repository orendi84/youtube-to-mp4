//! yt-dlp invocation, bot-challenge retry, and placing the result.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::binary::BinaryResolver;
use crate::media::split_audio_file;
use crate::runner::{self, CommandRunner};
use crate::sanitize::sanitize_filename;
use crate::{debug, error, info, warn};

const AUDIO_BITRATE: &str = "192K";
const VALID_QUALITIES: [&str; 7] = ["best", "1080p", "720p", "480p", "360p", "240p", "144p"];

/// yt-dlp message for the YouTube bot-challenge. Fragile by design: re-check it
/// after yt-dlp upgrades. YouTube uses a typographic apostrophe; the ASCII
/// spelling is kept too. HTTP 429 is deliberately not matched, it is a rate
/// limit that yt-dlp's own retries handle.
const BOT_CHALLENGE_MARKERS: [&str; 2] = [
    "Sign in to confirm you're not a bot",
    "Sign in to confirm you\u{2019}re not a bot",
];

#[derive(Debug, Clone)]
pub struct Config {
    pub url: String,
    pub output_dir: Option<String>,
    pub quality: String,
    pub audio_only: bool,
    pub split: bool,
    pub chunk_minutes: i64,
}

/// yt-dlp format selector for video downloads. Falls back to `best`.
pub fn select_format(quality: &str) -> String {
    let quality = if VALID_QUALITIES.contains(&quality) {
        quality
    } else {
        warn!("Invalid quality '{quality}', using 'best'");
        "best"
    };
    if quality == "best" {
        return "best[ext=mp4]/best".to_owned();
    }
    let height = quality.trim_end_matches('p');
    format!("best[height<={height}][ext=mp4]/best[height<={height}]/best")
}

fn resolve_output_dir(output_dir: Option<&str>) -> Option<PathBuf> {
    let home = dirs::home_dir();
    match output_dir {
        None => Some(home?.join("Downloads")),
        Some("~") => home,
        Some(dir) => match dir.strip_prefix("~/") {
            Some(rest) => Some(home?.join(rest.trim_start_matches('/'))),
            None => Some(PathBuf::from(dir)),
        },
    }
}

/// yt-dlp treats `%` in `-o` as a template field, including in directory names.
fn output_template(temp_dir: &Path) -> OsString {
    match temp_dir.to_str() {
        Some(dir) => Path::new(&dir.replace('%', "%%"))
            .join("download.%(ext)s")
            .into(),
        None => temp_dir.join("download.%(ext)s").into(),
    }
}

fn yt_dlp_args(config: &Config, temp_dir: &Path, ffmpeg: Option<&Path>) -> Vec<OsString> {
    let template = output_template(temp_dir);
    // Ignore user config files and stop on errors, so only these options apply.
    let mut args: Vec<OsString> = [
        "--ignore-config",
        "--abort-on-error",
        "--retries",
        "5",
        "--fragment-retries",
        "5",
        "--restrict-filenames",
        "--write-info-json",
    ]
    .map(OsString::from)
    .to_vec();
    args.extend(["-o".into(), template]);
    if let Some(ffmpeg) = ffmpeg {
        args.extend(["--ffmpeg-location".into(), ffmpeg.into()]);
    }
    if config.audio_only {
        info!("Audio-only mode: downloading and converting to MP3");
        args.extend(
            [
                "-f",
                "bestaudio/best",
                "-x",
                "--audio-format",
                "mp3",
                "--audio-quality",
                AUDIO_BITRATE,
                "--no-write-thumbnail",
                "--no-write-subs",
                "--no-write-auto-subs",
            ]
            .map(OsString::from),
        );
    } else {
        args.extend(["-f".into(), select_format(&config.quality).into()]);
        info!("Video mode: quality={}", config.quality);
    }
    args
}

/// Run yt-dlp once; on failure return what it reported.
fn try_download(
    runner: &dyn CommandRunner,
    yt_dlp: &Path,
    options: &[OsString],
    url: &str,
    out: &Path,
) -> Result<(), String> {
    info!("Downloading from: {url}");
    info!("Target folder: {}", out.display());
    let mut args = options.to_vec();
    // `--` stops a URL beginning with `-` from being read as an option.
    args.extend(["--".into(), url.into()]);
    match runner.run_streaming(yt_dlp, &args) {
        Ok(result) if result.success => Ok(()),
        Ok(result) => Err(format!("{}\n{}", result.stderr, result.stdout)),
        Err(err) => Err(format!("yt-dlp {err}")),
    }
}

/// The most useful line of yt-dlp's output for our own error message.
fn summary(output: &str) -> &str {
    let lines = || output.lines().rev().map(str::trim);
    lines()
        .find(|l| l.starts_with("ERROR:"))
        .or_else(|| lines().find(|l| !l.is_empty()))
        .unwrap_or("yt-dlp exited with an error")
}

/// Run yt-dlp, retrying once with another player client on a bot-challenge.
fn download_with_retry(
    runner: &dyn CommandRunner,
    yt_dlp: &Path,
    options: &[OsString],
    url: &str,
    out: &Path,
    temp_dir: &Path,
) -> Option<()> {
    let Err(output) = try_download(runner, yt_dlp, options, url, out) else {
        return Some(());
    };
    if runner::interrupted() {
        return None;
    }
    if !BOT_CHALLENGE_MARKERS.iter().any(|m| output.contains(m)) {
        error!(
            "Download failed: {}. The URL may be invalid, the video may be \
             unavailable or region-restricted, or yt-dlp may need updating \
             (brew upgrade yt-dlp, or pipx upgrade yt-dlp).",
            summary(&output)
        );
        return None;
    }

    warn!("YouTube bot-challenge detected; retrying once with player_client=android_vr");
    // Start clean: yt-dlp leaves a changing set of partial artifacts behind.
    let _ = std::fs::remove_dir_all(temp_dir);
    if let Err(err) = std::fs::create_dir_all(temp_dir) {
        error!("Could not recreate {}: {err}", temp_dir.display());
        return None;
    }
    let mut retry = options.to_vec();
    retry.extend([
        "--extractor-args".into(),
        "youtube:player_client=android_vr".into(),
    ]);
    match try_download(runner, yt_dlp, &retry, url, out) {
        Ok(()) => Some(()),
        Err(output) => {
            error!(
                "Bot-challenge retry with android_vr also failed: {}. The YouTube \
                 anti-bot fingerprint may have changed; check yt-dlp issues and \
                 consider upgrading yt-dlp.",
                summary(&output)
            );
            None
        }
    }
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    files
}

fn name_of(path: &Path) -> &str {
    path.file_name().and_then(OsStr::to_str).unwrap_or_default()
}

/// Title and duration from the info JSON yt-dlp wrote.
fn read_info(files: &[PathBuf]) -> (String, Option<f64>) {
    let info = files
        .iter()
        .find(|p| name_of(p).starts_with("download") && name_of(p).ends_with(".info.json"))
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .unwrap_or_default();
    let title = info["title"]
        .as_str()
        .filter(|t| !t.is_empty())
        .unwrap_or("download")
        .to_owned();
    (title, info["duration"].as_f64())
}

fn find_download<'a>(files: &'a [PathBuf], final_ext: &str) -> Option<&'a PathBuf> {
    let expected = format!("download.{final_ext}");
    files.iter().find(|p| name_of(p) == expected).or_else(|| {
        // Some post-processors emit a different extension.
        files.iter().find(|p| {
            let name = name_of(p);
            name.starts_with("download.")
                && ![".part", ".info.json", ".ytdl", ".tmp"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        })
    })
}

/// `<title>.<ext>`, or `<title>_1.<ext>`, `_2`, ... if taken.
fn free_path(dir: &Path, title: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{title}.{ext}"));
    let mut suffix = 1u64;
    // symlink_metadata also counts dangling symlinks as taken.
    while candidate.symlink_metadata().is_ok() {
        candidate = dir.join(format!("{title}_{suffix}.{ext}"));
        suffix += 1;
    }
    candidate
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if let Err(err) = std::fs::copy(from, to) {
        let _ = std::fs::remove_file(to);
        return Err(err);
    }
    std::fs::remove_file(from)
}

/// Download a YouTube URL. Returns the final output path, or `None` on failure.
pub fn download(
    config: &Config,
    runner: &dyn CommandRunner,
    resolve: BinaryResolver,
) -> Option<PathBuf> {
    let Some(yt_dlp) = resolve("yt-dlp") else {
        error!("yt-dlp not found. Install it: brew install yt-dlp (or pipx install yt-dlp)");
        return None;
    };

    let Some(out) = resolve_output_dir(config.output_dir.as_deref()) else {
        error!("Could not determine the home directory; pass --output");
        return None;
    };
    if let Err(err) = std::fs::create_dir_all(&out) {
        error!("Could not create {}: {err}", out.display());
        return None;
    }
    // Inside the output dir so the final move stays on one filesystem.
    // Removed on drop.
    let temp = match tempfile::Builder::new().prefix("yt_temp_").tempdir_in(&out) {
        Ok(temp) => temp,
        Err(err) => {
            error!("Could not create a temp dir in {}: {err}", out.display());
            return None;
        }
    };

    let ffmpeg = resolve("ffmpeg");
    match &ffmpeg {
        Some(path) => debug!("Using ffmpeg at: {}", path.display()),
        None => warn!("ffmpeg not found by detector; yt-dlp will try its own search"),
    }

    let options = yt_dlp_args(config, temp.path(), ffmpeg.as_deref());
    download_with_retry(runner, &yt_dlp, &options, &config.url, &out, temp.path())?;
    if runner::interrupted() {
        return None;
    }

    let final_ext = if config.audio_only { "mp3" } else { "mp4" };
    let files = files_in(temp.path());
    let (raw_title, duration) = read_info(&files);
    let Some(downloaded) = find_download(&files, final_ext) else {
        error!("No downloaded file found in temp dir");
        return None;
    };
    let actual_ext = downloaded
        .extension()
        .and_then(OsStr::to_str)
        .filter(|e| !e.is_empty())
        .unwrap_or(final_ext);
    if actual_ext != final_ext {
        warn!("Expected .{final_ext} but yt-dlp produced .{actual_ext}; saving as .{actual_ext}");
    }

    let final_path = free_path(&out, &sanitize_filename(&raw_title), actual_ext);
    if let Err(err) = move_file(downloaded, &final_path) {
        error!("Could not save {}: {err}", final_path.display());
        return None;
    }
    info!("Saved: {}", name_of(&final_path));

    if config.audio_only && config.split && actual_ext == "mp3" {
        let chunks = split_audio_file(
            runner,
            ffmpeg.as_deref(),
            resolve("ffprobe").as_deref(),
            &final_path,
            config.chunk_minutes,
            duration,
        );
        if chunks.len() > 1 {
            info!("Audio split into {} parts:", chunks.len());
            for chunk in &chunks {
                info!("  - {}", name_of(chunk));
            }
        }
    }

    Some(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::mock::{fail, ok, Call, MockRunner};
    use crate::runner::{CommandOutput, RunError};

    const BOT: &str = "ERROR: [youtube] Sign in to confirm you're not a bot";
    const RETRY_ARG: &str = "youtube:player_client=android_vr";

    fn temp_dir_of(call: &Call) -> PathBuf {
        Path::new(call.value_of("-o")).parent().unwrap().into()
    }

    /// Behave like a successful yt-dlp run.
    fn produce(
        call: &Call,
        ext: &str,
        title: &str,
        duration: u32,
    ) -> Result<CommandOutput, RunError> {
        let dir = temp_dir_of(call);
        std::fs::write(dir.join(format!("download.{ext}")), "media").unwrap();
        let info = serde_json::json!({ "title": title, "duration": duration });
        std::fs::write(dir.join("download.info.json"), info.to_string()).unwrap();
        ok()
    }

    fn producing(ext: &'static str, title: &'static str) -> MockRunner {
        MockRunner::new(move |_, call| produce(call, ext, title, 120))
    }

    fn config(out: &Path, audio_only: bool) -> Config {
        Config {
            url: "https://fake.invalid/v".into(),
            output_dir: Some(out.to_str().unwrap().into()),
            quality: "720p".into(),
            audio_only,
            split: false,
            chunk_minutes: 35,
        }
    }

    fn fake_tools(name: &str) -> Option<PathBuf> {
        Some(Path::new("/fake").join(name))
    }

    fn run(audio_only: bool, runner: &MockRunner) -> (tempfile::TempDir, Option<PathBuf>) {
        let tmp = tempfile::tempdir().unwrap();
        let result = download(&config(tmp.path(), audio_only), runner, &fake_tools);
        (tmp, result)
    }

    fn assert_no_temp_dirs(out: &Path) {
        assert!(std::fs::read_dir(out).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("yt_temp_")));
    }

    #[test]
    fn select_format_best() {
        assert_eq!(select_format("best"), "best[ext=mp4]/best");
    }

    #[test]
    fn select_format_720p() {
        assert_eq!(
            select_format("720p"),
            "best[height<=720][ext=mp4]/best[height<=720]/best"
        );
    }

    #[test]
    fn select_format_invalid_falls_back_to_best() {
        for quality in ["999p", "garbage", ""] {
            assert_eq!(select_format(quality), "best[ext=mp4]/best");
        }
    }

    #[test]
    fn keeps_the_extension_yt_dlp_produced() {
        for (ext, audio_only) in [("webm", false), ("mp4", false), ("mp3", true)] {
            let (tmp, result) = run(audio_only, &producing(ext, "Test Video : With | Special"));
            let name = format!("Test_Video_-_With_Special.{ext}");
            assert_eq!(result, Some(tmp.path().join(name)));
            assert_no_temp_dirs(tmp.path());
        }
    }

    #[test]
    fn audio_mode_splits_with_the_known_duration() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = MockRunner::new(|i, call| match i {
            0 => produce(call, "mp3", "Audio Test", 4200),
            _ => ok(),
        });
        let mut config = config(tmp.path(), true);
        config.split = true;
        assert!(download(&config, &runner, &fake_tools).is_some());

        let calls = runner.calls();
        assert_eq!(calls[0].value_of("-f"), "bestaudio/best");
        assert_eq!(calls[0].value_of("--audio-quality"), "192K");
        // yt-dlp plus two ffmpeg chunks, and no ffprobe call.
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[1].value_of("-t"), "2100");
    }

    #[test]
    fn video_mode_does_not_split() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = MockRunner::new(|_, call| produce(call, "mp4", "Long", 9999));
        let mut config = config(tmp.path(), false);
        config.split = true;
        assert!(download(&config, &runner, &fake_tools).is_some());
        assert_eq!(runner.calls().len(), 1);
    }

    #[test]
    fn passes_the_url_after_a_separator() {
        let runner = producing("mp4", "x");
        run(false, &runner);
        let args = &runner.calls()[0].args;
        assert_eq!(args[args.len() - 2..], ["--", "https://fake.invalid/v"]);
    }

    #[test]
    fn bot_challenge_retries_with_android_vr_in_a_clean_temp_dir() {
        for message in [BOT, "Sign in to confirm you\u{2019}re not a bot"] {
            let runner = MockRunner::new(move |i, call| {
                let partial = temp_dir_of(call).join("download.part");
                if i == 0 {
                    std::fs::write(partial, "partial garbage").unwrap();
                    fail(message)
                } else {
                    assert!(!partial.exists());
                    produce(call, "mp4", "Recovered", 90)
                }
            });
            let (_tmp, result) = run(false, &runner);
            assert!(result.is_some());
            let calls = runner.calls();
            assert_eq!(calls.len(), 2);
            assert!(!calls[0].args.iter().any(|a| a == "--extractor-args"));
            assert_eq!(calls[1].value_of("--extractor-args"), RETRY_ARG);
        }
    }

    #[test]
    fn other_errors_do_not_retry() {
        for message in [
            "ERROR: Video unavailable",
            "ERROR: [youtube] HTTP Error 429: Too Many Requests",
        ] {
            let runner = MockRunner::new(move |_, _| fail(message));
            let (tmp, result) = run(false, &runner);
            assert_eq!(result, None);
            assert_eq!(runner.calls().len(), 1);
            assert_no_temp_dirs(tmp.path());
        }
    }

    #[test]
    fn both_attempts_failing_returns_none() {
        let runner = MockRunner::new(|_, _| fail(BOT));
        let (_tmp, result) = run(false, &runner);
        assert_eq!(result, None);
        let calls = runner.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].value_of("--extractor-args"), RETRY_ARG);
    }

    #[test]
    fn collisions_get_a_counter_suffix() {
        for (existing, expected) in [
            (&["Test_Video.mp3"][..], "Test_Video_1.mp3"),
            (&["Test_Video.mp3", "Test_Video_1.mp3"], "Test_Video_2.mp3"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            for name in existing {
                std::fs::write(tmp.path().join(name), "pre-existing").unwrap();
            }
            let runner = producing("mp3", "Test Video");
            let result = download(&config(tmp.path(), true), &runner, &fake_tools);
            assert_eq!(result, Some(tmp.path().join(expected)));
            for name in existing {
                let kept = std::fs::read_to_string(tmp.path().join(name)).unwrap();
                assert_eq!(kept, "pre-existing");
            }
        }
    }

    #[test]
    fn no_downloaded_file_returns_none() {
        let (tmp, result) = run(true, &MockRunner::default());
        assert_eq!(result, None);
        assert_no_temp_dirs(tmp.path());
    }

    #[test]
    fn missing_yt_dlp_returns_none() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = MockRunner::default();
        let result = download(&config(tmp.path(), true), &runner, &|_| None);
        assert_eq!(result, None);
        assert!(runner.calls().is_empty());
    }
}
