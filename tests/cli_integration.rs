//! Runs the built binary offline against fake yt-dlp/ffmpeg/ffprobe scripts.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const URL: &str = "https://youtu.be/abc";

/// A copy of the binary with fakes in `ffmpeg/` beside it, which takes
/// precedence over any real tools installed on the machine.
struct Sandbox {
    tmp: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        // Same filesystem as the built binary, so it can be hard-linked.
        let tmp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        std::fs::hard_link(
            env!("CARGO_BIN_EXE_youtube-to-mp4"),
            tmp.path().join("youtube-to-mp4"),
        )
        .unwrap();
        std::fs::create_dir(tmp.path().join("ffmpeg")).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for tool in ["yt-dlp", "ffmpeg", "ffprobe"] {
            std::os::unix::fs::symlink(fixtures.join(tool), tmp.path().join("ffmpeg").join(tool))
                .unwrap();
        }
        Self { tmp }
    }

    fn out(&self) -> PathBuf {
        self.tmp.path().join("out")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.tmp.path().join("youtube-to-mp4"));
        command
            .args(args)
            .current_dir(self.tmp.path())
            .env("HOME", self.tmp.path())
            .env("FAKE_DIR", self.tmp.path())
            .env_remove("FAKE_EXT")
            .env_remove("FAKE_BOT");
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn yt_dlp_log(&self) -> String {
        std::fs::read_to_string(self.tmp.path().join("yt-dlp.log")).unwrap_or_default()
    }

    fn saved(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.out())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn help_lists_every_option() {
    let output = Sandbox::new().run(&["--help"]);
    assert!(output.status.success());
    let help = text(&output.stdout);
    for flag in [
        "--output",
        "--quality",
        "--audio-only",
        "--no-audio-only",
        "--no-split",
        "--chunk-minutes",
        "--verbose",
        "--version",
    ] {
        assert!(help.contains(flag), "missing {flag}");
    }
}

#[test]
fn version() {
    let output = Sandbox::new().run(&["--version"]);
    assert!(output.status.success());
    assert_eq!(text(&output.stdout).trim(), "youtube-to-mp4 0.2.0");
}

#[test]
fn usage_errors_exit_2() {
    let sandbox = Sandbox::new();
    for args in [
        &[][..],
        &["--chunk-minutes", "0", URL],
        &["--chunk-minutes", "abc", URL],
        &["--bogus", URL],
    ] {
        assert_eq!(sandbox.run(args).status.code(), Some(2), "{args:?}");
    }
    assert_eq!(sandbox.yt_dlp_log(), "");
}

#[test]
fn reads_url_from_file_and_splits_audio_into_default_downloads() {
    let sandbox = Sandbox::new();
    std::fs::write(
        sandbox.tmp.path().join("youtube_url.txt"),
        "# comment\nhttps://youtu.be/from-file\n",
    )
    .unwrap();
    let output = sandbox.run(&[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(sandbox
        .yt_dlp_log()
        .contains("-- https://youtu.be/from-file"));
    let downloads = sandbox.tmp.path().join("Downloads");
    assert!(downloads.join("Fake_Title_part01.mp3").exists());
    assert!(downloads.join("Fake_Title_part02.mp3").exists());
    assert!(!downloads.join("Fake_Title.mp3").exists());
}

#[test]
fn video_keeps_its_extension_and_avoids_collisions() {
    let sandbox = Sandbox::new();
    let out = sandbox.out();
    let args = ["--no-audio-only", "-o", out.to_str().unwrap(), URL];
    for _ in 0..2 {
        let output = sandbox
            .command(&args)
            .env("FAKE_EXT", "webm")
            .output()
            .unwrap();
        assert!(output.status.success());
    }
    assert_eq!(sandbox.saved(), ["Fake_Title.webm", "Fake_Title_1.webm"]);
}

#[test]
fn bot_challenge_is_retried() {
    let sandbox = Sandbox::new();
    let out = sandbox.out();
    let output = sandbox
        .command(&["--no-split", "-o", out.to_str().unwrap(), URL])
        .env("FAKE_BOT", "1")
        .output()
        .unwrap();
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    // yt-dlp's own output is passed through.
    assert!(stderr.contains("ERROR: [youtube] abc"));
    assert_eq!(sandbox.yt_dlp_log().lines().count(), 2);
    assert_eq!(sandbox.saved(), ["Fake_Title.mp3"]);
}
