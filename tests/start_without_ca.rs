//! End-to-end: `codescout start` answers `initialize` on a machine with no CA certificates.
//!
//! The start asks whether the project has an index, and with `[embeddings].url` set that builds an
//! HTTP client. reqwest loads the system CA certificates when a client is built, also for an
//! `http://` url, and refuses when there are none. The release profile aborts on a panic, so an
//! `.expect` there ended the server before its first answer, in every sandbox without `/etc/ssl`.
//!
//! Linux only: `SSL_CERT_FILE` and `SSL_CERT_DIR` stand in for the empty system store, and the
//! certificate loaders of the other platforms do not read them.
#![cfg(all(target_os = "linux", feature = "remote-embed"))]

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// The first line that the server prints on stdout after `initialize`, and its stderr.
fn first_answer(certificates: bool) -> (String, String) {
    let project = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join(".codescout")).unwrap();
    // Port 1 refuses at once: the start must survive an embedder that is down as well.
    std::fs::write(
        project.path().join(".codescout/project.toml"),
        "[project]\nname = \"p\"\n\n[embeddings]\nmodel = \"m\"\nurl = \"http://127.0.0.1:1/v1\"\n",
    )
    .unwrap();
    let librarian_ws = state.path().join("workspace.toml");
    std::fs::write(&librarian_ws, "").unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_codescout"));
    command
        .args(["start", "--locked-project", "--project"])
        .arg(project.path())
        .env("HOME", state.path())
        .env("XDG_STATE_HOME", state.path())
        .env("XDG_CONFIG_HOME", state.path())
        .env("LIBRARIAN_WORKSPACE", &librarian_ws)
        .env("LIBRARIAN_DB", state.path().join("catalog.db"))
        .env_remove("CODESCOUT_EMBEDDER_URL")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("CODEX_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if !certificates {
        command
            .env("SSL_CERT_FILE", "/nonexistent")
            .env("SSL_CERT_DIR", "/nonexistent");
    }
    let mut child = command.spawn().unwrap();

    let initialize = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "0.1"}
        }
    });
    // A server that died already closed the pipe; its stderr says why, so the write may fail.
    let mut stdin = child.stdin.take().unwrap();
    let _ = writeln!(stdin, "{initialize}");
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    drop(stdin);
    let _ = child.kill();
    let out = child.wait_with_output().unwrap();
    (line, String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn the_server_answers_initialize_without_system_ca_certificates() {
    let (line, stderr) = first_answer(false);
    assert!(line.contains("serverInfo"), "answer: {line:?}\n{stderr}");
    assert!(
        stderr.contains("no CA certificates"),
        "the log must say why https will fail: {stderr}"
    );
}

/// The control: with the certificates of the machine the server answers and gives no warning.
#[test]
fn the_server_gives_no_certificate_warning_when_the_system_has_them() {
    let (line, stderr) = first_answer(true);
    assert!(line.contains("serverInfo"), "answer: {line:?}\n{stderr}");
    assert!(!stderr.contains("no CA certificates"), "{stderr}");
}
