//! `doc(event_create)` over the derived index (E6b Task 10: R10, R17, R26). On an opted-in checkout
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
    break_derived_index, catalog_snapshot, derived_ctx, id_at, plain, BROKEN_INDEX_REFUSAL,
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
const ENTRY: &str = "docs/boxes/bugs/bugs/2026-01-01-broken.md";
const ENTRY_KEY: &str = "2026-01-01-broken";
const ENTRY_TEXT: &str = "---\nkind: bug\ntitle: Broken\nstatus: open\n---\n\n# Broken\n";

/// The keys of the answer of `event_create` (`event_create::answer`).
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
/// row made at the document's own path; the answer has `ANSWER_KEYS`.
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
    let target = crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&root2, A))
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
/// checkout: in a linked worktree the worktree's file, on a plain row at the worktree path (no
/// `worktree_fork` event, so the note has no default parent), while the main checkout's file and
/// row stay byte-identical.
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
    let main_row = crate::librarian::preview::row::TestArtifactRowBuilder::new(&main_id)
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
    assert_eq!(kinds_of(&wctx, &shadow_id), ["note"]);
    assert!(
        out["parent_event_id"].is_null(),
        "no fork event to parent the note: {out}"
    );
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
    let main_row =
        crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&main, ENTRY))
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

/// A document whose frontmatter does not parse is not a home: the note is refused, as a recoverable
/// refusal that names the document, the reason and the fix, and nothing is written.
#[tokio::test]
async fn a_note_on_a_document_whose_frontmatter_does_not_parse_is_refused_and_writes_nothing() {
    const BROKEN: &str = "docs/broken.md";
    const BROKEN_TEXT: &str = "---\nsingle_writer: [true\n---\n\n# Broken\n";
    let (_tmp, root, ctx) = derived(&[(BROKEN, BROKEN_TEXT)]);

    let err = event(&ctx, "broken", note("x")).await.expect_err("refused");

    assert!(
        err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .is_some(),
        "{err:#}"
    );
    let msg = format!("{err:#}");
    assert!(msg.contains(&format!("`{BROKEN}` is not written")), "{msg}");
    assert!(msg.contains("frontmatter does not parse"), "{msg}");
    assert!(msg.contains("fix the frontmatter of"), "{msg}");
    assert_eq!(read(&root.join(BROKEN)), BROKEN_TEXT);
    assert_eq!(count(&ctx, "events"), 0);
    assert_eq!(count(&ctx, "artifact"), 0, "no row was ensured");
}

/// E7c-1 R2: an `also_mutates` id only the old catalog holds (a document outside the key space)
/// is refused by the resolver, led by the field, before the twin is judged: nothing is written.
#[tokio::test]
async fn an_also_mutates_id_only_the_old_catalog_holds_is_refused() {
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

    assert!(msg.contains("event.also_mutates[0]"), "{msg}");
    assert!(
        msg.contains(&crate::librarian::tools::doc_ref::outside_key_space_where_instead())
            && !msg.contains("workspace="),
        "the not-indexed remedy, with no workspace= remedy: {msg}"
    );
    assert_eq!(read(&root.join(NOTES)), NOTES_TEXT);
    assert_eq!(count(&ctx, "events"), 0);
    assert_eq!(count(&ctx, "artifact"), artifacts, "no row was ensured");
}

/// An `also_mutates` item and a `superseded_by` target that no checkout of the index holds are
/// fields the call only refers to: repeating the call elsewhere cannot make them resolve, so the
/// refusal says the call cannot name them and gives no `workspace=` remedy; the call's own `id`
/// keeps it.
/// Mutation: make `write_target::FieldRole::Reference` fall to the subject's remedy.
#[tokio::test]
async fn a_field_that_is_not_the_subject_is_not_told_to_repeat_the_call_elsewhere() {
    let (_tmp, root) = opted_in(&[(NOTES, NOTES_TEXT), (PLAN, PLAN_TEXT)]);
    let ctx = derived_ctx(plain(&root), &[]);
    let unknown = "0123456789abcdef";
    let mut also = note("touches nothing real");
    also["also_mutates"] = json!([unknown]);
    let superseded = json!({"kind": "superseded_by", "payload": {"target_artifact_id": unknown}});

    for (id, ev, lead) in [
        ("notes", also, "`event.also_mutates[0]`: "),
        ("plan", superseded, "`event.payload.target_artifact_id`: "),
    ] {
        let msg = refusal(event(&ctx, id, ev).await);
        assert!(msg.starts_with(lead), "{msg}");
        assert!(msg.contains("so this call cannot name it"), "{msg}");
        assert!(!msg.contains("workspace="), "{msg}");
    }

    let msg = refusal(event(&ctx, unknown, note("by an unknown id")).await);
    assert!(msg.starts_with("`id`: "), "{msg}");
    assert!(
        msg.contains(&crate::librarian::tools::doc_ref::hex_not_held_where_instead()),
        "the subject keeps workspace= and the CLI remedy: {msg}"
    );
}

/// E7b-1 R3: an `also_mutates` target that the index holds but whose file name gives no key has no
/// `[[key]]` form, so the twin cannot name it: the event is refused and nothing is written.
#[tokio::test]
async fn an_also_mutates_target_that_is_a_keyless_document_of_the_index_is_refused() {
    let (_tmp, root) = opted_in(&[("docs/Bad_Name.md", "# Bad\n"), (NOTES, NOTES_TEXT)]);
    let ctx = derived_ctx(plain(&root), &[]);
    let keyless = id_at(&root, "docs/Bad_Name.md");
    let artifacts = count(&ctx, "artifact");
    let mut ev = note("touches a keyless document");
    ev["also_mutates"] = json!([keyless]);

    let msg = refusal(event(&ctx, "notes", ev).await);

    assert!(msg.contains("target not nameable: "), "{msg}");
    assert!(msg.contains("`docs/Bad_Name.md` has no key"), "{msg}");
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
            && twin.contains(crate::librarian::text::event_text::TWIN_READ_BY_PROGRAM),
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
    let main_row =
        crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&main, LEDGER))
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
    use crate::librarian::derived::testkit::{build_files, entry_tokens};
    use crate::librarian::text::event_text::parse_event_sections;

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

/// I-2 under I-1 (a): a note written in a worktree on a document the main checkout has a row
/// for, with two events, goes on a plain row at the worktree path, the id that each session's
/// readers key the document by (`old_id_for`): the worktree's row holds the note alone; the main
/// checkout's row keeps its two events.
#[tokio::test]
async fn a_typed_write_in_a_worktree_goes_on_the_worktree_row() {
    let (_tmp, main, wt, project) = linked_worktree(&[(PLAN, PLAN_TEXT)]);
    let main_id = id_at(&main, PLAN);
    let main_row = crate::librarian::preview::row::TestArtifactRowBuilder::new(&main_id)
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
        "the worktree's readers key the row at the worktree path"
    );
    assert_eq!(kinds_of(&ctx, &wt_id), ["note"]);
    {
        let cat = ctx.catalog.lock();
        let latest = events::latest_for_artifact(&cat, &wt_id).unwrap();
        assert_eq!(
            latest.map(|e| e.id),
            Some(note_id),
            "the worktree's row holds the note as its newest event"
        );
    }
    assert_eq!(
        kinds_of(&ctx, &main_id),
        ["reviewed", "reviewed"],
        "the main checkout's history is unchanged"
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

/// E4a-R10: no refusal names an absolute path or `reindex`.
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
    let main_row =
        crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&main, ENTRY))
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

/// A context over `root` that reads its derived index, the old catalog holding the row the old
/// indexer makes for each of `rows`. [`derived_ctx`] insists on an opted-in checkout; the guard
/// tests below need one that has not opted in.
fn ctx_with_rows(root: &Path, rows: &[&str]) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for rel in rows {
        index_row(&cat, root, rel);
    }
    TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .build()
}

/// Every refusal of `messages` is the write guard's: its own text, the line to commit and the file
/// that takes it, and no absolute path.
fn assert_guard_refusals(messages: &[String], root: &Path) {
    assert!(!messages.is_empty());
    for msg in messages {
        assert!(msg.contains("has not opted in"), "{msg}");
        assert!(msg.contains("/.codescout/derived.db*"), "{msg}");
        assert!(msg.contains(".gitignore"), "{msg}");
        assert!(
            !msg.contains(&root.display().to_string()),
            "names an absolute path: {msg}"
        );
    }
}

/// R1 (E7c-1): an event in a checkout that has not opted in is refused with the line to commit,
/// before any change, whichever way the call names the document and whatever it asks (a note with
/// `also_mutates`, a `superseded_by`, a `status_change`): the files' bytes and the old catalog
/// (rows, events, edges, links) are as they were. The old catalog holds a row for each document,
/// so a write that ran anyway would have found it.
#[tokio::test]
async fn a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    crate::librarian::derived::testkit::committed_checkout(
        &root,
        &[(PLAN, PLAN_TEXT), (A, A_TEXT), (NOTES, NOTES_TEXT)],
    );
    let ctx = ctx_with_rows(&root, &[PLAN, A, NOTES]);
    let (plan, a) = (id_at(&root, PLAN), id_at(&root, A));
    let files_before = [PLAN, A, NOTES].map(|rel| std::fs::read(root.join(rel)).unwrap());
    let catalog_before = catalog_snapshot(&ctx, &root);
    assert_eq!(count(&ctx, "artifact"), 3, "precondition: the old rows");

    let mut with_mutates = note("touches one");
    with_mutates["also_mutates"] = json!([a]);
    let mut messages = Vec::new();
    for ev in [
        note("first"),
        with_mutates,
        json!({"kind": "superseded_by", "payload": {"target_artifact_id": a}}),
        json!({"kind": "status_change", "payload": {"to": "active"}}),
    ] {
        messages.push(refusal(event(&ctx, &plan, ev).await));
    }
    // A note on the document that takes a text twin, by its hex id.
    messages.push(refusal(
        event(&ctx, &id_at(&root, NOTES), note("twin")).await,
    ));
    // By key and by `[[key]]`, into the verb, past the door.
    for artifact_id in ["plan", "[[plan]]"] {
        messages.push(refusal(
            super::event_create::call(
                &ctx,
                json!({"artifact_id": artifact_id, "kind": "note", "payload": {"text": "direct"}}),
            )
            .await,
        ));
    }
    assert_guard_refusals(&messages, &root);

    let files_after = [PLAN, A, NOTES].map(|rel| std::fs::read(root.join(rel)).unwrap());
    assert_eq!(files_after, files_before);
    assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
    for table in ["events", "event_edges", "artifact_link"] {
        assert_eq!(count(&ctx, table), 0, "{table}");
    }
}

/// A checkout whose derived catalog git ignores only through `.git/info/exclude` has not opted in
/// (the committed `.gitignore` lacks the line), although the derived index can be read there: the
/// write guard refuses it with its own text, before the resolver, which would accept it.
/// Mutation: replace `derived_checkout_for_write(ctx)?` in `event_create::call` by
/// `ctx.current_project` -> the event is recorded.
#[tokio::test]
async fn a_checkout_that_ignores_the_index_only_through_info_exclude_is_refused_by_the_guard() {
    let (_tmp, root) = crate::librarian::derived::testkit::ignored_only_by_info_exclude(&[
        (PLAN, PLAN_TEXT),
        (NOTES, NOTES_TEXT),
    ]);
    let ctx = ctx_with_rows(&root, &[]);
    let files_before = [PLAN, NOTES].map(|rel| std::fs::read(root.join(rel)).unwrap());
    let catalog_before = catalog_snapshot(&ctx, &root);

    let mut messages = Vec::new();
    for artifact_id in ["plan", "notes"] {
        messages.push(refusal(
            super::event_create::call(
                &ctx,
                json!({"artifact_id": artifact_id, "kind": "note", "payload": {"text": "x"}}),
            )
            .await,
        ));
    }
    assert_guard_refusals(&messages, &root);

    let files_after = [PLAN, NOTES].map(|rel| std::fs::read(root.join(rel)).unwrap());
    assert_eq!(files_after, files_before);
    assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
    assert_eq!(count(&ctx, "events"), 0);
}

/// R1 (E7c-1): a call with no project is refused with its own text, before any change.
#[tokio::test]
async fn a_write_with_no_project_is_refused() {
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();

    let msg = refusal(
        super::event_create::call(
            &ctx,
            json!({"artifact_id": "plan", "kind": "note", "payload": {"text": "x"}}),
        )
        .await,
    );

    assert!(msg.contains("no project is active"), "{msg}");
    assert_eq!(count(&ctx, "events"), 0);
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// R2 (E7c-1): a document id only the old catalog holds (a file the key space keeps out of the
/// index) is refused led by the field, and no row, event, edge or fork appears: here the `id` and
/// a `superseded_by` target (an `also_mutates` item is pinned by
/// `an_also_mutates_id_only_the_old_catalog_holds_is_refused`).
#[tokio::test]
async fn a_hex_id_only_the_old_catalog_holds_is_refused_in_each_field() {
    const VENDOR: &str = "contrib/vendor.md";
    let vendor_text = "---\nkind: spec\ntitle: Vendor\nstatus: active\n---\n\n# Vendor\n";
    let (_tmp, root) = opted_in(&[
        (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
        (VENDOR, vendor_text),
        (PLAN, PLAN_TEXT),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);
    let vendor = index_row(&ctx.catalog.lock(), &root, VENDOR);
    let before = catalog_snapshot(&ctx, &root);

    let cases = [
        (vendor.as_str(), note("by id"), "`id`: "),
        (
            "plan",
            json!({"kind": "superseded_by", "payload": {"target_artifact_id": vendor}}),
            "`event.payload.target_artifact_id`: ",
        ),
    ];
    for (id, ev, lead) in cases {
        let msg = refusal(event(&ctx, id, ev).await);
        assert!(msg.starts_with(lead), "{msg}");
        assert!(
            msg.contains(&crate::librarian::tools::doc_ref::outside_key_space_where_instead())
                && !msg.contains("workspace="),
            "the not-indexed remedy, with no workspace= remedy: {msg}"
        );
    }

    assert_eq!(read(&root.join(VENDOR)), vendor_text);
    assert_eq!(read(&root.join(PLAN)), PLAN_TEXT);
    assert_eq!(catalog_snapshot(&ctx, &root), before);
    for table in ["events", "event_edges", "artifact_link"] {
        assert_eq!(count(&ctx, table), 0, "{table}");
    }
}

// ---- the behaviours every event shares: rows, edges, observations, the text twin ----

/// The number of events on the row `id`.
fn event_rows(ctx: &ToolContext, id: &str) -> i64 {
    ctx.catalog
        .lock()
        .conn
        .query_row(
            "SELECT count(*) FROM events WHERE artifact_id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap()
}

/// A note is also an observation of its document's row.
#[tokio::test]
async fn a_note_also_writes_an_observation_row() {
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT)]);

    event(&ctx, "plan", note("hello observation"))
        .await
        .unwrap();

    let obs = crate::librarian::catalog::observations::list_for_artifact(
        &ctx.catalog.lock(),
        &id_at(&root, PLAN),
    )
    .unwrap();
    assert_eq!(obs.len(), 1);
    assert_eq!(obs[0].text, "hello observation");
}

/// An `intent` is resolved by a `verdict` with a `resolves` edge, and only once. The verdict's
/// section carries its `resolves` id and chains off the intent's.
#[tokio::test]
async fn a_verdict_resolves_an_intent_once() {
    use crate::librarian::catalog::event_edges;
    use crate::librarian::text::event_text::parse_event_sections;
    let (_tmp, root, ctx) = derived(&[(NOTES, NOTES_TEXT)]);
    let intent = event(
        &ctx,
        "notes",
        json!({"kind": "intent", "payload": {"hypothesis": "X causes Y"}}),
    )
    .await
    .unwrap();
    assert_eq!(intent["text_twin"], "written");
    let intent_id = intent["event_id"].as_str().unwrap().to_string();
    let verdict = |outcome: &str| {
        json!({"kind": "verdict", "payload": {"outcome": outcome},
               "resolves_intent_event_id": intent_id})
    };

    let first = event(&ctx, "notes", verdict("confirmed")).await.unwrap();

    assert_eq!(first["text_twin"], "written");
    let verdict_id = first["event_id"].as_str().unwrap();
    let edges = event_edges::outgoing(&ctx.catalog.lock(), verdict_id).unwrap();
    let resolves = edges.iter().find(|e| e.rel == "resolves").unwrap();
    assert_eq!(resolves.dst_event_id.as_deref(), Some(intent_id.as_str()));
    let text = read(&root.join(NOTES));
    assert!(text.contains("```event-payload\n"), "{text}");
    let sections = parse_event_sections(&text);
    assert_eq!(sections.len(), 2, "{text}");
    assert_eq!(
        (sections[0].id.as_str(), sections[0].kind.as_str()),
        (intent_id.as_str(), "intent")
    );
    assert_eq!(sections[1].id, verdict_id);
    assert_eq!(sections[1].payload, json!({"outcome": "confirmed"}));
    assert_eq!(sections[1].resolves.as_deref(), Some(intent_id.as_str()));
    assert_eq!(sections[1].parent.as_deref(), Some(intent_id.as_str()));

    let before = read(&root.join(NOTES));
    let msg = refusal(event(&ctx, "notes", verdict("refuted")).await);
    assert!(msg.contains("already resolved"), "{msg}");
    assert_eq!(read(&root.join(NOTES)), before, "the refusal wrote nothing");
    assert_eq!(event_rows(&ctx, &id_at(&root, NOTES)), 2);
}

/// An intent's `inputs` round-trip unchanged through `events.payload`.
#[tokio::test]
async fn intent_inputs_payload_passthrough() {
    let (_tmp, _root, ctx) = derived(&[(PLAN, PLAN_TEXT)]);
    let inputs = json!([
        {"kind": "doc", "ref": "spec/foo.md"},
        {"kind": "issue", "ref": "linear://abc-123"}
    ]);

    let out = event(
        &ctx,
        "plan",
        json!({"kind": "intent", "payload": {"hypothesis": "X works", "inputs": inputs.clone()}}),
    )
    .await
    .unwrap();

    let payload: String = ctx
        .catalog
        .lock()
        .conn
        .query_row(
            "SELECT payload FROM events WHERE id = ?1",
            [out["event_id"].as_str().unwrap()],
            |r| r.get(0),
        )
        .unwrap();
    let payload: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["inputs"], inputs);
}

/// A failure between the event's insert and its edges' leaves no event and no edge: the rows are
/// one transaction. The text twin written before it is put back.
#[tokio::test]
async fn a_failure_after_the_event_insert_rolls_the_event_back() {
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT)]);
    super::event_create::tests::INJECT_FAIL_AFTER_EVENT_INSERT.with(|c| c.set(true));

    let err = event(&ctx, "plan", note("should roll back"))
        .await
        .unwrap_err();

    assert!(format!("{err:#}").contains("test injection"), "{err:#}");
    assert_eq!(event_rows(&ctx, &id_at(&root, PLAN)), 0);
    assert_eq!(count(&ctx, "event_edges"), 0);
    assert_eq!(read(&root.join(PLAN)), PLAN_TEXT, "the twin is put back");
}

/// Two calls on one document at once chain (one has no parent, the other points at it) instead of
/// fanning out of the same parent: the process holds one writer per document.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_calls_on_one_document_chain_and_do_not_fan() {
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT)]);
    let ctx = Arc::new(ctx);
    let spawn_note = |text: &'static str| {
        let ctx = ctx.clone();
        tokio::spawn(async move {
            super::event_create::call(
                &ctx,
                json!({"artifact_id": "plan", "kind": "note", "payload": {"text": text}}),
            )
            .await
            .unwrap()
        })
    };
    let (h1, h2) = (spawn_note("first"), spawn_note("second"));
    let (r1, r2) = (h1.await.unwrap(), h2.await.unwrap());

    let id1 = r1["event_id"].as_str().unwrap();
    let id2 = r2["event_id"].as_str().unwrap();
    let p1 = r1["parent_event_id"].as_str();
    let p2 = r2["parent_event_id"].as_str();
    match (p1, p2) {
        (None, Some(p)) => assert_eq!(p, id1, "the second event chains off the first"),
        (Some(p), None) => assert_eq!(p, id2, "the second event chains off the first"),
        other => panic!("expected one None and one Some(other_id); got {other:?} ({id1}, {id2})"),
    }
    assert_eq!(event_rows(&ctx, &id_at(&root, PLAN)), 2);
}

/// A `field_patch` of a field the writer cannot write is refused before any event is recorded.
#[tokio::test]
async fn a_field_patch_of_an_unwritable_field_is_refused_and_writes_no_event() {
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT)]);

    let result = event(
        &ctx,
        "plan",
        json!({"kind": "field_patch", "payload": {"field": "owners", "to": ["alice"]}}),
    )
    .await;

    let err = result.expect_err("an unwritable field");
    assert!(
        err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .is_some(),
        "{err:#}"
    );
    assert!(format!("{err:#}").contains("not writable"), "{err:#}");
    assert_eq!(count(&ctx, "events"), 0);
    assert_eq!(read(&root.join(PLAN)), PLAN_TEXT);
}

/// Two notes keep one `## Events` heading and the call order, the second chaining off the first;
/// the frontmatter is untouched and the row describes the bytes written.
#[tokio::test]
async fn two_notes_keep_one_events_heading_and_call_order() {
    use crate::librarian::text::event_text::parse_event_sections;
    let (_tmp, root, ctx) = derived(&[(NOTES, NOTES_TEXT)]);

    let first = event(&ctx, "notes", note("first")).await.unwrap();
    let second = event(&ctx, "notes", note("second")).await.unwrap();

    let text = read(&root.join(NOTES));
    assert!(
        text.starts_with(
            "---\nkind: spec\ntitle: Notes\nstatus: active\nsingle_writer: true\n---\n"
        ),
        "the frontmatter is untouched: {text}"
    );
    assert_eq!(text.matches("## Events").count(), 1, "{text}");
    let sections = parse_event_sections(&text);
    let ids: Vec<&str> = sections.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            first["event_id"].as_str().unwrap(),
            second["event_id"].as_str().unwrap()
        ],
        "{text}"
    );
    assert_eq!(
        (sections[0].kind.as_str(), &sections[0].payload),
        ("note", &json!({"text": "first"}))
    );
    assert_eq!(sections[1].payload, json!({"text": "second"}));
    assert_eq!(sections[1].parent.as_deref(), first["event_id"].as_str());
    let row = artifact::get(&ctx.catalog.lock(), &id_at(&root, NOTES))
        .unwrap()
        .unwrap();
    assert_eq!(
        row.file_sha256,
        crate::librarian::util::sha_of_bytes(text.as_bytes()),
        "the row describes the bytes the calls wrote"
    );
}

/// The source's payload is stored in the `sources` row; the section keeps it too, or after the rows
/// stop being read it would exist nowhere.
#[tokio::test]
async fn a_source_payload_is_written_into_the_section() {
    use crate::librarian::text::event_text::parse_event_sections;
    let (_tmp, root, ctx) = derived(&[(NOTES, NOTES_TEXT)]);

    let out = event(
        &ctx,
        "notes",
        json!({"kind": "note", "payload": {"text": "seen"},
               "source": {"kind": "manual", "uri": "https://example.org/a",
                          "payload": {"sha": "abc", "n": [1, 2]}}}),
    )
    .await
    .unwrap();

    assert_eq!(out["text_twin"], "written", "{out}");
    let text = read(&root.join(NOTES));
    assert!(
        text.contains(
            r#""source":{"kind":"manual","uri":"https://example.org/a","payload":{"sha":"abc","n":[1,2]}}"#
        ),
        "{text}"
    );
    let sections = parse_event_sections(&text);
    assert_eq!(sections.len(), 1, "{text}");
    let source = sections[0]
        .source
        .as_ref()
        .expect("the section has a source");
    assert_eq!(source.kind, "manual");
    assert_eq!(source.payload, Some(json!({"sha": "abc", "n": [1, 2]})));
}

/// The section is committed text, so a `source.uri` that is a path on this machine is refused with
/// nothing written, and the refusal does not repeat the path. A URL, an identifier and a
/// repository-relative path are references another reader can follow and are kept.
// mutation: drop the `validate_source` call in `parse_args` -> the machine-path half is red.
#[tokio::test]
async fn a_source_uri_that_is_a_machine_path_is_refused_and_nothing_is_written() {
    let (_tmp, root, ctx) = derived(&[(NOTES, NOTES_TEXT)]);
    for uri in [
        "/home/someone/notes/x.md",
        "C:\\Users\\someone\\x.md",
        "c:/Users/someone/x.md",
        "\\\\host\\share\\x.md",
        "file:///home/someone/x.md",
        "FILE:///home/someone/x.md",
    ] {
        let mut ev = note("seen");
        ev["source"] = json!({"kind": "manual", "uri": uri});
        let err = event(&ctx, "notes", ev).await.expect_err(uri);
        let recoverable = err
            .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("{uri}: a recoverable refusal, got {err:#}"));
        let shown = format!("{recoverable:?} {err:#}");
        assert!(
            !shown.contains("someone"),
            "the refusal must not repeat the path: {shown}"
        );
        assert_eq!(
            read(&root.join(NOTES)),
            NOTES_TEXT,
            "{uri}: nothing is written"
        );
    }
    assert_eq!(count(&ctx, "events"), 0);
    for uri in [
        "https://example.org/a",
        "gh:owner/repo#12",
        "docs/notes/x.md",
        "doctor://tool-usage",
    ] {
        let mut ev = note("seen");
        ev["source"] = json!({"kind": "manual", "uri": uri});
        event(&ctx, "notes", ev)
            .await
            .unwrap_or_else(|e| panic!("{uri} is a followable reference: {e:#}"));
    }
}

/// A document whose file the user cannot write: the I/O error of the write door reaches the caller
/// by the document's `rel_path`, no row is recorded, the document keeps its bytes, and the error
/// does not say it may be cut.
#[cfg(unix)]
#[tokio::test]
async fn a_failed_io_write_leaves_the_document_unchanged_and_records_no_row() {
    let (tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT)]);
    // A user a read-only file does not bind (root) cannot set this case up.
    if !make_read_only(&root.join(PLAN)) {
        return;
    }

    let err = event(&ctx, "plan", note("never recorded"))
        .await
        .unwrap_err();
    make_writable(&root.join(PLAN));

    let shown = format!("{err:#}");
    assert!(
        shown.contains("event_create: cannot write `docs/plan.md`, so no event was recorded"),
        "{shown}"
    );
    assert!(shown.contains("Permission denied"), "{shown}");
    assert!(!shown.contains("partly written"), "{shown}");
    assert_names_no_path(&[shown], &[tmp.path(), &root]);
    assert_eq!(count(&ctx, "events"), 0, "no row remains");
    assert_eq!(read(&root.join(PLAN)), PLAN_TEXT);
}

/// An unclosed code fence swallows the section: the event would not read back, so the call is
/// refused, nothing is recorded and the document keeps its bytes.
#[tokio::test]
async fn an_unreadable_insertion_point_refuses_the_call_and_records_nothing() {
    let fenced = format!("{NOTES_TEXT}\n```\nunclosed\n");
    let (_tmp, root, ctx) = derived(&[(NOTES, &fenced)]);

    let msg = refusal(event(&ctx, "notes", note("never recorded")).await);

    assert!(msg.contains("nothing was added"), "{msg}");
    assert_eq!(read(&root.join(NOTES)), fenced);
    assert_eq!(count(&ctx, "events"), 0);
}

/// A target of `also_mutates` is written into the section as its `[[key]]`, never as a path.
#[tokio::test]
async fn a_mutates_target_is_written_into_the_section_as_its_key() {
    use crate::librarian::text::event_text::parse_event_sections;
    let (_tmp, root, ctx) = derived(&[(NOTES, NOTES_TEXT), (A, A_TEXT)]);
    let mut ev = note("changed things");
    ev["also_mutates"] = json!([id_at(&root, A)]);

    let out = event(&ctx, "notes", ev).await.unwrap();

    assert_eq!(out["text_twin"], "written", "{out}");
    let text = read(&root.join(NOTES));
    assert!(text.contains("**Mutates:** [[a]]"), "{text}");
    assert!(
        !text.contains("a.md") && !text.contains(&root.display().to_string()),
        "{text}"
    );
    assert_eq!(parse_event_sections(&text)[0].mutates, ["[[a]]"]);
}

/// A note in a linked worktree is judged on the file it is written into, the worktree's own copy:
/// a copy that is a ledger refuses the note and forks nothing (no shadow row, event or lineage
/// link), although the main checkout's file is a plain document; a copy that is a plain document
/// takes it, although the main checkout's file is a ledger, and the main checkout's file stays.
#[tokio::test]
async fn a_note_in_a_linked_worktree_is_judged_on_the_worktrees_own_copy() {
    let ledger =
        "---\nkind: tracker\ntitle: Notes\nstatus: active\nentry_prefix: F\n---\n\n# Notes\n";

    let (_tmp, main, wt, project) = linked_worktree(&[(NOTES, NOTES_TEXT)]);
    std::fs::write(wt.join(NOTES), ledger).unwrap();
    let main_row =
        crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&main, NOTES))
            .with_abs_path(main.join(NOTES))
            .build();
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let before = catalog_snapshot(&ctx, &wt);
    let msg = refusal(event(&ctx, "notes", note("x")).await);
    assert!(
        msg.contains("a ledger") && msg.contains("docs/notes.md"),
        "{msg}"
    );
    assert_eq!(
        catalog_snapshot(&ctx, &wt),
        before,
        "no shadow row, event or link"
    );
    assert_eq!(read(&wt.join(NOTES)), ledger);
    assert_eq!(read(&main.join(NOTES)), NOTES_TEXT);

    let (_tmp2, main2, wt2, project2) = linked_worktree(&[(NOTES, ledger)]);
    std::fs::write(wt2.join(NOTES), NOTES_TEXT).unwrap();
    let main_row2 =
        crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&main2, NOTES))
            .with_abs_path(main2.join(NOTES))
            .build();
    let ctx2 = derived_ctx(project2, std::slice::from_ref(&main_row2));
    let out = event(&ctx2, "notes", note("x")).await.unwrap();
    assert_eq!(out["text_twin"], "written", "{out}");
    assert!(read(&wt2.join(NOTES)).contains("## Events"));
    assert_eq!(read(&main2.join(NOTES)), ledger);
}

/// A document the main checkout holds and the worktree has no file for is not a document of the
/// worktree's index: a note is refused, by its key and by the main checkout's hex id, and forks
/// nothing (no shadow row, no `worktree_fork` event, no lineage link, no file).
#[tokio::test]
async fn a_note_on_a_document_only_the_main_checkout_has_is_refused_and_forks_nothing() {
    let (_tmp, main, wt, project) = linked_worktree(&[(PLAN, PLAN_TEXT)]);
    std::fs::write(main.join(A), A_TEXT).unwrap();
    let main_row = super::testfixture::indexed_row(&main, A);
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let before = catalog_snapshot(&ctx, &wt);

    let by_key = refusal(event(&ctx, "a", note("x")).await);
    let by_id = refusal(event(&ctx, &main_row.id, note("x")).await);

    assert!(by_key.starts_with("`id`: "), "{by_key}");
    // A path of the main checkout that the worktree has no file for: the main checkout may hold
    // it, so the refusal also says to call it there.
    assert_eq!(
        by_id,
        crate::librarian::tools::doc_ref::hex_not_in_index_refusal(
            &main_row.id,
            &crate::librarian::tools::doc_ref::hex_not_held_where_instead(),
        )
    );
    assert_eq!(catalog_snapshot(&ctx, &wt), before, "nothing was forked");
    assert!(!wt.join(A).exists(), "no file in the worktree");
    assert_eq!(read(&main.join(A)), A_TEXT);
}

/// A worktree write makes a plain row at the worktree path for each document it names, whether or
/// not the main checkout has a row for it: no fork, no `worktree_fork` event, no `worktree_of`
/// link. The main checkout's row stays as it was.
#[tokio::test]
async fn a_worktree_event_rows_each_document_it_names_at_the_worktree_path_and_forks_none() {
    let (_tmp, main, wt, project) = linked_worktree(&[(PLAN, PLAN_TEXT), (A, A_TEXT)]);
    let main_id = id_at(&main, PLAN);
    let main_row = crate::librarian::preview::row::TestArtifactRowBuilder::new(&main_id)
        .with_abs_path(main.join(PLAN))
        .build();
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let main_row_before = artifact::get(&ctx.catalog.lock(), &main_id).unwrap();
    let mut ev = note("touches a");
    ev["also_mutates"] = json!(["a"]);

    event(&ctx, "plan", ev).await.unwrap();

    assert_eq!(
        kinds_of(&ctx, &id_at(&wt, PLAN)),
        ["note"],
        "the document the main checkout has a row for gets a plain row"
    );
    assert!(
        artifact::get(&ctx.catalog.lock(), &id_at(&wt, A))
            .unwrap()
            .is_some(),
        "the document it has none for gets a row at the worktree path"
    );
    assert!(kinds_of(&ctx, &id_at(&wt, A)).is_empty(), "and no fork");
    let forks: i64 = ctx
        .catalog
        .lock()
        .conn
        .query_row(
            "SELECT count(*) FROM events WHERE kind = 'worktree_fork'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(forks, 0);
    assert_eq!(count(&ctx, "artifact_link"), 0, "no `worktree_of` link");
    assert_eq!(
        artifact::get(&ctx.catalog.lock(), &main_id).unwrap(),
        main_row_before,
        "the main checkout's row is unchanged"
    );
}
