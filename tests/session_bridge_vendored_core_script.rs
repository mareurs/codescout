//! Runs the shell suite for the vendored session-bridge hook core under `cargo test`, so the
//! gate covers it.
//!
//! `tests/session-bridge-vendored-core.sh` checks `scripts/sync-session-bridge-hooks.sh` and the
//! vendored files in `scripts/session-bridge-git-hooks/`. The suite is a bash script, not Rust,
//! and nothing else in the gate runs it: without this wrapper a hand edit of a vendored file, or
//! a broken sync script, is invisible to `cargo nextest run`
//! (`docs/issues/archive/2026-11-17-prepare-commit-msg-shell-suite-is-red-and-no-lane-runs-it.md` is the
//! same gap for another suite).
//!
//! Asserts one thing: the suite exits zero. On failure it prints the suite's own output, which
//! names the failing case and the values it saw.

// The suite needs GNU `sha256sum` and `mktemp -d` with a template: macOS and Windows have neither.
#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn the_vendored_session_bridge_core_suite_passes() {
    let out = Command::new("bash")
        .arg("tests/session-bridge-vendored-core.sh")
        .current_dir(repo_root())
        .output()
        .expect("failed to run `bash tests/session-bridge-vendored-core.sh`");
    assert!(
        out.status.success(),
        "tests/session-bridge-vendored-core.sh exited with {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
