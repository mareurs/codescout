//! The CLI doc write verbs name themselves in the audit trail, as the MCP tool does.
//!
//! `codescout doc create|update|move|link|event create` go through `Artifact::call` (by
//! `via_artifact` in `src/cli/doc.rs`), which stamps `doc.<action>` into `audit_ctx`; a verb that
//! called the tool directly would leave the audit rows with `verb` NULL. The unit tests in
//! `src/cli/doc.rs` pin each `*_call` seam; this test pins what they cannot reach: that each
//! `run_*` goes through its seam, and that the stamp lands BEFORE the write (the unit tests read
//! `audit_ctx` after the call, so a stamp placed after the write would pass them while the rows
//! carry NULL). It spawns the real binary against a throwaway project and reads `catalog_audit`
//! back, row by row.
//!
//! mutation: make `run_create` (or `run_update`, `run_move`, `run_link`, and `run_create` in
//! `doc_event.rs`) call the tool function directly; its row below then has no `doc.<action>` verb.
//!
//! The environment goes to the child through `Command::env`, never to this process
//! (`tests/env_mutation_isolation.rs`).
//!
//! Run with: `cargo test --test cli_doc_audit_verb`

use std::process::{Command, Stdio};

struct Fixture {
    project: tempfile::TempDir,
    state: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    std::fs::create_dir_all(project.path().join(".codescout")).unwrap();
    std::fs::write(
        project.path().join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n",
    )
    .unwrap();
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("workspace.toml"), "").unwrap();
    Fixture { project, state }
}

/// Run `codescout doc <args> --project <fixture>` with the environment redirected into the
/// fixture, assert it succeeded, and return its stdout.
fn doc(fx: &Fixture, args: &[&str]) -> String {
    let dir = fx.project.path().to_str().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.arg("doc")
        .args(args)
        .args(["--project", dir])
        .env("XDG_STATE_HOME", fx.state.path())
        .env(
            "LIBRARIAN_WORKSPACE",
            fx.state.path().join("workspace.toml"),
        )
        .env("LIBRARIAN_DB", fx.state.path().join("catalog.db"))
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("CODESCOUT_SESSION_ID")
        .stdin(Stdio::null());
    // The same hermeticity `tests/cli_doc.rs::run_cmd` documents: no embedder from the
    // machine's shell or its global `~/.config/codescout/.env`, and an unreachable Qdrant, so
    // the child behaves the same on every machine.
    for name in codescout::config::embedding_env::all_names() {
        cmd.env_remove(name);
    }
    cmd.env_remove("LIBRARIAN_EMBED_MODEL")
        .env_remove("LIBRARIAN_EMBED_URL")
        .env_remove("LIBRARIAN_EMBED_API_KEY")
        .env("CODESCOUT_ENV_FILE", fx.state.path().join("no-startup.env"))
        .env("CODESCOUT_QDRANT_URL", "http://127.0.0.1:1");
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "`codescout doc {}` failed: {}\nstderr:\n{}",
        args.join(" "),
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// Opts the checkout at `root` in to the derived index (a committed root `.gitignore` line): a
/// `doc` write needs it (E7c-1).
fn opt_in(root: &std::path::Path) {
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    if !root.join(".git/HEAD").exists() {
        let _ = std::fs::remove_dir_all(root.join(".git"));
        git(&["init", "-q"]);
    }
    std::fs::write(root.join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
    git(&["add", "-A"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "-m",
        "opt in",
    ]);
}

/// Keeps the old-catalog rows of the fixture project: an umbrella that holds it and a member with
/// no git repository (`old_rows_maintained`), so a `doc` write rows its document.
fn keep_rows(fx: &Fixture) {
    std::fs::write(
        fx.state.path().join("workspace.toml"),
        format!(
            "[[umbrella]]\nname = \"u\"\nmembers = [{:?}, \"/no-such-member-of-an-umbrella\"]\n",
            fx.project.path().display().to_string()
        ),
    )
    .unwrap();
}

fn create(fx: &Fixture, rel_path: &str) -> String {
    let out = doc(
        fx,
        &[
            "create",
            "--kind",
            "note",
            "--title",
            rel_path,
            "--rel-path",
            rel_path,
            "--json",
        ],
    );
    let v: serde_json::Value = serde_json::from_str(&out)
        .unwrap_or_else(|e| panic!("create --json prints JSON ({e}):\n{out}"));
    // A derived create names the document by its key, and by its id only where the key cannot
    // address it.
    v["id"]
        .as_str()
        .or(v["key"].as_str())
        .unwrap_or_else(|| panic!("create --json names the document by id or key:\n{v}"))
        .to_owned()
}

/// Does `catalog_audit` hold a row for `op` on `tbl` that carries `verb`?
fn audited(fx: &Fixture, verb: &str, tbl: &str, op: &str) -> bool {
    let conn = rusqlite::Connection::open_with_flags(
        fx.state.path().join("catalog.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM catalog_audit WHERE verb = ?1 AND tbl = ?2 AND op = ?3",
        [verb, tbl, op],
        |r| r.get::<_, i64>(0),
    )
    .unwrap()
        > 0
}

#[test]
fn every_cli_doc_write_verb_leaves_its_doc_action_in_the_audit_trail() {
    let fx = fixture();
    // An opted-in checkout whose old-catalog rows are kept: a `doc` write needs the first, and
    // the audit rows of the writers that keep a row (`update`, `link`, `event create`) the second.
    opt_in(fx.project.path());
    keep_rows(&fx);

    let a = create(&fx, "docs/a.md");
    let b = create(&fx, "docs/b.md");
    doc(&fx, &["update", &a, "--status", "done"]);
    doc(
        &fx,
        &["link", "--src", &a, "--dst", &b, "--rel", "supersedes"],
    );
    doc(
        &fx,
        &[
            "event",
            "create",
            "--id",
            &a,
            "--kind",
            "note",
            "--payload",
            r#"{"text":"x"}"#,
        ],
    );
    // Last: a move changes the document's key, and every step above addresses it by it. A move
    // writes no old-catalog row, so it leaves no audit row to read here; its stamp is pinned by
    // `move_stamps_the_same_audit_verb_as_the_mcp_path` in `src/cli/doc.rs`.
    doc(&fx, &["move", &a, "--new-rel-path", "docs/moved.md"]);

    for (verb, tbl, op) in [
        ("doc.create", "artifact", "insert"),
        ("doc.update", "artifact", "update"),
        ("doc.link", "artifact_link", "insert"),
        ("doc.event_create", "events", "insert"),
    ] {
        assert!(
            audited(&fx, verb, tbl, op),
            "no `{op}` audit row on `{tbl}` carries verb `{verb}`: the CLI verb wrote without \
             stamping it"
        );
    }
}
