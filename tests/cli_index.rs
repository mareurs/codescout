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
        .env_remove("CODESCOUT_SQLITE_DIR")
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
        .env_remove("CODESCOUT_SQLITE_DIR")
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
    // The shell of a developer names a real embedder, and its URL would win over the mock's.
    for name in codescout::config::embedding_env::all_names() {
        cmd.env_remove(name);
    }
    cmd.env("CODESCOUT_EMBEDDING_MODEL", "fixture-model")
        .env("CODESCOUT_EMBEDDING_URL", embed_url)
        // The length of the vectors of `embeddings_mock`.
        .env("CODESCOUT_EMBEDDING_DIM", "3")
        .env_remove("CODESCOUT_SPARSE_EMBEDDER_URL")
        .env("HOME", sandbox.join("home"))
        // The lock of an index run lies here, under the project's name: two tests share that name.
        .env("XDG_RUNTIME_DIR", sandbox.join("home"))
        .env("CODESCOUT_ENV_FILE", sandbox.join("empty.env"))
        .env("LIBRARIAN_WORKSPACE", sandbox.join("workspace.toml"))
        .env("LIBRARIAN_DB", sandbox.join("librarian/catalog.db"))
        .env("LIBRARIAN_EMBED_MODEL", "fixture-model")
        .env("LIBRARIAN_EMBED_URL", embed_url)
        .env("CODESCOUT_VECTOR_BACKEND", "sqlite-vec")
        // A shared store of the developer: the tests would write into it.
        .env_remove("CODESCOUT_SQLITE_DIR")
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

/// An embedder that answers every text with one vector.
#[cfg(feature = "remote-embed")]
fn embeddings_mock(server: &mut mockito::ServerGuard) -> mockito::Mock {
    server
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
}

/// The chunks of the checkout at `root` that have a vector; 0 when it has no vectors sidecar.
#[cfg(feature = "remote-embed")]
fn marker_count(root: &Path) -> i64 {
    use rusqlite::{Connection, OpenFlags};
    let Ok(conn) = Connection::open_with_flags(
        codescout::librarian::derived::vectors::vectors_in(root),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return 0;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(250));
    conn.query_row("SELECT count(*) FROM marker", [], |r| r.get(0))
        .unwrap_or(0)
}

/// Wait until `done`, at most 30 s; whether it came true.
#[cfg(feature = "remote-embed")]
fn wait_until(done: impl Fn() -> bool) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while std::time::Instant::now() < deadline {
        if done() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    done()
}

#[cfg(feature = "remote-embed")]
const SEED: (&str, &str) = (
    "docs/seed.md",
    "---\nkind: note\nstatus: active\ntitle: Seed\n---\n\n# Seed\n\nseed text\n",
);

// mutation: drop the `spawn_background_sync` call of `codescout call`.
#[cfg(feature = "remote-embed")]
#[test]
fn cli_call_doc_write_gets_its_vectors_from_a_background_sync() {
    let mut server = mockito::Server::new();
    let _embeddings = embeddings_mock(&mut server).create();
    let (sandbox, root) = opted_in_repo(&[SEED]);
    drop(codescout::librarian::derived::vectors::open_in(&root).unwrap());

    let out = isolated_codescout(sandbox.path(), &format!("{}/v1", server.url()))
        .args(["call", "--project", root.to_str().unwrap(), "doc"])
        .arg(r#"{"action":"create","rel_path":"docs/hello.md","kind":"note","title":"Hello","body":"hi"}"#)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        wait_until(|| marker_count(&root) > 0),
        "the write started no sync"
    );
}

/// `codescout index` does not wait for a running sync: it says so, and a worker waits instead.
// mutation: drop the `spawn_background_sync` call of `index_project_on_with`.
#[cfg(feature = "remote-embed")]
#[test]
fn an_index_run_beside_a_running_sync_queues_the_next_one() {
    let mut server = mockito::Server::new();
    let _embeddings = embeddings_mock(&mut server).create();
    let url = format!("{}/v1", server.url());
    let (sandbox, root) = opted_in_repo(&[SEED, ("src/a.rs", "fn a() {}\n")]);
    drop(codescout::librarian::derived::vectors::open_in(&root).unwrap());
    let running = std::fs::File::create(root.join(".codescout/derived.db.vectors.lock")).unwrap();
    running.lock().unwrap();

    let out = isolated_codescout(sandbox.path(), &url)
        .args(["index", "--yes", "--project"])
        .arg(&root)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("another sync is running; the next one is queued"),
        "{stdout}"
    );
    assert_eq!(marker_count(&root), 0, "the lock is held");

    drop(running);
    assert!(
        wait_until(|| marker_count(&root) > 0),
        "the queued sync never ran"
    );
}

/// One server session: an index run makes the vectors; a write through the MCP tools refreshes
/// them; and with no vectors sidecar the same write embeds nothing, as after a CLI write.
// mutation: drop the derived sync of `codescout index`, or that of the auto re-index
// (`note_dirty_for_reindex`); or sync there without `spawn_background_sync`'s sidecar gate.
#[cfg(feature = "remote-embed")]
#[test]
fn an_index_run_makes_the_vectors_and_an_mcp_write_only_refreshes_them() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;

    let mut server = mockito::Server::new();
    let _embeddings = embeddings_mock(&mut server).create();
    let url = format!("{}/v1", server.url());
    let (sandbox, root) = opted_in_repo(&[SEED, ("src/a.rs", "fn a() {}\n")]);
    let codescout = || {
        let mut cmd = isolated_codescout(sandbox.path(), &url);
        cmd.env("XDG_STATE_HOME", sandbox.path().join("state"));
        cmd
    };

    let out = codescout()
        .args(["index", "--yes", "--project"])
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let indexed = marker_count(&root);
    assert!(
        indexed > 0,
        "`codescout index` makes the vectors: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let mut mcp = codescout()
        .args(["start", "--project"])
        .arg(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = mcp.stdin.take().unwrap();
    let mut stdout = BufReader::new(mcp.stdout.take().unwrap());
    let mut call = |id: u64, method: &str, params: serde_json::Value| {
        let request =
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(stdin, "{request}").unwrap();
        if id == 1 {
            let ready =
                serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
            writeln!(stdin, "{ready}").unwrap();
        }
        loop {
            let mut line = String::new();
            assert!(
                stdout.read_line(&mut line).unwrap() > 0,
                "the server closed its stdout"
            );
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                if v["id"] == id {
                    assert!(v.get("error").is_none(), "{v}");
                    return v;
                }
            }
        }
    };
    call(
        1,
        "initialize",
        serde_json::json!({"protocolVersion": "2024-11-05", "capabilities": {},
                           "clientInfo": {"name": "test", "version": "0.1"}}),
    );
    let mut write = |id: u64, path: &str| {
        let body =
            format!("---\nkind: note\nstatus: active\ntitle: N{id}\n---\n\n# N{id}\n\ntext {id}\n");
        call(
            id,
            "tools/call",
            serde_json::json!({"name": "create_file", "arguments": {"path": path, "content": body}}),
        );
    };

    write(2, "docs/two.md");
    assert!(root.join("docs/two.md").exists());
    assert!(
        wait_until(|| marker_count(&root) > indexed),
        "the write through the server started no sync"
    );

    // No sidecar: the code index follows the write, the vectors are left to `codescout index`.
    let sidecar = codescout::librarian::derived::vectors::vectors_in(&root);
    std::fs::remove_file(&sidecar).unwrap();
    let state = root.join(".codescout/index-state.json");
    let before = std::fs::read(&state).unwrap();
    write(3, "docs/three.md");
    assert!(
        wait_until(|| std::fs::read(&state).is_ok_and(|now| now != before)),
        "the auto re-index ran"
    );
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert!(
        !sidecar.exists(),
        "one write must not embed a checkout that has no vectors"
    );
    mcp.kill().unwrap();
    mcp.wait().unwrap();
}

// mutation: break detached spawn from `codescout box add`, break `sync-derived-vectors --project .`
// from a subdirectory, or fail to persist chunk markers into `.codescout/derived.db.vectors`.
#[cfg(feature = "remote-embed")]
#[test]
fn cli_box_write_spawns_detached_sync_that_persists_markers_and_handles_relative_project() {
    use std::io::Write;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let mut server = mockito::Server::new();
    let embeddings = embeddings_mock(&mut server).expect_at_least(2).create();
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

/// `<sandbox>/ws` with the members `a/app` and `b/app`; the workspace calls the second `b-app`.
#[cfg(feature = "remote-embed")]
fn workspace_of_two_apps() -> (tempfile::TempDir, std::path::PathBuf) {
    let sandbox = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(sandbox.path().join("home")).unwrap();
    std::fs::write(sandbox.path().join("empty.env"), "").unwrap();
    std::fs::write(sandbox.path().join("workspace.toml"), "").unwrap();
    let workspace = std::fs::canonicalize(sandbox.path()).unwrap().join("ws");
    std::fs::create_dir_all(workspace.join(".codescout")).unwrap();
    std::fs::write(
        workspace.join(".codescout/workspace.toml"),
        "[workspace]\nname = \"ws\"\n",
    )
    .unwrap();
    write_two_apps(&workspace);
    (sandbox, workspace)
}

#[cfg(feature = "remote-embed")]
fn write_two_apps(checkout: &Path) {
    for member in ["a/app", "b/app"] {
        let root = checkout.join(member);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("go.mod"), "module m\n").unwrap();
        std::fs::write(root.join("hello.go"), "package m\n\nfunc Hello() {}\n").unwrap();
    }
}

/// Two members of one workspace have the directory name `app`, so the workspace calls the second
/// `b-app` and `codescout index` stores it under that id, while a search from its directory asks
/// for `app`. Both answers name the edit that joins the two, and after it the search finds the
/// index that is there. The search also names the id that finds it with no edit.
// mutation: drop the note from `index_project_on_with` or from the empty search, or the id from the
// candidates.
#[cfg(feature = "remote-embed")]
#[test]
fn an_index_and_an_empty_search_of_a_member_with_two_names_name_the_edit() {
    let mut server = mockito::Server::new();
    let _embeddings = embeddings_mock(&mut server).create();
    let url = format!("{}/v1", server.url());
    let (sandbox, workspace) = workspace_of_two_apps();
    for member in ["a/app", "b/app"] {
        std::fs::create_dir_all(workspace.join(member).join(".git")).unwrap();
    }
    let run = |member: &str, args: &[&str]| {
        isolated_codescout(sandbox.path(), &url)
            .args(args)
            .arg("--project")
            .arg(workspace.join(member))
            .output()
            .unwrap()
    };
    let index = |member: &str| {
        let out = run(member, &["index", "--yes"]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        String::from_utf8(out.stdout).unwrap()
    };
    let search = |member: &str| {
        let query = r#"{"query":"hello"}"#;
        stdout_json(&run(member, &["call", "search_by_description", query]))
    };
    let edit = "name = \"b-app\"";

    let one_name = index("a/app");
    assert!(!one_name.contains("two names"), "{one_name}");
    assert!(search("a/app")["total"].as_u64() > Some(0));

    let before = search("b/app");
    assert!(before["hint"].as_str().unwrap().contains(edit), "{before}");
    let indexed = index("b/app");
    assert!(indexed.contains(edit), "{indexed}");
    let missed = search("b/app");
    assert_eq!(missed["total"], 0, "{missed}");
    let hint = missed["hint"].as_str().unwrap();
    assert!(hint.contains(edit), "{missed}");
    assert!(hint.contains("`b-app`. Pass one"), "{missed}");
    let by_id = r#"{"query":"hello","project_id":"b-app"}"#;
    let by_id = stdout_json(&run("b/app", &["call", "search_by_description", by_id]));
    assert!(by_id["total"].as_u64() > Some(0), "{by_id}");

    let toml = workspace.join("b/app/.codescout/project.toml");
    std::fs::write(toml, format!("[project]\n{edit}\nlanguages = [\"go\"]\n")).unwrap();
    let found = search("b/app");
    assert!(found["total"].as_u64() > Some(0), "{found}");
    let indexed = index("b/app");
    assert!(!indexed.contains("two names"), "{indexed}");
}

/// One `CODESCOUT_SQLITE_DIR` for the members `a/app` and `b/app`, and a linked worktree without a
/// `workspace.toml`. The search from `b/app` asks for `app`, whose index is that of `a/app`: it
/// answers with no file and names the edit. In the worktree the commands know the id that the
/// workspace gives the member, and the refusal to index it names the main checkout, not a new name.
// mutation: make `dir_of_sqlite` answer `None`, or `has_workspace_config` ask `dir` only.
#[cfg(feature = "remote-embed")]
#[test]
fn in_a_shared_sqlite_directory_a_member_reads_no_other_index_and_a_worktree_knows_its_id() {
    let mut server = mockito::Server::new();
    let _embeddings = embeddings_mock(&mut server).create();
    let url = format!("{}/v1", server.url());
    let (sandbox, workspace) = workspace_of_two_apps();
    let worktree = workspace.with_file_name("feat");
    let meta = workspace.join(".git/worktrees/feat");
    std::fs::create_dir_all(&meta).unwrap();
    std::fs::write(meta.join("HEAD"), "ref: refs/heads/feat\n").unwrap();
    write_two_apps(&worktree);
    std::fs::write(
        worktree.join(".git"),
        format!("gitdir: {}\n", meta.display()),
    )
    .unwrap();

    let shared = sandbox.path().join("shared");
    let run = |root: std::path::PathBuf, args: &[&str]| {
        isolated_codescout(sandbox.path(), &url)
            .env("CODESCOUT_SQLITE_DIR", &shared)
            .args(args)
            .arg("--project")
            .arg(root)
            .output()
            .unwrap()
    };
    let search = |root: std::path::PathBuf| {
        let query = r#"{"query":"hello"}"#;
        stdout_json(&run(root, &["call", "search_by_description", query]))
    };
    let index = |root: std::path::PathBuf| run(root, &["index", "--yes"]);
    let edit = "name = \"b-app\"";

    let out = index(workspace.join("a/app"));
    assert!(out.status.success(), "{out:?}");
    assert!(search(workspace.join("a/app"))["total"].as_u64() > Some(0));
    assert!(shared.join("index-owners").is_dir());
    let found = search(workspace.join("b/app"));
    assert_eq!(found["total"], 0, "{found}");
    assert!(found["hint"].as_str().unwrap().contains(edit), "{found}");

    let out = index(workspace.join("b/app"));
    assert!(out.status.success(), "{out:?}");
    let found = search(workspace.join("b/app"));
    assert_eq!(found["total"], 0, "{found}");
    let hint = found["hint"].as_str().unwrap();
    assert!(hint.contains("pass `b-app` as project_id"), "{found}");

    let member = || worktree.join("b/app");
    let refused = index(member());
    assert!(!refused.status.success(), "{refused:?}");
    let refusal = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(refusal.contains("'b-app'"), "{refusal}");
    assert!(refusal.contains("main checkout owns"), "{refusal}");
    assert!(!refusal.contains("project.toml"), "{refusal}");

    let here = std::fs::canonicalize(member()).unwrap();
    let here = here.join(".codescout/project.toml").display().to_string();
    let verify = stdout_json(&run(member(), &["index", "--verify"]));
    assert_eq!(verify["project_id"], "b-app", "{verify}");
    let migrate = ["migrate-memories", "--in-place", "--dry-run"];
    let migrate = stdout_json(&run(member(), &migrate));
    for report in [verify, migrate] {
        let note = report["two_names"].as_str().unwrap_or_default();
        assert!(note.contains(edit) && note.contains(&here), "{report}");
    }
}

/// The project whose code index is in a shared sqlite-vec directory keeps the memory name too: a
/// namesake that writes its memories first gets a key of its own.
// mutation: give `NameOwners::of_store_for` the records of Qdrant for sqlite-vec.
#[cfg(feature = "remote-embed")]
#[test]
fn in_a_shared_sqlite_directory_the_owner_of_the_index_keeps_the_memory_name() {
    let mut server = mockito::Server::new();
    let _embeddings = embeddings_mock(&mut server).create();
    let url = format!("{}/v1", server.url());
    let (sandbox, workspace) = workspace_of_two_apps();
    let shared = sandbox.path().join("shared");
    let run = |root: &Path, args: &[&str]| {
        let out = isolated_codescout(sandbox.path(), &url)
            .env("CODESCOUT_SQLITE_DIR", &shared)
            .args(args)
            .arg("--project")
            .arg(root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    run(&workspace.join("a/app"), &["index", "--yes"]);
    let namesake = workspace.with_file_name("elsewhere").join("app");
    std::fs::create_dir_all(&namesake).unwrap();
    run(&namesake, &["migrate-memories", "--in-place"]);

    let keys: Vec<String> = std::fs::read_dir(shared.join("memory-owners"))
        .unwrap()
        .map(|record| record.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "owner"))
        .map(|path| std::fs::read_to_string(path).unwrap())
        .map(|text| text.lines().next().unwrap().to_string())
        .collect();
    assert!(
        matches!(&keys[..], [key] if key.starts_with("app~")),
        "{keys:?}"
    );
}

/// The default sqlite-vec store lies in the checkout, so a copy of an indexed project takes its
/// index with it and has no other owner.
// mutation: drop the `private` check of `dir_of_sqlite`.
#[cfg(all(feature = "remote-embed", unix))]
#[test]
fn a_copy_of_a_project_with_its_own_sqlite_store_indexes_and_searches() {
    let mut server = mockito::Server::new();
    let _embeddings = embeddings_mock(&mut server).create();
    let url = format!("{}/v1", server.url());
    let (sandbox, workspace) = workspace_of_two_apps();
    let original = workspace.join("a/app");
    let run = |root: &Path, args: &[&str]| {
        let out = isolated_codescout(sandbox.path(), &url)
            .args(args)
            .arg("--project")
            .arg(root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        out
    };
    run(&original, &["index", "--yes"]);
    let copy = workspace.with_file_name("elsewhere").join("app");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    let copied = Command::new("cp")
        .arg("-r")
        .args([&original, &copy])
        .status();
    assert!(copied.unwrap().success());

    let query = ["call", "search_by_description", r#"{"query":"hello"}"#];
    let search = || stdout_json(&run(&copy, &query));
    assert!(search()["total"].as_u64() > Some(0));
    run(&copy, &["index", "--yes"]);
    assert!(search()["total"].as_u64() > Some(0));
}
