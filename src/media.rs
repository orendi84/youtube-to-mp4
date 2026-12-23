//! Duration probing and MP3 splitting.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::runner::{self, CommandRunner, RunError};
use crate::{debug, error, info, warn};

const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
const CHUNK_TIMEOUT: Duration = Duration::from_secs(600);

/// Audio duration in seconds via ffprobe, or `None` if unavailable.
pub fn get_audio_duration(
    runner: &dyn CommandRunner,
    ffprobe: Option<&Path>,
    file_path: &Path,
) -> Option<f64> {
    let Some(ffprobe) = ffprobe else {
        debug!("ffprobe not found; cannot probe duration");
        return None;
    };
    let mut args: Vec<OsString> = ["-v", "quiet", "-print_format", "json", "-show_format"]
        .map(OsString::from)
        .to_vec();
    args.push(file_path.into());

    let out = match runner.run(ffprobe, &args, PROBE_TIMEOUT) {
        Ok(out) => out,
        Err(RunError::TimedOut) => {
            warn!("ffprobe timed out after 60s on {}", file_path.display());
            return None;
        }
        Err(err) => {
            debug!("ffprobe {err}");
            return None;
        }
    };
    if !out.success {
        debug!("ffprobe failed: {}", out.stderr);
        return None;
    }
    let duration = serde_json::from_str::<serde_json::Value>(&out.stdout)
        .ok()
        .and_then(|json| {
            let value = &json["format"]["duration"];
            value
                .as_f64()
                .or_else(|| value.as_str()?.trim().parse().ok())
        })
        .filter(|d: &f64| d.is_finite());
    if duration.is_none() {
        debug!("Could not parse ffprobe output");
    }
    duration
}

/// `<stem>_partNN.<ext>` next to the source file.
fn chunk_path(file_path: &Path, number: u64) -> PathBuf {
    let mut name = file_path.file_stem().unwrap_or_default().to_os_string();
    name.push(format!("_part{number:02}"));
    if let Some(ext) = file_path.extension() {
        name.push(".");
        name.push(ext);
    }
    file_path.with_file_name(name)
}

fn file_name(path: &Path) -> std::borrow::Cow<'_, str> {
    path.file_name().unwrap_or_default().to_string_lossy()
}

/// Split into fixed-duration chunks. Returns the chunk paths, or the original
/// path if nothing was split. The original is removed only if every chunk worked.
pub fn split_audio_file(
    runner: &dyn CommandRunner,
    ffmpeg: Option<&Path>,
    ffprobe: Option<&Path>,
    file_path: &Path,
    chunk_minutes: i64,
    known_duration: Option<f64>,
) -> Vec<PathBuf> {
    let original = || vec![file_path.to_path_buf()];
    let Some(ffmpeg) = ffmpeg else {
        warn!("ffmpeg not found; skipping split");
        return original();
    };
    let Some(duration) = known_duration.or_else(|| get_audio_duration(runner, ffprobe, file_path))
    else {
        warn!("Could not determine audio duration; skipping split");
        return original();
    };

    let chunk_seconds = u64::try_from(chunk_minutes).unwrap_or(0).saturating_mul(60);
    let total_chunks = if chunk_seconds == 0 {
        0
    } else {
        (duration / chunk_seconds as f64).ceil() as u64
    };
    if total_chunks <= 1 {
        info!(
            "Audio is {:.1} min; under {chunk_minutes} min threshold, no split",
            duration / 60.0
        );
        return original();
    }

    info!("Splitting into {total_chunks} chunks of {chunk_minutes} min each");
    let mut chunks = Vec::new();
    for i in 0..total_chunks {
        if runner::interrupted() {
            break;
        }
        let chunk = chunk_path(file_path, i + 1);
        let args: Vec<OsString> = vec![
            "-ss".into(),
            (i * chunk_seconds).to_string().into(),
            "-i".into(),
            file_path.into(),
            "-t".into(),
            chunk_seconds.to_string().into(),
            "-c".into(),
            "copy".into(),
            "-avoid_negative_ts".into(),
            "make_zero".into(),
            "-y".into(),
            chunk.clone().into(),
        ];
        info!("Creating part {}/{total_chunks}", i + 1);
        match runner.run(ffmpeg, &args, CHUNK_TIMEOUT) {
            Ok(out) if out.success => {
                info!("Created: {}", file_name(&chunk));
                chunks.push(chunk);
            }
            Ok(out) => error!("Failed chunk {}: {}", i + 1, out.stderr.trim()),
            Err(RunError::TimedOut) => {
                error!(
                    "ffmpeg chunk {} timed out after 600s; aborting split",
                    i + 1
                );
                let _ = std::fs::remove_file(&chunk);
                break;
            }
            Err(err) => error!("Failed chunk {}: ffmpeg {err}", i + 1),
        }
    }

    if chunks.is_empty() {
        warn!(
            "All chunks failed; keeping original at {}",
            file_path.display()
        );
        return original();
    }
    if chunks.len() as u64 == total_chunks {
        match std::fs::remove_file(file_path) {
            Ok(()) => info!("Removed original: {}", file_name(file_path)),
            Err(err) => warn!("Could not remove original: {err}"),
        }
    } else {
        warn!(
            "Only {}/{total_chunks} chunks succeeded; keeping original at {}",
            chunks.len(),
            file_path.display()
        );
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::mock::{fail, ok, MockRunner};

    struct Split {
        _tmp: tempfile::TempDir,
        source: PathBuf,
        chunks: Vec<PathBuf>,
        runner: MockRunner,
    }

    fn split(chunk_minutes: i64, duration_minutes: f64, runner: MockRunner) -> Split {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("fake.mp3");
        std::fs::write(&source, "audio").unwrap();
        let chunks = split_audio_file(
            &runner,
            Some(Path::new("/fake/ffmpeg")),
            None,
            &source,
            chunk_minutes,
            Some(duration_minutes * 60.0),
        );
        Split {
            _tmp: tmp,
            source,
            chunks,
            runner,
        }
    }

    #[test]
    fn chunk_minutes_reaches_ffmpeg_with_input_seeking() {
        let s = split(20, 50.0, MockRunner::default());
        assert_eq!(s.chunks.len(), 3);
        assert!(s.chunks[0].ends_with("fake_part01.mp3"));
        for (i, call) in s.runner.calls().iter().enumerate() {
            assert_eq!(call.value_of("-t"), "1200");
            assert_eq!(call.value_of("-ss"), (i * 1200).to_string());
            assert_eq!(call.timeout, Some(CHUNK_TIMEOUT));
            let at = |flag| call.args.iter().position(|a| a == flag).unwrap();
            assert!(at("-ss") < at("-i"));
        }
    }

    #[test]
    fn partial_failure_keeps_original() {
        let runner = MockRunner::new(|i, _| if i == 0 { ok() } else { fail("ffmpeg error") });
        let s = split(35, 80.0, runner);
        assert_eq!(s.chunks.len(), 1);
        assert!(s.source.exists());
    }

    #[test]
    fn all_success_removes_original() {
        let s = split(35, 80.0, MockRunner::default());
        assert_eq!(s.chunks.len(), 3);
        assert!(!s.source.exists());
    }

    #[test]
    fn no_split_when_under_threshold() {
        let s = split(35, 10.0, MockRunner::default());
        assert_eq!(s.chunks, vec![s.source.clone()]);
        assert!(s.runner.calls().is_empty());
    }

    #[test]
    fn no_split_when_ffmpeg_missing() {
        let runner = MockRunner::default();
        let source = Path::new("/tmp/fake.mp3");
        let chunks = split_audio_file(&runner, None, None, source, 35, Some(99.0 * 60.0));
        assert_eq!(chunks, vec![source.to_path_buf()]);
        assert!(runner.calls().is_empty());
    }

    #[test]
    fn ffprobe_timeout_returns_none() {
        let runner = MockRunner::new(|_, _| Err(RunError::TimedOut));
        let probe = Some(Path::new("/fake/ffprobe"));
        assert_eq!(
            get_audio_duration(&runner, probe, Path::new("/tmp/fake.mp3")),
            None
        );
        assert_eq!(runner.calls()[0].timeout, Some(PROBE_TIMEOUT));
    }

    #[test]
    fn chunk_timeout_aborts_split_and_preserves_original() {
        let runner = MockRunner::new(|_, call| {
            std::fs::write(call.args.last().unwrap(), "partial").unwrap();
            Err(RunError::TimedOut)
        });
        let s = split(35, 5.0 * 35.0, runner);
        assert_eq!(s.runner.calls().len(), 1);
        assert!(s.source.exists());
        assert!(!s.source.with_file_name("fake_part01.mp3").exists());
        assert_eq!(s.chunks, vec![s.source.clone()]);
    }

    #[test]
    fn all_chunks_failing_returns_original() {
        let s = split(35, 80.0, MockRunner::new(|_, _| fail("ffmpeg error")));
        assert_eq!(s.chunks, vec![s.source.clone()]);
        assert!(s.source.exists());
    }
}
