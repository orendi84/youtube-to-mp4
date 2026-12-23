# YouTube to MP3 Downloader with Auto-Split

A small command-line tool, written in Rust, to download YouTube videos as MP3 files with automatic splitting into 35-minute chunks - perfect for long-form content, podcasts, and music mixes.

## ✨ Features

- **🎵 Audio-only MP3 downloads** - High-quality audio extraction
- **✂️ Automatic MP3 splitting** - Long videos automatically split into 35-minute chunks
- **📁 Smart file management** - Organized output with sequential naming (`part01.mp3`, `part02.mp3`, etc.)
- **🔧 Flexible options** - Download video, audio-only, or disable splitting as needed
- **🔍 Auto tool detection** - Finds `yt-dlp` and FFmpeg next to the binary, in Homebrew, or on PATH
- **💻 For macOS (Apple Silicon + Intel) and Linux.** CI runs on Linux. Windows is untested.
- **🎯 Multiple input methods** - URL from command line or `youtube_url.txt` file

## 🛠 Installation

### Prerequisites
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) 2024.8.0 or newer
- FFmpeg (`ffmpeg` and `ffprobe`)
- A stable [Rust toolchain](https://rustup.rs), for building only

On macOS:
```bash
brew install yt-dlp ffmpeg
```

### Setup
```bash
git clone https://github.com/orendi84/youtube-to-mp4.git
cd youtube-to-mp4
cargo install --path .    # installs youtube-to-mp4 into ~/.cargo/bin
```

Or run `cargo build --release` and use `./target/release/youtube-to-mp4`.

## 🚀 Usage

### Quick Start
Put your YouTube URL in `youtube_url.txt` and run:
```bash
youtube-to-mp4
```

### Command Line Options

#### Basic audio download with auto-split:
```bash
youtube-to-mp4 "https://www.youtube.com/watch?v=VIDEO_ID"
```

#### Download without splitting (single file):
```bash
youtube-to-mp4 "https://www.youtube.com/watch?v=VIDEO_ID" --no-split
```

#### Download video (MP4):
```bash
youtube-to-mp4 "https://www.youtube.com/watch?v=VIDEO_ID" --no-audio-only
```

#### Custom output directory:
```bash
youtube-to-mp4 "https://www.youtube.com/watch?v=VIDEO_ID" -o ~/Downloads/music
```

#### Video with quality option:
```bash
youtube-to-mp4 "https://www.youtube.com/watch?v=VIDEO_ID" --no-audio-only -q 1080p
```

#### Custom chunk size (e.g. 20-minute parts):
```bash
youtube-to-mp4 "https://www.youtube.com/watch?v=VIDEO_ID" --chunk-minutes 20
```

## 📋 Command Line Arguments

```
Usage: youtube-to-mp4 [OPTIONS] [URL]

Arguments:
  [URL]  YouTube video URL

Options:
  -o, --output <OUTPUT>                Output directory (default: ~/Downloads)
  -q, --quality <QUALITY>              best (default), 1080p, 720p, 480p, 360p, 240p, 144p
      --audio-only                     Download audio as MP3 (default)
      --no-audio-only                  Download video instead of audio
      --no-split                       Do not split long MP3s into chunks
      --chunk-minutes <CHUNK_MINUTES>  Chunk size in minutes when splitting [default: 35]
  -v, --verbose                        Verbose logging
  -h, --help                           Print help
      --version                        Print version
```

Exit codes: `0` success, `1` download failed, `2` bad arguments or no URL, `130` interrupted.

An existing file is never overwritten by a download: the new one is saved as `title_1.mp3`, `title_2.mp3`, and so on. Split parts (`title_partNN.mp3`) do replace older parts of the same name.

## 🎵 MP3 Splitting Feature

### How it works:
- **Automatic detection**: Audio longer than 35 minutes are automatically split
- **Smart naming**: Files are named sequentially (`video_part01.mp3`, `video_part02.mp3`, etc.)
- **Perfect chunks**: Each part is exactly 35 minutes (except the last part)
- **Efficient processing**: Uses FFmpeg's copy mode for fast, lossless splitting
- **Clean output**: Original file is removed after successful splitting

### Example output:
```
Long Mix (2 hours) →
├── Long Mix_part01.mp3 (35 minutes)
├── Long Mix_part02.mp3 (35 minutes)
├── Long Mix_part03.mp3 (35 minutes)
└── Long Mix_part04.mp3 (15 minutes)
```

## 📝 Using the URL File

Create a `youtube_url.txt` file in the directory you run the command from (or next to the binary):
```
# Paste your YouTube URL below and save the file
# Then run without arguments: youtube-to-mp4

https://www.youtube.com/watch?v=YOUR_VIDEO_ID
```

Then simply run:
```bash
youtube-to-mp4
```

## 🎬 Available Video Quality Options

- `best` (default) - Best available quality
- `1080p` - Full HD
- `720p` - HD  
- `480p` - Standard definition
- `360p` - Low definition
- `240p` - Very low definition
- `144p` - Lowest definition

## 🔧 Technical Details

### Tool Detection
`yt-dlp`, `ffmpeg` and `ffprobe` are each looked up in this order:
1. An `ffmpeg/` directory next to the `youtube-to-mp4` binary
2. `/opt/homebrew/bin/` (Homebrew on Apple Silicon)
3. `/usr/local/bin/` (Homebrew on Intel Mac)
4. System PATH

`yt-dlp` runs with `--ignore-config`, so your yt-dlp config files do not affect this tool. If YouTube asks to confirm you're not a bot, the download is retried once with the `android_vr` player client.

### Development
```bash
cargo test
cargo clippy --all-targets -- -D warnings
```
Tests run offline against fake tools.

## 🎯 Use Cases

- **📻 Podcast episodes** - Split long podcasts into manageable chunks
- **🎼 DJ mixes** - Break down long music sets
- **🎓 Educational content** - Segment lectures and tutorials  
- **📱 Mobile-friendly** - Smaller files for easier transfer and storage
- **🔄 Platform limits** - Work around file size restrictions

## 🐛 Troubleshooting

### yt-dlp or FFmpeg not found
Install them (`brew install yt-dlp ffmpeg`) or make sure they are on your PATH.

### Download fails
- Update yt-dlp first (`brew upgrade yt-dlp` or `pipx upgrade yt-dlp`); YouTube changes often
- Check your internet connection
- Verify the YouTube URL is valid and public
- Some videos may have regional restrictions

## 📄 License

MIT License.

## 🤝 Contributing

Pull requests are welcome! For major changes, please open an issue first to discuss what you would like to change. 