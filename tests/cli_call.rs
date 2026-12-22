//! `codescout call doc '<json>'`: the generic door onto the MCP `doc` tool (`src/cli/call.rs`).
//!
//! Each test spawns the real `codescout` binary against a throwaway project with its state
//! (catalog, workspace file, guide ledger) redirected into a scratch directory, the way
//! `tests/cli_write_lock.rs` does. The environment is handed to the child through `Command::env`,
//! never set on the test process (`docs/conventions/test-env-isolation.md`).
//!
//! Run with: `cargo test --test cli_call`

use fs4::fs_std::FileExt;
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Output, Stdio};

/// A project the CLI resolves (`.git/` marks the repository root) and a scratch state directory
/// that holds everything the child would otherwise write under the developer's home.
struct Fixture {
    project: tempfile::TempDir,
    state: tempfile::TempDir,
}

/// `write_lock_timeout_secs` is the budget the child waits for the lock before it refuses.
fn fixture(write_lock_timeout_secs: u64) -> Fixture {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    std::fs::create_dir_all(project.path().join(".codescout")).unwrap();
    std::fs::write(
        project.path().join(".codescout/project.toml"),
        format!("[project]\nname = \"t\"\n[security]\nwrite_lock_timeout_secs = {write_lock_timeout_secs}\n"),
    )
    .unwrap();
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("workspace.toml"), "").unwrap();
    std::fs::write(state.path().join("no-startup.env"), "").unwrap();
    Fixture { project, state }
}

/// The `codescout` binary with its state redirected into the fixture and no embedder configured
/// (the whole embedding env family is stripped, and the startup dotenv is pointed at a file that
/// does not exist, so the machine's own settings cannot satisfy or defeat an assertion).
fn codescout(fx: &Fixture, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_codescout"));
    cmd.args(args)
        .env("XDG_STATE_HOME", fx.state.path())
        .env(
            "LIBRARIAN_WORKSPACE",
            fx.state.path().join("workspace.toml"),
        )
        .env("LIBRARIAN_DB", fx.state.path().join("catalog.db"))
        .env("CODESCOUT_ENV_FILE", fx.state.path().join("no-startup.env"))
        // An unreachable Qdrant, so the Qdrant-down path runs on every machine
        // (`tests/cli_doc.rs`: its probe prints to stdout when a server answers).
        .env("CODESCOUT_QDRANT_URL", "http://127.0.0.1:1")
        .env_remove("LIBRARIAN_EMBED_MODEL")
        .env_remove("LIBRARIAN_EMBED_URL")
        .env_remove("LIBRARIAN_EMBED_API_KEY")
        .env_remove("CODESCOUT_SESSION_ID")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("ANTIGRAVITY_AGENT")
        .env_remove("ANTIGRAVITY_CONVERSATION_ID")
        .env_remove("ANTIGRAVITY_SOURCE_METADATA")
        .stdin(Stdio::null());
    for name in codescout::config::embedding_env::all_names() {
        cmd.env_remove(name);
    }
    cmd
}

/// `codescout call doc <input> --project <fixture project>`.
fn door(fx: &Fixture, input: &Value) -> Output {
    door_raw(fx, &input.to_string())
}

fn door_raw(fx: &Fixture, input: &str) -> Output {
    let dir = fx.project.path().to_str().unwrap().to_owned();
    codescout(fx, &["call", "doc", input, "--project", &dir])
        .output()
        .unwrap()
}

/// The one JSON value the door printed on stdout.
fn printed(out: &Output) -> Value {
    let stdout = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(stdout.trim()).unwrap_or_else(|e| {
        panic!(
            "stdout is not one JSON value ({e}): {stdout}\nstderr: {}",
            String::from_utf8_lossy(&out.stderr)
        )
    })
}
/// In a Claude Code session (`CLAUDE_CODE_SESSION_ID` set) the first call of a shape carries the
/// guide section an MCP call would receive; the same shape again carries none; another session gets
/// it again. The ledger is the door's own file in the fixture's state directory, never the server's.
/// Every other test in this file runs with the variable removed, which is the evidence that a call
/// outside a session is unchanged.
#[test]
fn a_session_id_adds_the_guide_to_the_first_call_of_a_shape_only() {
    let fx = fixture(5);
    opt_in(&fx);
    let call = |input: &Value, session: &str| {
        let dir = fx.project.path().to_str().unwrap().to_owned();
        let out = codescout(&fx, &["call", "doc", &input.to_string(), "--project", &dir])
            .env("CLAUDE_CODE_SESSION_ID", session)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
        printed(&out)
    };
    let find = json!({"action": "find"});

    let first = call(&find, "sess-A");
    assert!(
        first["_guide"]
            .as_str()
            .is_some_and(|g| !g.trim().is_empty()),
        "the first call of the shape carries a guide: {first}"
    );
    assert!(
        first.get("count").is_some(),
        "the result is still there: {first}"
    );

    let again = call(&find, "sess-A");
    assert!(
        again.get("_guide").is_none(),
        "the same shape twice: {again}"
    );

    let other = call(&find, "sess-B");
    assert!(other.get("_guide").is_some(), "another session: {other}");

    let hints = fx.state.path().join("codescout").join("guide_hints");
    assert!(hints.join("door-sess-A.json").is_file());
    assert!(
        !hints.join("sess-A.json").exists(),
        "the server's own ledger file is not the door's"
    );
}

/// What names the document a printed result stands for, as the next call takes it: its `id`, else
/// its `key` (the derived path leaves `id` out where a key can address the document, E4c-2). Not
/// for an `id` that is an entry token (the result of `append_entry`).
fn named(v: &Value) -> String {
    ["id", "key"]
        .iter()
        .filter_map(|field| v[*field].as_str())
        .find(|text| !text.is_empty())
        .unwrap_or_else(|| panic!("the result names no document by `id` or `key`: {v}"))
        .to_owned()
}

/// Create a spec through the door and return its id.
fn create_spec(fx: &Fixture, rel_path: &str, title: &str) -> String {
    let out = door(
        fx,
        &json!({"action": "create", "kind": "spec", "title": title,
                "rel_path": rel_path, "body": "door body"}),
    );
    assert_eq!(out.status.code(), Some(0), "create: {}", printed(&out));
    named(&printed(&out))
}

/// Take the project's OS-level flock from this process, then write a holder record naming
/// `holder`, in the order `write_guard::acquire` uses. Dropping the returned file releases it.
fn hold_the_lock(project: &Path, holder: &str) -> std::fs::File {
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(project.join(".codescout/write.lock"))
        .unwrap();
    lock.try_lock_exclusive()
        .expect("the test process takes the lock uncontested");
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    std::fs::write(
        project.join(".codescout/write.lock.holder"),
        format!("{now_ms}\t{holder}"),
    )
    .unwrap();
    lock
}

// mutation: make `call_tool` print `{"items":[]}` for every call.
#[test]
fn a_read_action_prints_the_tools_json_and_exits_0() {
    let fx = fixture(1);
    opt_in(&fx);
    create_spec(&fx, "docs/one.md", "Door One");
    let out = door(&fx, &json!({"action": "find", "kind": "spec"}));
    assert_eq!(out.status.code(), Some(0));
    let v = printed(&out);
    assert_eq!(v["count"], 1, "one spec was created: {v}");
    assert_eq!(v["items"][0]["title"], "Door One", "{v}");
}

// mutation: drop `SERVER_CALLABLE` from `is_callable`, or answer "not a registered tool" for a
// server tool.
#[test]
fn a_server_tool_prints_its_schema_and_its_own_refusal() {
    let fx = fixture(1);
    let dir = fx.project.path().to_str().unwrap().to_owned();
    let schema = codescout(
        &fx,
        &[
            "call",
            "search_by_description",
            "--schema",
            "--project",
            &dir,
        ],
    )
    .output()
    .unwrap();
    assert_eq!(schema.status.code(), Some(0), "{}", printed(&schema));
    assert!(printed(&schema)["properties"].get("query").is_some());

    let out = codescout(
        &fx,
        &[
            "call",
            "search_by_description",
            r#"{"query":""}"#,
            "--project",
            &dir,
        ],
    )
    .output()
    .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", printed(&out));
    let v = printed(&out);
    assert_eq!(v["ok"], false, "{v}");
    assert!(
        v["error"].as_str().is_some_and(|e| e.contains("non-empty")),
        "the tool's own refusal, not the door's: {v}"
    );
}

/// `codescout call doc <input>` with its stdout replaced by `stdout`.
fn door_to(fx: &Fixture, input: &Value, stdout: Stdio) -> Output {
    let dir = fx.project.path().to_str().unwrap().to_owned();
    codescout(fx, &["call", "doc", &input.to_string(), "--project", &dir])
        .stdout(stdout)
        .output()
        .unwrap()
}

/// A stdio whose reader is gone: a pipe with its read end closed.
fn gone() -> Stdio {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    Stdio::from(writer)
}

/// A stdio that answers every write with ENOSPC.
#[cfg(target_os = "linux")]
fn full() -> Stdio {
    Stdio::from(
        std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap(),
    )
}

// mutation: drop every write error of the answer (`let _ = writeln!(..)`). A full disk is not a
// reader that left: `codescout call doc '{...}' > answer.json` must not report an empty file as a
// success.
#[cfg(target_os = "linux")]
#[test]
fn an_answer_that_cannot_be_written_fails_and_says_so() {
    let fx = fixture(1);
    let out = door_to(&fx, &json!({"action": "find", "kind": "spec"}), full());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "stderr: {stderr}");
    assert!(stderr.contains("writing to stdout"), "{stderr}");
}

// mutation: treat a reader that went away (EPIPE) as a failure. `codescout call doc ... | head -0`
// is a routine pipeline, and the call has already done its work.
#[test]
fn an_answer_for_a_reader_that_went_away_is_not_a_failure() {
    let fx = fixture(1);
    opt_in(&fx);
    let out = door_to(&fx, &json!({"action": "find", "kind": "spec"}), gone());
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// mutation: say nothing on stderr when the call itself failed. The write error is the news: the
// caller's script reads an empty file, not the failure body.
#[cfg(target_os = "linux")]
#[test]
fn a_failed_call_whose_answer_cannot_be_written_still_says_so() {
    let fx = fixture(1);
    let dir = fx.project.path().to_str().unwrap().to_owned();
    let out = codescout(&fx, &["call", "doc", "[]", "--project", &dir])
        .stdout(full())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "stderr: {stderr}");
    assert!(stderr.contains("writing to stdout"), "{stderr}");
}

// mutation: call `get` with the input unchanged but drop the `id` before the call.
#[test]
fn create_then_get_round_trips_through_the_door() {
    let fx = fixture(1);
    opt_in(&fx);
    let id = create_spec(&fx, "docs/round.md", "Round Trip Title");
    assert!(
        fx.project.path().join("docs/round.md").is_file(),
        "create wrote the file"
    );
    let out = door(&fx, &json!({"action": "get", "id": id}));
    assert_eq!(out.status.code(), Some(0));
    assert!(
        printed(&out).to_string().contains("Round Trip Title"),
        "get returns the title: {}",
        printed(&out)
    );
}

// mutation: refuse the `append_entry` action in `call_tool`, or lose the lock path so the ledger
// is written without the id allocation.
#[test]
fn append_entry_through_the_door_allocates_an_id() {
    let fx = fixture(5);
    opt_in(&fx);
    let anchor = "## Template for new entries";
    let created = door(
        &fx,
        &json!({"action": "create", "kind": "tracker", "title": "Ledger",
                "rel_path": "docs/trackers/ledger.md",
                "extra": {"entry_prefix": "F"},
                "body": format!("# Ledger\n\n{anchor}\n\nboilerplate\n")}),
    );
    assert_eq!(created.status.code(), Some(0), "{}", printed(&created));
    let ledger = named(&printed(&created));
    opt_in(&fx);

    let out = door(
        &fx,
        &json!({"action": "append_entry", "id": ledger, "id_prefix": "F",
                "title": "first finding", "body": "found it",
                "anchor_heading": anchor}),
    );
    let v = printed(&out);
    assert_eq!(out.status.code(), Some(0), "append_entry: {v}");
    let id = v["id"].as_str().unwrap_or_else(|| panic!("no id in {v}"));
    let shape = id.strip_prefix("F-").unwrap_or("");
    assert!(
        !shape.is_empty() && shape.bytes().all(|b| b.is_ascii_digit()),
        "an id of the shape F-<n>, got {id:?}: {v}"
    );
    let text = std::fs::read_to_string(fx.project.path().join("docs/trackers/ledger.md")).unwrap();
    assert!(
        text.contains(&format!("## {id} — first finding")),
        "the section was written into the ledger:\n{text}"
    );
}

// mutation: delete the `CALLABLE_TOOLS` check from `call_tool` and `refuse_uncallable`.
#[test]
fn an_unknown_tool_is_refused_with_the_allow_list() {
    let fx = fixture(1);
    let dir = fx.project.path().to_str().unwrap().to_owned();
    for tool in ["memory", "nonesuch"] {
        let out = codescout(&fx, &["call", tool, "{}", "--project", &dir])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{tool}");
        let v = printed(&out);
        assert_eq!(v["ok"], false, "{tool}: {v}");
        let error = v["error"].as_str().unwrap();
        assert!(
            error.contains(tool) && error.contains("doc"),
            "the refusal names the tool and the allow-list: {error}"
        );
    }
}

// mutation: drop the `is_object` check in `call_tool`; `[1]` then reaches the tool.
#[test]
fn input_that_is_not_an_object_is_refused() {
    let fx = fixture(1);
    for input in ["[1]", "{", ""] {
        let out = door_raw(&fx, input);
        assert_eq!(out.status.code(), Some(1), "input {input:?}");
        let v = printed(&out);
        assert_eq!(v["ok"], false, "input {input:?}: {v}");
        assert!(v["error"].is_string(), "input {input:?}: {v}");
    }
    // `[1]` is valid JSON, so only the object check can refuse it.
    let v = printed(&door_raw(&fx, "[1]"));
    assert!(
        v["error"].as_str().unwrap().contains("JSON object"),
        "the refusal says an object is needed: {v}"
    );
}
// An MCP call fails loudly on a `workspace` pin it cannot resolve, and agents pin every call. The
// door runs against `--project` only, so it refuses the key rather than ignore it.
// mutation: drop the `workspace` refusal from `call_tool`; the find then answers from `--project`.
#[test]
fn a_workspace_argument_is_refused_with_a_hint_naming_project() {
    let fx = fixture(1);
    opt_in(&fx);
    create_spec(&fx, "docs/pinned.md", "Pinned");
    for workspace in [
        json!("/definitely/not/here"),
        json!(fx.project.path().to_str().unwrap()),
    ] {
        let out = door(
            &fx,
            &json!({"action": "find", "kind": "spec", "workspace": workspace}),
        );
        assert_eq!(out.status.code(), Some(1), "workspace {workspace}");
        let v = printed(&out);
        assert_eq!(v["ok"], false, "{v}");
        assert!(
            v.get("items").is_none(),
            "a refused call returns no rows: {v}"
        );
        assert!(
            v["error"].as_str().unwrap().contains("workspace"),
            "the error names the key: {v}"
        );
        assert!(
            v["hint"].as_str().is_some_and(|h| h.contains("--project")),
            "the hint names `--project`: {v}"
        );
    }
}

// mutation: drop the `hint` field from `failure`.
#[test]
fn a_recoverable_error_carries_its_hint() {
    let fx = fixture(1);
    opt_in(&fx);
    let id = create_spec(&fx, "docs/hint.md", "Hint");
    let out = door(&fx, &json!({"action": "update", "id": id, "dry_run": true}));
    assert_eq!(out.status.code(), Some(1));
    let v = printed(&out);
    assert_eq!(v["ok"], false, "{v}");
    assert!(
        v["error"].as_str().unwrap().contains("dry_run"),
        "the error names the refused key: {v}"
    );
    assert!(v["hint"].is_string(), "a recoverable error has a hint: {v}");
}

// A body edit whose `old_string` is not in the named section fails with a host `RecoverableError`
// that carries `scoped_miss_tier` as an `extra`. The door renders it with the server's own
// renderer (`RecoverableError::to_body`), so a script sees the key an MCP caller sees.
// mutation: render a recoverable error as `{ok, error, hint}` only, dropping `extra`.
#[test]
fn a_scoped_miss_carries_scoped_miss_tier_like_the_mcp_body() {
    let fx = fixture(1);
    opt_in(&fx);
    let created = door(
        &fx,
        &json!({"action": "create", "kind": "spec", "title": "Edits",
                "rel_path": "docs/edits.md",
                "body": "# Edits\n\n## Section A\n\nthe real text\n"}),
    );
    assert_eq!(created.status.code(), Some(0), "{}", printed(&created));
    let id = named(&printed(&created));
    opt_in(&fx);

    let out = door(
        &fx,
        &json!({"action": "update", "id": id, "patch": {"body_edits": [
            {"heading": "## Section A", "action": "edit",
             "old_string": "zzzz not in the section zzzz", "new_string": "x"}]}}),
    );
    assert_eq!(out.status.code(), Some(1));
    let v = printed(&out);
    assert_eq!(v["ok"], false, "{v}");
    assert!(
        v["error"]
            .as_str()
            .unwrap()
            .contains("not found in section"),
        "{v}"
    );
    assert!(
        v["scoped_miss_tier"].is_string(),
        "the extra key is spliced at the top level: {v}"
    );
    assert!(v["hint"].is_string(), "and the hint is kept: {v}");
}

// mutation: drop the `normalize_params` call from `call_tool`; `query` is then ignored and the
// two calls give different outcomes, because only `semantic` is checked for an embedder.
//
// The fixture configures no embedder, so a `semantic` search is refused with exit 1; the test pins
// that refusal, and that `query` reaches the same one.
#[test]
fn query_is_an_alias_of_semantic() {
    let fx = fixture(1);
    opt_in(&fx);
    create_spec(&fx, "docs/alias.md", "Alias");
    let by_query = door(&fx, &json!({"action": "find", "query": "x"}));
    let by_semantic = door(&fx, &json!({"action": "find", "semantic": "x"}));
    assert_eq!(
        by_semantic.status.code(),
        Some(1),
        "no embedder, so a semantic search is refused: {}",
        printed(&by_semantic)
    );
    assert!(
        printed(&by_semantic)["error"].is_string(),
        "{}",
        printed(&by_semantic)
    );
    assert_eq!(
        by_query.status.code(),
        by_semantic.status.code(),
        "query: {} / semantic: {}",
        printed(&by_query),
        printed(&by_semantic)
    );
    let (q, s) = (printed(&by_query), printed(&by_semantic));
    assert_eq!(q["ok"], s["ok"], "query: {q} / semantic: {s}");
    if by_query.status.code() == Some(0) {
        assert_eq!(q["count"], s["count"], "query: {q} / semantic: {s}");
    } else {
        for v in [&q, &s] {
            assert!(
                v.get("items").is_none(),
                "a refused search returns no rows: {v}"
            );
        }
    }
}

// mutation: take the lock for a read too (`librarian_call_is_write` returning `true`), or skip
// the `take` for a write.
#[test]
fn a_write_waits_for_the_lock_and_names_the_holder() {
    let fx = fixture(1);
    // An un-opted-in checkout is refused before the lock (c437aacb5), so the write must pass the
    // opt-in to reach the lock this test is about.
    opt_in(&fx);
    let lock = hold_the_lock(fx.project.path(), "codescout:sid-beta append_entry");
    let out = door(
        &fx,
        &json!({"action": "create", "kind": "spec", "title": "T",
                "rel_path": "docs/t.md", "body": "b"}),
    );
    assert_eq!(out.status.code(), Some(1));
    let v = printed(&out);
    assert_eq!(v["ok"], false, "{v}");
    assert!(
        v["error"]
            .as_str()
            .unwrap()
            .contains("codescout:sid-beta append_entry"),
        "the refusal names the holder: {v}"
    );
    assert!(
        !fx.project.path().join("docs/t.md").exists(),
        "a refused create writes nothing"
    );
    drop(lock);
}

// mutation: make `librarian_call_is_write` return `true` for `find`.
#[test]
fn a_read_does_not_take_the_lock() {
    let fx = fixture(1);
    opt_in(&fx);
    let lock = hold_the_lock(fx.project.path(), "codescout:sid-beta append_entry");
    let out = door(&fx, &json!({"action": "find", "kind": "spec"}));
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    drop(lock);
}

// A project that sets `security.file_write_enabled = false` refuses a write-class call at the door
// with the server's own refusal text, and writes nothing; a read still answers, and the default
// config still writes.
// mutation: drop `refuse_when_writes_are_off` from `run_tool`; the create then succeeds.
#[test]
fn the_door_refuses_a_write_when_the_project_disables_file_writes() {
    let fx = fixture(5);
    let toml = ".codescout/project.toml";
    std::fs::write(
        fx.project.path().join(toml),
        "[project]\nname = \"t\"\n[security]\nfile_write_enabled = false\n",
    )
    .unwrap();
    opt_in(&fx);
    let create = json!({"action": "create", "kind": "spec", "title": "Off",
                        "rel_path": "docs/off.md", "body": "x"});
    let out = door(&fx, &create);
    assert_eq!(out.status.code(), Some(1), "{}", printed(&out));
    let v = printed(&out);
    assert_eq!(v["ok"], json!(false), "{v}");
    let text = v.to_string();
    assert!(text.contains("File writes are disabled"), "{text}");
    assert!(
        !fx.project.path().join("docs/off.md").exists(),
        "nothing was written"
    );
    let find = door(&fx, &json!({"action": "find"}));
    assert_eq!(find.status.code(), Some(0), "{}", printed(&find));

    std::fs::write(
        fx.project.path().join(toml),
        "[project]\nname = \"t\"\n[security]\nfile_write_enabled = true\n",
    )
    .unwrap();
    let ok = door(&fx, &create);
    assert_eq!(ok.status.code(), Some(0), "{}", printed(&ok));
    assert!(fx.project.path().join("docs/off.md").exists());
}

// The door runs `librarian` on the context `open_ctx` builds: the tool is not an MCP tool, and
// this call is the only route to its admin actions.
// mutation: drop `"librarian"` from `CALLABLE_TOOLS`; the call is then refused.
#[test]
fn the_door_runs_librarian() {
    let fx = fixture(1);
    opt_in(&fx);
    let dir = fx.project.path().to_str().unwrap().to_owned();
    let out = codescout(
        &fx,
        &[
            "call",
            "librarian",
            r#"{"action":"status"}"#,
            "--project",
            &dir,
        ],
    )
    .output()
    .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    assert_ne!(printed(&out)["ok"], false, "{}", printed(&out));
}

// mutation: run the door without the session env, or write `anonymous` as the actor. The entry's
// `log` line is the record of the actor.
#[test]
fn a_write_records_the_session_actor() {
    let fx = fixture(1);
    opt_in(&fx);
    let dir = fx.project.path().join("docs/boxes/l/l");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, fixed: terminal}\ninitial_status: open\n---\nBody.\n",
    )
    .unwrap();
    let project = fx.project.path().to_str().unwrap().to_owned();
    let input =
        json!({"action": "create", "collection": "l", "kind": "f", "title": "Actor"}).to_string();
    let out = codescout(&fx, &["call", "doc", &input, "--project", &project])
        .env("CODESCOUT_SESSION_ID", "sid-door")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let entry = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.file_name().is_some_and(|n| n != "readme.md"))
        .expect("the create wrote an entry file");
    let text = std::fs::read_to_string(&entry).unwrap();
    assert!(
        text.contains(" created codescout:sid-door"),
        "the log line names the session: {text}"
    );

    // Without an explicit id, an agy shell writes as its agy conversation, not as the Claude
    // session whose id it inherited.
    let input = json!({"action": "create", "collection": "l", "kind": "f", "title": "Agy actor"})
        .to_string();
    let out = codescout(&fx, &["call", "doc", &input, "--project", &project])
        .env("CLAUDE_CODE_SESSION_ID", "sess-9")
        .env("ANTIGRAVITY_AGENT", "1")
        .env("ANTIGRAVITY_CONVERSATION_ID", "agy-1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let logs: String = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert!(logs.contains(" created codescout:agy-1"), "{logs}");
}

// mutation: make `--schema` open the project context; the empty directory has no project.
#[test]
fn schema_prints_the_input_schema_without_a_project() {
    let empty = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("no-startup.env"), "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_codescout"))
        .args(["call", "doc", "--schema"])
        .current_dir(empty.path())
        .env("XDG_STATE_HOME", state.path())
        .env("LIBRARIAN_WORKSPACE", state.path().join("workspace.toml"))
        .env("LIBRARIAN_DB", state.path().join("catalog.db"))
        .env("CODESCOUT_ENV_FILE", state.path().join("no-startup.env"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = printed(&out);
    assert!(
        v["properties"]["action"].is_object(),
        "the schema describes `action`: {v}"
    );
    assert!(
        !state.path().join("catalog.db").exists(),
        "--schema opened no catalog"
    );
}
// The door answers with the whole schema, so a script sees every one of the fifteen `doc` actions.
// mutation: make `--schema` print a schema without the hidden actions.
#[test]
fn schema_lists_all_fifteen_doc_actions_including_the_unadvertised() {
    let empty = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    std::fs::write(state.path().join("no-startup.env"), "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_codescout"))
        .args(["call", "doc", "--schema"])
        .current_dir(empty.path())
        .env("XDG_STATE_HOME", state.path())
        .env("LIBRARIAN_WORKSPACE", state.path().join("workspace.toml"))
        .env("LIBRARIAN_DB", state.path().join("catalog.db"))
        .env("CODESCOUT_ENV_FILE", state.path().join("no-startup.env"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = printed(&out);
    let actions: Vec<&str> = v["properties"]["action"]["enum"]
        .as_array()
        .expect("the action enum")
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    assert_eq!(
        actions,
        [
            "find",
            "get",
            "create",
            "update",
            "move",
            "delete",
            "link",
            "graph",
            "state_at",
            "append_entry",
            "update_entry",
            "rekey_prefix",
            "event_create",
            "event_list",
            "augment"
        ]
    );
}

// mutation: make the door refuse an action `list_tools` does not advertise.
#[test]
fn an_unadvertised_action_still_reaches_its_arm_through_the_door() {
    let fx = fixture(1);
    let out = door(&fx, &json!({"action": "graph"}));
    // `printed` fails unless stdout is one JSON value, so the door answered in its own shape.
    let v = printed(&out);
    let error = v["error"]
        .as_str()
        .unwrap_or_else(|| panic!("the answer carries an `error`: {v}"));
    assert!(
        !error.contains("unknown action"),
        "`graph` is callable though not advertised: {v}"
    );
    // The `graph` arm's own refusal of a call without `id`; only that arm says this.
    assert!(
        error.contains("doc(action=\"graph\") requires 'id'"),
        "the call reached the `graph` arm: {v}"
    );
}

/// Run `git` in `dir` with an identity and no global, system or hook configuration (an empty
/// global config file, `GIT_CONFIG_NOSYSTEM`, and a `core.hooksPath` that holds no hook), so the
/// developer's own git setup cannot change the result; panics on failure.
fn git(dir: &Path, args: &[&str]) {
    let global = tempfile::NamedTempFile::new().unwrap();
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", global.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// The door has no server agent state. This pins what it does: a write aimed at a linked
// worktree lands in that worktree.
// mutation: resolve the project to the main checkout in `open_ctx`'s caller.
#[test]
fn a_write_from_a_linked_worktree_lands_in_that_worktree() {
    let fx = fixture(5);
    opt_in(&fx);
    let main = fx.project.path();
    std::fs::remove_dir_all(main.join(".git")).unwrap();
    git(main, &["init", "-q", "-b", "main"]);
    std::fs::write(
        main.join(".gitignore"),
        ".codescout/\n/.codescout/derived.db*\n",
    )
    .unwrap();
    git(main, &["add", ".gitignore"]);
    git(main, &["commit", "-q", "-m", "init"]);

    let wt_parent = tempfile::tempdir().unwrap();
    let wt = wt_parent.path().join("linked");
    git(
        main,
        &["worktree", "add", "-q", "-b", "wt", wt.to_str().unwrap()],
    );
    std::fs::create_dir_all(wt.join(".codescout")).unwrap();
    std::fs::write(
        wt.join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n",
    )
    .unwrap();

    let input = json!({"action": "create", "kind": "spec", "title": "In Worktree",
                       "rel_path": "docs/wt.md", "body": "b"})
    .to_string();
    let out = codescout(
        &fx,
        &["call", "doc", &input, "--project", wt.to_str().unwrap()],
    )
    .output()
    .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let v = printed(&out);
    assert!(
        wt.join("docs/wt.md").is_file(),
        "the file is under the worktree: {v}"
    );
    assert!(
        !main.join("docs/wt.md").exists(),
        "and not under the main checkout: {v}"
    );
}

// ---- usage recording (the door writes one `call:doc` row per call that reaches the tool) ----

/// Give the project a `usage.db`, made the way a server makes it: the library's `open_db` creates
/// the tables and runs the migrations, then the connection is dropped. The door records only into
/// a database that already exists and never creates or migrates one (rulings R9 and R10), so a
/// test that expects a row calls this first, and the database exists because a server made it.
fn with_usage_db(fx: &Fixture) {
    with_usage_db_at(fx.project.path());
}

fn with_usage_db_at(root: &Path) {
    drop(codescout::usage::db::open_db(root).unwrap());
}

/// Every `usage.db` row of the project at `root`, oldest first: `(tool_name, outcome,
/// cc_session_id, input_json)`. A database a door call has not written to has no rows.
fn usage_rows_at(root: &Path) -> Vec<(String, String, Option<String>, String)> {
    let path = root.join(".codescout/usage.db");
    let conn =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let mut stmt = conn
        .prepare("SELECT tool_name, outcome, cc_session_id, COALESCE(input_json, '') FROM tool_calls ORDER BY id")
        .unwrap();
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    rows
}

fn usage_rows(fx: &Fixture) -> Vec<(String, String, Option<String>, String)> {
    usage_rows_at(fx.project.path())
}

// mutation: replace the `if let Some(project)` in `call_tool` by an unwrap, or record into the
// fixture's database when no project resolved. `--project` naming a directory that does not exist
// resolves no project: a read is refused with the no-project text (E7e-1b) and the door has
// nowhere to write a row.
#[test]
fn a_call_with_no_resolved_project_is_refused_and_writes_no_row() {
    let fx = fixture(1);
    with_usage_db(&fx);
    let missing = fx.state.path().join("no-such-project");
    let out = codescout(
        &fx,
        &[
            "call",
            "doc",
            &json!({"action": "find", "kind": "spec"}).to_string(),
            "--project",
            missing.to_str().unwrap(),
        ],
    )
    .output()
    .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_ne!(out.status.code(), Some(0), "{said}");
    assert!(said.contains("no project is active"), "{said}");
    assert!(!missing.exists(), "the door must not create the project");
    assert_eq!(usage_rows(&fx), vec![], "no project, so no row anywhere");
}

// mutation: skip the `record_call` call in `call_tool`, or record under the bare tool name `doc`.
#[test]
fn a_door_call_leaves_one_call_doc_row() {
    let fx = fixture(1);
    opt_in(&fx);
    with_usage_db(&fx);
    let id = create_spec(&fx, "docs/usage.md", "Usage");
    let out = door(&fx, &json!({"action": "get", "id": id}));
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 2, "one row per call: {rows:?}");
    for (name, outcome, _, _) in &rows {
        assert_eq!(name, "call:doc", "{rows:?}");
        assert_eq!(outcome, "success", "{rows:?}");
    }
    assert!(
        rows[1].3.contains("\"action\":\"get\""),
        "the row keeps the input the tool saw: {rows:?}"
    );
    assert!(
        rows.iter().all(|r| r.0 != "doc"),
        "no row under the bare name"
    );
}

// mutation: skip the `Err` arm of `record_call`'s outcome (record every call as success).
#[test]
fn a_failed_call_is_a_failed_row() {
    let fx = fixture(1);
    with_usage_db(&fx);
    let out = door(&fx, &json!({"action": "get", "id": "no-such-id"}));
    assert_eq!(out.status.code(), Some(1));
    let v = printed(&out);
    assert_eq!(v["ok"], false, "stdout is the unchanged failure body: {v}");
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "call:doc");
    assert_eq!(rows[0].1, "recoverable_error", "{rows:?}");
}

// mutation: read no environment (cc_session_id always NULL), or stamp the empty string.
#[test]
fn the_session_id_comes_from_the_environment() {
    let fx = fixture(1);
    opt_in(&fx);
    with_usage_db(&fx);
    let dir = fx.project.path().to_str().unwrap().to_owned();
    let input = json!({"action": "find", "kind": "spec"}).to_string();

    let out = codescout(&fx, &["call", "doc", &input, "--project", &dir])
        .env("CLAUDE_CODE_SESSION_ID", "sess-9")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let out = codescout(&fx, &["call", "doc", &input, "--project", &dir])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let out = codescout(&fx, &["call", "doc", &input, "--project", &dir])
        .env("CLAUDE_CODE_SESSION_ID", "")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));

    // An agy shell keeps the Claude id of the shell that started agy.
    let out = codescout(&fx, &["call", "doc", &input, "--project", &dir])
        .env("CLAUDE_CODE_SESSION_ID", "sess-9")
        .env("ANTIGRAVITY_AGENT", "1")
        .env("ANTIGRAVITY_CONVERSATION_ID", "agy-1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));

    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 4, "{rows:?}");
    assert_eq!(rows[0].2.as_deref(), Some("sess-9"), "{rows:?}");
    assert_eq!(rows[1].2, None, "unset is NULL: {rows:?}");
    assert_eq!(rows[2].2, None, "empty is NULL: {rows:?}");
    assert_eq!(rows[3].2.as_deref(), Some("agy-1"), "{rows:?}");
}

// mutation: call `record_call` before the lock is taken, so a refusal leaves no row.
#[test]
fn a_call_refused_at_the_lock_is_a_failed_row() {
    let fx = fixture(1);
    with_usage_db(&fx);
    let lock = hold_the_lock(fx.project.path(), "codescout:sid-beta append_entry");
    let out = door(
        &fx,
        &json!({"action": "create", "kind": "spec", "title": "T",
                "rel_path": "docs/t.md", "body": "b"}),
    );
    assert_eq!(out.status.code(), Some(1));
    drop(lock);
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "call:doc");
    assert_eq!(rows[0].1, "recoverable_error", "{rows:?}");
}

// mutation: record on the early-failure paths (move the recording above the input checks).
#[test]
fn calls_refused_before_the_tool_leave_no_row() {
    let fx = fixture(1);
    with_usage_db(&fx);
    let dir = fx.project.path().to_str().unwrap().to_owned();

    let out = codescout(&fx, &["call", "doc", "--schema", "--project", &dir])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let out = codescout(&fx, &["call", "nope", "{}", "--project", &dir])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let out = door_raw(&fx, "[1]");
    assert_eq!(out.status.code(), Some(1));
    let out = door(&fx, &json!({"action": "find", "workspace": "other"}));
    assert_eq!(out.status.code(), Some(1));

    let rows = usage_rows(&fx);
    assert!(rows.is_empty(), "no row for a refused call: {rows:?}");
}

// mutation: make a recording error panic, or let it change stdout or the exit code.
#[test]
fn a_broken_usage_db_does_not_change_the_answer() {
    let fx = fixture(1);
    opt_in(&fx);
    let input = json!({"action": "find", "kind": "spec"});
    let usage = fx.project.path().join(".codescout/usage.db");

    std::fs::write(&usage, b"not a sqlite file").unwrap();
    let broken = door(&fx, &input);
    std::fs::remove_file(&usage).unwrap();
    let clean = door(&fx, &input);

    assert_eq!(broken.status.code(), Some(0), "{}", printed(&broken));
    assert_eq!(clean.status.code(), Some(0));
    assert_eq!(
        printed(&broken),
        printed(&clean),
        "stdout is the same one JSON value"
    );
    let stderr = String::from_utf8_lossy(&broken.stderr);
    assert!(
        stderr.contains("the usage record of this call was not written"),
        "stderr says the record was not written: {stderr}"
    );
}

// What this pins: every one of eight simultaneous doors answers (exit 0, the same stdout), and
// each door's row is either written or reported as lost on stderr; none vanishes silently. A door
// that finds the lock held for more than its 250 ms budget drops its row by design, so the number
// of rows is not always eight.
// mutation: record under a lock that serialises the doors, or share one connection; or lose a
// row without saying so.
#[test]
fn eight_doors_at_once_answer_and_every_row_is_written_or_reported() {
    let fx = fixture(5);
    opt_in(&fx);
    with_usage_db(&fx);
    let id = create_spec(&fx, "docs/many.md", "Many");
    let outs: Vec<Output> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..8)
            .map(|_| s.spawn(|| door(&fx, &json!({"action": "get", "id": id}))))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let codes: Vec<Option<i32>> = outs.iter().map(|o| o.status.code()).collect();
    assert_eq!(codes, vec![Some(0); 8]);
    let first = printed(&outs[0]);
    assert!(
        outs.iter().all(|o| printed(o) == first),
        "every door prints the same answer"
    );
    let lost = outs
        .iter()
        .filter(|o| {
            let stderr = String::from_utf8_lossy(&o.stderr);
            stderr.contains("the usage record of this call was not written")
                && stderr.contains("database is locked")
        })
        .count();
    let gets = usage_rows(&fx)
        .into_iter()
        .filter(|r| r.3.contains("\"action\":\"get\""))
        .count();
    assert!(
        gets >= 1,
        "the row path is exercised: {gets} rows, {lost} lost"
    );
    assert_eq!(
        gets + lost,
        8,
        "each row is written or reported as lost: {gets} rows, {lost} lost"
    );
}

// mutation: write into the worktree's own root (map the lock root onto `main_root` only for the
// main checkout, or not at all): the main checkout's database then takes no row.
#[test]
fn a_door_call_from_a_linked_worktree_writes_into_the_main_checkout() {
    let fx = fixture(5);
    opt_in(&fx);
    let main = fx.project.path();
    with_usage_db_at(main);

    let wt_parent = tempfile::tempdir().unwrap();
    let wt = wt_parent.path().join("wt");
    git(
        main,
        &["worktree", "add", "-q", "-b", "wt", wt.to_str().unwrap()],
    );
    std::fs::create_dir_all(wt.join(".codescout")).unwrap();
    std::fs::write(
        wt.join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n",
    )
    .unwrap();

    let input = json!({"action": "find", "kind": "spec"}).to_string();
    let out = codescout(
        &fx,
        &["call", "doc", &input, "--project", wt.to_str().unwrap()],
    )
    .output()
    .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\nstderr: {}",
        printed(&out),
        String::from_utf8_lossy(&out.stderr)
    );

    assert_eq!(
        usage_rows_at(main).len(),
        1,
        "the row is in the main checkout"
    );
    assert!(
        !wt.join(".codescout/usage.db").exists(),
        "and none was made in the worktree"
    );
    let conn = rusqlite::Connection::open_with_flags(
        main.join(".codescout/usage.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let root: String = conn
        .query_row("SELECT project_root FROM tool_calls", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        std::fs::canonicalize(&root).unwrap(),
        std::fs::canonicalize(&wt).unwrap(),
        "project_root is the worktree's own path"
    );
}

// A project nested in a checkout has its own `.codescout/project.toml` and its own `usage.db`, as
// `crates/*/.codescout/usage.db` in this repository: the server records for it there, so the door
// does too, with the nested root in `project_root`. The checkout's database stays empty.
// mutation: take the database root from the git root again (the row then lands in the checkout's).
#[test]
fn a_door_call_for_a_sub_project_writes_into_its_own_database() {
    let fx = fixture(5);
    opt_in(&fx);
    let root = fx.project.path();
    with_usage_db_at(root);
    let sub = root.join("crates/foo");
    std::fs::create_dir_all(sub.join(".codescout")).unwrap();
    std::fs::write(
        sub.join(".codescout/project.toml"),
        "[project]\nname = \"foo\"\n",
    )
    .unwrap();
    with_usage_db_at(&sub);

    let input = json!({"action": "find", "kind": "spec"}).to_string();
    let out = codescout(
        &fx,
        &["call", "doc", &input, "--project", sub.to_str().unwrap()],
    )
    .output()
    .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\nstderr: {}",
        printed(&out),
        String::from_utf8_lossy(&out.stderr)
    );

    assert_eq!(
        usage_rows_at(&sub).len(),
        1,
        "the row is in the sub-project"
    );
    assert!(
        usage_rows_at(root).is_empty(),
        "the checkout's database took no row"
    );
    let conn = rusqlite::Connection::open_with_flags(
        sub.join(".codescout/usage.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let project_root: String = conn
        .query_row("SELECT project_root FROM tool_calls", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        std::fs::canonicalize(&project_root).unwrap(),
        std::fs::canonicalize(&sub).unwrap(),
        "project_root is the sub-project"
    );
}

// A nested sub-project inside a linked worktree keeps its own database: the main checkout's and the
// worktree root's take no row.
// mutation: use the main checkout's database whenever the project is in a linked worktree.
#[test]
fn a_door_call_for_a_sub_project_inside_a_linked_worktree_writes_into_its_own_database() {
    let fx = fixture(5);
    opt_in(&fx);
    let main = fx.project.path();
    with_usage_db_at(main);

    let wt_parent = tempfile::tempdir().unwrap();
    let wt = wt_parent.path().join("wt");
    git(
        main,
        &["worktree", "add", "-q", "-b", "wt", wt.to_str().unwrap()],
    );
    let sub = wt.join("crates/foo");
    std::fs::create_dir_all(sub.join(".codescout")).unwrap();
    std::fs::write(
        sub.join(".codescout/project.toml"),
        "[project]\nname = \"foo\"\n",
    )
    .unwrap();
    with_usage_db_at(&sub);

    let input = json!({"action": "find", "kind": "spec"}).to_string();
    let out = codescout(
        &fx,
        &["call", "doc", &input, "--project", sub.to_str().unwrap()],
    )
    .output()
    .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\nstderr: {}",
        printed(&out),
        String::from_utf8_lossy(&out.stderr)
    );

    assert_eq!(
        usage_rows_at(&sub).len(),
        1,
        "the row is in the sub-project"
    );
    assert!(
        usage_rows_at(main).is_empty(),
        "the main checkout's database took no row"
    );
    assert!(
        !wt.join(".codescout/usage.db").exists(),
        "no database was made at the worktree root"
    );
}

// mutation: pass `abs_path` (the working directory) instead of the project root to `record_call`.
#[test]
fn a_door_call_from_a_subdirectory_writes_one_row() {
    let fx = fixture(1);
    opt_in(&fx);
    with_usage_db(&fx);
    let sub = fx.project.path().join("docs/sub");
    std::fs::create_dir_all(&sub).unwrap();
    let input = json!({"action": "find", "kind": "spec"}).to_string();
    let out = codescout(
        &fx,
        &["call", "doc", &input, "--project", sub.to_str().unwrap()],
    )
    .output()
    .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\nstderr: {}",
        printed(&out),
        String::from_utf8_lossy(&out.stderr)
    );
    let rows = usage_rows(&fx);
    assert_eq!(
        rows.len(),
        1,
        "a subdirectory is inside the project: {rows:?}"
    );
    assert!(
        !sub.join(".codescout").exists(),
        "and nothing is made in the subdirectory"
    );
}

// mutation: derive the database root from the working directory, or write `main_root` into the
// `project_root` column.
#[test]
fn a_door_call_from_a_worktree_subdirectory_lands_in_the_main_checkout() {
    let fx = fixture(5);
    opt_in(&fx);
    let main = fx.project.path();
    with_usage_db_at(main);

    let wt_parent = tempfile::tempdir().unwrap();
    let wt = wt_parent.path().join("wt");
    git(
        main,
        &["worktree", "add", "-q", "-b", "wt", wt.to_str().unwrap()],
    );
    let sub = wt.join("docs");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::create_dir_all(wt.join(".codescout")).unwrap();
    std::fs::write(
        wt.join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n",
    )
    .unwrap();

    let input = json!({"action": "find", "kind": "spec"}).to_string();
    let out = codescout(
        &fx,
        &["call", "doc", &input, "--project", sub.to_str().unwrap()],
    )
    .output()
    .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}\nstderr: {}",
        printed(&out),
        String::from_utf8_lossy(&out.stderr)
    );

    assert_eq!(
        usage_rows_at(main).len(),
        1,
        "the row is in the main checkout"
    );
    assert!(!sub.join(".codescout").exists(), "none in the subdirectory");
    assert!(
        !wt.join(".codescout/usage.db").exists(),
        "none in the worktree"
    );
    let conn = rusqlite::Connection::open_with_flags(
        main.join(".codescout/usage.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let root: String = conn
        .query_row("SELECT project_root FROM tool_calls", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        std::fs::canonicalize(&root).unwrap(),
        std::fs::canonicalize(&wt).unwrap(),
        "project_root is the worktree root, not the subdirectory"
    );
}

// mutation: create the database when it is missing (open without the `is_file` gate).
#[test]
fn a_project_without_a_usage_db_gets_none() {
    let fx = fixture(1);
    opt_in(&fx);
    let id = create_spec(&fx, "docs/none.md", "None");
    let ok = door(&fx, &json!({"action": "get", "id": id}));
    assert_eq!(ok.status.code(), Some(0));
    let bad = door(&fx, &json!({"action": "get", "id": "no-such-id"}));
    assert_eq!(bad.status.code(), Some(1));
    assert_eq!(printed(&bad)["ok"], false);
    let leaked: Vec<String> = std::fs::read_dir(fx.project.path().join(".codescout"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("usage.db"))
        .collect();
    assert!(leaked.is_empty(), "no usage.db was created: {leaked:?}");
    // No database is not a failure: nothing is attempted, so nothing is reported.
    for out in [&ok, &bad] {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stderr.contains("the usage record of this call was not written"),
            "a project with no usage database gets no warning: {stderr}"
        );
    }
}

// mutation: set the door's busy timeout to 5 s, or let a lost row change the answer.
#[test]
fn a_door_call_under_a_held_lock_answers_unchanged_and_fast() {
    let fx = fixture(5);
    opt_in(&fx);
    with_usage_db(&fx);
    let input = json!({"action": "find", "kind": "spec"});

    let clean_started = std::time::Instant::now();
    let clean = door(&fx, &input);
    let clean_elapsed = clean_started.elapsed();
    assert_eq!(clean.status.code(), Some(0), "{}", printed(&clean));
    assert_eq!(usage_rows(&fx).len(), 1, "the clean run wrote its row");

    // A second connection holds the write lock for the whole run, the way a busy server does.
    let holder = rusqlite::Connection::open(fx.project.path().join(".codescout/usage.db")).unwrap();
    holder.execute_batch("BEGIN IMMEDIATE;").unwrap();
    let started = std::time::Instant::now();
    let locked = door(&fx, &input);
    let elapsed = started.elapsed();
    holder.execute_batch("ROLLBACK;").unwrap();
    drop(holder);

    assert_eq!(locked.status.code(), Some(0), "{}", printed(&locked));
    assert_eq!(printed(&locked), printed(&clean), "the answer is unchanged");
    // The lock costs the door its 250 ms busy timeout. The allowance beyond that is relative to the
    // clean run on the same machine, so a loaded host does not fail this, and a 5 s timeout does.
    let limit = clean_elapsed + std::time::Duration::from_millis(250 + 1500);
    assert!(
        elapsed < limit,
        "the door waited {elapsed:?} for a lock held for the whole run (clean run {clean_elapsed:?}, limit {limit:?})"
    );
    let stderr = String::from_utf8_lossy(&locked.stderr);
    assert!(
        stderr.contains("usage record") && stderr.contains("not written"),
        "stderr names the lost row: {stderr}"
    );
    assert_eq!(
        usage_rows(&fx).len(),
        1,
        "no row for the call that found the lock held"
    );
}

// mutation: checkpoint when the door's connection closes (drop the no-checkpoint setting).
// Documents an accepted cost: the log stays on disk after a door call, and a tool that copies only
// `usage.db` misses the newest row. A file system that left no log here would make this fail.
#[test]
fn a_door_call_leaves_the_wal_in_place() {
    let fx = fixture(5);
    opt_in(&fx);
    with_usage_db(&fx);
    let wal = fx.project.path().join(".codescout/usage.db-wal");
    assert!(
        std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0) == 0,
        "no log before the call (the server connection that made the database is gone)"
    );
    let out = door(&fx, &json!({"action": "find", "kind": "spec"}));
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let len = std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
    assert!(len > 0, "{} is missing or empty", wal.display());
    assert_eq!(usage_rows(&fx).len(), 1);
}

// ---- `--text` and `--encoded`: a field filled raw from stdin or a file, and the control guard ----

/// `codescout <args> --project <fixture project>` with `stdin` piped to the child.
fn door_with(fx: &Fixture, args: &[&str], stdin: &[u8]) -> Output {
    use std::io::Write;
    let dir = fx.project.path().to_str().unwrap().to_owned();
    let mut all: Vec<&str> = args.to_vec();
    all.extend(["--project", &dir]);
    let mut child = codescout(fx, &all)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    let bytes = stdin.to_vec();
    // A thread writes, so a child that exits without reading cannot block the test.
    let writer = std::thread::spawn(move || {
        let _ = pipe.write_all(&bytes);
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    out
}

/// Opts the checkout in to the derived index (a committed root `.gitignore` line): a `doc` write
/// needs it (E7c-1). Documents made before it keep the ids they were made with.
fn opt_in(fx: &Fixture) {
    let root = fx.project.path();
    // Already opted in: the committed `.gitignore` holds the line.
    let committed = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["show", "HEAD:.gitignore"])
        .output()
        .unwrap();
    if committed.status.success()
        && String::from_utf8_lossy(&committed.stdout)
            .lines()
            .any(|l| l.trim_end() == "/.codescout/derived.db*")
    {
        return;
    }
    if !root.join(".git/HEAD").exists() {
        std::fs::remove_dir_all(root.join(".git")).unwrap();
        git(root, &["init", "-q"]);
    }
    std::fs::write(root.join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
    // The checkout write lock's own files stay out of `git status`.
    let exclude = root.join(".git/info/exclude");
    std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    std::fs::write(&exclude, "/.codescout/checkout.lock*\n").unwrap();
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
            "opt in",
        ],
    );
}

/// The text of `rel` in the fixture project.
fn project_file(fx: &Fixture, rel: &str) -> String {
    std::fs::read_to_string(fx.project.path().join(rel)).unwrap()
}

/// The body of a stored document: the text after its front matter block (`---` … `---`) and the
/// blank line that separates the two. A document without front matter is its own body.
fn body_of(stored: &str) -> &str {
    let Some(rest) = stored.strip_prefix("---\n") else {
        return stored;
    };
    let Some((_, after)) = rest.split_once("\n---\n") else {
        return stored;
    };
    after.strip_prefix('\n').unwrap_or(after)
}

// mutation: apply the text through a shell-side expansion (an unquoted heredoc). The taught form,
// run by a shell, as an agent runs it.
#[cfg(unix)]
#[test]
fn the_taught_create_form_writes_a_hostile_body_byte_for_byte_through_a_shell() {
    let fx = fixture(5);
    opt_in(&fx);
    let body =
        "Run `ls` and echo $HOME.\nHe said \"hi\" and it's C:\\temp\\new\n\tindented with a TAB";
    let script = format!(
        "\"$BIN\" call doc \
         '{{\"action\":\"create\",\"kind\":\"spec\",\"title\":\"Shell\",\"rel_path\":\"docs/shell.md\"}}' \
         --project \"$PROJ\" --text body - <<'EOF'\n{body}\nEOF\n"
    );
    let template = codescout(&fx, &[]);
    let mut shell = Command::new("sh");
    shell.args(["-c", &script]);
    for (key, value) in template.get_envs() {
        match value {
            Some(v) => shell.env(key, v),
            None => shell.env_remove(key),
        };
    }
    let out = shell
        .env("BIN", env!("CARGO_BIN_EXE_codescout"))
        .env("PROJ", fx.project.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let on_disk = project_file(&fx, "docs/shell.md");
    // The store ends a body with exactly one newline.
    assert_eq!(
        body_of(&on_disk),
        format!("{body}\n"),
        "the artifact body is the typed body, ended by the one newline the store adds: {on_disk:?}"
    );
}

// mutation: read the input from stdin only when no `--text` source is a file, or refuse a file
// source beside a stdin input.
#[test]
fn a_stdin_input_takes_a_file_text_source() {
    let fx = fixture(5);
    opt_in(&fx);
    let sources = tempfile::tempdir().unwrap();
    let source = sources.path().join("body.md");
    let body = "from a file: `x` $Y \\ \t end\n";
    std::fs::write(&source, body).unwrap();
    let out = door_with(
        &fx,
        &[
            "call",
            "doc",
            "-",
            "--text",
            "body",
            source.to_str().unwrap(),
        ],
        br#"{"action":"create","kind":"spec","title":"F","rel_path":"docs/f.md"}"#,
    );
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let on_disk = project_file(&fx, "docs/f.md");
    assert_eq!(body_of(&on_disk), body, "{on_disk:?}");
}

// mutation: apply the text through a JSON string round trip that re-escapes it.
#[test]
fn a_body_from_stdin_is_written_byte_for_byte() {
    let fx = fixture(5);
    opt_in(&fx);
    let id = create_spec(&fx, "docs/raw.md", "Raw");
    opt_in(&fx);
    let body = "Run `ls` in C:\\temp\\new and $HOME.\nIt's \"fine\".\n\tindented\n";
    let out = door_with(
        &fx,
        &[
            "call",
            "doc",
            &json!({"action": "update", "id": id, "patch": {}}).to_string(),
            "--text",
            "/patch/body",
            "-",
        ],
        body.as_bytes(),
    );
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let on_disk = project_file(&fx, "docs/raw.md");
    assert_eq!(
        body_of(&on_disk),
        body,
        "the body is on disk exactly as read: {on_disk:?}"
    );
}

// mutation: apply only the first `--text`, or fill both pointers from the first source.
#[test]
fn two_body_edits_from_two_files_land_in_one_call() {
    let fx = fixture(5);
    opt_in(&fx);
    let created = door(
        &fx,
        &json!({"action": "create", "kind": "spec", "title": "Two", "rel_path": "docs/two.md",
                "body": "## A\n\nold a\n\n## B\n\nold b\n"}),
    );
    assert_eq!(created.status.code(), Some(0), "{}", printed(&created));
    let id = named(&printed(&created));
    opt_in(&fx);
    let sources = tempfile::tempdir().unwrap();
    let (a, b) = (sources.path().join("a.md"), sources.path().join("b.md"));
    std::fs::write(&a, "new a with C:\\temp\n").unwrap();
    std::fs::write(&b, "new b\twith a tab\n").unwrap();
    let input = json!({"action": "update", "id": id, "patch": {"body_edits": [
        {"heading": "## A", "action": "replace"},
        {"heading": "## B", "action": "replace"}]}})
    .to_string();
    let out = door_with(
        &fx,
        &[
            "call",
            "doc",
            &input,
            "--text",
            "/patch/body_edits/0/content",
            a.to_str().unwrap(),
            "--text",
            "/patch/body_edits/1/content",
            b.to_str().unwrap(),
        ],
        b"",
    );
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let on_disk = project_file(&fx, "docs/two.md");
    assert!(on_disk.contains("new a with C:\\temp\n"), "{on_disk:?}");
    assert!(on_disk.contains("new b\twith a tab\n"), "{on_disk:?}");
    assert!(
        !on_disk.contains("old a") && !on_disk.contains("old b"),
        "{on_disk:?}"
    );
}

/// A `create` input whose body holds the two characters `\` `t`: JSON that decodes to a TAB.
const MIS_ESCAPED: &str =
    r#"{"action":"create","kind":"spec","title":"T","rel_path":"docs/e.md","body":"C:\temp"}"#;

// mutation: skip the guard, or build the refusal without the pointer or the escape name.
#[test]
fn a_mis_escaped_backslash_is_refused_and_names_the_field() {
    let fx = fixture(5);
    let out = door_with(&fx, &["call", "doc", "-"], MIS_ESCAPED.as_bytes());
    assert_eq!(out.status.code(), Some(1), "{}", printed(&out));
    let v = printed(&out);
    let error = v["error"].as_str().unwrap();
    assert!(error.contains("`/body`"), "the field is named: {v}");
    assert!(error.contains("\\t"), "the escape is named: {v}");
    let hint = v["hint"].as_str().unwrap();
    assert!(
        hint.lines().next().unwrap().contains("--text body -"),
        "the first hint line shows the form: {v}"
    );
    assert!(
        !fx.project.path().join("docs/e.md").exists(),
        "a refused call writes nothing"
    );
}

// mutation: ignore `--encoded` in `call_tool`.
#[test]
fn encoded_input_passes_a_real_tab() {
    let fx = fixture(5);
    opt_in(&fx);
    let out = door_with(
        &fx,
        &["call", "doc", "-", "--encoded"],
        MIS_ESCAPED.as_bytes(),
    );
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    assert!(project_file(&fx, "docs/e.md").contains("C:\temp"));
}

// The refusal comes before the input is parsed: stdin holds text that is not JSON, so a door that
// parsed it first would answer "not valid JSON" instead.
#[test]
fn text_on_stdin_while_the_input_is_stdin_is_refused_before_reading() {
    let fx = fixture(5);
    let out = door_with(
        &fx,
        &["call", "doc", "-", "--text", "body", "-"],
        b"{not json",
    );
    assert_eq!(out.status.code(), Some(1), "{}", printed(&out));
    let error = printed(&out)["error"].as_str().unwrap().to_owned();
    assert!(error.contains("both read stdin"), "{error}");
    assert!(error.contains("--text body -"), "{error}");
    assert!(
        !error.contains("not valid JSON"),
        "the refusal came before the input was read: {error}"
    );
}

// mutation: apply `--text` after `normalize_params`, or let `normalize_params` drop one of the two
// keys in silence.
#[test]
fn an_alias_key_from_text_reaches_its_field() {
    let fx = fixture(5);
    let by_text = door_with(
        &fx,
        &[
            "call",
            "doc",
            r#"{"action":"find"}"#,
            "--text",
            "query",
            "-",
        ],
        b"zzz",
    );
    let by_semantic = door(&fx, &json!({"action": "find", "semantic": "zzz"}));
    assert_eq!(
        by_text.status.code(),
        by_semantic.status.code(),
        "text: {} / semantic: {}",
        printed(&by_text),
        printed(&by_semantic)
    );
    assert_eq!(printed(&by_text), printed(&by_semantic));

    let both = door_with(
        &fx,
        &[
            "call",
            "doc",
            r#"{"action":"find","semantic":"a"}"#,
            "--text",
            "query",
            "-",
        ],
        b"b",
    );
    assert_eq!(both.status.code(), Some(1), "{}", printed(&both));
    let error = printed(&both)["error"].as_str().unwrap().to_owned();
    assert!(
        error.contains("`query`") && error.contains("`semantic`"),
        "both keys are named: {error}"
    );
}

// mutation: refuse an empty source as "no text", or skip the apply for it.
#[test]
fn an_empty_stdin_gives_an_empty_field() {
    let fx = fixture(5);
    opt_in(&fx);
    with_usage_db(&fx);
    let out = door_with(
        &fx,
        &[
            "call",
            "doc",
            &json!({"action": "create", "kind": "spec", "title": "E",
                    "rel_path": "docs/empty.md"})
            .to_string(),
            "--text",
            "body",
            "-",
        ],
        b"",
    );
    // An empty body is a body: the tool's own answer, not a door refusal naming `--text`.
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    assert!(fx.project.path().join("docs/empty.md").is_file());
    let rows = usage_rows(&fx);
    let recorded: Value = serde_json::from_str(&rows[0].3).unwrap();
    assert_eq!(
        recorded["body"], "",
        "the tool saw an empty `body`: {rows:?}"
    );
    assert_eq!(recorded["_door"]["text"], json!(["/body"]), "{rows:?}");
}

// mutation: look at the sources only as they are read (the second would be read and then refused),
// or compare the raw field text instead of the normalized pointer.
#[test]
fn a_field_given_twice_is_refused_naming_both_sources_before_any_is_read() {
    let fx = fixture(5);
    for (first, second) in [("body", "body"), ("body", "/body")] {
        let out = door_with(
            &fx,
            &[
                "call",
                "doc",
                r#"{"action":"find"}"#,
                "--text",
                first,
                "/no/such/first.md",
                "--text",
                second,
                "/no/such/second.md",
            ],
            b"",
        );
        assert_eq!(out.status.code(), Some(1), "{}", printed(&out));
        let error = printed(&out)["error"].as_str().unwrap().to_owned();
        assert!(
            error.contains("/no/such/first.md") && error.contains("/no/such/second.md"),
            "{first} {second}: both sources are named: {error}"
        );
        assert!(
            !error.contains("cannot read"),
            "{first} {second}: refused before reading: {error}"
        );
    }
}

// mutation: leave a refusal out of the `record_call` path.
#[test]
fn input_stage_failures_leave_a_usage_row() {
    let fx = fixture(5);
    with_usage_db(&fx);
    let sources = tempfile::tempdir().unwrap();
    let missing = sources.path().join("absent.md");
    let missing = missing.to_str().unwrap();
    let cases: Vec<(&str, Vec<&str>, &[u8])> = vec![
        ("parse", vec!["call", "doc", "{not json"], b""),
        ("guard", vec!["call", "doc", "-"], MIS_ESCAPED.as_bytes()),
        (
            "pointer miss",
            vec![
                "call",
                "doc",
                r#"{"action":"find"}"#,
                "--text",
                "/nope/x",
                "-",
            ],
            b"t",
        ),
        (
            "source read",
            vec![
                "call",
                "doc",
                r#"{"action":"find"}"#,
                "--text",
                "q",
                missing,
            ],
            b"",
        ),
        (
            "duplicate",
            vec![
                "call",
                "doc",
                r#"{"action":"find"}"#,
                "--text",
                "q",
                missing,
                "--text",
                "/q",
                missing,
            ],
            b"",
        ),
        (
            "alias collision",
            vec![
                "call",
                "doc",
                r#"{"action":"find","semantic":"a"}"#,
                "--text",
                "query",
                "-",
            ],
            b"b",
        ),
    ];
    for (n, (name, args, stdin)) in cases.iter().enumerate() {
        let out = door_with(&fx, args, stdin);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", printed(&out));
        let rows = usage_rows(&fx);
        assert_eq!(rows.len(), n + 1, "{name}: one more row: {rows:?}");
        let (tool, outcome, _, input_json) = rows.last().unwrap();
        assert_eq!(tool, "call:doc", "{name}");
        assert_ne!(outcome, "success", "{name}: {rows:?}");
        if *name == "parse" {
            let v: Value = serde_json::from_str(input_json).unwrap();
            assert_eq!(
                v,
                json!({"_door": {"unparsed": "{not json"}}),
                "{name}: {input_json}"
            );
        }
    }
}

// mutation: record the input before `--text` is applied, or leave `_door` out.
#[test]
fn a_text_call_records_its_fields_and_encoded() {
    let fx = fixture(5);
    opt_in(&fx);
    with_usage_db(&fx);
    let out = door_with(
        &fx,
        &[
            "call",
            "doc",
            &json!({"action": "create", "kind": "spec", "title": "Rec",
                    "rel_path": "docs/rec.md"})
            .to_string(),
            "--text",
            "body",
            "-",
        ],
        b"recorded body\n",
    );
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let out = door_with(
        &fx,
        &["call", "doc", r#"{"action":"find"}"#, "--encoded"],
        b"",
    );
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let out = door(&fx, &json!({"action": "find"}));
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));

    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 3, "{rows:?}");
    let recorded: Vec<Value> = rows
        .iter()
        .map(|r| serde_json::from_str(&r.3).unwrap())
        .collect();
    assert_eq!(
        recorded[0]["_door"],
        json!({"text": ["/body"], "encoded": false}),
        "{}",
        rows[0].3
    );
    assert_eq!(
        recorded[0]["body"], "recorded body\n",
        "the effective input"
    );
    assert_eq!(
        recorded[1]["_door"],
        json!({"text": [], "encoded": true}),
        "{}",
        rows[1].3
    );
    assert!(
        recorded[2].get("_door").is_none(),
        "a plain call records no `_door`: {}",
        rows[2].3
    );
}

// mutation: record `filled` (the pointers reached so far) instead of the requested ones, or leave
// `_door` out of a refusal's row.
#[test]
fn a_refused_text_call_records_the_requested_pointers() {
    let fx = fixture(5);
    with_usage_db(&fx);
    let sources = tempfile::tempdir().unwrap();
    let source = sources.path().join("t.md");
    std::fs::write(&source, "t").unwrap();
    let source = source.to_str().unwrap();
    let missing = sources.path().join("absent.md");
    let missing = missing.to_str().unwrap();
    // (name, args, stdin, the `_door` its row holds)
    let cases: Vec<(&str, Vec<&str>, &[u8], Value)> = vec![
        (
            "guard",
            vec!["call", "doc", "-", "--text", "q", source],
            MIS_ESCAPED.as_bytes(),
            json!({"text": ["/q"], "encoded": false}),
        ),
        (
            "pointer miss",
            vec![
                "call",
                "doc",
                r#"{"action":"find"}"#,
                "--text",
                "/nope/x",
                "-",
            ],
            b"t",
            json!({"text": ["/nope/x"], "encoded": false}),
        ),
        (
            "source read",
            vec![
                "call",
                "doc",
                r#"{"action":"find"}"#,
                "--text",
                "q",
                missing,
            ],
            b"",
            json!({"text": ["/q"], "encoded": false}),
        ),
        (
            "duplicate",
            vec![
                "call",
                "doc",
                r#"{"action":"find"}"#,
                "--text",
                "q",
                missing,
                "--text",
                "/q",
                missing,
            ],
            b"",
            json!({"text": ["/q", "/q"], "encoded": false}),
        ),
        (
            "alias collision",
            vec![
                "call",
                "doc",
                r#"{"action":"find","semantic":"a"}"#,
                "--text",
                "query",
                "-",
            ],
            b"b",
            json!({"text": ["/query"], "encoded": false}),
        ),
        (
            "invalid field",
            vec!["call", "doc", r#"{"action":"find"}"#, "--text", "a~", "-"],
            b"b",
            json!({"text": ["a~"], "encoded": false}),
        ),
    ];
    for (n, (name, args, stdin, door_key)) in cases.iter().enumerate() {
        let out = door_with(&fx, args, stdin);
        assert_eq!(out.status.code(), Some(1), "{name}: {}", printed(&out));
        let rows = usage_rows(&fx);
        assert_eq!(rows.len(), n + 1, "{name}: {rows:?}");
        let recorded: Value = serde_json::from_str(&rows.last().unwrap().3).unwrap();
        assert_eq!(recorded["_door"], *door_key, "{name}: {rows:?}");
    }
}

// mutation: leave `parse_error_hint` out of the parse failure.
#[test]
fn invalid_json_at_a_backslash_carries_the_text_hint() {
    let fx = fixture(5);
    let out = door_raw(&fx, r#"{"action":"find","q":"C:\Users"}"#);
    assert_eq!(out.status.code(), Some(1), "{}", printed(&out));
    let v = printed(&out);
    assert!(
        v["error"].as_str().unwrap().contains("not valid JSON"),
        "{v}"
    );
    assert!(v["hint"].as_str().unwrap().contains("--text"), "{v}");
}
// ---- the short form: `codescout doc get|find|create|update` run through the door's recorded path ----

/// `codescout doc <verb args> --project <fixture project>`, stdin from `stdin`.
fn short(fx: &Fixture, args: &[&str], stdin: &[u8]) -> Output {
    let mut all = vec!["doc"];
    all.extend_from_slice(args);
    door_with(fx, &all, stdin)
}

/// The `_door` object of the recorded input of row `n` (oldest first).
fn recorded_door(rows: &[(String, String, Option<String>, String)], n: usize) -> Value {
    let recorded: Value = serde_json::from_str(&rows[n].3).unwrap();
    recorded["_door"].clone()
}

// mutation: make `run_get` call `get::call` below the door again (no row, no guide).
// mutation: make `short_form_json` ignore a pipe (table when `--json` is absent): the `get`
// answer has a table shape, so it would print a table here and the parse in `printed` fails.
#[test]
fn short_form_get_equals_the_door_answer() {
    let fx = fixture(5);
    opt_in(&fx);
    let id = create_spec(&fx, "docs/g.md", "G");
    let short_out = short(&fx, &["get", &id, "--full"], b"");
    assert_eq!(
        short_out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&short_out.stderr)
    );
    let door_out = door(&fx, &json!({"action": "get", "id": id, "full": true}));
    // Stdout is a pipe here, so the short form printed JSON without `--json`.
    assert_eq!(printed(&short_out), printed(&door_out));
}

// Pins that the `find` verb prints the door's answer. It does NOT pin the pipe-means-JSON rule:
// a find answer carries `index.total`, not a top-level `total`, so `infer_shape` never returns
// `FindResult` and `write_value` falls back to JSON either way. That the verb goes through the
// recorded path is pinned by `short_form_rows_name_their_form`, the pipe rule by
// `short_form_get_equals_the_door_answer` and the unit test `short_form_json_table`.
#[test]
fn short_form_find_equals_the_door_answer() {
    let fx = fixture(5);
    opt_in(&fx);
    create_spec(&fx, "docs/f.md", "F");
    let short_out = short(&fx, &["find", "--kind", "spec"], b"");
    assert_eq!(
        short_out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&short_out.stderr)
    );
    let door_out = door(
        &fx,
        &json!({"action": "find", "filter": {"kind": {"eq": "spec"}}, "scope": "project",
                "include_archived": false, "limit": 50, "offset": 0}),
    );
    let (a, b) = (printed(&short_out), printed(&door_out));
    assert!(a["items"].as_array().is_some_and(|i| i.len() == 1), "{a}");
    assert_eq!(a, b);
}

// Review Focus 1.
// mutation: trim or re-encode the body in `build_create_tool_args`, or in the door path.
#[test]
fn short_form_body_from_stdin_keeps_the_bytes() {
    let fx = fixture(5);
    opt_in(&fx);
    let first = "a `b` $c\r\nend";
    let second = "x `y` $z\r\nlast";
    let out = short(
        &fx,
        &[
            "create",
            "--kind",
            "spec",
            "--title",
            "t",
            "--rel-path",
            "docs/b.md",
            "--body",
            "-",
        ],
        first.as_bytes(),
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let id = named(&printed(&out));
    opt_in(&fx);
    let read = || {
        let got = door(&fx, &json!({"action": "get", "id": id, "full": true}));
        printed(&got)["body"].as_str().unwrap().to_owned()
    };
    assert_eq!(read(), format!("{first}\n"));
    let out = short(&fx, &["update", &id, "--body", "-"], second.as_bytes());
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(read(), format!("{second}\n"));
}

// mutation: leave `via` out of the verbs' call to `run_recorded`, or pass `Some` text/encoded.
#[test]
fn short_form_rows_name_their_form() {
    let fx = fixture(5);
    opt_in(&fx);
    with_usage_db(&fx);
    let out = short(
        &fx,
        &[
            "create",
            "--kind",
            "spec",
            "--title",
            "t",
            "--rel-path",
            "docs/r.md",
            "--body",
            "-",
        ],
        b"body",
    );
    assert_eq!(out.status.code(), Some(0), "{}", printed(&out));
    let id = named(&printed(&out));
    opt_in(&fx);
    for args in [
        vec!["get", id.as_str()],
        vec!["find", "--kind", "spec"],
        vec!["update", id.as_str(), "--title", "t2"],
    ] {
        let out = short(&fx, &args, b"");
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 4, "{rows:?}");
    for (n, (name, outcome, _, _)) in rows.iter().enumerate() {
        assert_eq!(name, "call:doc", "{rows:?}");
        assert_eq!(outcome, "success", "{rows:?}");
        assert_eq!(
            recorded_door(&rows, n),
            json!({"text": [], "encoded": false, "via": "doc-verb"}),
            "row {n}: {rows:?}"
        );
    }
    let actions: Vec<String> = rows
        .iter()
        .map(|r| {
            let v: Value = serde_json::from_str(&r.3).unwrap();
            v["action"].as_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(actions, ["create", "get", "find", "update"]);
}

// Review Focus 2.
// mutation: record into the cwd's project instead of the one the context resolved.
#[test]
fn short_form_row_lands_in_the_named_project() {
    let fx = fixture(5);
    opt_in(&fx);
    with_usage_db(&fx);
    let elsewhere = tempfile::tempdir().unwrap();
    let dir = fx.project.path().to_str().unwrap().to_owned();
    let out = codescout(&fx, &["doc", "find", "--kind", "spec", "--project", &dir])
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "call:doc");
    assert!(
        !elsewhere.path().join(".codescout").exists(),
        "the cwd took no state"
    );
}

// Review Focus 3.
// mutation: print the failure body on stdout, or skip the row for an `Err`.
#[test]
fn short_form_failure_leaves_a_failed_row() {
    let fx = fixture(5);
    with_usage_db(&fx);
    let out = short(&fx, &["get", "nosuchid"], b"");
    assert_ne!(out.status.code(), Some(0));
    assert!(
        out.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(!out.stderr.is_empty(), "the error is on stderr");
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "call:doc");
    assert_ne!(rows[0].1, "success", "{rows:?}");
}
// mutation: print the key refusal on stdout, or skip the row for an `Err` of the key resolution.
#[test]
fn short_form_get_with_a_non_hex_missing_id_is_refused_as_a_key() {
    let fx = fixture(5);
    opt_in(&fx);
    with_usage_db(&fx);
    let out = short(&fx, &["get", "definitely-not-a-real-id"], b"");
    assert_ne!(out.status.code(), Some(0));
    assert!(
        out.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("has the key `definitely-not-a-real-id`"),
        "the key refusal: {stderr}"
    );
    assert!(
        stderr.contains("doc(action=\"find\") lists the keys"),
        "names where the keys are listed: {stderr}"
    );
    let rows = usage_rows(&fx);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "call:doc");
    assert_ne!(rows[0].1, "success", "{rows:?}");
    assert_eq!(recorded_door(&rows, 0)["via"], "doc-verb", "{rows:?}");
}

// Review Focus 4.
// mutation: skip `attach_door_guide` for the verbs, or write no ledger.
#[test]
fn short_form_first_call_carries_the_guide() {
    let fx = fixture(5);
    opt_in(&fx);
    let id = create_spec(&fx, "docs/guide.md", "Guide");
    let dir = fx.project.path().to_str().unwrap().to_owned();
    let call = || {
        let out = codescout(&fx, &["doc", "get", &id, "--project", &dir])
            .env("CLAUDE_CODE_SESSION_ID", "s1")
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        printed(&out)
    };
    let first = call();
    assert!(
        first["_guide"]
            .as_str()
            .is_some_and(|g| !g.trim().is_empty()),
        "the first call carries a guide: {first}"
    );
    assert!(
        first.get("id").is_some() || first.get("key").is_some(),
        "the answer is still there"
    );
    let second = call();
    assert!(
        second.get("_guide").is_none(),
        "the second does not: {second}"
    );
}
