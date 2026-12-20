//! A print-and-exit subcommand whose reader has gone away ends quietly, as `git log | head -1`
//! does. The Rust runtime ignores SIGPIPE, so `println!` on a closed pipe panics, and a release
//! build (`panic = "abort"`) turns that panic into SIGABRT and a core dump.

#![cfg(unix)]

use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};

/// A stdio whose reader is gone: a pipe with its read end closed before the child starts.
fn gone() -> Stdio {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    Stdio::from(writer)
}

// mutation: leave SIGPIPE ignored for a print-and-exit subcommand. `codescout box recon lessons |
// head -1` then panics on the write and the process dies of SIGABRT (11 cores in a day, one of
// them from this path).
#[test]
fn a_subcommand_that_prints_to_a_closed_pipe_dies_of_sigpipe_not_of_a_panic() {
    let out = Command::new(env!("CARGO_BIN_EXE_codescout"))
        .arg("version")
        .stdout(gone())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.signal(),
        Some(13),
        "want SIGPIPE (13), got {:?}; stderr: {stderr}",
        out.status
    );
    assert!(!stderr.contains("panicked"), "{stderr}");
}
