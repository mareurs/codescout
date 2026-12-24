//! End-to-end CLI door `client_name` attribution tests (`box`, `call`, `doc`, `py`).
//!
//! Spawns the real `codescout` binary against a throwaway opted-in repository with a seeded
//! `.codescout/usage.db`, handing environment variables exclusively to the child process.

use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::process::{Command, Stdio};

struct Fixture {
    project: tempfile::TempDir,
    state: tempfile::TempDir,
}

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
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
}

fn fixture() -> Fixture {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    git(root, &["init", "-q"]);
    std::fs::write(
        root.join(".gitignore"),
        "/.codescout/derived.db*\n/.codescout/\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("docs/boxes/quality/bugs")).unwrap();
    std::fs::write(
        root.join("docs/boxes/readme.md"),
        "---\ntitle: Boxes\n---\n\nBoxes.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/quality/readme.md"),
        "---\ntitle: Quality\n---\n\nQuality.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/boxes/quality/bugs/readme.md"),
        "---\nkind: collection\ntitle: Bugs\nlifetime: ledger\ncommit: new-entries\nentry_kinds: [bug]\ninitial_status: open\nstatuses:\n  open: open\n  fixed: terminal\n---\n\nBugs.\n",
    )
    .unwrap();
    git(root, &["add", "-A"]);
    git(
        root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    );

    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    drop(codescout::usage::db::open_db(root).unwrap());

    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("workspace.toml"), "").unwrap();
    Fixture { project, state }
}

fn codescout_cmd(fx: &Fixture, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.current_dir(fx.project.path())
        .args(args)
        .env("HOME", fx.state.path())
        .env("XDG_STATE_HOME", fx.state.path())
        .env("XDG_CACHE_HOME", fx.state.path().join("cache"))
        .env(
            "LIBRARIAN_WORKSPACE",
            fx.state.path().join("workspace.toml"),
        )
        .env("LIBRARIAN_DB", fx.state.path().join("catalog.db"))
        .env_remove("CODESCOUT_CLIENT")
        .env_remove("CODESCOUT_CALLER")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("CODEX_SESSION_ID")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA")
        .stdin(Stdio::null());
    cmd
}

fn recorded_rows(root: &Path) -> Vec<(String, Option<String>, Option<String>)> {
    let conn = Connection::open_with_flags(
        root.join(".codescout/usage.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let mut stmt = conn
        .prepare("SELECT tool_name, client_name, cc_session_id FROM tool_calls ORDER BY id")
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
}

#[test]
fn cli_doors_record_explicit_flag_env_hook_harness_and_terminal_client_labels() {
    let fx = fixture();

    // 1. Bare terminal run -> `"door"` with `cc_session_id = None`.
    let out = codescout_cmd(&fx, &["box", "quality/bugs", "list", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");

    // 2. `CODESCOUT_CLIENT` env var on `box` -> explicit consumer label.
    let out = codescout_cmd(&fx, &["box", "quality/bugs", "list", "--json"])
        .env("CODESCOUT_CLIENT", "ext-poller")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");

    // 3. `--client` flag overrides `CODESCOUT_CLIENT` and harness session vars.
    let out = codescout_cmd(
        &fx,
        &[
            "box",
            "--client",
            "cli-override",
            "quality/bugs",
            "list",
            "--json",
        ],
    )
    .env("CODESCOUT_CLIENT", "ext-poller")
    .env("CLAUDE_CODE_SESSION_ID", "sess-claude-1")
    .output()
    .unwrap();
    assert!(out.status.success(), "{out:?}");

    // 4. Companion hook (`CODESCOUT_CALLER=hook`) inside Claude Code -> `"door:hook"`.
    let out = codescout_cmd(&fx, &["box", "quality/bugs", "list", "--json"])
        .env("CODESCOUT_CALLER", "hook")
        .env("CLAUDE_CODE_SESSION_ID", "sess-claude-1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");

    // 5. Real Claude Code agent session on `codescout call doc` -> `"door:claude-code"`.
    let out = codescout_cmd(&fx, &["call", "doc", r#"{"action":"find","kind":"entry"}"#])
        .env("CLAUDE_CODE_SESSION_ID", "sess-claude-2")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");

    // 6. `codescout doc find --client doc-poller` -> `"doc-poller"`.
    let out = codescout_cmd(
        &fx,
        &["doc", "find", "--kind", "entry", "--client", "doc-poller"],
    )
    .output()
    .unwrap();
    assert!(out.status.success(), "{out:?}");

    // 7. `codescout py --client py-poller <script> --client "inner arg"` -> records `"py-poller"`
    // on `call:py`, propagates `CODESCOUT_CLIENT=py-poller` to nested `codescout.doc` door calls,
    // and leaves trailing `--client` arguments for the script itself.
    let script = fx.project.path().join("probe.py");
    std::fs::write(
        &script,
        "import sys\nfrom codescout import doc\nassert sys.argv[1:] == ['--client', 'inner arg'], sys.argv\nassert isinstance(doc.find(kind='entry'), dict)\n",
    )
    .unwrap();
    let out = codescout_cmd(
        &fx,
        &[
            "py",
            "--client",
            "py-poller",
            script.to_str().unwrap(),
            "--client",
            "inner arg",
        ],
    )
    .output()
    .unwrap();
    assert!(out.status.success(), "{out:?}");

    // 8. Codex session (`CODEX_SESSION_ID` alone) on `codescout call doc` and `codescout py` ->
    // records BOTH `client_name = "door:codex"` and `cc_session_id = "sess-codex-1"`, while keeping
    // Codex stdout free of `_guide` injection.
    let out = codescout_cmd(&fx, &["call", "doc", r#"{"action":"find","kind":"entry"}"#])
        .env("CODEX_SESSION_ID", "sess-codex-1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let codex_json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        codex_json.get("_guide").is_none(),
        "Codex stdout must stay free of _guide: {codex_json}"
    );
    let codex_py = fx.project.path().join("codex_noop.py");
    std::fs::write(&codex_py, "x = 1\n").unwrap();
    let out = codescout_cmd(&fx, &["py", codex_py.to_str().unwrap()])
        .env("CODEX_SESSION_ID", "sess-codex-1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");

    // 9. Box script verbs (`docs/boxes/scripts/rootprobe.py` and `docs/boxes/quality/bugs/scripts/sprobe.py`)
    // receive their own `--client` arguments untouched (including spaces), even when an outer
    // `--client` is given before the box `<key>` (and a root script's inner `call:py` inherits
    // `CODESCOUT_CLIENT` too).
    let root_scripts = fx.project.path().join("docs/boxes/scripts");
    std::fs::create_dir_all(&root_scripts).unwrap();
    std::fs::write(
        root_scripts.join("rootprobe.py"),
        "\"\"\"Root probe.\"\"\"\nimport sys\nassert sys.argv[1:] == ['--client', 'Acme Corp'], sys.argv\n",
    )
    .unwrap();
    let coll_scripts = fx.project.path().join("docs/boxes/quality/bugs/scripts");
    std::fs::create_dir_all(&coll_scripts).unwrap();
    std::fs::write(
        coll_scripts.join("sprobe.py"),
        "\"\"\"Coll probe.\"\"\"\nimport os, sys\nassert sys.argv[1:] == ['--client', 'inner space'], sys.argv\nassert os.environ.get('CODESCOUT_CLIENT') == 'outer-box'\n",
    )
    .unwrap();
    let out = codescout_cmd(&fx, &["box", "rootprobe", "--client", "Acme Corp"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let out = codescout_cmd(
        &fx,
        &[
            "--client",
            "outer-box",
            "box",
            "quality/bugs",
            "sprobe",
            "--client",
            "inner space",
        ],
    )
    .output()
    .unwrap();
    assert!(out.status.success(), "{out:?}");

    let rows = recorded_rows(fx.project.path());
    assert_eq!(
        rows,
        vec![
            ("call:box".to_string(), Some("door".to_string()), None),
            ("call:box".to_string(), Some("ext-poller".to_string()), None),
            (
                "call:box".to_string(),
                Some("cli-override".to_string()),
                Some("sess-claude-1".to_string()),
            ),
            (
                "call:box".to_string(),
                Some("door:hook".to_string()),
                Some("sess-claude-1".to_string()),
            ),
            (
                "call:doc".to_string(),
                Some("door:claude-code".to_string()),
                Some("sess-claude-2".to_string()),
            ),
            ("call:doc".to_string(), Some("doc-poller".to_string()), None),
            ("call:doc".to_string(), Some("py-poller".to_string()), None),
            ("call:py".to_string(), Some("py-poller".to_string()), None),
            (
                "call:doc".to_string(),
                Some("door:codex".to_string()),
                Some("sess-codex-1".to_string()),
            ),
            (
                "call:py".to_string(),
                Some("door:codex".to_string()),
                Some("sess-codex-1".to_string()),
            ),
            ("call:py".to_string(), Some("door".to_string()), None),
            ("call:box".to_string(), Some("door".to_string()), None),
            ("call:box".to_string(), Some("outer-box".to_string()), None),
        ]
    );
}
