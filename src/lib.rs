//! Download a YouTube video as MP3 (default) or MP4, with optional MP3 splitting.
//! `yt-dlp`, `ffmpeg` and `ffprobe` are external programs.

pub mod binary;
pub mod cli;
pub mod downloader;
pub mod logging;
pub mod media;
pub mod runner;
pub mod sanitize;
pub mod url_file;

use std::path::Path;

use binary::BinaryResolver;
use cli::Cli;
use runner::CommandRunner;

/// Run the program for already-parsed arguments and return the exit code.
pub fn run(
    args: &Cli,
    runner: &dyn CommandRunner,
    resolve: BinaryResolver,
    url_file_path: &Path,
) -> u8 {
    let url = args
        .url
        .clone()
        .filter(|u| !u.is_empty())
        .or_else(|| url_file::read_url_from_file(url_file_path));
    let Some(url) = url else {
        error!(
            "No URL provided and no URL found in youtube_url.txt. \
             Pass a URL as an argument or add one to youtube_url.txt."
        );
        return 2;
    };

    if args.chunk_minutes <= 0 {
        error!("--chunk-minutes must be positive");
        return 2;
    }

    let config = downloader::Config {
        url,
        output_dir: args.output.clone().filter(|o| !o.is_empty()),
        quality: args.quality.clone(),
        audio_only: args.audio_only(),
        split: !args.no_split,
        chunk_minutes: args.chunk_minutes,
    };
    match downloader::download(&config, runner, resolve) {
        Some(_) => 0,
        None => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use runner::mock::MockRunner;

    fn exit_code(argv: &[&str]) -> u8 {
        let args = Cli::try_parse_from(argv).unwrap();
        let runner = MockRunner::default();
        let code = run(&args, &runner, &|_| None, Path::new("/nonexistent/url.txt"));
        assert!(runner.calls().is_empty());
        code
    }

    #[test]
    fn returns_2_when_no_url() {
        assert_eq!(exit_code(&["youtube-to-mp4"]), 2);
    }

    #[test]
    fn returns_2_when_chunk_minutes_invalid() {
        for minutes in ["0", "-5"] {
            let argv = [
                "youtube-to-mp4",
                "--chunk-minutes",
                minutes,
                "https://youtu.be/abc",
            ];
            assert_eq!(exit_code(&argv), 2);
        }
    }
}
