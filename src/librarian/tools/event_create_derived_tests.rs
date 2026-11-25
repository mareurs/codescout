//! The derived arm of `doc(event_create)` (E6b Task 10: R10, R17, R26). On an opted-in checkout
//! the document, each `also_mutates` target and a `superseded_by` target resolve over the derived
//! index in one read; every refusal that needs no row runs first; then each foreign-key end gets its
//! row through `ensure_old_row`; then the file writes (a `status_change` or `field_patch`, or the
//! text twin of a home document) with no catalog lock held; then one short transaction
//! records the event. A failed row write puts back every file written. No refusal names an absolute
//! path or `reindex`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::ToolContext;
use super::{artifact::Artifact, TestToolContextBuilder, Tool};
use crate::librarian::catalog::{artifact, events, Catalog};
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::tools::testfixture::{
    break_derived_index, catalog_snapshot, derived_ctx, id_at, old_arm_legs, plain,
    BROKEN_INDEX_REFUSAL,
};

const PLAN: &str = "docs/plan.md";
const PLAN_TEXT: &str = "---\nkind: spec\ntitle: Plan\nstatus: draft\n---\n\n# Plan\n";
const SPEC: &str = "docs/specs/spec.md";
const SPEC_TEXT: &str = "---\nkind: spec\ntitle: Spec\nstatus: draft\n---\n\n# Spec\n";
const A: &str = "docs/a.md";
const A_TEXT: &str = "---\nkind: spec\ntitle: A\nstatus: draft\n---\n\n# A\n";
const B: &str = "docs/b.md";
const B_TEXT: &str = "---\nkind: spec\ntitle: B\nstatus: draft\n---\n\n# B\n";
/// A document that takes a text twin (it carries the flag, which no rule reads any longer).
const NOTES: &str = "docs/notes.md";
const NOTES_TEXT: &str =
    "---\nkind: spec\ntitle: Notes\nstatus: active\nsingle_writer: true\n---\n\n# Notes\n";
/// A ledger: a note on it gets no text twin.
const LEDGER: &str = "docs/trackers/log.md";
const LEDGER_TEXT: &str = "---\nkind: tracker\ntitle: Log\nstatus: active\nsingle_writer: true\nentry_prefix: F\n---\n\n# Log\n";
/// A lifecycle entry: its status, title and tags are written by `doc(update)` alone.
const ENTRY: &str = "docs/trackers/ledgers/bugs/2026-01-01-broken.md";
const ENTRY_KEY: &str = "2026-01-01-broken";
const ENTRY_TEXT: &str = "---\nkind: bug\ntitle: Broken\nstatus: open\n---\n\n# Broken\n";

/// The keys of the old arm's answer (`event_create.rs`), which the derived answer has too.
const ANSWER_KEYS: [&str; 5] = [
    "anchor_commit",
    "event_id",
    "head_commit",
    "parent_event_id",
    "text_twin",
];

async fn event(ctx: &ToolContext, id: &str, event: Value) -> anyhow::Result<Value> {
    Artifact
        .call(
            ctx,
            json!({"action": "event_create", "id": id, "event": event}),
        )
        .await
}

fn note(text: &str) -> Value {
    json!({"kind": "note", "payload": {"text": text}})
}

/// The refusal text of a failed call: message and hint.
fn refusal(result: anyhow::Result<Value>) -> String {
    format!("{:#}", result.expect_err("the event must be refused"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn count(ctx: &ToolContext, table: &str) -> i64 {
    ctx.catalog
        .lock()
        .conn
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

/// An opted-in checkout holding `files`, and a session in it whose old catalog is empty.
fn derived(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let (tmp, root) = opted_in(files);
    let ctx = derived_ctx(plain(&root), &[]);
    (tmp, root, ctx)
}

/// The row the old indexer makes for the file `rel` under `root`, with its slug; its id.
fn index_row(cat: &Catalog, root: &Path, rel: &str) -> String {
    let reader = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_current_project(Arc::new(plain(root)))
        .build();
    let facts = super::old_row::OldRowFacts::read(&reader, &root.join(rel), rel, "repo").unwrap();
    let row = facts.new_row();
    artifact::insert_new(cat, &row).unwrap();
    artifact::ensure_slug(&cat.conn, &row.id).unwrap();
    row.id
}

/// The event row `id`: `(artifact_id, kind)`.
fn event_row(ctx: &ToolContext, id: &str) -> Option<(String, String)> {
    use rusqlite::OptionalExtension;
    ctx.catalog
        .lock()
        .conn
        .query_row(
            "SELECT artifact_id, kind FROM events WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap()
}

/// The `dst_artifact_id` of every `mutates` edge of the event `id`, sorted.
fn mutates_of(ctx: &ToolContext, id: &str) -> Vec<String> {
    let cat = ctx.catalog.lock();
    let mut stmt = cat
        .conn
        .prepare(
            "SELECT dst_artifact_id FROM event_edges WHERE src_event_id = ?1 AND rel = 'mutates' \
             ORDER BY dst_artifact_id",
        )
        .unwrap();
    stmt.query_map([id], |r| r.get(0))
        .unwrap()
        .collect::<Result<Vec<String>, _>>()
        .unwrap()
}

/// The kinds of the events of the row `id`, oldest first.
fn kinds_of(ctx: &ToolContext, id: &str) -> Vec<String> {
    let cat = ctx.catalog.lock();
    let mut kinds: Vec<String> = events::timeline_for_artifact(&cat, id, None, None, 100)
        .unwrap()
        .into_iter()
        .map(|e| e.kind)
        .collect();
    kinds.reverse();
    kinds
}

/// A trigger that refuses every insert into `events` but a `worktree_fork`.
fn trip_event_inserts(ctx: &ToolContext) {
    ctx.catalog
        .lock()
        .conn
        .execute_batch(
            "CREATE TRIGGER event_tripwire BEFORE INSERT ON events
             WHEN NEW.kind != 'worktree_fork'
             BEGIN SELECT RAISE(ABORT, 'event tripwire'); END;",
        )
        .unwrap();
}

/// No text names `reindex` or any of `paths`.
fn assert_names_no_path(texts: &[String], paths: &[&Path]) {
    for msg in texts {
        assert!(!msg.contains("reindex"), "{msg}");
        for path in paths {
            for spelled in [
                path.display().to_string(),
                crate::util::fs::to_forward_slash(path),
            ] {
                assert!(!msg.contains(&spelled), "names a path: {msg}");
            }
        }
        assert!(!msg.contains("/tmp") && !msg.contains("/dev/shm"), "{msg}");
    }
}

/// Make the file at `path` read-only; `false` when this user can write it anyway (so a refused
/// write cannot be set up), the file then made writable again.
fn make_read_only(path: &Path) -> bool {
    let mut perms = std::fs::metadata(path).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(path, perms).unwrap();
    if std::fs::OpenOptions::new().write(true).open(path).is_ok() {
        make_writable(path);
        return false;
    }
    true
}

#[allow(clippy::permissions_set_readonly_false)]
fn make_writable(path: &Path) {
    let mut perms = std::fs::metadata(path).unwrap().permissions();
    perms.set_readonly(false);
    std::fs::set_permissions(path, perms).unwrap();
}

/// Review Focus 6: an event by key on a document the old catalog has no row for is recorded, on a
/// row made at the document's own path; the answer has the old arm's keys.
#[tokio::test]
async fn event_create_by_key_on_a_document_with_no_row_records_the_event_and_rows_it_at_its_path() {
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT)]);

    let out = event(&ctx, "plan", note("first")).await.unwrap();

    let mut keys: Vec<&str> = out
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ANSWER_KEYS, "{out}");
    assert_eq!(out["text_twin"], json!("written"), "{out}");
    assert_eq!(out["parent_event_id"], Value::Null, "{out}");
    let id = id_at(&root, PLAN);
    let row = artifact::get(&ctx.catalog.lock(), &id)
        .unwrap()
        .expect("a row at the document's path");
    assert_eq!(row.abs_path, root.join(PLAN));
    assert_eq!(
        event_row(&ctx, out["event_id"].as_str().unwrap()),
        Some((id, "note".to_string()))
    );
    assert_eq!(count(&ctx, "artifact"), 1);
    assert_eq!(read(&root.join(PLAN)).matches("<!-- event ").count(), 1);
}

/// Review Focus 6: `also_mutates` targets with no rows get rows, and the event a `mutates` edge
/// to each, with no foreign-key error.
#[tokio::test]
async fn also_mutates_keys_with_no_rows_get_rows_and_edges() {
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT), (A, A_TEXT), (B, B_TEXT)]);
    let mut ev = note("touches two");
    ev["also_mutates"] = json!(["a", "[[b]]"]);

    let out = event(&ctx, "plan", ev).await.unwrap();

    assert_eq!(count(&ctx, "artifact"), 3, "{out}");
    let event_id = out["event_id"].as_str().unwrap();
    let mut expected = vec![id_at(&root, A), id_at(&root, B)];
    expected.sort();
    assert_eq!(mutates_of(&ctx, event_id), expected);
    assert_eq!(
        event_row(&ctx, event_id).unwrap().0,
        id_at(&root, PLAN),
        "the event is on the document's row"
    );
}

/// A `superseded_by` target with no row gets one, and the document a `supersedes` link to it. A
/// target that has a row keeps it: refreshed, never upserted (its `created_at`, `source` and events
/// stay).
#[tokio::test]
async fn a_superseded_by_target_with_no_row_gets_a_row_and_a_supersedes_link() {
    let links = |ctx: &ToolContext| -> Vec<(String, String, String)> {
        let cat = ctx.catalog.lock();
        let mut stmt = cat
            .conn
            .prepare("SELECT src_id, dst_id, rel FROM artifact_link ORDER BY dst_id")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    let superseded_by =
        |target: &str| json!({"kind": "superseded_by", "payload": {"target_artifact_id": target}});

    // No row for either end.
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT), (A, A_TEXT)]);
    event(&ctx, "plan", superseded_by("a")).await.unwrap();
    assert_eq!(count(&ctx, "artifact"), 2);
    assert_eq!(
        links(&ctx),
        vec![(
            id_at(&root, PLAN),
            id_at(&root, A),
            "supersedes".to_string()
        )]
    );

    // The target has a row: kept, refreshed.
    let (_tmp2, root2) = opted_in(&[(PLAN, PLAN_TEXT), (A, A_TEXT)]);
    let target = artifact::TestArtifactRowBuilder::new(&id_at(&root2, A))
        .with_abs_path(root2.join(A))
        .with_source("custom")
        .with_created_at(7)
        .with_file_sha256("stale")
        .build();
    let ctx2 = derived_ctx(plain(&root2), std::slice::from_ref(&target));
    events::insert(
        &ctx2.catalog.lock(),
        &events::TestEventRowBuilder::new(&target.id, "note")
            .with_id("01J00000000000000000000OLD")
            .with_created_at(1)
            .build(),
    )
    .unwrap();

    event(&ctx2, "plan", superseded_by("a")).await.unwrap();

    let kept = artifact::get(&ctx2.catalog.lock(), &target.id)
        .unwrap()
        .expect("the target's row stays");
    assert_eq!(kept.created_at, 7, "never upserted");
    assert_eq!(kept.source.as_deref(), Some("custom"), "never upserted");
    assert_eq!(
        kept.file_sha256,
        crate::librarian::util::sha_of_bytes(A_TEXT.as_bytes()),
        "refreshed from the file"
    );
    assert_eq!(kinds_of(&ctx2, &target.id), ["note"], "its event stays");
    assert_eq!(
        links(&ctx2),
        vec![(
            id_at(&root2, PLAN),
            target.id.clone(),
            "supersedes".to_string()
        )]
    );
}

/// R10, R3, I-1: a note on a single-writer document writes its text twin into the session's own
/// checkout: in a linked worktree the worktree's file, forked with lineage (the default parent is
/// the `worktree_fork` event), while the main checkout's file and row stay byte-identical.
#[tokio::test]
async fn a_note_on_a_single_writer_document_writes_the_twin_in_the_session_checkout() {
    // The main checkout.
    let (_tmp, root, ctx) = derived(&[(NOTES, NOTES_TEXT)]);
    let out = event(&ctx, "notes", note("in main")).await.unwrap();
    assert_eq!(out["text_twin"], json!("written"), "{out}");
    let text = read(&root.join(NOTES));
    assert!(
        text.contains("## Events") && text.contains(out["event_id"].as_str().unwrap()),
        "{text}"
    );
    let row = artifact::get(&ctx.catalog.lock(), &id_at(&root, NOTES))
        .unwrap()
        .unwrap();
    assert_eq!(
        row.file_sha256,
        crate::librarian::util::sha_of_bytes(text.as_bytes()),
        "the row describes the file as written"
    );

    // A linked worktree whose main checkout has a row for the document.
    let (_wtmp, main, wt, project) = linked_worktree(&[(NOTES, NOTES_TEXT)]);
    let main_id = id_at(&main, NOTES);
    let main_row = artifact::TestArtifactRowBuilder::new(&main_id)
        .with_abs_path(main.join(NOTES))
        .build();
    let wctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let main_before = std::fs::read(main.join(NOTES)).unwrap();
    let main_row_before = artifact::get(&wctx.catalog.lock(), &main_id).unwrap();

    let out = event(&wctx, "notes", note("in the worktree"))
        .await
        .unwrap();

    assert_eq!(out["text_twin"], json!("written"), "{out}");
    let wt_text = read(&wt.join(NOTES));
    assert!(
        wt_text.contains(out["event_id"].as_str().unwrap()),
        "{wt_text}"
    );
    assert_eq!(std::fs::read(main.join(NOTES)).unwrap(), main_before);
    assert_eq!(
        artifact::get(&wctx.catalog.lock(), &main_id).unwrap(),
        main_row_before,
        "the main row is unchanged"
    );
    let shadow_id = id_at(&wt, NOTES);
    assert_eq!(kinds_of(&wctx, &shadow_id), ["worktree_fork", "note"]);
    let fork = events::timeline_for_artifact(&wctx.catalog.lock(), &shadow_id, None, None, 100)
        .unwrap()
        .into_iter()
        .find(|e| e.kind == "worktree_fork")
        .unwrap();
    assert_eq!(out["parent_event_id"], json!(fork.id), "{out}");
}

/// A `status_change` writes the file, then the rows: the document's row describes the file as
/// written, and the event is on it.
#[tokio::test]
async fn a_status_change_event_writes_the_file_then_the_row() {
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT)]);

    let out = event(
        &ctx,
        "plan",
        json!({"kind": "status_change", "payload": {"to": "active"}}),
    )
    .await
    .unwrap();

    let text = read(&root.join(PLAN));
    assert!(text.contains("status: active"), "{text}");
    let id = id_at(&root, PLAN);
    let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
    assert_eq!(row.status, "active");
    assert_eq!(
        row.file_sha256,
        crate::librarian::util::sha_of_bytes(text.as_bytes())
    );
    assert_eq!(
        event_row(&ctx, out["event_id"].as_str().unwrap()),
        Some((id, "status_change".to_string()))
    );
    assert_eq!(
        out["text_twin"],
        json!("skipped: kind has no text twin"),
        "{out}"
    );
}

/// I-8, N-1: a `status_change`, or a `field_patch` of `title`, on a lifecycle entry is refused
/// before anything is written, whether or not any checkout has a row for it: in the main checkout
/// (no row), and in a worktree whose main checkout has one (no shadow, no `worktree_fork` event, no
/// `worktree_of` link).
#[tokio::test]
async fn a_status_change_on_an_entry_is_refused() {
    let calls = [
        json!({"kind": "status_change", "payload": {"to": "fixed"}}),
        json!({"kind": "field_patch", "payload": {"field": "title", "to": "Other"}}),
    ];
    let refused = |msg: &str| {
        assert!(
            msg.contains("an entry's status is written by doc(action=\"update\")")
                && msg.contains("to change an entry's status"),
            "{msg}"
        );
    };

    let (_tmp, root, ctx) = derived(&[(ENTRY, ENTRY_TEXT)]);
    let snapshot = catalog_snapshot(&ctx, &root);
    for call in &calls {
        refused(&refusal(event(&ctx, ENTRY_KEY, call.clone()).await));
    }
    assert_eq!(read(&root.join(ENTRY)), ENTRY_TEXT);
    assert_eq!(catalog_snapshot(&ctx, &root), snapshot, "no row, no event");
    assert_eq!(count(&ctx, "artifact"), 0);

    let (_wtmp, main, wt, project) = linked_worktree(&[(ENTRY, ENTRY_TEXT)]);
    let main_row = artifact::TestArtifactRowBuilder::new(&id_at(&main, ENTRY))
        .with_abs_path(main.join(ENTRY))
        .build();
    let wctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let snapshot = catalog_snapshot(&wctx, &main);
    for call in &calls {
        refused(&refusal(event(&wctx, ENTRY_KEY, call.clone()).await));
    }
    assert_eq!(read(&wt.join(ENTRY)), ENTRY_TEXT);
    assert_eq!(read(&main.join(ENTRY)), ENTRY_TEXT);
    assert_eq!(
        catalog_snapshot(&wctx, &main),
        snapshot,
        "no shadow, no worktree_fork event, no worktree_of link"
    );
    assert_eq!(count(&wctx, "events"), 0);
    assert_eq!(count(&wctx, "artifact_link"), 0);
}

/// E7b-1 R3: a note on a ledger (flagged or not) is refused before any write: the file keeps its
/// bytes, no event row and no `artifact` row is made, and the refusal names the document and why.
#[tokio::test]
async fn a_note_on_a_ledger_is_refused_and_writes_nothing() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, LEDGER_TEXT)]);

    let msg = refusal(event(&ctx, "log", note("ledger")).await);

    assert!(msg.contains(&format!("`{LEDGER}`")), "{msg}");
    assert!(msg.contains("a ledger"), "{msg}");
    assert!(msg.contains("codescout box <key> add"), "{msg}");
    assert_eq!(read(&root.join(LEDGER)), LEDGER_TEXT);
    assert_eq!(count(&ctx, "events"), 0);
    assert_eq!(count(&ctx, "artifact"), 0, "no row was ensured");
    assert_names_no_path(&[msg], &[&root]);
}

/// E7b-1 R3: the same for a collection index.
#[tokio::test]
async fn a_note_on_a_collection_index_is_refused_and_writes_nothing() {
    const INDEX: &str = "docs/index.md";
    const INDEX_TEXT: &str = "---\nkind: collection\ntitle: Index\n---\n\n# Index\n";
    let (_tmp, root, ctx) = derived(&[(INDEX, INDEX_TEXT)]);

    let msg = refusal(event(&ctx, "index", note("x")).await);

    assert!(msg.contains(&format!("`{INDEX}`")), "{msg}");
    assert!(msg.contains("a collection index"), "{msg}");
    assert_eq!(read(&root.join(INDEX)), INDEX_TEXT);
    assert_eq!(count(&ctx, "events"), 0);
    assert_eq!(count(&ctx, "artifact"), 0, "no row was ensured");
}

/// E7b-1 R3: an `also_mutates` target the grammar cannot name (a hex id outside the key space)
/// leaves the twin without a `mutates` line, so the event is refused and nothing is written.
#[tokio::test]
async fn a_note_whose_also_mutates_target_has_no_key_is_refused() {
    let (_tmp, root) = opted_in(&[
        (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
        ("contrib/vendor.md", "# Vendor\n"),
        (NOTES, NOTES_TEXT),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);
    let vendor = index_row(&ctx.catalog.lock(), &root, "contrib/vendor.md");
    let artifacts = count(&ctx, "artifact");
    let mut ev = note("touches vendor");
    ev["also_mutates"] = json!([vendor]);

    let msg = refusal(event(&ctx, "notes", ev).await);

    assert!(msg.contains("target not nameable: "), "{msg}");
    assert!(msg.contains("outside the key space"), "{msg}");
    assert!(msg.contains(&format!("`{NOTES}`")), "{msg}");
    assert_eq!(read(&root.join(NOTES)), NOTES_TEXT);
    assert_eq!(count(&ctx, "events"), 0);
    assert_eq!(count(&ctx, "artifact"), artifacts, "no row was ensured");
}

/// E7b-1 R3: a document that cannot be read has no text to judge, so the note is refused.
#[tokio::test]
async fn a_note_on_an_unreadable_document_is_refused() {
    // The index never lists a file the user cannot read or one that is not UTF-8, so the check
    // that guards a race is called directly: a link to a file outside the checkout, which the read
    // door refuses.
    #[cfg(unix)]
    {
        let (_tmp, root, ctx) = derived(&[(NOTES, NOTES_TEXT)]);
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("outside.md");
        std::fs::write(&target, NOTES_TEXT).unwrap();
        std::fs::remove_file(root.join(NOTES)).unwrap();
        std::os::unix::fs::symlink(&target, root.join(NOTES)).unwrap();

        let err = super::event_create_derived::preflight_twin(
            &ctx,
            NOTES,
            &root.join(NOTES),
            "note",
            &Ok(Vec::new()),
        )
        .expect_err("an unreadable document is refused");
        let msg = format!("{err:#}");

        assert!(msg.contains("document unreadable"), "{msg}");
        assert!(msg.contains(&format!("`{NOTES}`")), "{msg}");
        assert_names_no_path(&[msg], &[&root, outside.path()]);
        // A kind with no twin is not asked.
        super::event_create_derived::preflight_twin(
            &ctx,
            NOTES,
            &root.join(NOTES),
            "status_change",
            &Ok(Vec::new()),
        )
        .unwrap();
    }
}

/// Review Focus 1: a `status_change` has no text twin, so a ledger still takes its field.
#[tokio::test]
async fn a_status_change_on_a_ledger_still_writes_its_field() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, LEDGER_TEXT)]);

    let out = event(
        &ctx,
        "log",
        json!({"kind": "status_change", "payload": {"to": "paused"}}),
    )
    .await
    .unwrap();

    assert!(read(&root.join(LEDGER)).contains("status: paused"));
    assert_eq!(
        out["text_twin"],
        json!("skipped: kind has no text twin"),
        "{out}"
    );
    assert_eq!(count(&ctx, "events"), 1);
}

/// Review Focus 2: a ledger that code also reads is skipped with the O2 reason (O2 runs first),
/// and its row is written.
#[tokio::test]
async fn a_note_on_a_ledger_that_code_reads_is_skipped_not_refused() {
    const REL: &str = ".codescout/log.md";
    let (_tmp, root, ctx) = derived(&[(REL, LEDGER_TEXT)]);
    let key = crate::librarian::identity::key::key_of(REL).unwrap();

    let out = event(&ctx, key.as_str(), note("x")).await.unwrap();

    let twin = out["text_twin"].as_str().unwrap();
    assert!(
        twin.starts_with("skipped: ")
            && twin.contains(crate::librarian::catalog::event_text::TWIN_READ_BY_PROGRAM),
        "{out}"
    );
    assert_eq!(read(&root.join(REL)), LEDGER_TEXT);
    assert_eq!(count(&ctx, "events"), 1);
}

/// Review Focus 3: a refused note in a linked worktree, for a document the main checkout has a row
/// for, forks nothing: no shadow row, no `worktree_fork` event, no file change.
#[tokio::test]
async fn a_refused_note_in_a_linked_worktree_forks_nothing() {
    let (_wtmp, main, wt, project) = linked_worktree(&[(LEDGER, LEDGER_TEXT)]);
    let main_row = artifact::TestArtifactRowBuilder::new(&id_at(&main, LEDGER))
        .with_abs_path(main.join(LEDGER))
        .build();
    let wctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let snapshot = catalog_snapshot(&wctx, &main);

    let msg = refusal(event(&wctx, "log", note("x")).await);

    assert!(msg.contains("a ledger"), "{msg}");
    assert_eq!(read(&wt.join(LEDGER)), LEDGER_TEXT);
    assert_eq!(read(&main.join(LEDGER)), LEDGER_TEXT);
    assert_eq!(
        catalog_snapshot(&wctx, &main),
        snapshot,
        "no shadow, no worktree_fork event, no worktree_of link"
    );
    assert_eq!(count(&wctx, "events"), 0);
    assert_eq!(count(&wctx, "artifact_link"), 0);
}

/// O2: a note on a document that code or a harness reads by its content (a dot directory, a root
/// `CLAUDE.md` or `AGENTS.md`, a page of an mdBook) records its row and writes no section: the
/// text is a program's input, so no event is spliced into it.
#[tokio::test]
async fn a_note_on_a_document_a_harness_reads_records_the_row_and_skips_the_twin() {
    let plain_text = "# Page\n\nbody\n";
    let book = ("docs/manual/book.toml", "[book]\ntitle = \"M\"\n");
    for (rel, read_by_program) in [
        ("CLAUDE.md", true),
        ("AGENTS.md", true),
        (".github/pull-request-template.md", true),
        (".codescout/system-prompt.md", true),
        ("docs/manual/src/page.md", true),
        // Controls: a nested CLAUDE.md and a page beside the book source are not read so.
        ("docs/CLAUDE.md", false),
        ("docs/manual/notes.md", false),
    ] {
        let (_tmp, root, ctx) = derived(&[(rel, plain_text), book]);
        let key = crate::librarian::identity::key::key_of(rel).unwrap();
        let out = event(&ctx, key.as_str(), note("a thought")).await.unwrap();
        if read_by_program {
            assert_eq!(
                out["text_twin"],
                json!("skipped: the document is read by code or a harness, so no event section is written into it"),
                "{rel}: {out}"
            );
            assert_eq!(read(&root.join(rel)), plain_text, "{rel}");
            assert!(
                event_row(&ctx, out["event_id"].as_str().unwrap()).is_some(),
                "{rel}: the row is kept"
            );
        } else {
            assert_eq!(out["text_twin"], json!("written"), "{rel}: {out}");
        }
    }
}

/// O2: a file that an `include_str!` names is embedded in the binary, so a live note records its
/// row and writes no section; a markdown file next to it that no macro names gets the section.
#[tokio::test]
async fn a_note_on_a_file_an_include_str_names_records_the_row_and_skips_the_twin() {
    let text = "# Guide\n\nbody\n";
    let rs = "const G: &str = include_str!(\"guides/embedded.md\");\nconst U: &str = include_str!(\"../../docs/up.md\");\n";
    let files = [
        ("src/prompts/mod.rs", rs),
        ("src/prompts/guides/embedded.md", text),
        ("src/prompts/guides/free.md", text),
        ("docs/up.md", text),
    ];
    for (key, embedded) in [("embedded", true), ("free", false), ("up", true)] {
        let (_tmp, root, ctx) = derived(&files);
        let out = event(&ctx, key, note("a thought")).await.unwrap();
        let rel = if key == "up" {
            "docs/up.md".to_owned()
        } else {
            format!("src/prompts/guides/{key}.md")
        };
        if embedded {
            assert_eq!(
                out["text_twin"],
                json!("skipped: the document is read by code or a harness, so no event section is written into it"),
                "{key}: {out}"
            );
            assert_eq!(read(&root.join(&rel)), text, "{key}");
            assert!(
                event_row(&ctx, out["event_id"].as_str().unwrap()).is_some(),
                "{key}: the row is kept"
            );
        } else {
            assert_eq!(out["text_twin"], json!("written"), "{key}: {out}");
        }
    }
}

/// E7a R3: a verdict on a spec with no flag is a home: the section is written and the derived
/// `event_list`, which reads the file's sections, lists it.
#[tokio::test]
async fn a_verdict_on_a_spec_without_the_flag_writes_the_twin() {
    let (_tmp, root, ctx) = derived(&[(SPEC, SPEC_TEXT)]);

    let out = event(
        &ctx,
        "spec",
        json!({"kind": "verdict", "payload": {"outcome": "confirmed"}}),
    )
    .await
    .unwrap();

    assert_eq!(out["text_twin"], json!("written"), "{out}");
    let event_id = out["event_id"].as_str().unwrap();
    assert_eq!(
        event_row(&ctx, event_id),
        Some((id_at(&root, SPEC), "verdict".to_string()))
    );
    assert!(read(&root.join(SPEC)).contains(event_id));
    let listed = Artifact
        .call(&ctx, json!({"action": "event_list", "id": "spec"}))
        .await
        .unwrap();
    assert!(listed.to_string().contains(event_id), "{listed}");
}

/// E7a R3: a box entry (a lifecycle entry file with `entry_kind` and a `log:` list) is an event
/// home. The file gains one `### ` event section, `parse_event_sections` reads it back, and the
/// derived index of the file defines the same entries as before (the section is no entry).
#[tokio::test]
async fn event_create_on_a_box_entry_writes_an_event_section() {
    use crate::librarian::catalog::event_text::parse_event_sections;
    use crate::librarian::derived::testkit::{build_files, entry_tokens};

    const BOX_ENTRY: &str = "docs/trackers/ledgers/r/2026-10-01-a-finding.md";
    const BOX_ENTRY_TEXT: &str = "---\nkind: entry\nentry_kind: finding\ntitle: A finding\nstatus: open\nstatus_since: 2026-10-01\ncreated: 2026-10-01\nlog:\n- '2026-10-01 open created codescout:a'\n---\n\nBody.\n";
    let (_tmp, root, ctx) = derived(&[(BOX_ENTRY, BOX_ENTRY_TEXT)]);

    let out = event(&ctx, "2026-10-01-a-finding", note("seen again"))
        .await
        .unwrap();

    assert_eq!(out["text_twin"], json!("written"), "{out}");
    let text = read(&root.join(BOX_ENTRY));
    assert!(text.starts_with(BOX_ENTRY_TEXT.trim_end()), "{text}");
    assert_eq!(text.lines().filter(|l| l.starts_with("### ")).count(), 1);
    assert_eq!(text.matches("<!-- event ").count(), 1, "{text}");
    let sections = parse_event_sections(&text);
    assert_eq!(sections.len(), 1, "{text}");
    assert_eq!(sections[0].id, out["event_id"].as_str().unwrap());
    let before = build_files(&[(BOX_ENTRY, BOX_ENTRY_TEXT)]);
    let after = build_files(&[(BOX_ENTRY, &text)]);
    assert_eq!(
        entry_tokens(&after.conn, BOX_ENTRY),
        entry_tokens(&before.conn, BOX_ENTRY),
        "the derived entry rows of the file are unchanged"
    );
}

/// I-2 under I-1 (a): a note in a worktree on a document the main checkout has a row with two
/// events for forks with lineage. The history the old catalog's `state_at` replays is read under
/// the id each session's readers key the document by (`old_id_for`): the worktree's is the shadow,
/// holding the `worktree_fork` event and the note (the note its latest event); the main checkout's
/// keeps its two events; after `merge_worktree` the main checkout's holds every one of them.
#[tokio::test]
async fn state_at_in_a_worktree_after_a_typed_write_reads_the_shadow_row() {
    let (_tmp, main, wt, project) = linked_worktree(&[(PLAN, PLAN_TEXT)]);
    let main_id = id_at(&main, PLAN);
    let main_row = artifact::TestArtifactRowBuilder::new(&main_id)
        .with_abs_path(main.join(PLAN))
        .build();
    let ctx = derived_ctx(project.clone(), std::slice::from_ref(&main_row));
    for (id, at) in [
        ("01J00000000000000000000AAA", 1),
        ("01J00000000000000000000BBB", 2),
    ] {
        events::insert(
            &ctx.catalog.lock(),
            &events::TestEventRowBuilder::new(&main_id, "reviewed")
                .with_id(id)
                .with_created_at(at)
                .build(),
        )
        .unwrap();
    }

    let out = event(&ctx, "plan", note("from the worktree"))
        .await
        .unwrap();
    let note_id = out["event_id"].as_str().unwrap().to_string();

    let wt_id = super::doc_ref::old_id_for(&ctx, &project, PLAN).unwrap();
    assert_eq!(
        wt_id,
        id_at(&wt, PLAN),
        "the worktree's readers key the shadow"
    );
    assert_eq!(kinds_of(&ctx, &wt_id), ["worktree_fork", "note"]);
    {
        let cat = ctx.catalog.lock();
        let shadow = artifact::get(&cat, &wt_id).unwrap().unwrap();
        let state = super::state_at::replay_state_at(&cat, &shadow, i64::MAX).unwrap();
        assert_eq!(
            state.latest_event_summary.as_ref().map(|e| e["id"].clone()),
            Some(json!(note_id)),
            "the worktree's state_at replays the note last"
        );
    }
    assert_eq!(
        kinds_of(&ctx, &main_id),
        ["reviewed", "reviewed"],
        "the main checkout's history is unchanged"
    );

    super::merge_worktree::call(&ctx, json!({"root": wt.to_str().unwrap()}))
        .await
        .unwrap();

    let on_main: Vec<String> =
        events::timeline_for_artifact(&ctx.catalog.lock(), &main_id, None, None, 100)
            .unwrap()
            .into_iter()
            .map(|e| e.id)
            .collect();
    for id in [
        "01J00000000000000000000AAA",
        "01J00000000000000000000BBB",
        note_id.as_str(),
    ] {
        assert!(on_main.iter().any(|e| e == id), "{id} on main: {on_main:?}");
    }
    assert!(
        artifact::get(&ctx.catalog.lock(), &wt_id)
            .unwrap()
            .is_none(),
        "the shadow is folded"
    );
}

/// M-12, R1: a broken index refuses the event and nothing is written.
#[tokio::test]
async fn a_broken_index_refuses_and_writes_nothing() {
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT), (NOTES, NOTES_TEXT)]);
    break_derived_index(&root);

    for (id, ev) in [
        ("plan", note("x")),
        (
            "plan",
            json!({"kind": "status_change", "payload": {"to": "active"}}),
        ),
        ("notes", note("x")),
    ] {
        let msg = refusal(event(&ctx, id, ev).await);
        assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{msg}");
    }
    assert_eq!(read(&root.join(PLAN)), PLAN_TEXT);
    assert_eq!(read(&root.join(NOTES)), NOTES_TEXT);
    assert_eq!(count(&ctx, "artifact"), 0);
    assert_eq!(count(&ctx, "events"), 0);
}

/// R17: a row write that fails after the file writes puts back every file the call wrote (the
/// `status_change` file write, and the text twin) and says so naming `rel_path`; the rows
/// `ensure_old_row` made stay (they name files that exist), and no event is recorded.
#[tokio::test]
async fn a_failed_row_write_restores_every_file_written() {
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT), (NOTES, NOTES_TEXT)]);
    trip_event_inserts(&ctx);

    for (id, rel, text, ev) in [
        (
            "plan",
            PLAN,
            PLAN_TEXT,
            json!({"kind": "status_change", "payload": {"to": "active"}}),
        ),
        ("notes", NOTES, NOTES_TEXT, note("twin")),
    ] {
        let msg = refusal(event(&ctx, id, ev).await);
        assert_eq!(read(&root.join(rel)), text, "{rel}: put back");
        assert!(
            msg.contains(&format!(
                "event_create on `{rel}`: the catalog write failed after "
            )) && msg.contains("event tripwire")
                && msg.contains("The document was put back as it was."),
            "{msg}"
        );
        assert!(
            artifact::get(&ctx.catalog.lock(), &id_at(&root, rel))
                .unwrap()
                .is_some(),
            "{rel}: the ensured row stays"
        );
    }
    assert_eq!(count(&ctx, "events"), 0);
}

/// The goal tracker's auto-close note of `augment` (`augment.rs`, a hex id) is recorded through
/// the derived arm: it lands on the document's row. With the index broken nothing is recorded:
/// `augment` has a derived arm too (E6b Task 11), so the merge itself is refused (R1) and no note
/// is attempted.
#[tokio::test]
async fn the_gate_check_note_of_augment_records_through_the_derived_arm() {
    const GOAL: &str = "docs/goal.md";
    const GOAL_TEXT: &str = "---\nkind: goal\ntitle: Goal\nstatus: active\n---\n\n# Goal\n";
    let gate_notes = |ctx: &ToolContext, id: &str| -> usize {
        events::timeline_for_artifact(&ctx.catalog.lock(), id, None, None, 50)
            .unwrap()
            .iter()
            .filter(|e| e.kind == "note" && e.payload.contains("\"gate_check\""))
            .count()
    };
    let close = |broken: bool| async move {
        let (tmp, root) = opted_in(&[(GOAL, GOAL_TEXT)]);
        let ctx = derived_ctx(plain(&root), &[]);
        let id = index_row(&ctx.catalog.lock(), &root, GOAL);
        super::augment::call(
            &ctx,
            json!({
                "id": id,
                "prompt": "p",
                "params": {
                    "criterion": "x",
                    "status": "active",
                    "acceptance_signals": [
                        {"description": "A", "met": true, "kind": "freeform"},
                        {"description": "B", "met": true, "kind": "freeform"}
                    ],
                    "children": [
                        {"id": "C-1", "artifact_id": "a", "title": "A",
                         "archetype": "task_list", "status": "done"},
                        {"id": "C-2", "artifact_id": "b", "title": "B",
                         "archetype": "task_list", "status": "done"}
                    ]
                }
            }),
        )
        .await
        .unwrap();
        if broken {
            break_derived_index(&root);
        }
        let merged = super::augment::call(
            &ctx,
            json!({"id": id, "merge": true, "params": {"status": "done"}}),
        )
        .await;
        (tmp, ctx, id, merged)
    };

    let (_tmp, ctx, id, merged) = close(false).await;
    merged.unwrap();
    assert_eq!(gate_notes(&ctx, &id), 1);
    let (_tmp, ctx, id, merged) = close(true).await;
    let msg = refusal(merged);
    assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{msg}");
    assert_eq!(
        gate_notes(&ctx, &id),
        0,
        "the merge was refused, so no note"
    );
}

/// E4a-R10: no refusal of the derived arm names an absolute path or `reindex`.
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    let (tmp, root, ctx) = derived(&[
        (PLAN, PLAN_TEXT),
        (NOTES, NOTES_TEXT),
        (ENTRY, ENTRY_TEXT),
        ("docs/x/dup.md", "# X\n"),
        ("docs/y/dup.md", "# Y\n"),
    ]);
    let mut texts = Vec::new();
    let mut unknown_target = note("x");
    unknown_target["also_mutates"] = json!(["nothing-has-this-key"]);
    let mut resolves_on_note = note("x");
    resolves_on_note["resolves_intent_event_id"] = json!("01J00000000000000000000XXX");
    for (id, ev) in [
        ("nothing-has-this-key", note("x")),
        ("dup", note("x")),
        ("plan", unknown_target),
        ("plan", resolves_on_note),
        (
            "plan",
            json!({"kind": "verdict", "payload": {"outcome": "confirmed"},
                   "resolves_intent_event_id": "01J00000000000000000000XXX"}),
        ),
        (
            "plan",
            json!({"kind": "field_patch", "payload": {"field": "owners", "to": "me"}}),
        ),
        (
            ENTRY_KEY,
            json!({"kind": "status_change", "payload": {"to": "fixed"}}),
        ),
    ] {
        texts.push(refusal(event(&ctx, id, ev).await));
    }
    // A file write that fails: the status change, and the twin.
    for (id, rel, ev) in [
        (
            "plan",
            PLAN,
            json!({"kind": "status_change", "payload": {"to": "active"}}),
        ),
        ("notes", NOTES, note("x")),
    ] {
        let path = root.join(rel);
        if make_read_only(&path) {
            let msg = refusal(event(&ctx, id, ev).await);
            assert!(msg.contains(&format!("`{rel}`")), "{msg}");
            texts.push(msg);
            make_writable(&path);
        } else {
            eprintln!("the failed-write case skipped: a read-only file does not bind this user");
        }
    }
    // A row write that fails after the file write.
    trip_event_inserts(&ctx);
    texts.push(refusal(
        event(
            &ctx,
            "plan",
            json!({"kind": "status_change", "payload": {"to": "active"}}),
        )
        .await,
    ));
    // A broken index.
    break_derived_index(&root);
    texts.push(refusal(event(&ctx, "plan", note("x")).await));
    // An entry from a worktree whose main checkout has a row for it.
    let (wt_tmp, main, wt, project) = linked_worktree(&[(ENTRY, ENTRY_TEXT)]);
    let main_row = artifact::TestArtifactRowBuilder::new(&id_at(&main, ENTRY))
        .with_abs_path(main.join(ENTRY))
        .build();
    let wctx = derived_ctx(project, std::slice::from_ref(&main_row));
    texts.push(refusal(
        event(
            &wctx,
            ENTRY_KEY,
            json!({"kind": "status_change", "payload": {"to": "fixed"}}),
        )
        .await,
    ));

    assert!(texts.len() >= 10, "{texts:#?}");
    assert_names_no_path(&texts, &[tmp.path(), &root, wt_tmp.path(), &main, &wt]);
}

/// A checkout that has not opted in, and an opted-in one with the rollback switch set, record
/// events as the old arm did: a note with `also_mutates`, a verdict, a `superseded_by`, a
/// `field_patch` (a text twin carries the event's id and time, which differ by clock, so they are
/// masked before the legs are compared). The two legs write alike (files and catalogs, compared by `catalog_snapshot`) and
/// answer alike once the event ids are masked. A linked worktree with the switch set forks the main
/// row as the old arm does.
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_writes_exactly_as_before() {
    let files = [(PLAN, PLAN_TEXT), (A, A_TEXT), (B, B_TEXT)];
    let [not_opted, switch, worktree] = old_arm_legs(&files);
    let ulid = regex::Regex::new(r"\b[0-9A-HJKMNP-TV-Z]{26}\b").unwrap();
    let stamp =
        regex::Regex::new(r#"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ|"created_at_ms":\d+"#).unwrap();
    let sha = regex::Regex::new(r"file_sha256=[0-9a-f]{64}").unwrap();

    let mut written = Vec::new();
    let mut answers = Vec::new();
    for leg in [&not_opted, &switch] {
        let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
        let mut with_mutates = note("touches two");
        with_mutates["also_mutates"] = json!(["a", "[[b]]"]);
        let calls = [
            ("plan", with_mutates),
            (
                "plan",
                json!({"kind": "verdict", "payload": {"outcome": "partial"}}),
            ),
            (
                "plan",
                json!({"kind": "superseded_by", "payload": {"target_artifact_id": "a"}}),
            ),
            (
                "plan",
                json!({"kind": "field_patch", "payload": {"field": "title", "to": "Renamed"}}),
            ),
        ];
        let mut leg_answers = Vec::new();
        for (id, ev) in calls {
            let out = event(ctx, id, ev.clone())
                .await
                .unwrap_or_else(|e| panic!("{label} {ev}: {e:#}"));
            leg_answers.push(ulid.replace_all(&out.to_string(), "<ulid>").into_owned());
        }
        answers.push(leg_answers);
        // A text twin carries the event's id and time, and the row's hash covers the twin:
        // mask what differs by clock, keep the rest.
        let mask = |s: &str| {
            let s = ulid.replace_all(s, "<ulid>");
            let s = stamp.replace_all(&s, "<time>");
            sha.replace_all(&s, "file_sha256=<sha>").into_owned()
        };
        let texts: Vec<String> = files
            .iter()
            .map(|(rel, _)| mask(&read(&root.join(rel))))
            .collect();
        written.push((texts, mask(&catalog_snapshot(ctx, root))));
    }
    assert!(
        written[0].0[0].contains("title: Renamed"),
        "the field_patch was written: {}",
        written[0].0[0]
    );
    assert_eq!(answers[0], answers[1], "the two legs answer alike");
    assert_eq!(written[0], written[1], "the two legs write alike");

    let out = event(&worktree.ctx, "plan", note("from the worktree"))
        .await
        .unwrap();
    let wt_root = worktree
        .ctx
        .current_project
        .as_ref()
        .unwrap()
        .git_root
        .clone();
    let shadow = id_at(&wt_root, PLAN);
    assert_eq!(
        event_row(&worktree.ctx, out["event_id"].as_str().unwrap()),
        Some((shadow, "note".to_string())),
        "the old arm forks the main row in a worktree: {out}"
    );
}

/// R26 (T10-C1): the old arm resolves its refs on entry, so keys that reach it unresolved (the
/// gate closed between the door and the verb, or a direct caller of `event_create::call`) resolve to
/// the rows' ids, never used as given: the document, an `also_mutates` item and a `superseded_by`
/// target.
#[tokio::test]
async fn event_create_resolves_keys_that_reach_its_old_arm_unresolved() {
    let [not_opted, switch, _worktree] = old_arm_legs(&[(PLAN, PLAN_TEXT), (A, A_TEXT)]);
    for leg in [&not_opted, &switch] {
        let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
        let (plan, a) = (id_at(root, PLAN), id_at(root, A));

        let out = super::event_create::call(
            ctx,
            json!({"artifact_id": "plan", "kind": "note", "payload": {"text": "direct"},
                   "also_mutates": ["[[a]]"]}),
        )
        .await
        .unwrap_or_else(|e| panic!("{label}: {e:#}"));
        let event_id = out["event_id"].as_str().unwrap();
        assert_eq!(
            event_row(ctx, event_id),
            Some((plan.clone(), "note".to_string())),
            "{label}"
        );
        assert_eq!(mutates_of(ctx, event_id), vec![a.clone()], "{label}");

        super::event_create::call(
            ctx,
            json!({"artifact_id": "[[plan]]", "kind": "superseded_by",
                   "payload": {"target_artifact_id": "a"}}),
        )
        .await
        .unwrap_or_else(|e| panic!("{label}: {e:#}"));
        let link: (String, String) = ctx
            .catalog
            .lock()
            .conn
            .query_row(
                "SELECT src_id, dst_id FROM artifact_link WHERE rel = 'supersedes'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(link, (plan, a), "{label}");
    }
}
