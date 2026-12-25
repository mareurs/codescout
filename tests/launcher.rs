//! The release marker and the launcher, driven through the real binary with temp state.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use codescout::launcher::marker;

const BINARY: &str = env!("CARGO_BIN_EXE_codescout");

/// `codescout release mark <args>` with its own `PATH`, home and state folder.
fn release_mark(dir: &Path, path_dir: &Path, args: &[&str]) -> Output {
    Command::new(BINARY)
        .args(["release", "mark"])
        .args(args)
        .current_dir(dir)
        .env("PATH", path_dir)
        .env("HOME", dir)
        .env("XDG_STATE_HOME", dir.join("state"))
        .output()
        .unwrap()
}

fn marker_path(dir: &Path) -> PathBuf {
    dir.join("state/codescout/release.json")
}

#[test]
fn release_mark_refuses_a_binary_that_is_not_the_installed_one() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let running = Path::new(BINARY).canonicalize().unwrap();
    let path_dir = dir.join("bin");
    std::fs::create_dir(&path_dir).unwrap();

    let out = release_mark(&dir, &path_dir, &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "nothing on PATH: {stderr}");
    assert!(stderr.contains(running.to_str().unwrap()), "{stderr}");
    assert!(!marker_path(&dir).exists());

    let installed = path_dir.join("codescout");
    std::fs::write(&installed, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&installed, std::fs::Permissions::from_mode(0o755)).unwrap();

    let out = release_mark(&dir, &path_dir, &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(running.to_str().unwrap()), "{stderr}");
    assert!(stderr.contains(installed.to_str().unwrap()), "{stderr}");
    assert!(!marker_path(&dir).exists());
}

#[test]
fn release_mark_marks_the_binary_that_codescout_on_the_path_resolves_to() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path_dir = dir.join("bin");
    std::fs::create_dir(&path_dir).unwrap();
    std::os::unix::fs::symlink(BINARY, path_dir.join("codescout")).unwrap();

    for (args, git_sha) in [
        (&[][..], env!("CODESCOUT_GIT_SHA")),
        (&["--git-sha", "1a2b3c4"][..], "1a2b3c4"),
    ] {
        let out = release_mark(dir, &path_dir, args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{stderr}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            format!("marked {git_sha} as the installed release\n")
        );
        let written = marker::read(&marker_path(dir)).unwrap();
        assert_eq!(written.git_sha, git_sha);
        assert_eq!(
            written.sha256,
            marker::sha256_of(Path::new(BINARY)).unwrap()
        );
    }
}
