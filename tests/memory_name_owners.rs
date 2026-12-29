//! The owner records of memory names in the real binary: unit tests turn them off
//! (`NameOwners::of_store_for`), so only this sees which store has them and that the command uses
//! them. No model, no server, no user data.
#![cfg(feature = "remote-embed")]

use codescout::memory::semantic_store::SemanticMemoryStore;
use codescout::memory::sqlite_semantic_store::SqliteVecSemanticMemoryStore;
use codescout::retrieval::memory_payload::SemanticMemory;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A project named `svc` at `<dir>/<at>`. Its embedder url refuses every connection.
fn project(dir: &Path, at: &str) -> PathBuf {
    let root = dir.join(at);
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        root.join(".codescout/project.toml"),
        "[project]\nname = \"svc\"\nlanguages = [\"markdown\"]\n\n\
         [embeddings]\nmodel = \"fixture-model\"\nurl = \"http://127.0.0.1:9/v1\"\n",
    )
    .unwrap();
    root
}

/// The report of `codescout migrate-memories <flag>` for `project`. Without a flag the command imports
/// an old database: there is none here, so it embeds nothing and only takes the name.
fn migrate(
    dir: &Path,
    project: &Path,
    sqlite_dir: Option<&Path>,
    flags: &[&str],
) -> serde_json::Value {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.env_clear()
        .env("HOME", dir.join("home"))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("CODESCOUT_VECTOR_BACKEND", "sqlite-vec")
        .args(["migrate-memories", "--project"])
        .arg(project)
        .args(flags);
    if let Some(sqlite_dir) = sqlite_dir {
        cmd.env("CODESCOUT_SQLITE_DIR", sqlite_dir);
    }
    let output = cmd.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let report = stdout.lines().find(|l| l.starts_with('{'));
    let report = report.unwrap_or_else(|| {
        panic!(
            "no report: {stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    serde_json::from_str(report).unwrap()
}

const PREVIEW: &[&str] = &["--in-place", "--dry-run"];

async fn seed_fact(store: &Path) {
    let fact = SemanticMemory {
        project_id: "svc".into(),
        bucket: "system".into(),
        title: "port".into(),
        content: "8080".into(),
        anchors: Vec::new(),
        created_at: "0000000100".into(),
        updated_at: "0000000100".into(),
    };
    SqliteVecSemanticMemoryStore::at(store.to_path_buf())
        .upsert(&fact, &[1.0, 0.0])
        .await
        .unwrap();
}

#[tokio::test]
async fn in_a_shared_sqlite_directory_the_second_project_of_a_name_is_split() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (a, b, shared) = (project(dir, "a"), project(dir, "b"), dir.join("shared"));
    seed_fact(&shared).await;
    let run = |root: &Path, flags| migrate(dir, root, Some(&shared), flags);

    // A dry run takes nothing: `b` still counts the fact as its own.
    let before = run(&b, PREVIEW);
    assert_eq!(before["read"], 1, "{before}");
    assert_eq!(before["copied"], serde_json::json!([]), "{before}");
    assert!(!shared.join("memory-owners").exists());

    run(&a, &[]);
    assert!(shared.join("memory-owners").is_dir());

    let second = run(&b, PREVIEW);
    assert_eq!(
        second["copied"],
        serde_json::json!(["system/port"]),
        "{second}"
    );
}

/// The default directory lies in the project, so a second project of the name is not split there.
#[tokio::test]
async fn in_its_own_sqlite_directory_a_project_keeps_its_points() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (a, b) = (project(dir, "a"), project(dir, "b"));
    for root in [&a, &b] {
        seed_fact(&root.join(".codescout/embeddings")).await;
        migrate(dir, root, None, &[]);
    }
    for root in [&a, &b] {
        let report = migrate(dir, root, None, PREVIEW);
        assert_eq!(report["read"], 1, "{report}");
        assert_eq!(report["copied"], serde_json::json!([]), "{report}");
    }
}
