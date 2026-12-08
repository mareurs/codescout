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

/// The project with a size limit the one source file exceeds, so the scope guard fires.
fn project_over_the_limit() -> tempfile::TempDir {
    let dir = project();
    let toml = dir.path().join(".codescout/project.toml");
    let mut text = std::fs::read_to_string(&toml).unwrap();
    text.push_str("\n[security]\nmax_index_bytes = 1\n");
    std::fs::write(&toml, text).unwrap();
    dir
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

#[test]
fn cli_index_yes_conflicts_with_status_and_verify() {
    let dir = project();
    for other in ["--status", "--verify"] {
        let out = index(dir.path(), &["--yes", other]);
        assert_eq!(out.status.code(), Some(2), "--yes with {other}");
    }
}

/// No terminal on stdin: a root over `max_index_bytes` is refused with exit 2, the text names
/// `--yes`, and nothing is built (no store is created).
#[test]
fn cli_index_refuses_an_oversized_root_without_a_terminal() {
    let dir = project_over_the_limit();
    let out = Command::new(env!("CARGO_BIN_EXE_codescout"))
        .arg("index")
        .arg("--project")
        .arg(dir.path())
        .env("CODESCOUT_VECTOR_BACKEND", "sqlite-vec")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("--yes"), "{stderr}");
    assert!(
        stderr.contains("Large index scope"),
        "names the scope: {stderr}"
    );
    assert!(
        !dir.path().join(".codescout/embeddings").exists(),
        "a refused build creates no store"
    );
}

/// `--yes` answers the question: the same root is not refused (the build then runs; its
/// embedder is unreachable, so it may fail, but not with the refusal).
#[test]
fn cli_index_yes_builds_an_oversized_root() {
    let dir = project_over_the_limit();
    let out = index(dir.path(), &["--yes"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_ne!(out.status.code(), Some(2), "{stderr}");
    assert!(!stderr.contains("Refusing to index"), "{stderr}");
    assert!(
        stderr.contains("Indexing project at"),
        "the build started past the scope check: {stderr}"
    );
}
