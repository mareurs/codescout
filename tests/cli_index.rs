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

/// Build an isolated git checkout opted in to the derived index, alongside isolated home/config
/// paths so binary tests never load the host's `~/.codescout/.env` or `~/.local/share/librarian/`.
fn opted_in_repo(extra_files: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    let git = |args: &[&str]| {
        let mut cmd = Command::new("git");
        cmd.current_dir(&root).args(args);
        for var in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
            "GIT_COMMON_DIR",
        ] {
            cmd.env_remove(var);
        }
        assert!(cmd.status().unwrap().success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "Test"]);
    std::fs::write(root.join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        root.join(".codescout/project.toml"),
        "[project]\nname = \"opted\"\nlanguages = [\"rust\"]\n\n\
         [librarian]\nvector_backend = \"sqlite-vec\"\n",
    )
    .unwrap();
    let mut to_add = vec![".gitignore", ".codescout/project.toml"];
    for (rel, body) in extra_files {
        let full = root.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&full, body).unwrap();
        to_add.push(rel);
    }
    let mut add_args = vec!["add"];
    add_args.extend(to_add);
    git(&add_args);
    git(&["commit", "-q", "-m", "init"]);

    // Isolated home, empty dotenv, empty workspace.toml, and isolated librarian db dir.
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(dir.path().join("empty.env"), "").unwrap();
    std::fs::write(dir.path().join("workspace.toml"), "").unwrap();
    (dir, root)
}

fn isolated_codescout(sandbox: &Path, embed_url: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.env("HOME", sandbox.join("home"))
        .env("CODESCOUT_ENV_FILE", sandbox.join("empty.env"))
        .env("LIBRARIAN_WORKSPACE", sandbox.join("workspace.toml"))
        .env("LIBRARIAN_DB", sandbox.join("librarian/catalog.db"))
        .env("LIBRARIAN_EMBED_MODEL", "fixture-model")
        .env("LIBRARIAN_EMBED_URL", embed_url)
        .env("CODESCOUT_VECTOR_BACKEND", "sqlite-vec")
        .env_remove("CODESCOUT_NO_AUTO_REINDEX");
    cmd
}

// mutation: make `sync-derived-vectors` exit non-zero when offline/not-opted-in, print to stdout,
// or leave stdout/stderr pipes inherited in `spawn_background_sync` (causing `Command::output()`
// to block).
#[test]
fn cli_sync_derived_vectors_is_silent_nonfatal_and_detached_spawn_does_not_hold_pipes() {
    let dir = project();
    let sandbox = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(sandbox.path().join("home")).unwrap();
    std::fs::write(sandbox.path().join("empty.env"), "").unwrap();
    std::fs::write(sandbox.path().join("workspace.toml"), "").unwrap();

    // Non-git / non-opted-in directory: exits 0, empty stdout, creates no derived files.
    let out = isolated_codescout(sandbox.path(), "http://127.0.0.1:9/v1")
        .args(["sync-derived-vectors", "--project"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "sync-derived-vectors must exit 0 on non-opted-in root: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stdout.is_empty(),
        "sync-derived-vectors must print nothing to stdout: {:?}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(!dir.path().join(".codescout/derived.db").exists());
    assert!(!dir.path().join(".codescout/derived.db.vectors").exists());

    // Opted-in git repo with an unreachable embedder and an initialized vectors sidecar:
    // 1) `sync-derived-vectors` exercises `run_if_idle` (building `derived.db` and hitting the
    //    unreachable embedder) yet exits 0 silently.
    // 2) `codescout call doc` create spawns the detached worker without hanging `Command::output()`
    //    or polluting stdout JSON.
    let (repo_dir, root) = opted_in_repo(&[(
        "docs/seed.md",
        "---\nkind: note\nstatus: active\ntitle: Seed\n---\n\n# Seed\n\nseed text\n",
    )]);
    drop(codescout::librarian::derived::vectors::open_in(&root).unwrap());

    let sync_out = isolated_codescout(repo_dir.path(), "http://127.0.0.1:9/v1")
        .args(["sync-derived-vectors", "--project"])
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        sync_out.status.success(),
        "sync-derived-vectors must exit 0 even when embedder is unreachable: {}",
        String::from_utf8_lossy(&sync_out.stderr)
    );
    assert!(
        sync_out.stdout.is_empty(),
        "sync-derived-vectors stdout must stay empty: {:?}",
        String::from_utf8_lossy(&sync_out.stdout)
    );
    #[cfg(feature = "remote-embed")]
    assert!(
        root.join(".codescout/derived.db").exists(),
        "offline opted-in sync must actually reach run_if_idle (not skip as unconfigured)"
    );

    let call_out = isolated_codescout(repo_dir.path(), "http://127.0.0.1:9/v1")
        .args([
            "call",
            "--project",
            root.to_str().unwrap(),
            "doc",
            r#"{"action":"create","rel_path":"docs/hello.md","kind":"note","title":"Hello","body":"hi"}"#,
        ])
        .output()
        .unwrap();
    assert!(
        call_out.status.success(),
        "codescout call doc create must succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&call_out.stdout),
        String::from_utf8_lossy(&call_out.stderr)
    );
    let parsed: serde_json::Value = serde_json::from_slice(&call_out.stdout).unwrap_or_else(|e| {
        panic!(
            "codescout call doc create stdout must remain valid JSON ({e}): {}",
            String::from_utf8_lossy(&call_out.stdout)
        )
    });
    assert_eq!(parsed["rel_path"], "docs/hello.md");
}

// mutation: break detached spawn from `codescout box add`, break `sync-derived-vectors --project .`
// from a subdirectory, or fail to persist chunk markers into `.codescout/derived.db.vectors`.
#[cfg(feature = "remote-embed")]
#[test]
fn cli_box_write_spawns_detached_sync_that_persists_markers_and_handles_relative_project() {
    use rusqlite::{Connection, OpenFlags};
    use std::io::Write;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let mut server = mockito::Server::new();
    let embeddings = server
        .mock("POST", "/v1/embeddings")
        .with_status(200)
        .with_body_from_request(|request| {
            let body: serde_json::Value = serde_json::from_slice(request.body().unwrap()).unwrap();
            let data: Vec<_> = body["input"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(index, _)| serde_json::json!({"embedding": [1.0, 0.0, 0.0], "index": index}))
                .collect();
            serde_json::json!({"data": data}).to_string().into_bytes()
        })
        .expect_at_least(2)
        .create();
    let embed_url = format!("{}/v1", server.url());

    let readme = "---\ntitle: Notes\nlifetime: ledger\nentry_kinds: [note]\n\
                  statuses: {open: open, done: terminal}\ninitial_status: open\n---\n\n\
                  # Notes\n";
    let (repo_dir, root) = opted_in_repo(&[
        (
            "docs/boxes/notes/readme.md",
            "---\nkind: box\ntitle: notes\n---\n",
        ),
        ("docs/boxes/notes/notes/readme.md", readme),
    ]);
    // Initialize the vectors sidecar so `should_spawn_background_sync` allows detached upkeep.
    drop(codescout::librarian::derived::vectors::open_in(&root).unwrap());

    let marker_count = |root: &Path| -> i64 {
        let conn = Connection::open_with_flags(
            codescout::librarian::derived::vectors::vectors_in(root),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .unwrap();
        let _ = conn.busy_timeout(Duration::from_millis(250));
        conn.query_row("SELECT count(*) FROM marker", [], |r| r.get(0))
            .unwrap_or(0)
    };
    assert_eq!(marker_count(&root), 0);

    // 1) `codescout box notes add` writes a new entry and spawns `sync-derived-vectors` detached.
    let mut child = isolated_codescout(repo_dir.path(), &embed_url)
        .args([
            "box",
            "--project",
            root.to_str().unwrap(),
            "notes",
            "add",
            "--title",
            "Detached Sync Entry",
            "--text",
            "body",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Body text embedded by the detached sync worker.\n")
        .unwrap();
    let box_out = child.wait_with_output().unwrap();
    assert!(
        box_out.status.success(),
        "codescout box notes add must succeed: stdout={} stderr={}",
        String::from_utf8_lossy(&box_out.stdout),
        String::from_utf8_lossy(&box_out.stderr)
    );

    // Poll until the detached worker finishes writing markers into `.codescout/derived.db.vectors`.
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut count_after_box = 0;
    while Instant::now() < deadline {
        count_after_box = marker_count(&root);
        if count_after_box > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        count_after_box > 0,
        "detached sync worker spawned by `codescout box add` must persist markers"
    );

    // 2) Add another document on disk and run `sync-derived-vectors --project .` from a deep
    //    subdirectory to verify relative-path canonicalization resolves the enclosing git root.
    std::fs::write(
        root.join("docs/extra.md"),
        "---\nkind: note\nstatus: active\ntitle: Extra\n---\n\n# Extra\n\nExtra chunk text.\n",
    )
    .unwrap();
    let rel_sync = isolated_codescout(repo_dir.path(), &embed_url)
        .current_dir(root.join("docs/boxes/notes/notes"))
        .args(["sync-derived-vectors", "--project", "."])
        .output()
        .unwrap();
    assert!(
        rel_sync.status.success(),
        "sync-derived-vectors --project . must succeed: {}",
        String::from_utf8_lossy(&rel_sync.stderr)
    );
    assert!(rel_sync.stdout.is_empty());
    let count_after_rel = marker_count(&root);
    assert!(
        count_after_rel > count_after_box,
        "relative --project . from a subdirectory must embed the new doc ({count_after_rel} vs {count_after_box})"
    );
    embeddings.assert();
}
