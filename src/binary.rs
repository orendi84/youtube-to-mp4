//! Locate the external programs.

use std::path::{Path, PathBuf};

/// How callers look a program up by name; injectable for tests.
pub type BinaryResolver<'a> = &'a dyn Fn(&str) -> Option<PathBuf>;

/// Directory of the running executable, with symlinks resolved.
pub fn exe_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    exe.parent().map(Path::to_path_buf)
}

/// Prefer `<exe dir>/ffmpeg/<name>`, then Homebrew, then PATH.
pub fn find_binary(name: &str) -> Option<PathBuf> {
    let which = |n: &str| which::which(n).ok();
    match exe_dir() {
        Some(dir) => find_binary_with_base(name, &dir, which),
        None => which(name),
    }
}

pub fn find_binary_with_base(
    name: &str,
    base_dir: &Path,
    which_fn: impl Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    [
        base_dir.join("ffmpeg").join(name),
        Path::new("/opt/homebrew/bin").join(name),
        Path::new("/usr/local/bin").join(name),
    ]
    .into_iter()
    .find(|path| is_executable_file(path))
    .or_else(|| which_fn(name))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    // A name no real Homebrew or /usr/local install provides.
    const NAME: &str = "yt2mp4-test-binary";

    fn local_binary(mode: u32) -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("ffmpeg");
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join(NAME);
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        (tmp, path)
    }

    fn on_path(_: &str) -> Option<PathBuf> {
        Some(PathBuf::from("/fake/bin/tool"))
    }

    #[test]
    fn prefers_local() {
        let (tmp, path) = local_binary(0o755);
        assert_eq!(find_binary_with_base(NAME, tmp.path(), on_path), Some(path));
    }

    #[test]
    fn falls_back_to_which() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(
            find_binary_with_base(NAME, tmp.path(), on_path),
            on_path(NAME)
        );
    }

    #[test]
    fn returns_none_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(find_binary_with_base(NAME, tmp.path(), |_| None), None);
    }

    #[test]
    fn skips_non_executable_file() {
        let (tmp, _) = local_binary(0o644);
        assert_eq!(
            find_binary_with_base(NAME, tmp.path(), on_path),
            on_path(NAME)
        );
    }
}
