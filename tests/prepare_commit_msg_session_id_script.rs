//! Runs the shell suite for `scripts/prepare-commit-msg-session-id.sh` under `cargo test`, so
//! the gate covers it.
//!
//! The suite (`tests/prepare-commit-msg-session-id.sh`) builds throwaway git repositories and
//! checks the Session-Id stamp, the `Co-Authored-Session-Id` trailers the hook writes for an
//! acked commit, and the warning for a Session-Id outside the final paragraph. It is a bash
//! script, not Rust, and no job in `ci.yml` or the gate ran it: commit `41bfc5311` changed the
//! hook and left this suite red for nine days
//! (`docs/issues/archive/2026-11-17-prepare-commit-msg-shell-suite-is-red-and-no-lane-runs-it.md`).
//!
//! Asserts one thing: the suite exits zero. On failure it prints the suite's own output, which
//! names the failing case and the values it saw.

// The suite needs GNU userland (`mktemp -d` with a template) and `bash`: macOS and Windows lack them.
#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn the_prepare_commit_msg_session_id_suite_passes() {
    let out = Command::new("bash")
        .arg("tests/prepare-commit-msg-session-id.sh")
        .current_dir(repo_root())
        .output()
        .expect("failed to run `bash tests/prepare-commit-msg-session-id.sh`");
    assert!(
        out.status.success(),
        "tests/prepare-commit-msg-session-id.sh exited with {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
