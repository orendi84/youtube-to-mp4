# AGENTS.md: youtube-to-mp4

Instructions for any coding agent (Claude Code, Codex, Cursor, Gemini, Perplexity) working in this repo.

## Purpose

Rust CLI that downloads YouTube videos as MP3 (audio only) and splits long files into 35-minute chunks (`part01.mp3`, `part02.mp3`, ...). It can also download video or disable splitting. It finds `yt-dlp` and FFmpeg next to the binary, in Homebrew, or on PATH. Targets macOS (Apple Silicon and Intel) and Linux; Windows is untested. The repo is public.

## Layout

- `src/`: `main.rs`, `cli.rs` (arguments), `downloader.rs` (yt-dlp), `media.rs` (ffmpeg/ffprobe, splitting), `binary.rs` (tool discovery), `runner.rs`, `sanitize.rs` (file names), `url_file.rs`, `logging.rs`, `lib.rs`.
- `tests/cli_integration.rs` with fake `yt-dlp`, `ffmpeg` and `ffprobe` in `tests/fixtures/`, so tests stay offline.
- `youtube_url.txt`: default URL input when no URL is given.
- `.github/workflows/rust.yml`: test, clippy, release build.

## Commands and gates

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

All must pass before merge, together with a clean `codex review --base origin/main`.

## Guardrails

- Tests must not call the network or real yt-dlp/FFmpeg; use the fixtures.
- Treat URLs and video titles as untrusted input: keep file-name sanitising and argument passing without a shell.
- Download only content the user is allowed to download.

## Standing rules

- Rust is the default language for new tools, CLIs and backends whenever it makes sense. Write efficient, well-tested code.
- Security and performance are very important in every plan, change and review.
- Coding loop: Gemini 4 Neon plans, Claude Code builds, Codex reviews read-only with `codex review --base origin/main`. Squash-merge through a pull request only after the Codex review is clean and the local gates pass. GitHub Actions is currently blocked by billing, so local gates plus the Codex review are the merge gate.
- Dependabot pull requests are merged only with Gary's explicit yes.
- Never force-push, and never push directly to `main`. Work on a branch and open a pull request.
- No secrets (keys, tokens, passwords, credentials) in code, commits, command lines or logs.
- Never use the em dash character (U+2014) in anything written. Use commas, colons or hyphens.

## Keeping this file current

Any pull request that changes commands, structure, dependencies, workflow or rules must update `AGENTS.md` in the same pull request.
