//! Command-line definition.

use clap::{ArgAction, Parser};

pub const CHUNK_MINUTES_DEFAULT: i64 = 35;

#[derive(Parser, Debug)]
#[command(
    name = "youtube-to-mp4",
    version,
    about = "Download a YouTube video as MP3 (default) or MP4.",
    disable_version_flag = true,
    // argparse parity: unambiguous prefixes work, and a repeated option wins.
    infer_long_args = true,
    args_override_self = true
)]
pub struct Cli {
    /// YouTube video URL
    pub url: Option<String>,

    /// Output directory (default: ~/Downloads)
    #[arg(short, long)]
    pub output: Option<String>,

    /// Video quality, one of: 1080p, 144p, 240p, 360p, 480p, 720p, best
    #[arg(short, long, default_value = "best")]
    pub quality: String,

    /// Download audio as MP3 (default). Use --no-audio-only for video.
    #[arg(long = "audio-only", overrides_with = "no_audio_only")]
    audio_only_flag: bool,

    /// Download video instead of audio
    #[arg(long, overrides_with = "audio_only_flag")]
    no_audio_only: bool,

    /// Do not split long MP3s into chunks
    #[arg(long)]
    pub no_split: bool,

    /// Chunk size in minutes when splitting
    #[arg(long, default_value_t = CHUNK_MINUTES_DEFAULT, allow_negative_numbers = true)]
    pub chunk_minutes: i64,

    /// Verbose logging
    #[arg(short, long)]
    pub verbose: bool,

    /// Print version
    #[arg(long, action = ArgAction::Version)]
    version: Option<bool>,
}

impl Cli {
    pub fn audio_only(&self) -> bool {
        !self.no_audio_only
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://youtu.be/abc";

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("youtube-to-mp4").chain(args.iter().copied())).unwrap()
    }

    #[test]
    fn defaults() {
        let args = parse(&[URL]);
        assert_eq!(args.url.as_deref(), Some(URL));
        assert!(args.audio_only());
        assert!(!args.no_split);
        assert_eq!(args.chunk_minutes, CHUNK_MINUTES_DEFAULT);
        assert_eq!(args.quality, "best");
        assert!(!args.verbose);
    }

    #[test]
    fn no_audio_only() {
        assert!(!parse(&["--no-audio-only", URL]).audio_only());
    }

    #[test]
    fn last_audio_flag_wins() {
        assert!(parse(&["--no-audio-only", "--audio-only", URL]).audio_only());
        assert!(!parse(&["--audio-only", "--no-audio-only", URL]).audio_only());
    }

    #[test]
    fn no_split() {
        assert!(parse(&["--no-split", URL]).no_split);
    }

    #[test]
    fn chunk_minutes() {
        assert_eq!(parse(&["--chunk-minutes", "20", URL]).chunk_minutes, 20);
    }

    #[test]
    fn invalid_quality_passes_through() {
        assert_eq!(parse(&["-q", "garbage", URL]).quality, "garbage");
    }

    #[test]
    fn repeated_and_abbreviated_options_work_like_argparse() {
        let args = parse(&["-q", "720p", "-q", "480p", "--verb", "--no-sp", URL]);
        assert_eq!(args.quality, "480p");
        assert!(args.verbose && args.no_split);
    }
}
