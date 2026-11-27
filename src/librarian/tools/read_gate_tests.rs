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
        ("doc.gather", json!({"action": "gather", "id": id})),
        ("doc.list_stale", json!({"action": "list_stale"})),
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
            "librarian.legibility_scan",
            json!({"action": "legibility_scan"}),
        ),
        (
            "librarian.audit_doc_refs",
            json!({"action": "audit_doc_refs"}),
        ),
    ]
}

/// The read verbs this gate leaves out, each with why.
const EXCLUDED: [(&str, &str); 4] = [
    (
        "librarian.doctor",
        "reports the state instead of refusing (E7e-1 Task 3)",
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
/// `list_stale` or `tracker_design` (the verbs that own their gate); the `id` reads are refused by
/// the door first, and their own gates are pinned by
/// `the_id_reads_refuse_without_the_door_in_front_of_them`.
#[tokio::test]
async fn a_read_on_a_checkout_that_has_not_opted_in_refuses_for_every_read_verb() {
    let (_tmp, root, ctx, id) = not_opted_in();
    let snapshot = catalog_snapshot(&ctx, &root);
    let plan = std::fs::read(root.join("docs/plan.md")).unwrap();

    let refused = refusals(&ctx, &id).await;

    assert!(refused.len() >= 12, "the table is not vacuous: {refused:?}");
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

    for action in ["get", "graph", "state_at", "event_list", "gather"] {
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

/// A context that does not read derived (`Absent`) or has no project is no refusal: the caller
/// keeps its own handling.
#[test]
fn a_context_without_derived_reads_or_without_a_project_is_not_refused() {
    let (_tmp, root, _ctx, _id) = not_opted_in();
    let absent = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(Arc::new(plain(&root)))
        .build();
    assert!(derived_checkout_for_read(&absent).unwrap().is_none());
    let no_project = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_derived_reads()
        .build();
    assert!(derived_checkout_for_read(&no_project).unwrap().is_none());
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
    // `event_list` is `timeline`, `gather` is `refresh`: the table names the doc action.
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
    assert!(gated.len() >= 12, "{gated:?}");
    assert!(
        gated.iter().filter(|k| k.starts_with("doc.")).count() >= 7,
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
/// `Artifact` door in front of them (`legibility_scan` and `audit_doc_refs` call them so): each is
/// called directly with well-formed arguments.
/// Mutation: revert `get_derived::subject`, `derived_read::with_subject` or `refresh::call` to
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
        (
            "refresh",
            super::refresh::call(&ctx, json!({"action": "gather", "id": id})).await,
        ),
    ];
    assert_eq!(calls.len(), 5);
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
    {
        let cat = ctx.catalog.lock();
        let tables: Vec<String> = cat
            .conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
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

    let refused = refusals(&ctx, &id).await;

    assert!(refused.len() >= 12, "{refused:?}");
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
