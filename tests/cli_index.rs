//! `codescout index` through the built binary: `--status` and `--verify` print the JSON the MCP
//! actions answered, and conflict with each other and with `--force`.

use std::path::Path;
use std::process::{Command, Output};

/// A project the sqlite-vec backend can answer for with an empty index. The embeddings url is
/// never contacted: status and verify read the store and embed nothing.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join(".codescout/project.toml"),
        "[project]\nname = \"p\"\nlanguages = [\"rust\"]\n\n\
         [embeddings]\nmodel = \"fixture-model\"\nurl = \"http://127.0.0.1:9/v1\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
    dir
}

fn index(dir: &Path, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codescout"))
        .arg("index")
        .args(flags)
        .arg("--project")
        .arg(dir)
        .env("CODESCOUT_VECTOR_BACKEND", "sqlite-vec")
        .output()
        .unwrap()
}

fn stdout_json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "exit {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

#[test]
fn cli_index_status_prints_the_status_json() {
    let dir = project();
    let v = stdout_json(&index(dir.path(), &["--status"]));
    assert!(v.get("indexed").is_some(), "no `indexed` field: {v}");
}

// Verify builds the retrieval client, and the fixture's embeddings url needs the HTTP transport.
#[cfg(feature = "remote-embed")]
#[test]
fn cli_index_verify_prints_the_verify_json() {
    let dir = project();
    let v = stdout_json(&index(dir.path(), &["--verify"]));
    assert!(v.get("verdict").is_some(), "no `verdict` field: {v}");
}

#[test]
fn cli_index_status_and_force_conflict() {
    let dir = project();
    let out = index(dir.path(), &["--status", "--force"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "clap usage error expects exit 2"
    );
}

#[test]
fn cli_index_status_and_verify_conflict() {
    let dir = project();
    let out = index(dir.path(), &["--status", "--verify"]);
    assert_eq!(out.status.code(), Some(2));
}
