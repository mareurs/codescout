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
    migrate_logged(dir, project, sqlite_dir, flags, "warn").0
}

/// [`migrate`] and the stderr of the command at the log level `log`.
fn migrate_logged(
    dir: &Path,
    project: &Path,
    sqlite_dir: Option<&Path>,
    flags: &[&str],
    log: &str,
) -> (serde_json::Value, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.env_clear()
        .env("HOME", dir.join("home"))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("CODESCOUT_VECTOR_BACKEND", "sqlite-vec")
        .env("RUST_LOG", log)
        .args(["migrate-memories", "--project"])
        .arg(project)
        .args(flags);
    if let Some(sqlite_dir) = sqlite_dir {
        cmd.env("CODESCOUT_SQLITE_DIR", sqlite_dir);
    }
    let output = cmd.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let report = stdout.lines().find(|l| l.starts_with('{'));
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let report = report.unwrap_or_else(|| panic!("no report: {stdout}\n{stderr}"));
    (serde_json::from_str(report).unwrap(), stderr)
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

/// `migrate-memories` asks the workspace above the project for its key two times, and each time it
/// walked every directory of that workspace: seconds below a home directory with a
/// `workspace.toml`. The `ignore` crate logs each `.gitignore` a walk reads, so the log names the
/// directories every walk of the command reached. It reads the one of a directory it does not
/// list too, so a file one level below a directory tells whether a walk listed that directory.
// mutation: make `member_in` take its members from `resolve_projects`.
#[test]
fn the_command_does_not_walk_the_trees_beside_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap();
    let above = dir.join("above");
    let member = project(&above, "group/svc");
    let sibling = above.join("sibling");
    std::fs::create_dir_all(above.join(".codescout")).unwrap();
    std::fs::write(
        above.join(".codescout/workspace.toml"),
        "[workspace]\nname = \"above\"\n",
    )
    .unwrap();
    let (deep, deeper) = (sibling.join("deep"), sibling.join("deep/deeper"));
    let deepest = deeper.join("deepest");
    std::fs::create_dir_all(&deepest).unwrap();
    for walked in [&sibling, &deep, &deeper, &deepest] {
        std::fs::write(walked.join(".gitignore"), "*.tmp\n").unwrap();
    }
    let read_in = |log: &str, at: &Path| {
        let file = at.join(".gitignore").display().to_string();
        log.lines()
            .filter(|l| l.contains("opened gitignore file") && l.contains(&file))
            .count()
    };

    // No manifest: the project is not a member, and no directory beside its path is listed.
    let (_, log) = migrate_logged(&dir, &member, None, PREVIEW, "debug");
    assert!(read_in(&log, &sibling) > 0, "the control: {log}");
    assert_eq!(read_in(&log, &deep), 0, "{log}");

    // A member at the second level: a directory beside its parent is listed, because a project
    // in it can hold the member's id. Nothing below that listing is read.
    std::fs::write(member.join("Cargo.toml"), "[package]\nname = \"svc\"\n").unwrap();
    let (_, log) = migrate_logged(&dir, &member, None, PREVIEW, "debug");
    assert!(read_in(&log, &deep) > 0, "the control: {log}");
    assert_eq!(read_in(&log, &deeper), 0, "{log}");

    // A member only an entry declares, in a workspace of depth 3: a project on any level can hold
    // the id. On the third level only a directory whose name fits the id is listed.
    std::fs::remove_file(member.join("Cargo.toml")).unwrap();
    std::fs::write(
        above.join(".codescout/workspace.toml"),
        "[workspace]\nname = \"above\"\n\n[[project]]\nid = \"svc\"\nroot = \"group/svc\"\n",
    )
    .unwrap();
    let (_, log) = migrate_logged(&dir, &member, None, PREVIEW, "debug");
    assert!(read_in(&log, &deeper) > 0, "the control: {log}");
    assert_eq!(read_in(&log, &deepest), 0, "{log}");
}

/// A member that its workspace calls by another id: the report names the one edit that gives it one
/// name. After the edit the command has nothing to say.
#[test]
fn migrate_memories_names_the_fix_of_a_member_with_two_names() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = std::fs::canonicalize(dir.path()).unwrap().join("ws");
    let member = project(&workspace, "addon");
    std::fs::create_dir_all(workspace.join(".codescout")).unwrap();
    std::fs::write(
        workspace.join(".codescout/workspace.toml"),
        "[workspace]\nname = \"ws\"\n\n[[project]]\nid = \"declared-id\"\nroot = \"addon\"\n\
         languages = [\"markdown\"]\n",
    )
    .unwrap();

    let report = migrate(dir.path(), &member, None, PREVIEW);
    let note = report["two_names"].as_str().unwrap_or_default();
    assert!(note.contains("name = \"declared-id\""), "{report}");
    assert!(note.contains("`svc`"), "{report}");

    let toml = member.join(".codescout/project.toml");
    let fixed = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, fixed.replace("\"svc\"", "\"declared-id\"")).unwrap();
    let report = migrate(dir.path(), &member, None, PREVIEW);
    assert!(report.get("two_names").is_none(), "{report}");
}
