//! The `youtube_url.txt` fallback for the URL argument.

use std::path::{Path, PathBuf};

const FILE_NAME: &str = "youtube_url.txt";

/// `./youtube_url.txt` if present, otherwise the one next to the executable.
pub fn default_url_file_path() -> PathBuf {
    let local = PathBuf::from(FILE_NAME);
    if local.exists() {
        return local;
    }
    match crate::binary::exe_dir() {
        Some(dir) => dir.join(FILE_NAME),
        None => local,
    }
}

/// First non-comment line that looks like a YouTube URL. Invalid UTF-8 is tolerated.
pub fn read_url_from_file(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    String::from_utf8_lossy(&bytes)
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .find(|line| line.contains("youtube.com") || line.contains("youtu.be"))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(contents: &[u8]) -> Option<String> {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(FILE_NAME);
        std::fs::write(&path, contents).unwrap();
        read_url_from_file(&path)
    }

    #[test]
    fn skips_comments_and_returns_url() {
        let url = "https://www.youtube.com/watch?v=abc123";
        let contents = format!("# a comment\n\n{url}\n");
        assert_eq!(read(contents.as_bytes()).as_deref(), Some(url));
    }

    #[test]
    fn missing_file_returns_none() {
        assert_eq!(read_url_from_file(Path::new("/nonexistent/nope.txt")), None);
    }

    #[test]
    fn no_url_in_file_returns_none() {
        assert_eq!(read(b"# only comments\n\n# another comment\n"), None);
    }

    #[test]
    fn tolerates_non_utf8_bytes() {
        let contents =
            b"# smart-quoted intro \x93garbled\x94\nhttps://www.youtube.com/watch?v=abc\n";
        assert_eq!(
            read(contents).as_deref(),
            Some("https://www.youtube.com/watch?v=abc")
        );
    }
}
