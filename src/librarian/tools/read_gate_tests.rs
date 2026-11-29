//! The read gate `derived_checkout_for_read` (E7e-1, R1, R2): a librarian read in a checkout that
//! has not opted in to the derived index is refused with what, why and where instead, before it
//! reads the old catalog. Every test here builds a context with `with_derived_reads` over a git
//! checkout that has not committed the ignore line, and seeds the old catalog with the one
//! document the checkout's file also is, under a title only the old catalog holds: an old-catalog
//! answer would carry that title, a refusal carries none.

use std::sync::Arc;

use serde_json::{json, Value};

use super::testfixture::{catalog_snapshot, derived_ctx, plain};
use super::{
    derived_checkout, derived_checkout_for_read, derived_checkout_for_write,
    LibrarianRecoverableError, TestToolContextBuilder, Tool, ToolContext,
};
use crate::librarian::catalog::{artifact, Catalog};
use crate::librarian::derived::guard::IGNORE_LINE;
use crate::librarian::derived::testkit::{committed_checkout, git, opted_in};
use crate::librarian::workspace::Root;

/// The title the old catalog holds for the one document; no file and no derived index has it.
const OLD_ONLY: &str = "OLD-CATALOG-ONLY-TITLE";

/// A context over `root` that reads derived, its old catalog holding the row of `docs/plan.md`.
fn ctx_over(root: &std::path::Path) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    artifact::upsert(
        &cat,
        &super::find_derived::find_derived_tests::old_row(root, "docs/plan.md", OLD_ONLY),
    )
    .unwrap();
    let store_catalog = Arc::new(parking_lot::Mutex::new(Catalog::open_in_memory().unwrap()));
    TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .with_derived_reads()
        .with_embedding(Arc::new(
            crate::librarian::embedding::EmbeddingService::new(
                crate::librarian::embedding::test_support::CountingEmbedder::new(768),
            ),
        ))
        .with_artifact_store(Arc::new(
            crate::librarian::artifact_store::SqliteVecArtifactStore::new(store_catalog),
        ))
        .build()
}

/// A checkout that has not opted in, its context, and the old id of `docs/plan.md`.
fn not_opted_in() -> (tempfile::TempDir, std::path::PathBuf, ToolContext, String) {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    committed_checkout(&root, &[("docs/plan.md", "# Plan\n")]);
    let ctx = ctx_over(&root);
    assert!(
        derived_checkout(&ctx).unwrap().is_none(),
        "precondition: the checkout has not opted in"
    );
    let id = super::testfixture::id_at(&root, "docs/plan.md");
    (tmp, root, ctx, id)
}

/// The read verbs of `doc` and `librarian` that refuse a checkout that has not opted in, each with
/// the call that reaches it, keyed `<tool>.<action>`.
fn gated_reads(id: &str) -> Vec<(&'static str, Value)> {
    vec![
        ("doc.find", json!({"action": "find"})),
        ("doc.get", json!({"action": "get", "id": id})),
        (
            "doc.state_at",
            json!({"action": "state_at", "id": id, "timestamp": 9_999_999_999_999i64}),
        ),
        (
            "doc.graph",
            json!({"action": "graph", "id": id, "depth": 1}),
        ),
        ("doc.event_list", json!({"action": "event_list", "id": id})),
        ("librarian.context", json!({"action": "context"})),
        (
            "librarian.tracker_design",
            json!({"action": "tracker_design"}),
        ),
        ("librarian.link_scan", json!({"action": "link_scan"})),
        (
            "librarian.workspace_state_at",
            json!({"action": "workspace_state_at", "timestamp": 9_999_999_999_999i64}),
        ),
        (
            "librarian.audit_doc_refs",
            json!({"action": "audit_doc_refs"}),
        ),
    ]
}

/// The read verbs this gate leaves out, each with why.
const EXCLUDED: [(&str, &str); 5] = [
    (
        "librarian.legibility_scan",
        "ranks candidates from the symbol index and the usage db; it reads no catalog",
    ),
    (
        "librarian.doctor",
        "reports the state of a checkout that has not opted in instead of refusing (E7e-1 Task 3); with no project it refuses (`doctor_with_no_current_project_refuses_in_one_line`)",
    ),
    (
        "librarian.status",
        "reports the state instead of refusing (E7e-1 Task 3)",
    ),
    (
        "librarian.reindex",
        "refuses when no target has opted in (reindex_refusal); an umbrella skips the unopted targets",
    ),
    (
        "librarian.audit_log",
        "reads the machine catalog's audit trail, not a document of a checkout",
    ),
];

/// Drop every table of the context's old catalog, so a read that touches the catalog before it
/// refuses fails with "no such table" instead of refusing.
pub(super) fn drop_every_table(ctx: &ToolContext) {
    let cat = ctx.catalog.lock();
    let tables: Vec<String> = cat
        .conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        tables.len() > 5,
        "the catalog has tables to drop: {tables:?}"
    );
    cat.conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    for table in &tables {
        // A virtual table's shadow tables go with it; a failed drop of one of those is fine.
        let _ = cat
            .conn
            .execute_batch(&format!("DROP TABLE IF EXISTS \"{table}\""));
    }
}

async fn run(ctx: &ToolContext, key: &str, args: Value) -> anyhow::Result<Value> {
    match key.split_once('.').unwrap().0 {
        "doc" => super::artifact::Artifact.call(ctx, args).await,
        "librarian" => super::librarian::Librarian.call(ctx, args).await,
        other => panic!("unknown tool {other}"),
    }
}

fn message(err: anyhow::Error, what: &str) -> String {
    err.downcast::<LibrarianRecoverableError>()
        .unwrap_or_else(|e| panic!("{what}: a refusal must be recoverable, got: {e:#}"))
        .message
}

/// Every read verb of the table, refused: `(verb, refusal text)`.
async fn refusals(ctx: &ToolContext, id: &str) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for (key, args) in gated_reads(id) {
        let err = run(ctx, key, args).await.expect_err(&format!(
            "{key}: a read on a checkout that has not opted in is refused"
        ));
        out.push((key, message(err, key)));
    }
    out
}

/// A read on a checkout that has not opted in refuses for every read verb, with the line to commit,
/// and reads nothing of the old catalog: the old row (a title no file holds) is in no answer, and
/// the catalog and the documents are as they were.
/// Mutation: take the gate out of `find`, `context`, `link_scan`, `workspace_state_at`,
/// or `tracker_design` (the verbs that own their gate); the `id` reads are refused by
/// the door first, and their own gates are pinned by
/// `the_id_reads_refuse_without_the_door_in_front_of_them`.
#[tokio::test]
async fn a_read_on_a_checkout_that_has_not_opted_in_refuses_for_every_read_verb() {
    let (_tmp, root, ctx, id) = not_opted_in();
    let snapshot = catalog_snapshot(&ctx, &root);
    let plan = std::fs::read(root.join("docs/plan.md")).unwrap();

    let refused = refusals(&ctx, &id).await;

    assert!(refused.len() >= 10, "the table is not vacuous: {refused:?}");
    for (key, msg) in &refused {
        assert!(msg.contains("has not opted in"), "{key} what: {msg}");
        assert!(msg.contains("reads come from"), "{key} why: {msg}");
        assert!(msg.contains(IGNORE_LINE), "{key} the line to commit: {msg}");
        assert!(msg.contains("/.codescout/derived.db*"), "{key}: {msg}");
        assert!(
            msg.contains("repeat the call"),
            "{key} where instead: {msg}"
        );
        assert!(!msg.contains('\n'), "{key} one line: {msg}");
        assert!(!msg.contains(OLD_ONLY), "{key} read the old catalog: {msg}");
    }
    assert_eq!(catalog_snapshot(&ctx, &root), snapshot, "the catalog");
    assert_eq!(std::fs::read(root.join("docs/plan.md")).unwrap(), plan);
}

#[tokio::test]
async fn the_refusal_names_no_absolute_path() {
    let (tmp, root, ctx, id) = not_opted_in();

    for (key, msg) in refusals(&ctx, &id).await {
        for path in [root.as_path(), tmp.path()] {
            assert!(
                !msg.contains(&path.display().to_string()),
                "{key} names an absolute path: {msg}"
            );
        }
        assert!(!msg.contains("reindex"), "{key}: {msg}");
    }
}

/// The read refusal and the write refusal are one text that differs in the verb alone.
#[test]
fn the_read_and_the_write_refusal_differ_only_in_the_verb() {
    let (_tmp, _root, ctx, _id) = not_opted_in();
    let read = message(derived_checkout_for_read(&ctx).unwrap_err(), "read");
    let write = message(derived_checkout_for_write(&ctx).unwrap_err(), "write");

    assert_eq!(
        write.replace(
            "writes go to its files and its derived index",
            "reads come from its derived index"
        ),
        read
    );
    assert_ne!(write, read);
}

/// A checkout whose `HEAD` is unborn has not opted in: refusal, not the old catalog.
#[tokio::test]
async fn an_unborn_head_refuses_instead_of_reading_the_old_catalog() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::write(root.join("docs/plan.md"), "# Plan\n").unwrap();
    git(&root, &["init", "--quiet"]);
    let ctx = ctx_over(&root);
    let id = super::testfixture::id_at(&root, "docs/plan.md");

    let refused = refusals(&ctx, &id).await;

    for (key, msg) in &refused {
        assert!(msg.contains(IGNORE_LINE), "{key}: {msg}");
        assert!(!msg.contains(OLD_ONLY), "{key}: {msg}");
    }
}

/// A committed `.gitignore` that is not UTF-8 is no opt-in: refusal, not a panic and not the old
/// catalog.
#[tokio::test]
async fn a_gitignore_that_is_not_utf8_refuses_instead_of_reading_the_old_catalog() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    committed_checkout(&root, &[("docs/plan.md", "# Plan\n")]);
    std::fs::write(root.join(".gitignore"), [0xffu8, 0xfe, b'\n']).unwrap();
    git(&root, &["add", "-A"]);
    git(
        &root,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "binary ignore",
        ],
    );
    let ctx = ctx_over(&root);
    let id = super::testfixture::id_at(&root, "docs/plan.md");

    for (key, msg) in refusals(&ctx, &id).await {
        assert!(msg.contains(IGNORE_LINE), "{key}: {msg}");
        assert!(!msg.contains(OLD_ONLY), "{key}: {msg}");
    }
}

/// An opt-in that git cannot read is the refusal of `derived_checkout` itself for a structured and
/// for a semantic `find`: neither takes the old catalog's path.
#[tokio::test]
async fn an_opt_in_git_cannot_read_refuses_a_structured_and_a_semantic_find() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
    let ctx = ctx_over(&root);
    std::fs::write(
        root.join(".git/config"),
        "[core\n\trepositoryformatversion = x\n",
    )
    .unwrap();
    let opt_in_refusal = message(derived_checkout(&ctx).unwrap_err(), "opt-in");

    for args in [
        json!({"action": "find"}),
        json!({"action": "find", "semantic": "plan"}),
        json!({"action": "find", "semantic": "plan", "scope": "repo"}),
    ] {
        let err = super::artifact::Artifact
            .call(&ctx, args.clone())
            .await
            .expect_err("an unreadable opt-in is refused");
        let msg = message(err, &args.to_string());
        assert_eq!(msg, opt_in_refusal, "{args}");
        assert!(!msg.contains(OLD_ONLY), "{args}: {msg}");
    }
}

/// A semantic `find` at scope project or repo on a checkout that has not opted in is refused.
#[tokio::test]
async fn a_semantic_find_on_a_checkout_that_has_not_opted_in_refuses() {
    let (_tmp, _root, ctx, _id) = not_opted_in();

    for scope in ["project", "repo"] {
        let err = super::artifact::Artifact
            .call(
                &ctx,
                json!({"action": "find", "semantic": "plan", "scope": scope}),
            )
            .await
            .expect_err("refused");
        let msg = message(err, scope);
        assert!(msg.contains(IGNORE_LINE), "{scope}: {msg}");
    }
}

/// A document key (not a 16-hex id) in a read's `id` is refused with the same text: the door that
/// turns a key into an id (`doc_ref::resolve_doc_refs`) does not read the old catalog first.
/// Mutation: drop the `derived_checkout_for_read` call of `resolve_doc_refs`.
#[tokio::test]
async fn a_key_in_the_id_of_a_read_is_refused_before_the_old_catalog_resolves_it() {
    let (_tmp, _root, ctx, _id) = not_opted_in();

    for action in ["get", "graph", "state_at", "event_list"] {
        let err = super::artifact::Artifact
            .call(&ctx, json!({"action": action, "id": "plan"}))
            .await
            .expect_err("refused");
        let msg = message(err, action);
        assert!(
            msg.contains("reads come from its derived index"),
            "{action}: {msg}"
        );
        assert!(msg.contains(IGNORE_LINE), "{action}: {msg}");
    }
}

/// A checkout with the committed line still answers, from its derived index.
#[tokio::test]
async fn a_checkout_with_the_line_still_answers() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
    let ctx = derived_ctx(plain(&root), &[]);
    let id = super::testfixture::id_at(&root, "docs/plan.md");

    assert!(derived_checkout_for_read(&ctx).unwrap().is_some());
    let found = super::artifact::Artifact
        .call(&ctx, json!({"action": "find"}))
        .await
        .unwrap();
    let items = found["items"].as_array().unwrap();
    assert!(
        items
            .iter()
            .any(|i| i["rel_path"].as_str() == Some("docs/plan.md")),
        "{found}"
    );
    let got = super::artifact::Artifact
        .call(&ctx, json!({"action": "get", "id": "plan"}))
        .await
        .unwrap();
    assert_eq!(got["title"], "Plan", "{got}");
    let _ = id;
}

/// A context that does not read derived (`Absent`) is no refusal, with a project or with none: the
/// caller keeps its own handling. A Checkout context with no project is refused
/// (`a_read_with_no_project_is_refused`).
#[test]
fn a_context_without_derived_reads_is_not_refused() {
    let (_tmp, root, _ctx, _id) = not_opted_in();
    let absent = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(Arc::new(plain(&root)))
        .build();
    assert!(derived_checkout_for_read(&absent).unwrap().is_none());
    let absent_no_project = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
    assert!(derived_checkout_for_read(&absent_no_project)
        .unwrap()
        .is_none());
}

/// A context that does not read derived (`Absent`) is refused by the point readers (`get`, `graph`,
/// `state_at`, `event_list`, `workspace_state_at`), in one recoverable line that names no path;
/// none of them reads the old catalog (its row of `docs/plan.md` holds a title only the old
/// catalog has, and the answer would carry it). The verbs are called directly, so the refusal is
/// the verb's own and not the door's.
/// Mutation: make a verb's `with_subject` / `subject` give an old-catalog answer back on `Ok(None)`.
#[tokio::test]
async fn a_context_that_does_not_read_derived_refuses_a_point_read() {
    let (_tmp, root, _ctx, id) = not_opted_in();
    let cat = Catalog::open_in_memory().unwrap();
    artifact::upsert(
        &cat,
        &super::find_derived::find_derived_tests::old_row(&root, "docs/plan.md", OLD_ONLY),
    )
    .unwrap();
    let absent = TestToolContextBuilder::new(cat)
        .with_current_project(Arc::new(plain(&root)))
        .build();
    assert!(derived_checkout_for_read(&absent).unwrap().is_none());
    let calls: Vec<(&str, anyhow::Result<Value>)> = vec![
        ("get", super::get::call(&absent, json!({"id": id})).await),
        (
            "graph",
            super::graph::call(&absent, json!({"id": id, "depth": 1})).await,
        ),
        (
            "state_at",
            super::state_at::call(
                &absent,
                json!({"artifact_id": id, "timestamp": 9_999_999_999_999i64}),
            )
            .await,
        ),
        (
            "event_list",
            super::timeline::call(&absent, json!({"artifact_id": id})).await,
        ),
        (
            "workspace_state_at",
            super::workspace_state_at::call(&absent, json!({"timestamp": 9_999_999_999_999i64}))
                .await,
        ),
    ];
    for (verb, got) in calls {
        let text = match got {
            Ok(answer) => panic!("{verb} answered a context that does not read derived: {answer}"),
            Err(e) => message(e, verb),
        };
        assert!(
            text.contains("does not read the derived index"),
            "{verb}: {text}"
        );
        assert!(!text.contains('\n'), "{verb}: one line: {text}");
        assert!(
            !text.contains(root.to_str().unwrap()),
            "{verb}: no absolute path: {text}"
        );
        assert!(!text.contains(OLD_ONLY), "{verb}: {text}");
    }
}

/// The table of read verbs against what the code exposes, as `write_guard_tests.rs` pins the
/// writers: every action of `doc` that `librarian_call_is_write` calls a read, and every action of
/// `librarian`, is gated here or excluded with a reason, and nothing else is. A read verb added to
/// either tool without a place in the table fails here, so it cannot read the old catalog of a
/// checkout that has not opted in unseen. The `doc` writes are `write_guard_tests.rs`'s.
/// Mutation: add a name to the `action` enum of `Artifact::input_schema` or `Librarian::input_schema`.
#[test]
fn the_read_verbs_of_doc_and_librarian_are_gated_or_excluded_with_a_reason() {
    let mut exposed: Vec<String> = Vec::new();
    for action in super::schema_actions(&super::artifact::Artifact.input_schema()) {
        let write =
            crate::librarian::adapter::librarian_call_is_write("doc", &json!({ "action": action }));
        if !write {
            exposed.push(format!("doc.{action}"));
        }
    }
    for action in super::schema_actions(&super::librarian::Librarian.input_schema()) {
        exposed.push(format!("librarian.{action}"));
    }
    // `event_list` is `timeline`: the table names the doc action.
    let gated: Vec<&str> = gated_reads("id").iter().map(|(k, _)| *k).collect();
    let excluded: Vec<&str> = EXCLUDED.iter().map(|(k, _)| *k).collect();

    let mut known: Vec<&str> = gated.iter().chain(excluded.iter()).copied().collect();
    let distinct = known.len();
    known.sort_unstable();
    known.dedup();
    assert_eq!(known.len(), distinct, "a read verb is in two places");
    exposed.sort();
    assert_eq!(
        exposed, known,
        "the read verbs the code exposes and the verbs this table places differ"
    );
    // Anti-vacuity floors: the doc reads and the librarian actions are really there, and every
    // exclusion has a reason.
    assert!(gated.len() >= 10, "{gated:?}");
    assert!(
        gated.iter().filter(|k| k.starts_with("doc.")).count() >= 5,
        "{gated:?}"
    );
    assert!(
        [
            "doc.find",
            "doc.get",
            "librarian.context",
            "librarian.link_scan"
        ]
        .iter()
        .all(|k| exposed.iter().any(|e| e == k)),
        "{exposed:?}"
    );
    for (key, why) in EXCLUDED {
        assert!(why.len() > 20, "{key}: an exclusion states why");
    }
}

/// The verbs that take an `id` refuse a checkout that has not opted in by their own gate, with no
/// `Artifact` door in front of them (`audit_doc_refs` calls them so): each is
/// called directly with well-formed arguments.
/// Mutation: revert `get_derived::subject` or `derived_read::with_subject` to
/// `derived_checkout` (or drop its gate); the call then reads the old catalog and this goes red.
#[tokio::test]
async fn the_id_reads_refuse_without_the_door_in_front_of_them() {
    let (_tmp, root, ctx, id) = not_opted_in();
    let snapshot = catalog_snapshot(&ctx, &root);
    let calls: Vec<(&str, anyhow::Result<Value>)> = vec![
        (
            "get",
            super::get::call(&ctx, json!({"action": "get", "id": id})).await,
        ),
        (
            "graph",
            super::graph::call(&ctx, json!({"action": "graph", "id": id, "depth": 1})).await,
        ),
        (
            "state_at",
            super::state_at::call(
                &ctx,
                json!({"action": "state_at", "id": id, "timestamp": 9_999_999_999_999i64}),
            )
            .await,
        ),
        (
            "timeline",
            super::timeline::call(&ctx, json!({"action": "event_list", "artifact_id": id})).await,
        ),
    ];
    assert_eq!(calls.len(), 4);
    for (verb, result) in calls {
        let err = result.expect_err(&format!("{verb}: refused"));
        let msg = message(err, verb);
        assert!(
            msg.contains("reads come from its derived index"),
            "{verb}: {msg}"
        );
        assert!(msg.contains(IGNORE_LINE), "{verb}: {msg}");
    }
    assert_eq!(catalog_snapshot(&ctx, &root), snapshot, "the catalog");
}

/// `find` refuses before it reads the old catalog or embeds the query: with the catalog's tables
/// gone, every project-scope `find` still answers with the refusal, not a catalog error.
/// Mutation: move the gate in `find::call` below the `visibility_cutoff_ms` read.
#[tokio::test]
async fn find_refuses_before_it_touches_the_old_catalog() {
    let (_tmp, _root, ctx, _id) = not_opted_in();
    ctx.catalog
        .lock()
        .conn
        .execute_batch(
            "PRAGMA foreign_keys = OFF; DROP TABLE catalog_meta; DROP TABLE artifact_augmentation;",
        )
        .unwrap();

    for args in [
        json!({"action": "find"}),
        json!({"action": "find", "augmented": true}),
        json!({"action": "find", "kind": "spec", "scope": "repo"}),
        json!({"action": "find", "semantic": "plan"}),
    ] {
        let err = super::artifact::Artifact
            .call(&ctx, args.clone())
            .await
            .expect_err("refused");
        let msg = message(err, &args.to_string());
        assert!(msg.contains(IGNORE_LINE), "{args}: {msg}");
    }
}

/// Every gated read verb refuses before it reads the old catalog (Review Focus 1): with every
/// table of the catalog dropped, each verb of the table still answers with the refusal, never a
/// catalog error. A gate placed after a catalog read in any verb goes red here.
/// Mutation: move the gate of one verb (for example `context`) below its first catalog read.
#[tokio::test]
async fn every_gated_read_refuses_before_it_touches_the_old_catalog() {
    let (_tmp, _root, ctx, id) = not_opted_in();
    drop_every_table(&ctx);

    let refused = refusals(&ctx, &id).await;

    assert!(refused.len() >= 10, "{refused:?}");
    for (key, msg) in &refused {
        assert!(
            msg.contains(IGNORE_LINE),
            "{key} read the catalog first: {msg}"
        );
        assert!(!msg.contains("no such table"), "{key}: {msg}");
    }
}

/// A project that is not a git repository is named so and told `git init` or another repository; a git checkout gets the
/// line to commit. The read and the write refusal share that branch and name no absolute path.
#[test]
fn a_project_with_no_repository_is_named_so_and_told_git_init_and_a_checkout_gets_the_line() {
    let tmp = tempfile::tempdir().unwrap();
    let bare = std::fs::canonicalize(tmp.path()).unwrap().join("no-git");
    std::fs::create_dir_all(&bare).unwrap();
    let no_repo = ctx_over(&bare);
    let (_t, root, repo, _id) = not_opted_in();

    for (ctx, dir, git) in [(&no_repo, &bare, false), (&repo, &root, true)] {
        let read = message(derived_checkout_for_read(ctx).unwrap_err(), "read");
        let write = message(derived_checkout_for_write(ctx).unwrap_err(), "write");
        for msg in [&read, &write] {
            assert_eq!(msg.contains("git init"), !git, "{msg}");
            assert_eq!(msg.contains(IGNORE_LINE), git, "{msg}");
            assert_eq!(msg.contains("is not a git repository"), !git, "{msg}");
            assert!(msg.contains("has not opted in"), "{msg}");
            assert!(!msg.contains(&dir.display().to_string()), "{msg}");
            assert!(!msg.contains('\n'), "{msg}");
        }
    }
}

/// A Checkout context that reads derived and has no current project, its old catalog seeded with
/// the row of `docs/plan.md` under [`OLD_ONLY`] and every table then dropped on request.
fn no_project_ctx() -> (tempfile::TempDir, ToolContext) {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    let cat = Catalog::open_in_memory().unwrap();
    artifact::upsert(
        &cat,
        &super::find_derived::find_derived_tests::old_row(&root, "docs/plan.md", OLD_ONLY),
    )
    .unwrap();
    let ctx = TestToolContextBuilder::new(cat)
        .with_derived_reads()
        .build();
    assert!(ctx.current_project.is_none(), "precondition: no project");
    (tmp, ctx)
}

/// The refusal text of a read with no project: what, where instead, one line, no path, not the
/// opt-in text.
pub(super) fn assert_no_project_refusal(what: &str, msg: &str) {
    assert!(msg.contains("no project"), "{what} what: {msg}");
    assert!(msg.contains("workspace"), "{what} where instead: {msg}");
    assert!(msg.contains("repeat the call"), "{what}: {msg}");
    assert!(
        !msg.contains(IGNORE_LINE),
        "{what} no project is not an opt-in problem: {msg}"
    );
    assert!(!msg.contains('\n'), "{what} one line: {msg}");
    assert!(!msg.contains('/'), "{what} names a path: {msg}");
    assert!(
        !msg.contains(OLD_ONLY),
        "{what} read the old catalog: {msg}"
    );
    assert!(
        !msg.contains("no such table"),
        "{what} read the catalog: {msg}"
    );
}

/// A read with no project is refused at the door, as the write is, with the write's text but for
/// the verb.
#[test]
fn a_read_with_no_project_is_refused() {
    let (_tmp, ctx) = no_project_ctx();

    let read = message(derived_checkout_for_read(&ctx).unwrap_err(), "read");
    let write = message(derived_checkout_for_write(&ctx).unwrap_err(), "write");

    assert_no_project_refusal("read", &read);
    assert_eq!(write.replace("`doc` write", "`doc` read"), read);
    assert_ne!(write, read);
}

/// Every gated verb refuses a Checkout context with no project before it touches the old catalog:
/// every table is dropped, so a catalog read first would fail with "no such table".
/// Mutation: make the door return `Ok(None)` for no project; or move one verb's gate below its
/// first catalog read.
#[tokio::test]
async fn every_gated_read_refuses_with_no_project_before_it_touches_the_old_catalog() {
    let (_tmp, ctx) = no_project_ctx();
    drop_every_table(&ctx);

    let mut n = 0;
    for (key, args) in gated_reads("0123456789abcdef") {
        let err = run(&ctx, key, args)
            .await
            .expect_err(&format!("{key}: a read with no project is refused"));
        assert_no_project_refusal(key, &message(err, key));
        n += 1;
    }
    assert!(n >= 10, "the table is not vacuous");
}

/// The scopes that reach no door of their own (`all`, and `project`/`repo`, which `resolve_scope`
/// widens to `all` with no project) refuse too.
/// Mutation: call the door after `resolve_scope` in `find`, `workspace_state_at`, `context`,
/// or only at scope `project` and `repo`.
#[tokio::test]
async fn an_umbrella_find_and_workspace_state_at_with_no_project_refuse() {
    let (_tmp, ctx) = no_project_ctx();
    drop_every_table(&ctx);
    let mut calls: Vec<(&str, Value)> = Vec::new();
    for scope in ["all", "project", "repo", "umbrella"] {
        calls.push(("doc", json!({"action": "find", "scope": scope})));
        calls.push((
            "doc",
            json!({"action": "find", "scope": scope, "semantic": "plan"}),
        ));
        calls.push((
            "librarian",
            json!({"action": "workspace_state_at", "scope": scope, "timestamp": 9_999_999_999_999i64}),
        ));
        calls.push((
            "librarian",
            json!({"action": "workspace_state_at", "scope": scope, "commit": "HEAD"}),
        ));
        calls.push(("librarian", json!({"action": "context", "scope": scope})));
    }
    for (tool, args) in calls {
        let key = format!("{tool}.x");
        let err = run(&ctx, &key, args.clone())
            .await
            .expect_err(&format!("{args}: refused"));
        assert_no_project_refusal(&args.to_string(), &message(err, &key));
    }
}

/// `link_scan write=true` with no project is refused and writes no old `cites` edge.
/// Mutation: let `link_scan` fall to its old scanner for a Checkout context with no project.
#[tokio::test]
async fn link_scan_write_true_with_no_project_writes_no_old_edge() {
    let (tmp, ctx) = no_project_ctx();
    let snapshot = catalog_snapshot(&ctx, tmp.path());

    for args in [
        json!({"action": "link_scan", "write": true}),
        json!({"action": "link_scan", "write": true, "scope": "all"}),
        json!({"action": "link_scan", "write": true, "scope": "repo"}),
    ] {
        let err = run(&ctx, "librarian.link_scan", args.clone())
            .await
            .expect_err("refused");
        assert_no_project_refusal(&args.to_string(), &message(err, "link_scan"));
    }
    assert_eq!(catalog_snapshot(&ctx, tmp.path()), snapshot, "the catalog");
}

/// `status`, `reindex` and `audit_log` report the state: a Checkout context with no project does
/// not get the no-project read refusal from any of them. `doctor` reads the checkout's documents
/// and is refused (`doctor_with_no_current_project_refuses_in_one_line`).
#[tokio::test]
async fn status_reindex_and_audit_log_with_no_project_are_not_gated() {
    let (_tmp, ctx) = no_project_ctx();

    for action in ["status", "reindex", "audit_log"] {
        let result = super::librarian::Librarian
            .call(&ctx, json!({"action": action}))
            .await;
        let text = match result {
            Ok(v) => v.to_string(),
            Err(e) => format!("{e:#}"),
        };
        assert!(
            !text.contains("no project is active, so there is no checkout"),
            "{action} is gated: {text}"
        );
    }
}

/// A context that does not read derived (`Absent`) with no project gets no no-project refusal from
/// the door; `find` refuses it as a context that does not read the derived index.
#[tokio::test]
async fn an_absent_context_with_no_project_is_refused_as_not_reading_the_index() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    let cat = Catalog::open_in_memory().unwrap();
    artifact::upsert(
        &cat,
        &super::find_derived::find_derived_tests::old_row(&root, "docs/plan.md", OLD_ONLY),
    )
    .unwrap();
    let ctx = TestToolContextBuilder::new(cat).build();
    assert!(ctx.current_project.is_none());

    assert!(derived_checkout_for_read(&ctx).unwrap().is_none());
    let err = super::artifact::Artifact
        .call(&ctx, json!({"action": "find", "scope": "all"}))
        .await
        .expect_err("a context that does not read the derived index is refused");
    let text = format!("{err:#}");
    assert!(text.contains("does not read the derived index"), "{text}");
    assert!(!text.contains("no project is active"), "{text}");
    assert!(!text.contains(OLD_ONLY), "{text}");
}

// E7e-2: a hex id the derived index does not hold refuses in a Checkout context.

/// The four verbs that take a hex id, each with the call that reaches it through the door.
fn hex_id_reads(id: &str) -> Vec<(&'static str, Value)> {
    vec![
        ("doc.get", json!({"action": "get", "id": id})),
        (
            "doc.graph",
            json!({"action": "graph", "id": id, "depth": 1}),
        ),
        (
            "doc.state_at",
            json!({"action": "state_at", "id": id, "timestamp": 9_999_999_999_999i64}),
        ),
        ("doc.event_list", json!({"action": "event_list", "id": id})),
    ]
}

/// Drop every table of the old catalog but `artifact`, the one table the id lookup reads.
fn drop_every_table_but_artifact(ctx: &ToolContext) {
    let cat = ctx.catalog.lock();
    let tables: Vec<String> = cat
        .conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        tables.len() > 5 && tables.iter().any(|t| t == "artifact"),
        "the catalog has tables to drop, and the `artifact` one to keep: {tables:?}"
    );
    cat.conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    for table in tables.iter().filter(|t| t.as_str() != "artifact") {
        let _ = cat
            .conn
            .execute_batch(&format!("DROP TABLE IF EXISTS \"{table}\""));
    }
    let events: i64 = cat
        .conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'events'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(events, 0, "the other tables are gone");
}

/// A hex id of a row under neither root of an opted-in checkout refuses for `get`, `graph`,
/// `state_at` and `event_list` with the not-held text, names no absolute path, and reads no old
/// table but the row's own: with every other catalog table dropped the call still refuses.
/// Mutation: return the old catalog for the outside row in `read_by_hex`.
#[tokio::test]
async fn a_hex_id_of_a_row_under_neither_root_refuses_for_get_graph_state_at_and_event_list() {
    let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
    let elsewhere = root.parent().unwrap().join("other-repo");
    let outside = super::testfixture::id_at(&elsewhere, "docs/far.md");
    let cat = Catalog::open_in_memory().unwrap();
    artifact::upsert(
        &cat,
        &super::find_derived::find_derived_tests::old_row(&elsewhere, "docs/far.md", OLD_ONLY),
    )
    .unwrap();
    let ctx = TestToolContextBuilder::new(cat)
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .build();
    drop_every_table_but_artifact(&ctx);

    for (key, args) in hex_id_reads(&outside) {
        let err = run(&ctx, key, args)
            .await
            .expect_err(&format!("{key}: refused"));
        let msg = message(err, key);
        assert!(
            msg.contains(&super::doc_ref::hex_not_held_where_instead()),
            "{key}: {msg}"
        );
        assert!(!msg.contains("no such table"), "{key}: {msg}");
        assert!(!msg.contains(OLD_ONLY), "{key}: {msg}");
        assert!(
            !msg.contains(root.to_str().unwrap()) && !msg.contains(elsewhere.to_str().unwrap()),
            "{key}: no absolute path: {msg}"
        );
    }
}

/// A hex id of a file of the checkout that the key space keeps out of the index refuses with the
/// outside-the-key-space text.
/// Mutation: give the skipped file the not-held text in `read_by_hex`.
#[tokio::test]
async fn a_hex_id_of_a_skipped_file_refuses_with_the_not_indexed_text() {
    let (_tmp, root) = opted_in(&[
        (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
        ("contrib/vendor.md", "# Vendor\n"),
        ("docs/plan.md", "# Plan\n"),
    ]);
    let id = super::testfixture::id_at(&root, "contrib/vendor.md");
    let cat = Catalog::open_in_memory().unwrap();
    artifact::upsert(
        &cat,
        &super::find_derived::find_derived_tests::old_row(&root, "contrib/vendor.md", OLD_ONLY),
    )
    .unwrap();
    let ctx = TestToolContextBuilder::new(cat)
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .build();

    for (key, args) in hex_id_reads(&id) {
        let err = run(&ctx, key, args)
            .await
            .expect_err(&format!("{key}: refused"));
        let msg = message(err, key);
        assert!(
            msg.contains(&super::doc_ref::outside_key_space_where_instead()),
            "{key}: {msg}"
        );
        assert!(!msg.contains(OLD_ONLY), "{key}: {msg}");
        assert!(!msg.contains(root.to_str().unwrap()), "{key}: {msg}");
    }
}

/// A `get` in a linked-worktree session carries no `overlay_hint`, even where a `worktree_of` link
/// names a row of the worktree as the shadow of the main row it reads.
/// Mutation: re-add the overlay hint block to `get::call`.
#[tokio::test]
async fn a_get_in_a_worktree_session_has_no_overlay_hint() {
    use crate::librarian::catalog::links::{self, LinkRow};
    use crate::librarian::derived::testkit::linked_worktree;
    use crate::librarian::tools::worktree::LINEAGE_REL;

    let (_tmp, main, wt, project) =
        linked_worktree(&[("docs/plan.md", "# Plan\n"), ("docs/other.md", "# Other\n")]);
    let main_id = super::testfixture::id_at(&main, "docs/plan.md");
    let shadow_id = super::testfixture::id_at(&wt, "docs/other.md");
    let ctx = derived_ctx(
        project,
        &[
            super::find_derived::find_derived_tests::old_row(&main, "docs/plan.md", "Main"),
            super::find_derived::find_derived_tests::old_row(&wt, "docs/other.md", "Shadow"),
        ],
    );
    links::insert(
        &ctx.catalog.lock(),
        &LinkRow {
            src_id: shadow_id,
            dst_id: main_id.clone(),
            rel: LINEAGE_REL.into(),
            created_at: 0,
        },
    )
    .unwrap();

    let out = run(&ctx, "doc.get", json!({"action": "get", "id": main_id}))
        .await
        .unwrap();
    assert!(out.get("overlay_hint").is_none(), "{out}");
}

/// The not-held refusal says what a CLI caller can do as well as `workspace=`, once, in one line,
/// and names no absolute path.
#[test]
fn the_not_held_refusal_names_the_cli_remedy_once() {
    let text = super::doc_ref::hex_not_held_where_instead();
    assert!(text.contains("workspace="), "{text}");
    assert!(text.contains("--project"), "{text}");
    assert_eq!(text.matches("--project").count(), 1, "{text}");
    assert!(!text.contains('\n'), "{text}");
    assert!(!text.contains("/home") && !text.contains("/tmp"), "{text}");
}
