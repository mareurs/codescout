//! `doc(event_create)` over the derived index (E6b Task 10: R10, R17, R26; E8-1a: R2, R5). On an
//! opted-in checkout the document and each `also_mutates` target resolve over the derived index in
//! one read; every refusal that needs no read of the document runs first (a kind with no text twin
//! and a document that a program reads are refused, R2); then the verdict's intent check and the
//! default parent read the document's events from the index (R5); then the text twin is written, the
//! one change a call makes: no old-catalog row is written. No refusal names an absolute path or
//! `reindex`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::ToolContext;
use super::{artifact::Artifact, TestToolContextBuilder, Tool};
use crate::librarian::catalog::{artifact, Catalog};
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

/// E8-1a: an event with a text twin writes the section and no row, also where the checkout's
/// old-catalog rows are kept (an umbrella with a member that has not opted in). The default parent
/// is the newest event of the document in the derived index (`query::events_of`), an explicit
/// `parent_event_id` wins, and the answer has `ANSWER_KEYS`.
// mutation: write the old row of the document again, or take the default parent from the old
// catalog's events.
#[tokio::test]
async fn an_event_with_a_twin_records_no_old_row_and_answers_the_parent_from_the_index() {
    let (_tmp, root, ctx) = super::testfixture::mixed_umbrella(&[(NOTES, NOTES_TEXT)]);
    assert!(
        super::row_upkeep::old_rows_maintained(&ctx, &root),
        "precondition: rows kept"
    );
    let before = catalog_snapshot(&ctx, &root);

    let first = event(&ctx, "notes", note("first")).await.unwrap();
    let mut keys: Vec<&str> = first
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ANSWER_KEYS, "{first}");
    assert_eq!(first["text_twin"], json!("written"), "{first}");
    assert_eq!(first["parent_event_id"], Value::Null, "{first}");

    let second = event(&ctx, "notes", note("second")).await.unwrap();
    assert_eq!(
        second["parent_event_id"], first["event_id"],
        "the newest event of the document, read from the index: {second}"
    );

    let mut explicit = note("third");
    explicit["parent_event_id"] = first["event_id"].clone();
    let third = event(&ctx, "notes", explicit).await.unwrap();
    assert_eq!(third["parent_event_id"], first["event_id"], "{third}");

    assert_eq!(read(&root.join(NOTES)).matches("<!-- event ").count(), 3);
    assert_eq!(catalog_snapshot(&ctx, &root), before, "the old catalog");
    assert_eq!(count(&ctx, "artifact"), 0, "no row for the document");
    assert_eq!(count(&ctx, "events"), 0);
}

/// R2 (E8-1a): an event whose text twin would be skipped is refused before any byte is written,
/// naming the document by its `rel_path`: a kind with no twin (`status_change`, `field_patch`,
/// `superseded_by`) and a document that code or a harness reads (`CLAUDE.md`, a dot directory). The
/// files and the old catalog stay as they were, on a checkout whose old-catalog rows are kept.
// mutation: record the event and skip the twin again, or judge the kind after the file is written.
#[tokio::test]
async fn an_event_whose_twin_would_be_skipped_is_refused_naming_the_document_and_writes_nothing() {
    const SYSTEM_PROMPT: &str = ".codescout/system-prompt.md";
    let files = [
        (PLAN, PLAN_TEXT),
        (LEDGER, LEDGER_TEXT),
        (A, A_TEXT),
        ("CLAUDE.md", "# Rules\n"),
        (SYSTEM_PROMPT, "# Prompt\n"),
    ];
    let (_tmp, root, ctx) = super::testfixture::mixed_umbrella(&files);
    assert!(
        super::row_upkeep::old_rows_maintained(&ctx, &root),
        "precondition: rows kept"
    );
    let before = catalog_snapshot(&ctx, &root);

    let no_twin = [
        (
            "plan",
            PLAN,
            json!({"kind": "status_change", "payload": {"to": "active"}}),
        ),
        (
            "plan",
            PLAN,
            json!({"kind": "field_patch", "payload": {"field": "title", "to": "Other"}}),
        ),
        (
            "plan",
            PLAN,
            json!({"kind": "superseded_by", "payload": {"target_artifact_id": "a"}}),
        ),
        (
            "log",
            LEDGER,
            json!({"kind": "status_change", "payload": {"to": "paused"}}),
        ),
        // A refused kind is refused first: its payload is never read.
        (
            "plan",
            PLAN,
            json!({"kind": "status_change", "payload": {}}),
        ),
    ];
    for (id, rel, ev) in no_twin {
        let remedy = if ev["kind"] == "superseded_by" {
            "src_id=<the newer document>, dst_id=<this document>"
        } else {
            "doc(action=\"update\")"
        };
        let msg = refusal(event(&ctx, id, ev).await);
        assert!(
            msg.contains(&format!("`{rel}` is not written: kind has no text twin")),
            "{msg}"
        );
        assert!(msg.contains(remedy), "the remedy: {msg}");
        assert_eq!(msg.matches("; ").count(), 1, "one remedy: {msg}");
        assert_names_no_path(&[msg], &[&root]);
    }
    for rel in ["CLAUDE.md", SYSTEM_PROMPT] {
        let key = crate::librarian::identity::key::key_of(rel).unwrap();
        let msg = refusal(event(&ctx, key.as_str(), note("x")).await);
        assert!(
            msg.contains(&format!(
                "`{rel}` is not written: {}",
                crate::librarian::text::event_text::TWIN_READ_BY_PROGRAM
            )),
            "{msg}"
        );
        assert!(msg.contains("no program reads"), "the remedy: {msg}");
        assert_names_no_path(&[msg], &[&root]);
    }

    for (rel, text) in files {
        assert_eq!(read(&root.join(rel)), text, "{rel}: no byte changed");
    }
    assert_eq!(catalog_snapshot(&ctx, &root), before, "the old catalog");
    assert_eq!(count(&ctx, "artifact"), 0);
    assert_eq!(count(&ctx, "events"), 0);
}

/// `also_mutates` targets are named by `[[key]]` in the section, and no document gets a row, on a
/// checkout whose old-catalog rows are kept.
// mutation: write the old row of each target again.
#[tokio::test]
async fn also_mutates_keys_are_written_as_forms_and_no_target_gets_a_row() {
    use crate::librarian::text::event_text::parse_event_sections;
    let (_tmp, root, ctx) =
        super::testfixture::mixed_umbrella(&[(PLAN, PLAN_TEXT), (A, A_TEXT), (B, B_TEXT)]);
    assert!(
        super::row_upkeep::old_rows_maintained(&ctx, &root),
        "precondition: rows kept"
    );
    let before = catalog_snapshot(&ctx, &root);
    let mut ev = note("touches two");
    ev["also_mutates"] = json!(["a", "[[b]]"]);

    let out = event(&ctx, "plan", ev).await.unwrap();

    assert_eq!(out["text_twin"], json!("written"), "{out}");
    let sections = parse_event_sections(&read(&root.join(PLAN)));
    assert_eq!(sections[0].mutates, ["[[a]]", "[[b]]"]);
    assert_eq!(catalog_snapshot(&ctx, &root), before, "the old catalog");
    assert_eq!(count(&ctx, "artifact"), 0, "no row for any of the three");
}

/// R10, R3, I-1: a note on a single-writer document writes its text twin into the session's own
/// checkout: in a linked worktree the worktree's file (the note has no default parent: the worktree's
/// copy holds no event), while the main checkout's file and the old catalog stay byte-identical.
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
    assert_eq!(count(&ctx, "artifact"), 0, "no row is written");

    // A linked worktree whose main checkout has a row for the document.
    let (_wtmp, main, wt, project) = linked_worktree(&[(NOTES, NOTES_TEXT)]);
    let main_id = id_at(&main, NOTES);
    let main_row = crate::librarian::preview::row::TestArtifactRowBuilder::new(&main_id)
        .with_abs_path(main.join(NOTES))
        .build();
    let wctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let main_before = std::fs::read(main.join(NOTES)).unwrap();
    let snapshot = catalog_snapshot(&wctx, &main);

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
        catalog_snapshot(&wctx, &main),
        snapshot,
        "no row is written or touched"
    );
    assert!(
        out["parent_event_id"].is_null(),
        "the worktree's copy holds no event to parent the note: {out}"
    );
}

/// I-8, N-1, R2: a `status_change`, or a `field_patch` of `title`, on a lifecycle entry is refused
/// before anything is written (a kind with no text twin), whether or not any checkout has a row for
/// it: in the main checkout (no row), and in a worktree whose main checkout has one (no shadow, no
/// `worktree_fork` event, no `worktree_of` link).
#[tokio::test]
async fn a_status_change_on_an_entry_is_refused() {
    let calls = [
        json!({"kind": "status_change", "payload": {"to": "fixed"}}),
        json!({"kind": "field_patch", "payload": {"field": "title", "to": "Other"}}),
        json!({"kind": "superseded_by", "payload": {"target_artifact_id": "x"}}),
    ];
    let refused = |msg: &str| {
        assert!(
            msg.contains(&format!("`{ENTRY}` is not written: kind has no text twin"))
                && msg.contains("doc(action=\"update\")"),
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

/// An `also_mutates` item that no checkout of the index holds is a field the call only refers to:
/// repeating the call elsewhere cannot make it resolve, so the refusal says the call cannot name it
/// and gives no `workspace=` remedy; the call's own `id` keeps it.
/// Mutation: make `write_target::FieldRole::Reference` fall to the subject's remedy.
#[tokio::test]
async fn a_field_that_is_not_the_subject_is_not_told_to_repeat_the_call_elsewhere() {
    let (_tmp, root) = opted_in(&[(NOTES, NOTES_TEXT), (PLAN, PLAN_TEXT)]);
    let ctx = derived_ctx(plain(&root), &[]);
    let unknown = "0123456789abcdef";
    let mut also = note("touches nothing real");
    also["also_mutates"] = json!([unknown]);

    let msg = refusal(event(&ctx, "notes", also).await);
    assert!(msg.starts_with("`event.also_mutates[0]`: "), "{msg}");
    assert!(msg.contains("so this call cannot name it"), "{msg}");
    assert!(!msg.contains("workspace="), "{msg}");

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
            Ok(Vec::new()),
        )
        .expect_err("an unreadable document is refused");
        let msg = format!("{err:#}");

        assert!(msg.contains("document unreadable"), "{msg}");
        assert!(msg.contains(&format!("`{NOTES}`")), "{msg}");
        assert_names_no_path(&[msg], &[&root, outside.path()]);
    }
}

/// Review Focus 2, R2: a ledger that code also reads is refused with the program-read reason (it
/// runs before the ledger's own), naming the document, and nothing is written.
#[tokio::test]
async fn a_note_on_a_ledger_that_code_reads_is_refused_not_skipped() {
    const REL: &str = ".codescout/log.md";
    let (_tmp, root, ctx) = derived(&[(REL, LEDGER_TEXT)]);
    let key = crate::librarian::identity::key::key_of(REL).unwrap();

    let msg = refusal(event(&ctx, key.as_str(), note("x")).await);

    assert!(
        msg.contains(&format!(
            "`{REL}` is not written: {}",
            crate::librarian::text::event_text::TWIN_READ_BY_PROGRAM
        )),
        "{msg}"
    );
    assert_eq!(read(&root.join(REL)), LEDGER_TEXT);
    assert_eq!(count(&ctx, "events"), 0);
    assert_eq!(count(&ctx, "artifact"), 0);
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

/// O2, R2: a note on a document that code or a harness reads by its content (a dot directory, a root
/// `CLAUDE.md` or `AGENTS.md`, a page of an mdBook) is refused, naming the document, with nothing
/// written: the text is a program's input, so no event is spliced into it, and an event with no twin
/// would be recorded nowhere.
#[tokio::test]
async fn a_note_on_a_document_a_harness_reads_is_refused_and_writes_nothing() {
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
        if read_by_program {
            let msg = refusal(event(&ctx, key.as_str(), note("a thought")).await);
            assert!(
                msg.contains(&format!(
                    "`{rel}` is not written: the document is read by code or a harness"
                )),
                "{rel}: {msg}"
            );
            assert_eq!(read(&root.join(rel)), plain_text, "{rel}");
            assert_eq!(count(&ctx, "artifact"), 0, "{rel}: no row");
        } else {
            let out = event(&ctx, key.as_str(), note("a thought")).await.unwrap();
            assert_eq!(out["text_twin"], json!("written"), "{rel}: {out}");
        }
    }
}

/// O2, R2: a file that an `include_str!` names is embedded in the binary, so a note on it is
/// refused, naming the document, with nothing written; a markdown file next to it that no macro
/// names gets the section.
#[tokio::test]
async fn a_note_on_a_file_an_include_str_names_is_refused_and_writes_nothing() {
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
        let rel = if key == "up" {
            "docs/up.md".to_owned()
        } else {
            format!("src/prompts/guides/{key}.md")
        };
        if embedded {
            let msg = refusal(event(&ctx, key, note("a thought")).await);
            assert!(
                msg.contains(&format!(
                    "`{rel}` is not written: the document is read by code or a harness"
                )),
                "{key}: {msg}"
            );
            assert_eq!(read(&root.join(&rel)), text, "{key}");
            assert_eq!(count(&ctx, "artifact"), 0, "{key}: no row");
        } else {
            let out = event(&ctx, key, note("a thought")).await.unwrap();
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

/// A note written in a worktree goes into the worktree's own copy and chains off the events of that
/// copy (the default parent is read from the worktree's index); the main checkout's file and the old
/// catalog stay as they were, and no row is written.
// mutation: write the old row at the worktree path, or read the default parent from the main
// checkout.
#[tokio::test]
async fn a_note_in_a_worktree_chains_off_the_worktrees_own_events_and_writes_no_row() {
    let (_tmp, main, wt, project) = linked_worktree(&[(PLAN, PLAN_TEXT)]);
    let main_row = crate::librarian::preview::row::TestArtifactRowBuilder::new(&id_at(&main, PLAN))
        .with_abs_path(main.join(PLAN))
        .build();
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let main_before = std::fs::read(main.join(PLAN)).unwrap();
    let snapshot = catalog_snapshot(&ctx, &main);

    let first = event(&ctx, "plan", note("first from the worktree"))
        .await
        .unwrap();
    let second = event(&ctx, "plan", note("second from the worktree"))
        .await
        .unwrap();

    assert_eq!(first["parent_event_id"], Value::Null, "{first}");
    assert_eq!(second["parent_event_id"], first["event_id"], "{second}");
    let wt_text = read(&wt.join(PLAN));
    assert!(wt_text.contains(first["event_id"].as_str().unwrap()));
    assert!(wt_text.contains(second["event_id"].as_str().unwrap()));
    assert_eq!(std::fs::read(main.join(PLAN)).unwrap(), main_before);
    assert_eq!(
        catalog_snapshot(&ctx, &main),
        snapshot,
        "no row at the worktree path, none touched"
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
    // A file write that fails: the twin.
    let path = root.join(NOTES);
    if make_read_only(&path) {
        let msg = refusal(event(&ctx, "notes", note("x")).await);
        assert!(msg.contains(&format!("`{NOTES}`")), "{msg}");
        texts.push(msg);
        make_writable(&path);
    } else {
        eprintln!("the failed-write case skipped: a read-only file does not bind this user");
    }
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

    assert!(texts.len() >= 9, "{texts:#?}");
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
/// index) is refused led by the field, and no row, event, edge or fork appears: here the `id` (an
/// `also_mutates` item is pinned by `an_also_mutates_id_only_the_old_catalog_holds_is_refused`).
#[tokio::test]
async fn a_hex_id_only_the_old_catalog_holds_is_refused_as_the_document() {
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

    let msg = refusal(event(&ctx, vendor.as_str(), note("by id")).await);
    assert!(msg.starts_with("`id`: "), "{msg}");
    assert!(
        msg.contains(&crate::librarian::tools::doc_ref::outside_key_space_where_instead())
            && !msg.contains("workspace="),
        "the not-indexed remedy, with no workspace= remedy: {msg}"
    );

    assert_eq!(read(&root.join(VENDOR)), vendor_text);
    assert_eq!(read(&root.join(PLAN)), PLAN_TEXT);
    assert_eq!(catalog_snapshot(&ctx, &root), before);
    for table in ["events", "event_edges", "artifact_link"] {
        assert_eq!(count(&ctx, table), 0, "{table}");
    }
}

// ---- the behaviours every event shares: rows, edges, observations, the text twin ----

/// R5: an `intent` of the same document is resolved by a `verdict`, and only once; the verdict's
/// section carries its `resolves` id and chains off the intent's. A target that is no intent is
/// refused. On a checkout whose old-catalog rows are kept the calls write no row.
// mutation: read the intent's events from the old catalog, or leave out the `already resolved`
// check.
#[tokio::test]
async fn a_verdict_intent_in_the_same_document_resolves() {
    use crate::librarian::text::event_text::parse_event_sections;
    let (_tmp, root, ctx) = super::testfixture::mixed_umbrella(&[(NOTES, NOTES_TEXT)]);
    assert!(
        super::row_upkeep::old_rows_maintained(&ctx, &root),
        "precondition: rows kept"
    );
    let before = catalog_snapshot(&ctx, &root);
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

    let before_text = read(&root.join(NOTES));
    let msg = refusal(event(&ctx, "notes", verdict("refuted")).await);
    assert!(
        msg.contains(&format!("intent {intent_id} already resolved")),
        "{msg}"
    );
    assert_eq!(
        read(&root.join(NOTES)),
        before_text,
        "the refusal wrote nothing"
    );

    // A target that is a note, not an intent.
    let noted = event(&ctx, "notes", note("a note")).await.unwrap();
    let note_id = noted["event_id"].as_str().unwrap();
    let msg = refusal(
        event(
            &ctx,
            "notes",
            json!({"kind": "verdict", "payload": {"outcome": "confirmed"},
                   "resolves_intent_event_id": note_id}),
        )
        .await,
    );
    assert!(
        msg.contains(&format!("target event {note_id} is kind=note, not intent")),
        "{msg}"
    );
    assert_eq!(count(&ctx, "artifact"), 0, "no row for the document");
    assert_eq!(catalog_snapshot(&ctx, &root), before, "the old catalog");
}

/// R5: an intent of another document is not found: the check reads the events of the target
/// document alone. The same verdict on the intent's own document resolves it.
// mutation: resolve the intent over the events of every document.
#[tokio::test]
async fn a_verdict_intent_in_another_document_is_refused_as_not_found() {
    let (_tmp, root, ctx) = derived(&[(NOTES, NOTES_TEXT), (PLAN, PLAN_TEXT)]);
    let intent = event(
        &ctx,
        "notes",
        json!({"kind": "intent", "payload": {"hypothesis": "X causes Y"}}),
    )
    .await
    .unwrap();
    let intent_id = intent["event_id"].as_str().unwrap().to_string();
    let verdict = json!({"kind": "verdict", "payload": {"outcome": "confirmed"},
                         "resolves_intent_event_id": intent_id});
    let plan_before = read(&root.join(PLAN));
    let notes_before = read(&root.join(NOTES));

    let msg = refusal(event(&ctx, "plan", verdict.clone()).await);

    assert!(
        msg.contains(&format!("target event {intent_id} not found")),
        "{msg}"
    );
    assert_eq!(read(&root.join(PLAN)), plan_before, "nothing was written");
    assert_eq!(read(&root.join(NOTES)), notes_before);
    let out = event(&ctx, "notes", verdict).await.unwrap();
    assert_eq!(out["text_twin"], "written", "{out}");
}

/// An intent's `inputs` round-trip unchanged through the section's payload.
#[tokio::test]
async fn intent_inputs_payload_passthrough() {
    use crate::librarian::text::event_text::parse_event_sections;
    let (_tmp, root, ctx) = derived(&[(PLAN, PLAN_TEXT)]);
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

    let sections = parse_event_sections(&read(&root.join(PLAN)));
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].id, out["event_id"].as_str().unwrap());
    assert_eq!(sections[0].payload["inputs"], inputs);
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
    let sections =
        crate::librarian::text::event_text::parse_event_sections(&read(&root.join(PLAN)));
    assert_eq!(sections.len(), 2, "both events are in the file");
}

/// Two notes keep one `## Events` heading and the call order, the second chaining off the first;
/// the frontmatter is untouched.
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
    assert_eq!(count(&ctx, "artifact"), 0, "no row describes the bytes");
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

/// A worktree write makes no row for any document it names, whether or not the main checkout has a
/// row for it: no fork, no `worktree_fork` event, no `worktree_of` link. The main checkout's row
/// stays as it was.
#[tokio::test]
async fn a_worktree_event_writes_no_row_for_any_document_it_names() {
    let (_tmp, main, wt, project) = linked_worktree(&[(PLAN, PLAN_TEXT), (A, A_TEXT)]);
    let main_id = id_at(&main, PLAN);
    let main_row = crate::librarian::preview::row::TestArtifactRowBuilder::new(&main_id)
        .with_abs_path(main.join(PLAN))
        .build();
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
    let snapshot = catalog_snapshot(&ctx, &main);
    let mut ev = note("touches a");
    ev["also_mutates"] = json!(["a"]);

    let out = event(&ctx, "plan", ev).await.unwrap();

    assert_eq!(out["text_twin"], json!("written"), "{out}");
    assert!(read(&wt.join(PLAN)).contains("[[a]]"));
    assert_eq!(count(&ctx, "artifact"), 1, "only the seeded main row");
    assert_eq!(count(&ctx, "events"), 0, "no event, no worktree_fork");
    assert_eq!(count(&ctx, "artifact_link"), 0, "no `worktree_of` link");
    assert_eq!(catalog_snapshot(&ctx, &main), snapshot);
}
