//! Integration smoke tests for `codescout doc <verb>` CLI subcommands.
//!
//! Each test isolates state via tempdir + env overrides so they can run in
//! parallel without stepping on each other.

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

/// The path every test in this file executes: a **hardlink** to the built binary, taken
/// once, which pins the INODE so no peer can swap it mid-suite.
///
/// [`Command::cargo_bin`] resolves `target/debug/codescout` at RUN time and `target/` is
/// shared by every session in this checkout, so the file at that path can be replaced
/// between this lane's build and this lane's execution. Two measurements, 2026-09-14:
///
/// * Cargo holds `target/debug/.cargo-lock` through the BUILD phase (holder pid observed on
///   four consecutive samples) and **releases it before running tests** (no holder, sampled
///   with three `cli_doc` processes alive). So a peer's `--no-default-features` build lands
///   inside this window **however either session orders its lanes** — which is why the
///   gate's ordering rule cannot close it and no amount of compliance by anyone helps.
/// * Cargo replaces the binary by **rename**, not by writing in place: inode `196951675` →
///   `197002269` across one rebuild. **That is what makes a hardlink a fix rather than a
///   gesture** — the rename swaps the directory entry, and this link keeps the original
///   inode alive and unmodified for the life of the suite.
///
/// Both were measured under `cargo test`. The gate now runs `cargo nextest run`, which builds
/// through cargo and then runs the test binaries itself; that was not re-measured here.
///
/// Without this, the outage is 13 of 15 tests failing on `unrecognized subcommand 'doc'`,
/// reading as a feature-gating regression in whatever the reader just committed. The one
/// test that looks like it would catch it — [`the_old_artifact_subcommand_is_gone`] — keeps
/// PASSING, because its absence assertion is monotone under losing the whole verb set
/// rather than just the old verb.
///
/// The `doc`-advertised check runs **once**, here, and that is only correct BECAUSE of the
/// pin: an unpinned path would need re-checking before every invocation and would still
/// leave a window between the check and the exec. Pinning is what collapses a recurring race
/// into a single precondition.
///
/// Stale pins are swept by AGE rather than by pid, which needs no `/proc` and so behaves the
/// same on the Windows lane. A pin is one directory entry, but it holds a ~200 MB inode
/// alive, so leaking them is not free.
///
/// `cluster/transient-shared-state-lies-to-readers` —
/// `docs/issues/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md`
fn pinned_binary() -> &'static std::path::Path {
    static PIN: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    PIN.get_or_init(|| {
        let src = assert_cmd::cargo::cargo_bin("codescout");
        let dir = src
            .parent()
            .expect("built binary has a parent dir")
            .to_path_buf();

        // Sweep pins older than 6h. Best-effort throughout: a failure to tidy must never
        // fail a test run.
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(6 * 3600);
            for e in entries.flatten() {
                let name = e.file_name();
                let Some(name) = name.to_str() else { continue };
                if !name.starts_with(".cli_doc-pin-") {
                    continue;
                }
                if e.metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|m| m < cutoff)
                {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }

        // Link into the binary's OWN directory, so the link is guaranteed to be on the same
        // filesystem. A tempdir is not: `/tmp` is tmpfs here and `link()` would fail EXDEV.
        let pin = dir.join(format!(".cli_doc-pin-{}", std::process::id()));
        let _ = std::fs::remove_file(&pin);
        if std::fs::hard_link(&src, &pin).is_err() {
            // Cross-device, or a filesystem without links: copy instead. Costs ~200 MB once
            // and pins the bytes just as well; only the mechanism differs.
            std::fs::copy(&src, &pin).expect("cannot pin the codescout binary for this run");
        }

        let out = std::process::Command::new(&pin)
            .args(["doc", "--help"])
            .output()
            .expect("the pinned codescout binary must be runnable");
        assert!(
            out.status.success(),
            "the binary at {src:?} cannot run `doc --help`. It may not be a build of this tree: \
              `target/` is shared across every session in this checkout, and cargo releases its \
              build lock before running tests, so a peer's build can replace the binary between \
              this lane's build and this pin.\n\
              REPAIR, which you can perform alone and which is also the cheapest discriminator: \
              re-run `cargo nextest run --test cli_doc`. The window is minutes. If it reds a second \
              time with this message, the binary on disk is broken or stale: rebuild it \
              with `cargo nextest run --workspace`.\n\
             binary stderr: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
        pin
    })
}

fn run_cmd(tmp: &TempDir) -> Command {
    let mut cmd = Command::new(pinned_binary());
    let db = tmp.path().join("cat.db");
    let ws = tmp.path().join("workspace.toml");
    std::fs::write(&ws, "").ok();
    cmd.env("LIBRARIAN_DB", &db);
    cmd.env("LIBRARIAN_WORKSPACE", &ws);
    cmd.env_remove("LIBRARIAN_EMBED_MODEL");
    // Since LibrarianEnv::from_env falls back to the shared CODESCOUT_EMBEDDING_*
    // family (2026-09-18, Task 6 of the embedding-config-consolidation plan), a
    // no-embedder assertion needs that whole family cleared too — not just
    // LIBRARIAN_EMBED_MODEL — or a machine whose shell has CODESCOUT_EMBEDDING_MODEL
    // (or a deprecated alias) exported ambiently would silently satisfy the
    // fallback and this test would pass or fail depending on who runs it.
    // `env_remove` only strips the name from THIS child's inherited environment;
    // it says nothing about the parent shell, which is exactly the part that
    // varies machine to machine.
    for name in codescout::config::embedding_env::all_names() {
        cmd.env_remove(name);
    }
    cmd.env_remove("LIBRARIAN_EMBED_URL");
    cmd.env_remove("LIBRARIAN_EMBED_API_KEY");
    // The rollback switch, exported in a shell, would send the derived-write tests down the old
    // arm, so they would stop testing what they name (as `tests/cli_box.rs` removes it).
    cmd.env_remove("CODESCOUT_DERIVED_WRITES");
    // Hermeticity: block the startup dotenv (main.rs `load_startup_env`) from
    // re-supplying LIBRARIAN_EMBED_MODEL out of the machine's global
    // ~/.config/codescout/.env. dotenvy does not override already-set vars but
    // WILL set a var we just removed, which would defeat the env_remove above
    // and make no-embedder assertions env-dependent. Point CODESCOUT_ENV_FILE
    // at a path that does not exist so load_startup_env is a no-op.
    cmd.env("CODESCOUT_ENV_FILE", tmp.path().join("no-startup.env"));
    // Regression guard: pin an unreachable Qdrant so the Qdrant-down path runs
    // on EVERY machine. qdrant-client's compatibility probe `println!`s onto
    // stdout when it cannot reach a server, prepending prose to the `--json`
    // envelopes these tests parse; with a live Qdrant on the default port the
    // probe succeeds silently, so the bug is invisible anywhere the stack is
    // running and only surfaces in CI. Do NOT make this hermetic by forcing
    // CODESCOUT_ARTIFACT_BACKEND=sqlite-vec instead — that skips the Qdrant path
    // entirely and could never catch the bug again.
    // docs/issues/archive/2026-08-08-qdrant-compat-check-printlns-to-stdout.md
    cmd.env("CODESCOUT_QDRANT_URL", "http://127.0.0.1:1");
    // The `get`, `find`, `create` and `update` verbs run through the door's recorded path
    // (`cli::call::run_recorded`): they write a `call:doc` usage row into the resolved
    // project's `usage.db` (only when one exists there) and, with a session id, serve the guide
    // from a ledger under `XDG_STATE_HOME`. So the child runs in a private state directory,
    // outside the developer's session, and, unless a test names its own `current_dir`, in the
    // scratch directory instead of the package root (which resolves to the real checkout's
    // database). `tests/cli_write_lock.rs` and `tests/cli_call.rs` do the same.
    //
    // The CLI also reads the derived index of the repository it runs in (E4c1-R7): a process
    // left in the cargo test's cwd would build and write `<this checkout>/.codescout/derived.db`,
    // and three of them at once lock each other out. The scratch directory is a plain tempdir,
    // no repository, so the old catalog is read.
    cmd.env_remove("CLAUDE_CODE_SESSION_ID");
    cmd.env_remove("CODESCOUT_SESSION_ID");
    cmd.env("XDG_STATE_HOME", tmp.path().join("state"));
    cmd.current_dir(tmp.path());
    cmd
}

#[test]
fn doc_find_on_empty_catalog_returns_empty_items_json() {
    let tmp = TempDir::new().unwrap();
    let assert = run_cmd(&tmp)
        .args(["doc", "find", "--json"])
        .assert()
        .success();
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    // The exact key set depends on the tool; require at least an "items" array.
    assert!(
        out.contains("\"items\""),
        "expected items field; got: {out}"
    );
}

#[test]
fn doc_find_bad_filter_reports_error() {
    let tmp = TempDir::new().unwrap();
    run_cmd(&tmp)
        .args(["doc", "find", "--filter", "{not-json"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--filter is not valid JSON"));
}

#[test]
fn doc_find_semantic_without_embedder_reports_hint() {
    let tmp = TempDir::new().unwrap();
    run_cmd(&tmp)
        .args(["doc", "find", "--semantic", "anything"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("LIBRARIAN_EMBED_MODEL"));
}

#[test]
fn doc_find_semantic_falls_back_to_codescout_embedding_model() {
    // LIBRARIAN_EMBED_MODEL absent (run_cmd's default), but CODESCOUT_EMBEDDING_MODEL
    // set — the pre-check must not report "requires the embedding service", since
    // LibrarianEnv::from_env now falls back to that family (Task 6, 2026-09-18).
    // The command may still fail LATER for an unrelated reason (no reachable server
    // for this bogus model name, an empty catalog, ...) — this asserts only that the
    // PRE-CHECK'S OWN message is absent, isolating "did the fallback satisfy the
    // gate" from "did semantic search actually run end to end", which is a separate
    // concern already covered elsewhere.
    let tmp = TempDir::new().unwrap();
    let assert = run_cmd(&tmp)
        .env("CODESCOUT_EMBEDDING_MODEL", "local:AllMiniLML6V2Q")
        .args(["doc", "find", "--semantic", "anything"])
        .assert();
    let out = assert.get_output();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("requires the embedding service"),
        "the pre-check's own refusal fired even though CODESCOUT_EMBEDDING_MODEL was set: {stderr}"
    );
}

#[test]
fn doc_get_missing_id_errors_and_names_both_recovery_paths() {
    let tmp = TempDir::new().unwrap();
    // An unknown id is an ERROR, not an Ok(null). A null could not be told from an
    // artifact that exists with an empty body, so the CLI printed "no such thing"
    // and "found it, it's empty" identically — and as a SUCCESS.
    //
    // This test previously asserted `.success()` and carried a comment stating the
    // null return as the contract, so it went red when 9a71357e fixed the tool.
    // That is the CLI-side half of the same fix, not a separate regression.
    // `doc get <id>`: a 16-hex id that no row holds. (A key-shaped text such as
    // `definitely-not-a-real-id` is now resolved as a key by the dispatcher and refused with the
    // key resolver's text; the unknown-id text below is the one a 16-hex id reaches.)
    let assert = run_cmd(&tmp)
        .args(["doc", "get", "0123456789abcdef", "--json"])
        .assert()
        .failure();
    let err = String::from_utf8(assert.get_output().stderr.clone()).unwrap();
    assert!(
        err.contains("0123456789abcdef"),
        "the error must name the id it could not resolve; got: {err}"
    );
    // Both branches, deliberately. A re-keyed id and a never-indexed one need
    // opposite repairs, and the caller cannot choose without being told both
    // exist — a single-branch hint sends every reader to `reindex`, which does
    // not help the far more common case of an id changed by an archive move.
    assert!(
        err.contains("reindex"),
        "must name the never-indexed repair; got: {err}"
    );
    assert!(
        err.contains("include_archived"),
        "must name the re-keyed repair; got: {err}"
    );
}

#[test]
fn doc_graph_missing_id_runs() {
    let tmp = TempDir::new().unwrap();
    // Tool emits a graph with a single seed node and no edges for an unknown id —
    // it doesn't error. Smoke confirms clap + dispatch + JSON shape.
    let assert = run_cmd(&tmp)
        .args(["doc", "graph", "0123456789abcdef", "--json"])
        .assert()
        .success();
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(
        out.contains("\"nodes\"") && out.contains("\"edges\""),
        "expected nodes/edges fields; got: {out}"
    );
}

#[test]
fn doc_state_at_requires_commit_or_timestamp() {
    let tmp = TempDir::new().unwrap();
    run_cmd(&tmp)
        .args(["doc", "state-at", "x", "--json"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--commit").or(predicate::str::contains("--timestamp")));
}

/// Clap's own error text for a subcommand this collapse removed. Verified
/// live 2026-09-02 by running the built binary rather than trusting the
/// snippet in the plan/brief — `codescout artifact find --json` prints:
///   error: unrecognized subcommand 'artifact'
/// on this clap version. Paired with a positive test (below and throughout
/// this file) that the replacement wiring works — an absence assertion alone
/// is monotone under removal of the WHOLE binary, not just the old verb.
#[test]
fn the_old_artifact_subcommand_is_gone() {
    let tmp = TempDir::new().unwrap();
    run_cmd(&tmp)
        .args(["artifact", "find", "--json"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unrecognized subcommand"));
}

/// Parse the name of the new document out of a `doc create` JSON envelope: its `id` (the old
/// catalog's create result carries one), else its `key` (a derived write result names the document
/// by key where a key can address it, E4c-2). The tool returns
/// `{"id":"...","abs_path":"...","tracker_hint":...?}` — adjust this helper if the envelope shape
/// changes.
fn extract_created_id(stdout: &str) -> String {
    let parsed: serde_json::Value = serde_json::from_str(stdout)
        .unwrap_or_else(|e| panic!("create stdout is not JSON: {stdout}\nerror: {e}"));
    reference(&parsed)
        .as_str()
        .map(|s| s.to_string())
        .unwrap_or_else(|| panic!("create envelope has no 'id' or 'key' field: {parsed}"))
}

#[test]
fn doc_create_then_get_round_trip() {
    let tmp = TempDir::new().unwrap();
    let work = tmp.path().join("project");
    std::fs::create_dir_all(work.join("docs")).unwrap();

    let create = run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "create",
            "--kind",
            "spec",
            "--title",
            "Test Spec",
            "--rel-path",
            "docs/test-spec.md",
            "--body",
            "round-trip body",
            "--json",
        ])
        .assert()
        .success();
    let create_out = String::from_utf8(create.get_output().stdout.clone()).unwrap();
    let id = extract_created_id(&create_out);

    run_cmd(&tmp)
        .current_dir(&work)
        .args(["doc", "get", &id, "--json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Test Spec"));
}

#[test]
fn doc_update_status_archived_then_find_excludes() {
    let tmp = TempDir::new().unwrap();
    let work = tmp.path().join("project");
    std::fs::create_dir_all(work.join("docs")).unwrap();

    let create = run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "create",
            "--kind",
            "spec",
            "--title",
            "Soon Archived",
            "--rel-path",
            "docs/soon-archived.md",
            "--body",
            "to be archived",
            "--json",
        ])
        .assert()
        .success();
    let id = extract_created_id(&String::from_utf8(create.get_output().stdout.clone()).unwrap());

    run_cmd(&tmp)
        .current_dir(&work)
        .args(["doc", "update", &id, "--status", "archived", "--json"])
        .assert()
        .success();

    let find = run_cmd(&tmp)
        .current_dir(&work)
        .args(["doc", "find", "--kind", "spec", "--json"])
        .assert()
        .success();
    let find_out = String::from_utf8(find.get_output().stdout.clone()).unwrap();
    assert!(
        !find_out.contains(&id),
        "archived artifact should not appear in default find; got: {find_out}"
    );
}

#[test]
fn doc_link_then_graph_shows_edge() {
    let tmp = TempDir::new().unwrap();
    let work = tmp.path().join("project");
    std::fs::create_dir_all(work.join("docs")).unwrap();

    let create_a = run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "create",
            "--kind",
            "spec",
            "--title",
            "A",
            "--rel-path",
            "docs/a.md",
            "--body",
            "a body",
            "--json",
        ])
        .assert()
        .success();
    let a_id =
        extract_created_id(&String::from_utf8(create_a.get_output().stdout.clone()).unwrap());

    let create_b = run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "create",
            "--kind",
            "spec",
            "--title",
            "B",
            "--rel-path",
            "docs/b.md",
            "--body",
            "b body",
            "--json",
        ])
        .assert()
        .success();
    let b_id =
        extract_created_id(&String::from_utf8(create_b.get_output().stdout.clone()).unwrap());

    run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "link",
            "--src",
            &a_id,
            "--dst",
            &b_id,
            "--rel",
            "implements",
            "--json",
        ])
        .assert()
        .success();

    let graph = run_cmd(&tmp)
        .current_dir(&work)
        .args(["doc", "graph", &a_id, "--depth", "1", "--json"])
        .assert()
        .success();
    let graph_out = String::from_utf8(graph.get_output().stdout.clone()).unwrap();
    assert!(
        graph_out.contains(&b_id),
        "graph should mention B's id; got: {graph_out}"
    );
}

// --- `doc event <verb>` --------------------------------------------------

#[test]
fn doc_event_list_empty_catalog_runs() {
    let tmp = TempDir::new().unwrap();
    // Behavior depends on the tool — accept either "error: artifact not found" or success/empty.
    // We only assert it doesn't hang and exits with some status.
    let _ = run_cmd(&tmp)
        .args(["doc", "event", "list", "--id", "x", "--json"])
        .assert();
}

/// Observable-effect test for the `doc event create` / `doc event list`
/// pair — IC-15 means a wrong internal JSON key would be silently swallowed
/// rather than rejected, so exit-status alone proves nothing about wiring.
/// This asserts the created event's payload marker round-trips through list.
#[test]
fn doc_event_create_then_list_shows_the_event() {
    let tmp = TempDir::new().unwrap();
    let work = tmp.path().join("project");
    std::fs::create_dir_all(work.join("docs")).unwrap();

    let create = run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "create",
            "--kind",
            "spec",
            "--title",
            "Event Target",
            "--rel-path",
            "docs/evt.md",
            "--body",
            "body",
            "--json",
        ])
        .assert()
        .success();
    let id = extract_created_id(&String::from_utf8(create.get_output().stdout.clone()).unwrap());

    run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "event",
            "create",
            "--id",
            &id,
            "--kind",
            "note",
            "--payload",
            r#"{"text":"cli-doc-marker"}"#,
            "--json",
        ])
        .assert()
        .success();

    let list = run_cmd(&tmp)
        .current_dir(&work)
        .args(["doc", "event", "list", "--id", &id, "--json"])
        .assert()
        .success();
    let list_out = String::from_utf8(list.get_output().stdout.clone()).unwrap();
    assert!(
        list_out.contains("cli-doc-marker"),
        "listed events must include the note just created; got: {list_out}"
    );
}

// --- `doc refresh <verb>` -------------------------------------------------

#[test]
fn doc_refresh_list_stale_empty_catalog_succeeds() {
    let tmp = TempDir::new().unwrap();
    run_cmd(&tmp)
        .args(["doc", "refresh", "list-stale", "--json"])
        .assert()
        .success();
}

/// Observable-effect test for `doc refresh gather` — confirms the CLI's
/// `{"id": ...}` input resolves the artifact rather than silently
/// gathering nothing for an unrecognized key.
#[test]
fn doc_refresh_gather_on_augmented_artifact_returns_its_prompt() {
    let tmp = TempDir::new().unwrap();
    let work = tmp.path().join("project");
    std::fs::create_dir_all(work.join("docs")).unwrap();

    let create = run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "create",
            "--kind",
            "spec",
            "--title",
            "Gather Target",
            "--rel-path",
            "docs/gather.md",
            "--body",
            "body",
            "--augment-prompt",
            "gather-marker-prompt",
            "--json",
        ])
        .assert()
        .success();
    let id = extract_created_id(&String::from_utf8(create.get_output().stdout.clone()).unwrap());

    let gather = run_cmd(&tmp)
        .current_dir(&work)
        .args(["doc", "refresh", "gather", &id, "--json"])
        .assert()
        .success();
    let gather_out = String::from_utf8(gather.get_output().stdout.clone()).unwrap();
    assert!(
        gather_out.contains("gather-marker-prompt") || gather_out.contains(&id),
        "gather output should reflect the target artifact's augmentation; got: {gather_out}"
    );
}

// --- `doc augment <id>` ---------------------------------------------------

/// Observable-effect test for `doc augment` — confirms the prompt reaches
/// the catalog by round-tripping through `doc get`, not just checking exit
/// status (which a dropped/mis-keyed field would not disturb; see IC-15).
#[test]
fn doc_augment_then_get_shows_the_prompt() {
    let tmp = TempDir::new().unwrap();
    let work = tmp.path().join("project");
    std::fs::create_dir_all(work.join("docs")).unwrap();

    let create = run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "create",
            "--kind",
            "spec",
            "--title",
            "Augment Target",
            "--rel-path",
            "docs/augment.md",
            "--body",
            "body",
            "--json",
        ])
        .assert()
        .success();
    let id = extract_created_id(&String::from_utf8(create.get_output().stdout.clone()).unwrap());

    run_cmd(&tmp)
        .current_dir(&work)
        .args([
            "doc",
            "augment",
            &id,
            "--prompt",
            "cli-doc-augment-marker",
            "--json",
        ])
        .assert()
        .success();

    let get = run_cmd(&tmp)
        .current_dir(&work)
        .args(["doc", "get", &id, "--json"])
        .assert()
        .success();
    let get_out = String::from_utf8(get.get_output().stdout.clone()).unwrap();
    assert!(
        get_out.contains("cli-doc-augment-marker"),
        "the augmentation prompt must be readable back via `doc get`; got: {get_out}"
    );
}

// --- keys and the dispatcher ---------------------------------------------
//
// `codescout doc <verb>` goes through `Artifact::call` (`via_artifact` in `src/cli/doc.rs`), so a
// document key works in every `id` field and the results carry what the dispatcher adds.

/// A throwaway repository: a `.git` directory and a project file, so the CLI resolves an active
/// project and a key has a repository to resolve in. The documents are created through the CLI.
fn keyed_project(tmp: &TempDir) -> std::path::PathBuf {
    let work = tmp.path().join("project");
    std::fs::create_dir_all(work.join(".git")).unwrap();
    std::fs::create_dir_all(work.join(".codescout")).unwrap();
    std::fs::write(
        work.join(".codescout/project.toml"),
        "[project]\nname = \"t\"\n",
    )
    .unwrap();
    work
}

/// Run `codescout doc <args> --json` in `work`; returns the finished assertion.
fn doc_in(tmp: &TempDir, work: &std::path::Path, args: &[&str]) -> assert_cmd::assert::Assert {
    run_cmd(tmp)
        .current_dir(work)
        .arg("doc")
        .args(args)
        .arg("--json")
        .assert()
}

/// Run a verb that must succeed and parse its `--json` stdout.
fn doc_json(tmp: &TempDir, work: &std::path::Path, args: &[&str]) -> serde_json::Value {
    let out = doc_in(tmp, work, args).success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    serde_json::from_str(&stdout).unwrap_or_else(|e| {
        panic!(
            "`doc {}` stdout is not JSON ({e}): {stdout}",
            args.join(" ")
        )
    })
}

/// Create a note at `rel_path` through the CLI and return its `create` result.
fn create_note(tmp: &TempDir, work: &std::path::Path, rel_path: &str) -> serde_json::Value {
    doc_json(
        tmp,
        work,
        &[
            "create",
            "--kind",
            "note",
            "--title",
            rel_path,
            "--rel-path",
            rel_path,
            "--body",
            "body",
        ],
    )
}

fn stderr_of(a: &assert_cmd::assert::Assert) -> String {
    String::from_utf8_lossy(&a.get_output().stderr).into_owned()
}

#[test]
fn doc_get_by_key_works_through_the_cli() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);
    let created = create_note(&tmp, &work, "docs/conventions.md");
    assert_eq!(created["key"], "conventions", "{created}");

    for form in ["conventions", "[[conventions]]"] {
        let got = doc_json(&tmp, &work, &["get", form]);
        assert_eq!(got["id"], created["id"], "`doc get {form}`: {got}");
    }
}

#[test]
fn doc_update_by_key_works_through_the_cli() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);
    let created = create_note(&tmp, &work, "docs/conventions.md");

    // Refused before this change: the CLI sent the key to `update::call` as if it were an id.
    let updated = doc_json(&tmp, &work, &["update", "conventions", "--status", "done"]);
    assert_eq!(updated["id"], created["id"], "{updated}");
    let got = doc_json(&tmp, &work, &["get", created["id"].as_str().unwrap()]);
    assert_eq!(got["status"], "done", "{got}");
}

#[test]
fn doc_move_link_augment_event_create_and_event_list_accept_a_key() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);
    create_note(&tmp, &work, "docs/alpha.md");
    create_note(&tmp, &work, "docs/beta.md");

    // link: both ends by key.
    doc_in(
        &tmp,
        &work,
        &[
            "link",
            "--src",
            "alpha",
            "--dst",
            "[[beta]]",
            "--rel",
            "implements",
        ],
    )
    .success();
    // augment, then gather (a read of the augmentation) by key.
    doc_in(
        &tmp,
        &work,
        &["augment", "alpha", "--prompt", "key-augment-marker"],
    )
    .success();
    let gathered = doc_json(&tmp, &work, &["refresh", "gather", "alpha"]);
    assert!(
        gathered.to_string().contains("key-augment-marker"),
        "gather by key reads the augmentation: {gathered}"
    );
    // event create, then event list, by key.
    doc_in(
        &tmp,
        &work,
        &[
            "event",
            "create",
            "--id",
            "alpha",
            "--kind",
            "note",
            "--payload",
            r#"{"text":"key-event-marker"}"#,
        ],
    )
    .success();
    let listed = doc_json(&tmp, &work, &["event", "list", "--id", "alpha"]);
    assert!(
        listed.to_string().contains("key-event-marker"),
        "event list by key shows the event: {listed}"
    );
    // move last: it changes the key.
    let moved = doc_json(
        &tmp,
        &work,
        &["move", "alpha", "--new-rel-path", "docs/gamma.md"],
    );
    assert!(moved.to_string().contains("gamma.md"), "{moved}");
    let got = doc_json(&tmp, &work, &["get", "gamma"]);
    assert!(
        got["abs_path"]
            .as_str()
            .is_some_and(|p| p.ends_with("docs/gamma.md")),
        "the moved document answers to its new key: {got}"
    );
}

/// The CLI sends the MCP shape: `event create` an `{id, event: {..}}` object and `augment` an
/// `{id, augment: {..}}` one, because `Artifact::call` validates nothing and the tools refuse
/// unknown fields. Each field of the event and of the augmentation must come back out.
#[test]
fn doc_event_create_and_augment_send_the_mcp_shape() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);
    let id = create_note(&tmp, &work, "docs/shape.md")["id"]
        .as_str()
        .unwrap()
        .to_owned();

    doc_in(
        &tmp,
        &work,
        &[
            "event",
            "create",
            "--id",
            &id,
            "--kind",
            "note",
            "--author",
            "shape-author",
            "--payload",
            r#"{"text":"shape-payload"}"#,
        ],
    )
    .success();
    let listed = doc_json(
        &tmp,
        &work,
        &["event", "list", "--id", &id, "--kinds", "note"],
    );
    let listed = listed.to_string();
    assert!(
        listed.contains("shape-payload") && listed.contains("shape-author"),
        "event fields round-trip: {listed}"
    );

    doc_in(
        &tmp,
        &work,
        &[
            "augment",
            &id,
            "--prompt",
            "shape-prompt",
            "--params",
            r#"{"shape_param":7}"#,
        ],
    )
    .success();
    let got = doc_json(&tmp, &work, &["get", &id]).to_string();
    assert!(
        got.contains("shape-prompt") && got.contains("shape_param"),
        "augment fields round-trip: {got}"
    );
}

/// Two files with one key: a key naming both is refused naming both holders, on every verb that
/// takes one, in every field the verb reads (`link` reads two); the 16-hex id of either still
/// works.
#[test]
fn a_shared_key_is_refused_by_the_cli_naming_both_holders() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);
    let a = create_note(&tmp, &work, "docs/a/notes.md");
    create_note(&tmp, &work, "docs/b/notes.md");
    let a_id = a["id"].as_str().unwrap();

    // Each case: the verb's arguments and the field the refusal must name (`id` where the verb
    // reads one document, `src_id` / `dst_id` for the two ends of a link).
    for (args, field) in [
        (vec!["get", "notes"], "id"),
        (vec!["update", "notes", "--status", "done"], "id"),
        (
            vec!["move", "notes", "--new-rel-path", "docs/c/moved.md"],
            "id",
        ),
        (vec!["refresh", "gather", "notes"], "id"),
        (vec!["event", "list", "--id", "notes"], "id"),
        (
            vec![
                "event",
                "create",
                "--id",
                "notes",
                "--kind",
                "note",
                "--payload",
                r#"{"text":"shared-key-marker"}"#,
            ],
            "id",
        ),
        (
            vec!["augment", "notes", "--prompt", "shared-key-marker"],
            "id",
        ),
        (
            vec![
                "link",
                "--src",
                "notes",
                "--dst",
                a_id,
                "--rel",
                "implements",
            ],
            "src_id",
        ),
        (
            vec![
                "link",
                "--src",
                a_id,
                "--dst",
                "notes",
                "--rel",
                "implements",
            ],
            "dst_id",
        ),
    ] {
        let out = doc_in(&tmp, &work, &args).failure();
        let err = stderr_of(&out);
        assert!(
            err.contains("docs/a/notes.md") && err.contains("docs/b/notes.md"),
            "`doc {}` must name both holders; got: {err}",
            args.join(" ")
        );
        assert!(
            err.contains(&format!("`{field}`")),
            "`doc {}` must name the field `{field}`; got: {err}",
            args.join(" ")
        );
    }
    // The id of one of them is not ambiguous.
    let got = doc_json(&tmp, &work, &["get", a_id]);
    assert_eq!(got["id"], a["id"]);
    // And nothing the refused verbs name was written: no status change, no augmentation, no event.
    assert_ne!(got["status"], "done", "{got}");
    let all =
        doc_json(&tmp, &work, &["event", "list", "--id", a_id]).to_string() + &got.to_string();
    assert!(!all.contains("shared-key-marker"), "{all}");
}

/// A key that no file holds is refused with the resolver's text, which names the scope the key was
/// looked up in ("of this repository"), on every verb and in every field that takes one. A key the
/// repository does hold still works in the same project.
#[test]
fn a_key_nobody_holds_is_refused_by_the_cli_naming_the_scope() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);
    let held = create_note(&tmp, &work, "docs/held.md");
    let held_id = held["id"].as_str().unwrap();

    for (args, field) in [
        (vec!["get", "nobody-holds-this"], "id"),
        (
            vec!["update", "nobody-holds-this", "--status", "done"],
            "id",
        ),
        (
            vec!["move", "nobody-holds-this", "--new-rel-path", "docs/m.md"],
            "id",
        ),
        (vec!["refresh", "gather", "nobody-holds-this"], "id"),
        (vec!["event", "list", "--id", "nobody-holds-this"], "id"),
        (
            vec![
                "event",
                "create",
                "--id",
                "nobody-holds-this",
                "--kind",
                "note",
                "--payload",
                r#"{"text":"x"}"#,
            ],
            "id",
        ),
        (vec!["augment", "nobody-holds-this", "--prompt", "p"], "id"),
        (
            vec![
                "link",
                "--src",
                "nobody-holds-this",
                "--dst",
                held_id,
                "--rel",
                "implements",
            ],
            "src_id",
        ),
        (
            vec![
                "link",
                "--src",
                held_id,
                "--dst",
                "[[nobody-holds-this]]",
                "--rel",
                "implements",
            ],
            "dst_id",
        ),
    ] {
        let out = doc_in(&tmp, &work, &args).failure();
        let err = stderr_of(&out);
        assert!(
            err.contains(
                "no catalogued document of this repository has the key `nobody-holds-this`"
            ),
            "`doc {}` must name the scope and the key; got: {err}",
            args.join(" ")
        );
        assert!(
            err.contains(&format!("`{field}`")),
            "`doc {}` must name the field `{field}`; got: {err}",
            args.join(" ")
        );
    }
    let got = doc_json(&tmp, &work, &["get", "held"]);
    assert_eq!(got["id"], held["id"], "{got}");
}

/// `codescout doc event list --id <not a key>`: the dispatcher's text, which names the field and what
/// it takes.
#[test]
fn input_that_is_neither_hex_nor_a_key_is_refused_with_the_resolve_text() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);
    let out = doc_in(&tmp, &work, &["event", "list", "--id", "docs/x.md"]).failure();
    let err = stderr_of(&out);
    assert!(
        err.contains("neither a document key nor a 16-hex id"),
        "got: {err}"
    );
}

/// `link` and `augment` answer a bare `ok`; the dispatcher names the path they landed on. The human
/// view prints `ok` and `--json` shows the path.
#[test]
fn doc_link_and_augment_print_ok_in_human_mode_and_json_shows_the_landed_path() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);
    create_note(&tmp, &work, "docs/alpha.md");
    create_note(&tmp, &work, "docs/beta.md");

    let human = |args: &[&str]| -> String {
        let out = run_cmd(&tmp)
            .current_dir(&work)
            .arg("doc")
            .args(args)
            .assert()
            .success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    };
    assert_eq!(
        human(&["augment", "alpha", "--prompt", "p"]),
        "ok\n",
        "augment, human mode"
    );
    assert_eq!(
        human(&[
            "link",
            "--src",
            "alpha",
            "--dst",
            "beta",
            "--rel",
            "implements"
        ]),
        "ok\n",
        "link, human mode"
    );

    let augmented = doc_json(&tmp, &work, &["augment", "beta", "--prompt", "q"]);
    assert_eq!(augmented["status"], "ok", "{augmented}");
    assert_eq!(augmented["rel_path"], "docs/beta.md", "{augmented}");
    assert!(
        augmented["abs_path"]
            .as_str()
            .is_some_and(|p| p.ends_with("docs/beta.md")),
        "{augmented}"
    );
    let linked = doc_json(
        &tmp,
        &work,
        &[
            "link", "--src", "beta", "--dst", "alpha", "--rel", "see-also",
        ],
    );
    assert_eq!(linked["rel_path"], "docs/beta.md", "{linked}");
}

/// The same document and the same call give the same keys and values through the two doors,
/// `codescout doc` and `codescout call doc`, for `get` and `find`; `create` and `update` agree on
/// their key sets (their ids and paths differ per call).
#[test]
fn doc_and_call_doc_give_the_same_key_set_and_values_for_get_and_find() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);
    let created = create_note(&tmp, &work, "docs/twin.md");
    let id = created["id"].as_str().unwrap();

    let call = |input: serde_json::Value| -> serde_json::Value {
        let out = run_cmd(&tmp)
            .current_dir(&work)
            .args(["call", "doc", &input.to_string()])
            .assert()
            .success();
        let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("call doc: {e}: {stdout}"))
    };
    let keys =
        |v: &serde_json::Value| -> Vec<String> { v.as_object().unwrap().keys().cloned().collect() };

    let via_doc = doc_json(&tmp, &work, &["get", id]);
    let via_call = call(serde_json::json!({"action": "get", "id": id}));
    assert_eq!(via_doc, via_call, "get: the two doors answer alike");

    let via_doc = doc_json(&tmp, &work, &["find", "--kind", "note"]);
    let via_call = call(serde_json::json!({
        "action": "find", "filter": {"kind": {"eq": "note"}}, "scope": "project",
        "limit": 50, "offset": 0, "include_archived": false,
    }));
    assert_eq!(via_doc, via_call, "find: the two doors answer alike");

    // create and update: the key sets.
    let via_call = call(serde_json::json!({
        "action": "create", "kind": "note", "title": "t2", "rel_path": "docs/twin2.md", "body": "b",
    }));
    assert_eq!(
        keys(&created)
            .iter()
            .collect::<std::collections::BTreeSet<_>>(),
        keys(&via_call)
            .iter()
            .collect::<std::collections::BTreeSet<_>>(),
        "create: {created} vs {via_call}"
    );
    let via_doc = doc_json(&tmp, &work, &["update", id, "--status", "done"]);
    let via_call = call(serde_json::json!({
        "action": "update", "id": id, "patch": {"status": "active"},
    }));
    assert_eq!(
        keys(&via_doc)
            .iter()
            .collect::<std::collections::BTreeSet<_>>(),
        keys(&via_call)
            .iter()
            .collect::<std::collections::BTreeSet<_>>(),
        "update: {via_doc} vs {via_call}"
    );
}

/// Argument errors and `--semantic` without an embedder keep their exact text: they are raised
/// before the dispatcher is reached.
#[test]
fn codescout_doc_flags_and_errors_are_unchanged() {
    let tmp = TempDir::new().unwrap();
    let work = keyed_project(&tmp);

    let semantic = doc_in(&tmp, &work, &["find", "--semantic", "anything"]).failure();
    let err = stderr_of(&semantic);
    assert!(
        err.contains(
            "--semantic requires the embedding service. Set LIBRARIAN_EMBED_MODEL, \
             or CODESCOUT_EMBEDDING_MODEL (the librarian now falls back to it"
        ),
        "{err}"
    );
    let depth = doc_in(&tmp, &work, &["graph", "0123456789abcdef", "--depth", "0"]).failure();
    assert!(
        stderr_of(&depth).contains("--depth must be in 1..=3 (got 0)"),
        "{}",
        stderr_of(&depth)
    );
    let state = doc_in(&tmp, &work, &["state-at", "0123456789abcdef"]).failure();
    assert!(
        stderr_of(&state)
            .contains("state-at requires exactly one of --commit <sha> or --timestamp <ms>"),
        "{}",
        stderr_of(&state)
    );
    let filter = doc_in(&tmp, &work, &["find", "--filter", "{not-json"]).failure();
    assert!(stderr_of(&filter).contains("--filter is not valid JSON: {not-json"));
    let source = doc_in(
        &tmp,
        &work,
        &[
            "event",
            "create",
            "--id",
            "0123456789abcdef",
            "--kind",
            "note",
            "--source-uri",
            "u",
        ],
    )
    .failure();
    assert!(stderr_of(&source).contains("--source-uri and --source-kind must be passed together"));
    let prompt = doc_in(&tmp, &work, &["augment", "0123456789abcdef"]).failure();
    assert!(stderr_of(&prompt)
        .contains("--prompt (or --prompt-file) is required unless --merge is passed"));
}

// --- the CLI reads the derived index (E4c1-R7) ----------------------------
//
// An opted-in repository is one whose root `.gitignore` carries the derived index's ignore line
// at `HEAD` (`derived_checkout`). The CLI then reads `<git root>/.codescout/derived.db`, building
// it on the first read, like the server. A repository that has not opted in, or has no git, reads
// the old catalog and writes no `derived.db`.

/// The ignore line a repository commits to opt in (`IGNORE_LINE` in `derived::guard`, which is
/// crate-private). If it drifts, every test below that expects the derived index fails: the
/// repository reads the old catalog and writes no `derived.db`.
const OPT_IN_LINE: &str = "/.codescout/derived.db*";

/// A committed document with the frontmatter the derived items show.
const PLAN: &str = "---\nkind: spec\nstatus: active\ntitle: Plan A\n---\n# Plan A\n\nbody\n";

/// `git` with the machine's own configuration out of the way.
fn git(dir: &std::path::Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A git repository at `<tmp>/<name>` (canonical), `files` committed in one commit, and the
/// ignore line committed too when `opted_in`.
fn repo_in(
    tmp: &TempDir,
    name: &str,
    opted_in: bool,
    files: &[(&str, &str)],
) -> std::path::PathBuf {
    let root = std::fs::canonicalize(tmp.path()).unwrap().join(name);
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet"]);
    git(&root, &["config", "core.autocrlf", "false"]);
    git(&root, &["config", "core.excludesFile", "/dev/null"]);
    let ignore = format!("{OPT_IN_LINE}\n");
    let mut all: Vec<(&str, &str)> = files.to_vec();
    if opted_in {
        all.push((".gitignore", &ignore));
    }
    // A repository must have something to commit.
    if all.is_empty() {
        all.push(("README.md", "# r\n"));
    }
    for (rel, text) in &all {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    git(&root, &["add", "-A"]);
    git(
        &root,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            "fixture",
        ],
    );
    root
}

fn opted_in_repo(tmp: &TempDir, files: &[(&str, &str)]) -> std::path::PathBuf {
    repo_in(tmp, "checkout", true, files)
}

fn derived_db(root: &std::path::Path) -> std::path::PathBuf {
    root.join(".codescout/derived.db")
}

fn items_of(v: &serde_json::Value) -> &Vec<serde_json::Value> {
    v["items"]
        .as_array()
        .unwrap_or_else(|| panic!("no items: {v}"))
}

/// The `rel_path` of every item, in page order.
fn rel_paths(v: &serde_json::Value) -> Vec<String> {
    items_of(v)
        .iter()
        .map(|i| {
            i["rel_path"]
                .as_str()
                .unwrap_or_else(|| panic!("no rel_path: {i}"))
                .to_owned()
        })
        .collect()
}

/// The two names every derived read gives a document: its `key` and its `rel_path`. A test that
/// asks "is this the same document" compares them, so it holds whether or not the output carries an
/// `id` (the derived path leaves it out where a key can address the document, E4c-2).
fn names_of(v: &serde_json::Value) -> (serde_json::Value, serde_json::Value) {
    (v["key"].clone(), v["rel_path"].clone())
}

/// What names the document an object stands for, as a follow-up call takes it: its `id` when it has
/// one, else its `key`.
fn reference(v: &serde_json::Value) -> serde_json::Value {
    match v.get("id") {
        Some(id) if id.as_str().is_some_and(|s| !s.is_empty()) => id.clone(),
        _ => v["key"].clone(),
    }
}

/// The old id of the file `rel` under `root`: the id the old catalog keys it by, which a derived
/// read shows as `id` while it shows one.
fn id_at(root: &std::path::Path, rel: &str) -> String {
    codescout::librarian::ids::artifact_id_from_abs(&root.join(rel))
}

#[test]
fn cli_get_and_find_read_the_derived_index_in_an_opted_in_repository() {
    let tmp = TempDir::new().unwrap();
    let root = opted_in_repo(&tmp, &[("docs/plan.md", PLAN)]);
    assert!(!derived_db(&root).exists(), "precondition: no index yet");

    let found = doc_json(&tmp, &root, &["find"]);
    assert_eq!(rel_paths(&found), ["docs/plan.md"], "{found}");
    assert_eq!(found["items"][0]["key"], "plan", "{found}");
    assert!(
        derived_db(&root).is_file(),
        "a derived read writes <git root>/.codescout/derived.db"
    );

    let by_key = doc_json(&tmp, &root, &["get", "plan"]);
    // The `get` head and the `find` item name one document: the same `key` and `rel_path`. These
    // are what a consumer addresses it by wherever the derived path leaves `id` out (E4c-2).
    assert_eq!(
        names_of(&by_key),
        (serde_json::json!("plan"), serde_json::json!("docs/plan.md")),
        "{by_key}"
    );
    assert_eq!(names_of(&by_key), names_of(&found["items"][0]), "{by_key}");
    let by_form = doc_json(&tmp, &root, &["get", "[[plan]]"]);
    assert_eq!(names_of(&by_form), names_of(&by_key), "{by_form}");
    // The old id, computed from the path, reaches the same document, and an output that carries
    // an `id` carries that one.
    let old_id = id_at(&root, "docs/plan.md");
    let by_id = doc_json(&tmp, &root, &["get", old_id.as_str()]);
    assert_eq!(names_of(&by_id), names_of(&by_key), "{by_id}");
    for named in [&by_key, &by_form, &found["items"][0]] {
        if let Some(id) = named.get("id") {
            assert_eq!(id, &serde_json::json!(old_id), "{named}");
        }
    }
}

#[test]
fn cli_in_a_repository_that_is_not_opted_in_reads_the_old_catalog_and_creates_no_derived_db() {
    let tmp = TempDir::new().unwrap();
    // A real git repository that never committed the ignore line, and one with no git at all.
    let plain_repo = repo_in(&tmp, "plain", false, &[("README.md", "# r\n")]);
    let no_git = keyed_project(&tmp);
    for work in [&plain_repo, &no_git] {
        let created = create_note(&tmp, work, "docs/old.md");
        let found = doc_json(&tmp, work, &["find"]);
        let item = &items_of(&found)[0];
        assert_eq!(item["id"], created["id"], "{found}");
        // The old catalog's `find` item: today's key set, no `key`, no `rel_path`.
        let keys: std::collections::BTreeSet<&str> = item
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            std::collections::BTreeSet::from([
                "abs_path",
                "id",
                "kind",
                "status",
                "title",
                "updated_at"
            ]),
            "{found}"
        );
        let got = doc_json(&tmp, work, &["get", created["id"].as_str().unwrap()]);
        assert!(
            got.get("rel_path").is_none() && got.get("key").is_none(),
            "{got}"
        );
        assert!(
            !derived_db(work).exists(),
            "{} is not opted in: no derived.db",
            work.display()
        );
    }
}

/// A CLI call from a subfolder of the repository answers for the repository: the process cwd
/// walks up to the nearest `.git` (as the server resolves a call, and as the box verbs rely on),
/// so `find` lists every document, each `rel_path` relative to the git root, and the index is the
/// repository's. `LIBRARIAN_CWD` is taken as given, so it is the explicit way to scope a call to the
/// subfolder.
#[test]
fn cli_in_a_subdirectory_answers_for_the_repository_and_librarian_cwd_scopes_it() {
    let tmp = TempDir::new().unwrap();
    let root = opted_in_repo(
        &tmp,
        &[
            ("docs/top.md", PLAN),
            ("sub/docs/inner.md", PLAN),
            ("sub-x/other.md", PLAN),
        ],
    );
    let all_three = ["docs/top.md", "sub-x/other.md", "sub/docs/inner.md"];

    let from_root = doc_json(&tmp, &root, &["find"]);
    let mut all = rel_paths(&from_root);
    all.sort();
    assert_eq!(all, all_three, "{from_root}");

    let sub = root.join("sub");
    let from_sub = doc_json(&tmp, &sub, &["find"]);
    let mut listed = rel_paths(&from_sub);
    listed.sort();
    assert_eq!(
        listed, all_three,
        "the repository, from its subfolder: {from_sub}"
    );
    // The index belongs to the repository, not to the directory the CLI ran in.
    assert!(derived_db(&root).is_file());
    assert!(!derived_db(&sub).exists());

    // `LIBRARIAN_CWD` is taken as given: the call is scoped to the subfolder, and `rel_path` is
    // still relative to the git root.
    let out = run_cmd(&tmp)
        .current_dir(&root)
        .env("LIBRARIAN_CWD", &sub)
        .args(["doc", "find", "--json"])
        .assert()
        .success();
    let scoped: serde_json::Value =
        serde_json::from_slice(&out.get_output().stdout).expect("find --json answers JSON");
    assert_eq!(rel_paths(&scoped), ["sub/docs/inner.md"], "{scoped}");
    assert_eq!(scoped["items"][0]["key"], "inner", "{scoped}");
    assert!(!derived_db(&sub).exists());
}

#[tokio::test]
async fn cli_in_a_linked_worktree_gives_the_keys_the_server_context_gives() {
    use codescout::librarian::tools::{artifact::Artifact, Tool};

    let tmp = TempDir::new().unwrap();
    let main = opted_in_repo(&tmp, &[("docs/plan.md", PLAN), ("docs/gone.md", PLAN)]);
    let wt = main.join(".worktrees/feat");
    git(
        &main,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "feat",
            wt.to_str().unwrap(),
        ],
    );
    let wt = std::fs::canonicalize(&wt).unwrap();
    // The worktree's own state: an edit and a deletion the main checkout does not have.
    std::fs::write(wt.join("docs/new.md"), PLAN).unwrap();
    std::fs::remove_file(wt.join("docs/gone.md")).unwrap();

    let cli_find = doc_json(&tmp, &wt, &["find"]);
    let cli_get = doc_json(&tmp, &wt, &["get", "plan"]);

    // The server's context, built by the shared bootstrap from this process's environment: the
    // CLI's own `LIBRARIAN_DB`, `LIBRARIAN_WORKSPACE` and cwd.
    let env = codescout::librarian::LibrarianEnv {
        workspace: Some(tmp.path().join("workspace.toml")),
        db: Some(tmp.path().join("cat.db")),
        cwd: Some(wt.clone()),
        ..Default::default()
    };
    let ctx =
        codescout::librarian::build_tool_context_with(codescout::lsp::LspManager::new_arc(), &env)
            .await
            .unwrap();
    let server_find = Artifact
        .call(&ctx, serde_json::json!({"action": "find"}))
        .await
        .unwrap();
    let server_get = Artifact
        .call(&ctx, serde_json::json!({"action": "get", "id": "plan"}))
        .await
        .unwrap();

    // What a consumer addresses a document by: its key and its repository-relative path. The
    // derived path leaves `id` out where a key can address the document (E4c-2).
    let names = |v: &serde_json::Value| -> Vec<(String, String)> {
        items_of(v)
            .iter()
            .map(|i| {
                (
                    i["key"].as_str().unwrap().to_owned(),
                    i["rel_path"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    let cli_names = names(&cli_find);
    assert_eq!(
        cli_names.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(),
        ["docs/new.md", "docs/plan.md"],
        "the worktree's own files: {cli_find}"
    );
    assert_eq!(
        cli_names,
        names(&server_find),
        "find: CLI {cli_find} vs server {server_find}"
    );
    assert_eq!(
        names_of(&cli_get),
        names_of(&server_get),
        "{cli_get} vs {server_get}"
    );
    assert_eq!(
        names_of(&cli_get),
        (serde_json::json!("plan"), serde_json::json!("docs/plan.md")),
        "{cli_get}"
    );
    // A worktree document is addressed by the main checkout's id (E4a-R8): the CLI run in the
    // main checkout names plan the same way, and the main checkout's id, computed from the path,
    // reaches it from the worktree. An output that carries an `id` carries that one.
    let main_get = doc_json(&tmp, &main, &["get", "plan"]);
    assert_eq!(
        names_of(&cli_get),
        names_of(&main_get),
        "{cli_get} vs {main_get}"
    );
    let main_id = id_at(&main, "docs/plan.md");
    let by_main_id = doc_json(&tmp, &wt, &["get", main_id.as_str()]);
    assert_eq!(names_of(&by_main_id), names_of(&cli_get), "{by_main_id}");
    for named in [&cli_get, &server_get, &main_get] {
        if let Some(id) = named.get("id") {
            assert_eq!(id, &serde_json::json!(main_id), "{named}");
        }
    }
    for (item, (_, rel)) in items_of(&cli_find).iter().zip(&cli_names) {
        if let Some(id) = item.get("id") {
            assert_eq!(id, &serde_json::json!(id_at(&main, rel)), "{rel}: {item}");
        }
    }
}

#[test]
fn cli_with_project_naming_another_repository_reads_that_repository() {
    let tmp = TempDir::new().unwrap();
    let here = repo_in(&tmp, "here", true, &[("docs/here.md", PLAN)]);
    let there = repo_in(&tmp, "there", true, &[("docs/there.md", PLAN)]);

    let found = doc_json(&tmp, &here, &["find", "--project", there.to_str().unwrap()]);
    assert_eq!(rel_paths(&found), ["docs/there.md"], "{found}");
    assert!(derived_db(&there).is_file(), "the named repository's index");
    assert!(
        !derived_db(&here).exists(),
        "the repository the CLI ran in is not read"
    );
}

/// R7: the CLI's project takes umbrellas from the global registry only. A project that declares
/// an umbrella in its own `.codescout/workspace.toml` has one in a server call (the lib test
/// `a_project_local_umbrella_is_the_servers_and_not_the_clis` pins that side) and none here, so
/// scope `umbrella` is refused. The server's umbrella is only a name: it cannot serve it either
/// (docs/issues/2026-11-20-scope-umbrella-cannot-find-an-umbrella-the-project-declares-only-in-its-own-workspace-toml.md).
#[test]
fn cli_ignores_a_project_local_umbrella_and_refuses_scope_umbrella() {
    let tmp = TempDir::new().unwrap();
    let root = opted_in_repo(&tmp, &[("docs/plan.md", PLAN)]);
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        root.join(".codescout/workspace.toml"),
        format!(
            "[[umbrella]]\nname = \"local\"\nmembers = [\"{}\"]\n",
            root.display()
        ),
    )
    .unwrap();

    let out = doc_in(&tmp, &root, &["find", "--scope", "umbrella"]).failure();
    let err = stderr_of(&out);
    assert!(
        err.contains("scope=umbrella but no umbrella declared"),
        "{err}"
    );
}

#[test]
fn cli_first_read_of_an_opted_in_repository_builds_the_index_and_logs_only_the_refresh_line() {
    // What every CLI process logs to stderr, derived read or not: the startup env-file notice (this
    // harness points `CODESCOUT_ENV_FILE` at a file that does not exist) and the project line. A
    // derived read adds one more, the reader's own `derived index refreshed` INFO line (it has
    // `refresh_ms` in it), the same line the server logs; anything else would be new.
    fn beyond_the_usual(stderr: &str) -> Vec<&str> {
        stderr
            .lines()
            .filter(|l| !l.contains("CODESCOUT_ENV_FILE set to"))
            .filter(|l| !l.contains("current project resolved"))
            .filter(|l| !(l.contains("INFO") && l.contains("derived index refreshed")))
            .collect()
    }

    let tmp = TempDir::new().unwrap();
    // The control: the old catalog's read has nothing beyond the usual, so the filter hides nothing.
    let plain_repo = repo_in(&tmp, "plain", false, &[("README.md", "# r\n")]);
    let control = doc_in(&tmp, &plain_repo, &["find"]).success();
    assert_eq!(
        beyond_the_usual(&stderr_of(&control)),
        Vec::<&str>::new(),
        "{}",
        stderr_of(&control)
    );

    let root = opted_in_repo(&tmp, &[("docs/plan.md", PLAN)]);
    for (round, verb) in [
        ["find"].as_slice(),
        ["get", "plan"].as_slice(),
        ["find"].as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let out = doc_in(&tmp, &root, verb).success();
        let stderr = stderr_of(&out);
        assert_eq!(
            beyond_the_usual(&stderr),
            Vec::<&str>::new(),
            "round {round} (`doc {}`; the first builds the index): {stderr}",
            verb.join(" ")
        );
        let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
        serde_json::from_str::<serde_json::Value>(&stdout)
            .unwrap_or_else(|e| panic!("stdout is the JSON and nothing else ({e}): {stdout}"));
    }
    assert!(derived_db(&root).is_file());
}

#[test]
fn cli_audit_doc_refs_on_an_opted_in_repository_finds_its_tracker() {
    let tmp = TempDir::new().unwrap();
    let root = opted_in_repo(&tmp, &[("docs/spec.md", "See `gone/missing.py`.\n")]);
    let audit = || -> serde_json::Value {
        let out = run_cmd(&tmp)
            .current_dir(&root)
            .args(["audit-doc-refs", "--paths", "docs/**/*.md", "--json"])
            .assert()
            .success();
        let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("audit-doc-refs: {e}: {stdout}"))
    };

    let first = audit();
    let id = first["tracker_id"]
        .as_str()
        .unwrap_or_else(|| panic!("the first audit created a tracker: {first}"))
        .to_owned();
    assert!(root.join("docs/trackers/doc-ref-audit.md").is_file());
    assert!(
        derived_db(&root).is_file(),
        "the audit read the derived index"
    );

    // The second audit finds the tracker through the derived index (an uncommitted file) and
    // updates it: the same id, and no refusal.
    let second = audit();
    assert_eq!(second["tracker_id"], id.as_str(), "{second}");
}
/// `scripts/pre-commit-dead-artifact-ids.sh` on an opted-in repository, with the real binary and a real
/// old-catalog row (E4d-R8): a staged citation of an id the non-empty catalog does not resolve is
/// refused, and the remedy teaches the `[[key]]` form; a staged citation of an id it does resolve is a
/// legacy form (`legacy_id`, `low`), which the hook's filter never matches, so the commit passes.
///
/// The hook passes open and says so on stderr (`SKIPPED`, `NOT CHECKED`) whenever it cannot ask its
/// question, and that is also exit 0: the control asserts neither word, so a pass is the audit's.
/// `tests/pre-commit-dead-artifact-ids.sh` drives the hook's filter and wording through a stub.
///
/// The row comes from a `create` with the rollback switch set (`CODESCOUT_DERIVED_WRITES=0`): a
/// solo opted-in checkout keeps no old-catalog rows, so a create with writes on makes none (E6b Task
/// 12); the stopped twin is `the_dead_id_hook_cannot_call_an_id_dead_over_a_stopped_checkouts_empty_catalog`.
#[test]
fn the_dead_id_hook_refuses_a_dead_id_on_an_opted_in_fixture() {
    let tmp = TempDir::new().unwrap();
    let root = opted_in_repo(&tmp, &[("docs/plan.md", PLAN)]);
    // A row in the old catalog: only a non-empty catalog can call an id dead.
    let out = run_cmd(&tmp)
        .current_dir(&root)
        .env("CODESCOUT_DERIVED_WRITES", "0")
        .args([
            "doc",
            "create",
            "--kind",
            "note",
            "--title",
            "evt",
            "--rel-path",
            "docs/evt.md",
            "--body",
            "body",
            "--json",
        ])
        .assert()
        .success();
    let created: serde_json::Value =
        serde_json::from_slice(&out.get_output().stdout).expect("the create answers JSON");
    assert_eq!(created["key"], "evt", "{created}");
    let live = id_at(&root, "docs/evt.md");
    let dead = "0123456789abcdef";
    assert_ne!(live, dead);

    let hook = |text: &str| -> std::process::Output {
        std::fs::write(root.join("docs/cite.md"), text).unwrap();
        git(&root, &["add", "docs/cite.md"]);
        let mut cmd = std::process::Command::new("bash");
        cmd.arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/scripts/pre-commit-dead-artifact-ids.sh"
        ))
        .current_dir(&root)
        .env("CODESCOUT_BIN", pinned_binary())
        .env("LIBRARIAN_DB", tmp.path().join("cat.db"))
        .env("LIBRARIAN_WORKSPACE", tmp.path().join("workspace.toml"))
        .env("CODESCOUT_ENV_FILE", tmp.path().join("no-startup.env"))
        .env("CODESCOUT_QDRANT_URL", "http://127.0.0.1:1")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("LIBRARIAN_EMBED_MODEL")
        .env_remove("LIBRARIAN_EMBED_URL")
        .env_remove("LIBRARIAN_EMBED_API_KEY");
        for name in codescout::config::embedding_env::all_names() {
            cmd.env_remove(name);
        }
        cmd.output().expect("bash runs the hook")
    };
    let stderr_of = |out: &std::process::Output| String::from_utf8_lossy(&out.stderr).into_owned();

    let refused = hook(&format!("# Cite\n\nSee `{dead}`.\n"));
    let stderr = stderr_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("REFUSED"), "{stderr}");
    assert!(
        stderr.contains(&format!("docs/cite.md:3  {dead}")),
        "{stderr}"
    );
    assert!(
        stderr.contains("[[key]]"),
        "the remedy teaches the key form: {stderr}"
    );
    // A dead id has no document to name, so no key is read: the index is not opened for it.
    assert!(
        !derived_db(&root).exists(),
        "a dead id needs no key, so the audit builds no derived index"
    );

    let passed = hook(&format!("# Cite\n\nSee `{live}`.\n"));
    let stderr = stderr_of(&passed);
    assert_eq!(passed.status.code(), Some(0), "{stderr}");
    for word in ["REFUSED", "SKIPPED", "NOT CHECKED"] {
        assert!(!stderr.contains(word), "{word}: {stderr}");
    }
    assert!(
        derived_db(&root).is_file(),
        "a legacy id the catalog resolves needs its document's key, read from the derived index"
    );
}

/// The stopped twin of [`the_dead_id_hook_refuses_a_dead_id_on_an_opted_in_fixture`] (E6b Task 12):
/// on a solo opted-in checkout with writes on, `create` writes the file and no old-catalog row, so
/// the catalog stays empty, and an empty catalog cannot call an id dead: the hook does not refuse
/// the citation and the commit passes.
#[test]
fn the_dead_id_hook_cannot_call_an_id_dead_over_a_stopped_checkouts_empty_catalog() {
    let tmp = TempDir::new().unwrap();
    let root = opted_in_repo(&tmp, &[("docs/plan.md", PLAN)]);
    let created = doc_json(
        &tmp,
        &root,
        &[
            "create",
            "--kind",
            "note",
            "--title",
            "evt",
            "--rel-path",
            "docs/evt.md",
            "--body",
            "body",
        ],
    );
    assert_eq!(created["key"], "evt", "{created}");
    assert!(root.join("docs/evt.md").is_file());
    let dead = "0123456789abcdef";

    std::fs::write(
        root.join("docs/cite.md"),
        format!("# Cite\n\nSee `{dead}`.\n"),
    )
    .unwrap();
    git(&root, &["add", "docs/cite.md"]);
    let mut cmd = std::process::Command::new("bash");
    cmd.arg(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scripts/pre-commit-dead-artifact-ids.sh"
    ))
    .current_dir(&root)
    .env("CODESCOUT_BIN", pinned_binary())
    .env("LIBRARIAN_DB", tmp.path().join("cat.db"))
    .env("LIBRARIAN_WORKSPACE", tmp.path().join("workspace.toml"))
    .env("CODESCOUT_ENV_FILE", tmp.path().join("no-startup.env"))
    .env("CODESCOUT_QDRANT_URL", "http://127.0.0.1:1")
    .env_remove("CLAUDE_CODE_SESSION_ID")
    .env_remove("GIT_DIR")
    .env_remove("GIT_WORK_TREE")
    .env_remove("GIT_INDEX_FILE")
    .env_remove("LIBRARIAN_EMBED_MODEL")
    .env_remove("LIBRARIAN_EMBED_URL")
    .env_remove("LIBRARIAN_EMBED_API_KEY");
    for name in codescout::config::embedding_env::all_names() {
        cmd.env_remove(name);
    }
    let out = cmd.output().expect("bash runs the hook");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(!stderr.contains("REFUSED"), "{stderr}");
}

#[test]
fn cli_event_list_on_an_opted_in_repository_lists_dual_written_notes() {
    let tmp = TempDir::new().unwrap();
    let root = opted_in_repo(&tmp, &[("docs/seed.md", PLAN)]);
    // A single-writer document takes a note's text twin. `create` writes the file (on this
    // checkout, whose old-catalog rows are not kept, no row); the event rows the document it needs
    // through `ensure_old_row`; the derived index lists the file.
    let created = doc_json(
        &tmp,
        &root,
        &[
            "create",
            "--kind",
            "note",
            "--title",
            "evt",
            "--rel-path",
            "docs/evt.md",
            "--body",
            "body",
            "--extra",
            r#"{"single_writer": true}"#,
        ],
    );
    assert_eq!(created["key"], "evt", "{created}");

    let event = doc_json(
        &tmp,
        &root,
        &[
            "event",
            "create",
            "--id",
            "evt",
            "--kind",
            "note",
            "--payload",
            r#"{"text":"dual-marker"}"#,
        ],
    );
    assert_eq!(event["text_twin"], "written", "{event}");
    // Dual-written: the text is in the document's event section ...
    let file = std::fs::read_to_string(root.join("docs/evt.md")).unwrap();
    assert!(file.contains("dual-marker"), "the section holds it: {file}");
    // ... and `event list` reads it back from the event sections, not from the catalog: the old
    // catalog and the index are both removed, so only the file can answer, and the read rebuilds the
    // index.
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let _ = std::fs::remove_file(tmp.path().join(format!("cat.db{suffix}")));
        let _ = std::fs::remove_file(root.join(format!(".codescout/derived.db{suffix}")));
    }
    assert!(!derived_db(&root).exists(), "precondition: no index");
    let list = doc_json(&tmp, &root, &["event", "list", "--id", "evt"]);
    assert!(list.to_string().contains("dual-marker"), "{list}");
    assert!(
        derived_db(&root).is_file(),
        "`event list` reads the checkout's event sections"
    );
}

/// Through the CLI in an opted-in repository, `update <key>` and `link <key>` resolve the key,
/// write, and answer the dispatcher's shape. The other key tests run in a repository with no
/// opt-in (`keyed_project`), where every verb reads the old catalog. A verb that is not a derived
/// read (`update`, `link`) resolves its key over the old catalog's rows even here, so the two
/// documents are created through the CLI, which writes both the file and the row.
#[test]
fn cli_update_and_link_by_key_in_an_opted_in_repository_write_and_answer() {
    let tmp = TempDir::new().unwrap();
    let root = opted_in_repo(&tmp, &[("docs/seed.md", PLAN)]);
    let alpha = create_note(&tmp, &root, "docs/alpha.md");
    let beta = create_note(&tmp, &root, "docs/beta.md");
    assert_eq!(alpha["key"], "alpha", "{alpha}");
    assert_eq!(alpha["rel_path"], "docs/alpha.md", "{alpha}");
    assert_eq!(beta["key"], "beta", "{beta}");
    // A uniquely keyed new document is named by its key alone (E4c2-R6).
    for created in [&alpha, &beta] {
        assert!(
            created.get("id").is_none() && created.get("abs_path").is_none(),
            "{created}"
        );
    }

    // `update <key>`: the write lands in the file, and the answer is the update result: it names the
    // document the way `create` named it (`id`, else `key`).
    let updated = doc_json(&tmp, &root, &["update", "alpha", "--status", "done"]);
    assert_eq!(reference(&updated), reference(&alpha), "{updated}");
    // An output that carries an `id` carries the old id of the file.
    for named in [&alpha, &updated] {
        if let Some(id) = named.get("id") {
            assert_eq!(
                id,
                &serde_json::json!(id_at(&root, "docs/alpha.md")),
                "{named}"
            );
        }
    }
    let file = std::fs::read_to_string(root.join("docs/alpha.md")).unwrap();
    assert!(file.contains("status: done"), "the file holds it: {file}");
    // The same document is read back through the derived index, by key.
    let got = doc_json(&tmp, &root, &["get", "alpha"]);
    assert_eq!(got["status"], "done", "{got}");
    assert_eq!(got["rel_path"], "docs/alpha.md", "{got}");
    assert!(
        derived_db(&root).is_file(),
        "the get read the derived index"
    );

    // `link <key>` with a key at each end: the answer names the file written (the source's) by key
    // and path (E4c2-R6: no `abs_path` on the derived path), the relation line is in that file, and
    // the derived graph shows the edge.
    let linked = doc_json(
        &tmp,
        &root,
        &[
            "link",
            "--src",
            "alpha",
            "--dst",
            "[[beta]]",
            "--rel",
            "implements",
        ],
    );
    assert_eq!(linked["status"], "ok", "{linked}");
    assert_eq!(linked["key"], "alpha", "{linked}");
    assert_eq!(linked["rel_path"], "docs/alpha.md", "{linked}");
    assert_eq!(
        linked.as_object().unwrap().len(),
        3,
        "status, key and rel_path, nothing else: {linked}"
    );
    let file = std::fs::read_to_string(root.join("docs/alpha.md")).unwrap();
    assert!(
        file.contains("**Implements:** [[beta]]"),
        "the relation line is written: {file}"
    );
    let graph = doc_json(&tmp, &root, &["graph", "alpha", "--depth", "1"]);
    // The nodes are `alpha` and `beta`, and the edge's ends name them by the reference the `create`
    // results gave (E4c2-R7: `id` when present, else `key`): what one tool names, the next one
    // matches.
    let nodes = graph["nodes"].as_array().unwrap();
    assert_eq!(
        nodes.iter().map(|n| n["key"].clone()).collect::<Vec<_>>(),
        [serde_json::json!("alpha"), serde_json::json!("beta")],
        "{graph}"
    );
    assert_eq!(
        graph["edges"],
        serde_json::json!([{
            "src": reference(&alpha), "dst": reference(&beta), "rel": "implements"
        }]),
        "{graph}"
    );
}
/// On an opted-in checkout `link` and `augment` answer `{status:"ok", key, rel_path}`: the
/// dispatcher names the written file by key and path (E4c2-R6). That is still only an
/// acknowledgement, so the human view prints `ok`, not the JSON.
#[test]
fn doc_link_and_augment_print_ok_in_human_mode_in_an_opted_in_repository() {
    let tmp = TempDir::new().unwrap();
    let root = opted_in_repo(&tmp, &[("docs/seed.md", PLAN)]);
    create_note(&tmp, &root, "docs/alpha.md");
    create_note(&tmp, &root, "docs/beta.md");

    let human = |args: &[&str]| -> String {
        let out = run_cmd(&tmp)
            .current_dir(&root)
            .arg("doc")
            .args(args)
            .assert()
            .success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    };
    assert_eq!(
        human(&["augment", "alpha", "--prompt", "p"]),
        "ok\n",
        "augment, human mode"
    );
    assert_eq!(
        human(&[
            "link",
            "--src",
            "alpha",
            "--dst",
            "beta",
            "--rel",
            "implements"
        ]),
        "ok\n",
        "link, human mode"
    );
    // The same answer in `--json` is the derived shape the human view collapsed.
    let augmented = doc_json(&tmp, &root, &["augment", "beta", "--prompt", "q"]);
    assert_eq!(
        augmented,
        serde_json::json!({"status": "ok", "key": "beta", "rel_path": "docs/beta.md"}),
        "{augmented}"
    );
}

/// E6b-R27: two CLI processes whose project write locks are different files (a project at the
/// repository root and one at `sub/`, whose own `.codescout/project.toml` makes it its lock root)
/// still write one document of their opted-in checkout one at a time: each takes the checkout lock
/// of the git root. Two streams of ten `call doc` updates, each adding its own line, keep all twenty.
#[test]
fn two_processes_with_different_project_locks_never_lose_an_update() {
    let tmp = TempDir::new().unwrap();
    let project_toml = "[project]\nname = \"t\"\n\n[security]\nwrite_lock_timeout_secs = 60\n";
    let root = opted_in_repo(
        &tmp,
        &[
            (
                "docs/log.md",
                "---\nkind: note\ntitle: Log\nstatus: active\n---\n# Log\n\n## Entries\n\n- start\n",
            ),
            (".codescout/project.toml", project_toml),
            ("sub/.codescout/project.toml", project_toml),
        ],
    );
    let sub = root.join("sub");

    let stream = |name: &str, project: &std::path::Path| {
        for i in 0..10 {
            let input = serde_json::json!({
                "action": "update", "id": "log",
                "patch": {"body_edits": [{
                    "heading": "## Entries", "action": "insert_after",
                    "content": format!("- {name}-{i}\n"),
                }]},
            });
            let out = run_cmd(&tmp)
                .current_dir(project)
                .env("LIBRARIAN_CWD", project)
                .args(["call", "doc", &input.to_string()])
                .output()
                .expect("run codescout");
            let stdout = String::from_utf8_lossy(&out.stdout);
            assert!(
                out.status.success() && !stdout.contains("\"error\""),
                "{name}-{i}: {stdout}{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    };
    std::thread::scope(|s| {
        s.spawn(|| stream("a", &root));
        s.spawn(|| stream("b", &sub));
    });

    let text = std::fs::read_to_string(root.join("docs/log.md")).unwrap();
    let mut lost = Vec::new();
    for name in ["a", "b"] {
        for i in 0..10 {
            let line = format!("- {name}-{i}\n");
            if !text.contains(&line) {
                lost.push(line);
            }
        }
    }
    assert!(lost.is_empty(), "lost updates {lost:?} in:\n{text}");
}

/// The answer of one `codescout call doc` with `input`, run in `project`: refused by the test
/// unless the process exits 0 with no `"error"` in its output.
fn call_doc_in(tmp: &TempDir, project: &std::path::Path, input: &serde_json::Value, what: &str) {
    let out = run_cmd(tmp)
        .current_dir(project)
        .env("LIBRARIAN_CWD", project)
        .args(["call", "doc", &input.to_string()])
        .output()
        .expect("run codescout");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && !stdout.contains("\"error\""),
        "{what}: {stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// An opted-in repository holding `files`, whose root and `sub/` are two projects with two project
/// write locks (each has its own `.codescout/project.toml`). Returns the root and `sub/`.
fn two_project_locks(
    tmp: &TempDir,
    files: &[(&str, &str)],
) -> (std::path::PathBuf, std::path::PathBuf) {
    let project_toml = "[project]\nname = \"t\"\n\n[security]\nwrite_lock_timeout_secs = 60\n";
    let mut all = files.to_vec();
    all.push((".codescout/project.toml", project_toml));
    all.push(("sub/.codescout/project.toml", project_toml));
    let root = opted_in_repo(tmp, &all);
    let sub = root.join("sub");
    (root, sub)
}

/// E6b-R9, R22, M-6: two CLI processes whose project write locks are different files append to
/// one prose ledger of their opted-in checkout, ten sequential calls each: every id is issued once
/// (`F-1`..`F-20`, each defined by one section), and the mark holds the last.
#[test]
fn two_processes_with_different_project_locks_never_share_an_entry_id() {
    let tmp = TempDir::new().unwrap();
    let ledger =
        "---\nkind: tracker\ntitle: Log\nstatus: active\nentry_prefix: F\n---\n\n# Log\n\n\
                  | ID | Title |\n|----|-------|\n\n## Archive\n";
    let (root, sub) = two_project_locks(&tmp, &[("docs/log.md", ledger)]);

    let stream = |name: &str, project: &std::path::Path| {
        for i in 0..10 {
            let input = serde_json::json!({
                "action": "append_entry", "id": "log", "id_prefix": "F",
                "title": format!("{name}-{i}"), "body": "b", "anchor_heading": "## Archive",
                "index_row": "| {id} | x |", "index_after_line": "|----|-------|",
            });
            call_doc_in(&tmp, project, &input, &format!("{name}-{i}"));
        }
    };
    std::thread::scope(|s| {
        s.spawn(|| stream("a", &root));
        s.spawn(|| stream("b", &sub));
    });

    let text = std::fs::read_to_string(root.join("docs/log.md")).unwrap();
    let mut wrong = Vec::new();
    for n in 1..=21 {
        let sections = text.matches(&format!("## F-{n} — ")).count();
        let rows = text.matches(&format!("| F-{n} | x |\n")).count();
        let want = usize::from(n <= 20);
        if (sections, rows) != (want, want) {
            wrong.push(format!("F-{n}: {sections} sections, {rows} rows"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?} in:\n{text}");
    assert!(text.contains("entry_high_water_F: 20\n"), "{text}");
}

/// E6b I-5, M-6: one process appends to a params ledger while another, through a different
/// project lock, runs `update_entry` on an entry of the same ledger: both writes are kept, every
/// appended section, index row and the final mark in the file, the last patch in the params.
#[test]
fn an_update_entry_and_an_append_from_two_project_locks_keep_both_writes() {
    let tmp = TempDir::new().unwrap();
    let ledger = "---\nkind: tracker\ntitle: Tasks\nstatus: active\nentry_prefix: T\n\
                  expects_augmentation: docs/augmentations/tasks.yaml\n---\n\n# Tasks\n\n\
                  | ID | Title |\n|----|-------|\n\n## Archive\n";
    let (root, sub) = two_project_locks(
        &tmp,
        &[
            ("docs/tasks.md", ledger),
            (
                "docs/augmentations/tasks.yaml",
                "prompt: Track tasks.\nentry_collection: items\n",
            ),
        ],
    );
    let append = |title: &str| {
        serde_json::json!({
            "action": "append_entry", "id": "tasks", "id_prefix": "T",
            "entry_collection": "items", "entry": {"title": title},
            "title": title, "body": "b", "anchor_heading": "## Archive",
            "index_row": "| {id} | x |", "index_after_line": "|----|-------|",
        })
    };
    call_doc_in(&tmp, &root, &append("seed"), "seed");

    std::thread::scope(|s| {
        s.spawn(|| {
            for i in 0..10 {
                call_doc_in(&tmp, &root, &append(&format!("a-{i}")), &format!("a-{i}"));
            }
        });
        s.spawn(|| {
            for i in 0..10 {
                let input = serde_json::json!({
                    "action": "update_entry", "id": "tasks", "entry_collection": "items",
                    "entry_id": "T-1", "fields": {"note": format!("b-{i}")},
                });
                call_doc_in(&tmp, &sub, &input, &format!("b-{i}"));
            }
        });
    });

    let text = std::fs::read_to_string(root.join("docs/tasks.md")).unwrap();
    let mut missing = Vec::new();
    if !text.contains("## T-1 — seed\n") {
        missing.push("T-1 is the seed".to_string());
    }
    for title in std::iter::once("seed".to_string()).chain((0..10).map(|i| format!("a-{i}"))) {
        if text.matches(&format!(" — {title}\n")).count() != 1 {
            missing.push(format!("section {title}"));
        }
    }
    for n in 1..=11 {
        if text.matches(&format!("| T-{n} | x |\n")).count() != 1 {
            missing.push(format!("row T-{n}"));
        }
    }
    assert!(missing.is_empty(), "{missing:?} in:\n{text}");
    assert!(text.contains("entry_high_water_T: 11\n"), "{text}");

    let db = rusqlite::Connection::open(tmp.path().join("cat.db")).unwrap();
    let params: String = db
        .query_row("SELECT params FROM artifact_augmentation", [], |r| r.get(0))
        .unwrap();
    let params: serde_json::Value = serde_json::from_str(&params).unwrap();
    let items = params["items"].as_array().unwrap();
    assert_eq!(items.len(), 11, "{params}");
    let first = items
        .iter()
        .find(|e| e["id"] == "T-1")
        .unwrap_or_else(|| panic!("{params}"));
    assert_eq!(first["note"], "b-9", "the last patch is kept: {params}");
}
