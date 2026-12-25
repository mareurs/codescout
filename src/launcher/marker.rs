//! The release marker: one JSON file that names the installed build.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The installed build, as the marker file holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    /// SHA-256 of the installed binary's bytes, in hex.
    pub sha256: String,
    /// The commit the binary was built from.
    pub git_sha: String,
    /// When the marker was written, RFC 3339.
    pub at: String,
}

/// Where this user's marker lives. `None` when there is no per-user state folder.
pub fn default_path() -> Option<PathBuf> {
    crate::util::fs::per_user_state_dir().map(|d| d.join("codescout").join("release.json"))
}

/// The marker at `path`. `None` when the file is absent, unreadable or not a marker.
pub fn read(path: &Path) -> Option<Marker> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Name `binary`, built from `git_sha`, as the installed release in the marker at `path`.
///
/// The marker is staged beside `path` and renamed onto it, so a reader sees the old marker or
/// the new one. On Unix it is readable by its owner only.
pub fn write(path: &Path, binary: &Path, git_sha: &str) -> anyhow::Result<Marker> {
    let marker = Marker {
        sha256: sha256_of(binary).with_context(|| format!("cannot hash {}", binary.display()))?,
        git_sha: git_sha.to_string(),
        at: chrono::Utc::now().to_rfc3339(),
    };
    let dir = path
        .parent()
        .with_context(|| format!("{} has no parent folder", path.display()))?;
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staged
            .as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    staged.write_all(&serde_json::to_vec(&marker)?)?;
    staged
        .persist(path)
        .with_context(|| format!("cannot write {}", path.display()))?;
    Ok(marker)
}

/// SHA-256 of the file at `path`, in hex. The file is streamed, not read into memory.
pub fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut hasher)?;
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SHA-256 of the three bytes `abc` (FIPS 180-2).
    const SHA256_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// A temp folder that holds one file of `bytes`, and the marker path in a folder that does
    /// not exist yet.
    fn fixture(bytes: &[u8]) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("binary");
        std::fs::write(&binary, bytes).unwrap();
        let marker = dir.path().join("state/codescout/release.json");
        (dir, binary, marker)
    }

    #[test]
    fn write_then_read_gives_the_same_marker() {
        let (_dir, binary, path) = fixture(b"abc");
        let written = write(&path, &binary, "1a2b3c4").unwrap();
        assert_eq!(written.sha256, SHA256_ABC);
        assert_eq!(written.git_sha, "1a2b3c4");
        chrono::DateTime::parse_from_rfc3339(&written.at).unwrap();
        assert_eq!(read(&path), Some(written));
    }

    #[test]
    fn a_marker_that_is_half_written_reads_as_none() {
        let (_dir, binary, path) = fixture(b"abc");
        assert_eq!(read(&path), None, "no file");
        write(&path, &binary, "1a2b3c4").unwrap();
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
        assert_eq!(read(&path), None, "half of a file");
    }

    #[cfg(unix)]
    #[test]
    fn the_marker_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, binary, path) = fixture(b"abc");
        let mode = || std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777;
        write(&path, &binary, "1a2b3c4").unwrap();
        assert_eq!(mode(), 0o600);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write(&path, &binary, "5d6e7f8").unwrap();
        assert_eq!(mode(), 0o600, "a marker written over a readable one");
    }

    // Replacing an open file can fail on Windows.
    #[cfg(unix)]
    #[test]
    fn a_reader_of_the_old_marker_keeps_it_whole() {
        use std::io::Read;
        let (_dir, binary, path) = fixture(b"abc");
        let old = write(&path, &binary, "1a2b3c4").unwrap();
        let mut open = std::fs::File::open(&path).unwrap();
        write(&path, &binary, "5d6e7f8").unwrap();
        let mut bytes = Vec::new();
        open.read_to_end(&mut bytes).unwrap();
        assert_eq!(serde_json::from_slice::<Marker>(&bytes).unwrap(), old);
    }

    #[test]
    fn the_hash_changes_with_one_byte() {
        let mut bytes = vec![7u8; 200_000];
        let (_dir, binary, _) = fixture(&bytes);
        let before = sha256_of(&binary).unwrap();
        *bytes.last_mut().unwrap() = 8;
        std::fs::write(&binary, &bytes).unwrap();
        assert_ne!(sha256_of(&binary).unwrap(), before);
    }
}
