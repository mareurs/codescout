//! The derived arm of `doc(link)` (E6b Task 11: R12, R17, R26). On an opted-in checkout both ends
//! resolve over the derived index in one read; every refusal that needs no row runs first; then the
//! files (a `supersedes` link's destination status, then the relation line in the source) with no
//! catalog lock held; then each end of the `artifact_link` row gets its row through
//! `ensure_old_row` and one short transaction records the link. A failed row write puts the source
//! back and says the destination already changed. No refusal names an absolute path or `reindex`.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::ToolContext;
use super::{artifact::Artifact, Tool};
use crate::librarian::catalog::{artifact, events};
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::tools::testfixture::{
    assert_names_no_path, break_derived_index, catalog_snapshot, derived_ctx, id_at,
    indexed_row as index_row, make_read_only, make_writable, old_arm_legs, plain,
    BROKEN_INDEX_REFUSAL,
};

const NEW: &str = "docs/specs/new-plan.md";
const NEW_TEXT: &str = "---\nkind: spec\ntitle: New plan\nstatus: draft\n---\n\n# New plan\n";
const OLD: &str = "docs/specs/old-plan.md";
const OLD_TEXT: &str = "---\nkind: spec\ntitle: Old plan\nstatus: active\n---\n\n# Old plan\n";
const OTHER: &str = "docs/other.md";
const OTHER_TEXT: &str = "---\nkind: spec\ntitle: Other\nstatus: draft\n---\n\n# Other\n";
/// A file name that gives no key: only its hex id and its `rel_path` name it.
const KEYLESS: &str = "docs/Spec Notes.md";
const KEYLESS_TEXT: &str = "---\nkind: spec\ntitle: Notes\nstatus: draft\n---\n\n# Notes\n";
/// A lifecycle entry: its status is written by `doc(update)` alone.
const ENTRY: &str = "docs/trackers/ledgers/bugs/2026-01-01-broken.md";
const ENTRY_KEY: &str = "2026-01-01-broken";
const ENTRY_TEXT: &str = "---\nkind: bug\ntitle: Broken\nstatus: open\n---\n\n# Broken\n";

/// `link.rs`'s refusal of a superseding link to a lifecycle entry.
const ENTRY_REMEDY: &str =
    "set the status with doc(action=\"update\") and cite the successor in the entry body";

async fn link(ctx: &ToolContext, src: &str, dst: &str, rel: &str) -> anyhow::Result<Value> {
    Artifact
        .call(
            ctx,
            json!({"action": "link", "src_id": src, "dst_id": dst, "rel": rel}),
        )
        .await
}

/// The refusal text of a failed call: message and hint.
fn refusal(result: anyhow::Result<Value>) -> String {
    format!("{:#}", result.expect_err("the link must be refused"))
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

/// Every `artifact_link` row but the worktree lineage, as `(src_id, dst_id, rel)`, sorted.
fn links(ctx: &ToolContext) -> Vec<(String, String, String)> {
    let cat = ctx.catalog.lock();
    let mut stmt = cat
        .conn
        .prepare(
            "SELECT src_id, dst_id, rel FROM artifact_link WHERE rel != 'worktree_of' \
             ORDER BY src_id, dst_id, rel",
        )
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

fn link_row(src: &str, dst: &str, rel: &str) -> (String, String, String) {
    (src.to_string(), dst.to_string(), rel.to_string())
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

/// An opted-in checkout holding `files`, and a session in it whose old catalog is empty.
fn derived(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let (tmp, root) = opted_in(files);
    let ctx = derived_ctx(plain(&root), &[]);
    (tmp, root, ctx)
}

/// A trigger that refuses every insert into `artifact_link` but a worktree lineage link.
fn trip_link_inserts(ctx: &ToolContext) {
    ctx.catalog
        .lock()
        .conn
        .execute_batch(
            "CREATE TRIGGER link_tripwire BEFORE INSERT ON artifact_link
             WHEN NEW.rel != 'worktree_of'
             BEGIN SELECT RAISE(ABORT, 'link tripwire'); END;",
        )
        .unwrap();
}

/// Review Focus 6: a link by keys between two documents the old catalog has no row for writes the
/// relation line into the source, then rows both ends at their own paths and records the edge,
/// with no foreign-key error. The answer names the source by key and `rel_path`.
#[tokio::test]
async fn link_by_keys_with_no_rows_writes_the_line_and_rows_both_ends() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    let before = count(&ctx, "artifact");

    let out = link(&ctx, "new-plan", "[[old-plan]]", "implements")
        .await
        .unwrap();

    assert_eq!(
        out,
        json!({"status": "ok", "key": "new-plan", "rel_path": NEW}),
        "{out}"
    );
    assert_eq!(count(&ctx, "artifact"), before + 2);
    assert_eq!(
        links(&ctx),
        vec![link_row(
            &id_at(&root, NEW),
            &id_at(&root, OLD),
            "implements"
        )]
    );
    let text = read(&root.join(NEW));
    assert_eq!(
        text,
        format!("{NEW_TEXT}\n## Relations\n\n**Implements:** [[old-plan]]\n")
    );
    let src_row = artifact::get(&ctx.catalog.lock(), &id_at(&root, NEW))
        .unwrap()
        .expect("the source's row at its path");
    assert_eq!(src_row.abs_path, root.join(NEW));
    assert_eq!(
        src_row.file_sha256,
        crate::librarian::util::sha_of_bytes(text.as_bytes()),
        "the row describes the file as written"
    );
    let dst_row = artifact::get(&ctx.catalog.lock(), &id_at(&root, OLD))
        .unwrap()
        .expect("the destination's row at its path");
    assert_eq!(dst_row.abs_path, root.join(OLD));
    assert_eq!(
        read(&root.join(OLD)),
        OLD_TEXT,
        "a plain link writes no dst"
    );
}

/// A `supersedes` link writes the destination's `status: superseded` into its file, then brings
/// the destination's existing row in step with that file: the row keeps its id, `created_at` and
/// `source` (it is refreshed, never upserted), and a row at another path is untouched. The source
/// gets its line, the edge and the `superseded_by` event. The answer names the destination.
#[tokio::test]
async fn a_supersedes_link_writes_the_dst_status_then_refreshes_its_row_and_never_upserts() {
    let (_tmp, root) = opted_in(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT), (OTHER, OTHER_TEXT)]);
    let dst_row = artifact::TestArtifactRowBuilder::new(&id_at(&root, OLD))
        .with_abs_path(root.join(OLD))
        .with_kind("spec")
        .with_status("active")
        .with_source("custom")
        .with_created_at(7)
        .with_file_sha256("stale")
        .build();
    let other_row = index_row(&root, OTHER);
    let ctx = derived_ctx(plain(&root), &[dst_row.clone(), other_row.clone()]);
    events::insert(
        &ctx.catalog.lock(),
        &events::TestEventRowBuilder::new(&other_row.id, "note")
            .with_id("01J00000000000000000000OLD")
            .with_created_at(1)
            .build(),
    )
    .unwrap();
    let other_label = format!(
        "<id:{}>",
        root.join(OTHER)
            .display()
            .to_string()
            .replace(&root.display().to_string(), "<root>")
    );
    let other_lines = |snapshot: &str| -> Vec<String> {
        snapshot
            .lines()
            .filter(|line| line.contains(&other_label))
            .map(str::to_string)
            .collect()
    };
    let others_before = other_lines(&catalog_snapshot(&ctx, &root));
    assert_eq!(
        others_before.len(),
        2,
        "precondition: its row and its event"
    );

    let out = link(&ctx, "new-plan", "old-plan", "supersedes")
        .await
        .unwrap();

    assert_eq!(
        out,
        json!({
            "ok": true,
            "superseded": {"key": "old-plan", "rel_path": OLD, "status": "superseded",
                           "previous_status": "active"},
            "text_twin": "written",
            "key": "old-plan",
            "rel_path": OLD,
        }),
        "{out}"
    );
    let dst_text = read(&root.join(OLD));
    assert!(dst_text.contains("status: superseded"), "{dst_text}");
    let kept = artifact::get(&ctx.catalog.lock(), &dst_row.id)
        .unwrap()
        .expect("the destination's row stays");
    assert_eq!(kept.status, "superseded", "refreshed from the file");
    assert_eq!(
        kept.file_sha256,
        crate::librarian::util::sha_of_bytes(dst_text.as_bytes()),
        "refreshed from the file"
    );
    assert_eq!(kept.created_at, 7, "never upserted");
    assert_eq!(kept.source.as_deref(), Some("custom"), "never upserted");
    assert_eq!(
        other_lines(&catalog_snapshot(&ctx, &root)),
        others_before,
        "a row at another path is untouched"
    );
    let src = id_at(&root, NEW);
    assert!(read(&root.join(NEW)).ends_with("## Relations\n\n**Supersedes:** [[old-plan]]\n"));
    assert_eq!(links(&ctx), vec![link_row(&src, &dst_row.id, "supersedes")]);
    assert_eq!(kinds_of(&ctx, &src), ["superseded_by"]);
}

/// R3, R19, I-1: a link in a linked worktree writes the worktree's files; each end the main
/// checkout has a row for is forked with lineage into a shadow at the worktree path, the edge joins
/// the shadows, and the main checkout's files and rows stay byte-identical.
#[tokio::test]
async fn a_link_in_a_worktree_writes_the_worktree_files_and_leaves_the_main_rows_byte_identical() {
    let (_tmp, main, wt, project) = linked_worktree(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    let main_rows = [index_row(&main, NEW), index_row(&main, OLD)];
    let ctx = derived_ctx(project, &main_rows);
    let main_files: Vec<Vec<u8>> = [NEW, OLD]
        .iter()
        .map(|rel| std::fs::read(main.join(rel)).unwrap())
        .collect();
    let rows_of = |ctx: &ToolContext| -> Vec<Option<artifact::ArtifactRow>> {
        main_rows
            .iter()
            .map(|row| artifact::get(&ctx.catalog.lock(), &row.id).unwrap())
            .collect()
    };
    let main_before = rows_of(&ctx);

    let out = link(&ctx, "new-plan", "old-plan", "supersedes")
        .await
        .unwrap();

    assert_eq!(out["text_twin"], json!("written"), "{out}");
    assert!(read(&wt.join(NEW)).contains("**Supersedes:** [[old-plan]]"));
    assert!(read(&wt.join(OLD)).contains("status: superseded"));
    let main_after: Vec<Vec<u8>> = [NEW, OLD]
        .iter()
        .map(|rel| std::fs::read(main.join(rel)).unwrap())
        .collect();
    assert_eq!(main_after, main_files, "the main checkout's files");
    assert_eq!(rows_of(&ctx), main_before, "the main checkout's rows");
    let (src, dst) = (id_at(&wt, NEW), id_at(&wt, OLD));
    assert_eq!(links(&ctx), vec![link_row(&src, &dst, "supersedes")]);
    for shadow in [&src, &dst] {
        assert!(
            kinds_of(&ctx, shadow).contains(&"worktree_fork".to_string()),
            "{shadow}: forked with lineage"
        );
    }
    let shadow = artifact::get(&ctx.catalog.lock(), &dst).unwrap().unwrap();
    assert_eq!(shadow.status, "superseded");
}

/// E7b-1 R5: a destination the index holds with no key has no `[[key]]` form, so the link has no
/// text home: it is refused, naming the source and why, before any row or file is written.
#[tokio::test]
async fn a_link_whose_destination_has_no_key_is_refused() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (KEYLESS, KEYLESS_TEXT)]);
    let keyless = id_at(&root, KEYLESS);

    let msg = refusal(link(&ctx, "new-plan", &keyless, "implements").await);

    assert!(
        msg.contains("doc(link)")
            && msg.contains(&format!("`{NEW}` is not written"))
            && msg.contains(&format!("target not nameable: `{KEYLESS}` has no key")),
        "{msg}"
    );
    assert_eq!(read(&root.join(NEW)), NEW_TEXT);
    assert!(links(&ctx).is_empty(), "no edge row");
    assert_eq!(count(&ctx, "artifact"), 0, "no ensured row");
    assert_names_no_path(&[msg], &[&root]);
}

/// E7b-1 R5: a rel that gives no label cannot be written as a relation line, so the link is
/// refused and records nothing.
#[tokio::test]
async fn a_link_whose_rel_is_not_a_label_is_refused() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "new-plan", "old-plan", "depends2").await);

    assert!(
        msg.contains(&format!("`{NEW}` is not written")) && msg.contains("rel is not a label: "),
        "{msg}"
    );
    assert_eq!(read(&root.join(NEW)), NEW_TEXT);
    assert!(links(&ctx).is_empty(), "no edge row");
    assert_eq!(count(&ctx, "artifact"), 0, "no ensured row");
}

const LEDGER: &str = "docs/ledger.md";
const LEDGER_TEXT: &str = "---\nkind: tracker\nentry_prefix: F\n---\n\n# Ledger\n";
const INDEX: &str = "docs/index.md";
const INDEX_TEXT: &str = "---\nkind: collection\n---\n\n# Index\n";

/// E7b-1 R5: a ledger or a collection index holds many records, so a relation line in it names no
/// one subject: the link from it is refused with the reason, and nothing is written.
#[tokio::test]
async fn a_link_from_a_ledger_is_refused_and_writes_nothing() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, LEDGER_TEXT), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "ledger", "old-plan", "implements").await);

    assert!(
        msg.contains(&format!("`{LEDGER}` is not written")) && msg.contains("a ledger"),
        "{msg}"
    );
    assert_eq!(read(&root.join(LEDGER)), LEDGER_TEXT, "the source bytes");
    assert_eq!(read(&root.join(OLD)), OLD_TEXT);
    assert!(links(&ctx).is_empty(), "no edge row");
    assert_eq!(count(&ctx, "artifact"), 0, "no ensured row");
    assert_eq!(count(&ctx, "events"), 0);
    assert_names_no_path(&[msg], &[&root]);
}

#[tokio::test]
async fn a_link_from_a_collection_index_is_refused() {
    let (_tmp, root, ctx) = derived(&[(INDEX, INDEX_TEXT), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "index", "old-plan", "implements").await);

    assert!(msg.contains("a collection index"), "{msg}");
    assert_eq!(read(&root.join(INDEX)), INDEX_TEXT);
    assert!(links(&ctx).is_empty());
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// E7b-1 R5: only the source is judged; a link to a ledger names the ledger by key in the line of
/// a plain source.
#[tokio::test]
async fn a_link_to_a_ledger_is_written() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (LEDGER, LEDGER_TEXT)]);

    let out = link(&ctx, "new-plan", "ledger", "implements")
        .await
        .unwrap();

    assert_eq!(out["status"], json!("ok"), "{out}");
    assert_eq!(
        read(&root.join(NEW)),
        format!("{NEW_TEXT}\n## Relations\n\n**Implements:** [[ledger]]\n")
    );
    assert_eq!(read(&root.join(LEDGER)), LEDGER_TEXT);
    assert_eq!(links(&ctx).len(), 1);
}

/// Review Focus 4: a superseding link from a ledger is refused before the destination's status
/// write, so the destination file keeps its status.
#[tokio::test]
async fn a_superseding_link_from_a_ledger_leaves_the_destination_status() {
    let (_tmp, root, ctx) = derived(&[(LEDGER, LEDGER_TEXT), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "ledger", "old-plan", "supersedes").await);

    assert!(msg.contains("a ledger"), "{msg}");
    assert_eq!(read(&root.join(OLD)), OLD_TEXT, "the destination's status");
    assert_eq!(read(&root.join(LEDGER)), LEDGER_TEXT);
    assert!(links(&ctx).is_empty());
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// A superseding link whose destination has no key is refused before the destination's status
/// write too.
#[tokio::test]
async fn a_superseding_link_to_a_keyless_destination_leaves_its_status() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (KEYLESS, KEYLESS_TEXT)]);
    let keyless = id_at(&root, KEYLESS);

    let msg = refusal(link(&ctx, "new-plan", &keyless, "supersedes").await);

    assert!(msg.contains("target not nameable"), "{msg}");
    assert_eq!(read(&root.join(KEYLESS)), KEYLESS_TEXT);
    assert_eq!(read(&root.join(NEW)), NEW_TEXT);
    assert!(links(&ctx).is_empty());
}

/// Review Focus 5: the shared check runs first, so a ledger that already holds the identical line
/// is refused, not skipped as `already present`.
#[tokio::test]
async fn a_link_from_a_ledger_with_the_line_present_is_refused() {
    let with_line = format!("{LEDGER_TEXT}\n## Relations\n\n**Implements:** [[old-plan]]\n");
    let (_tmp, root, ctx) = derived(&[(LEDGER, &with_line), (OLD, OLD_TEXT)]);

    let msg = refusal(link(&ctx, "ledger", "old-plan", "implements").await);

    assert!(msg.contains("a ledger"), "{msg}");
    assert!(!msg.contains("already present"), "{msg}");
    assert_eq!(read(&root.join(LEDGER)), with_line);
    assert!(links(&ctx).is_empty());
}

/// Review Focus 3: in a linked worktree the file judged is the worktree's copy (the file the write
/// lands on), and a refusal forks nothing: the main checkout has rows for both documents, the
/// worktree's copy of the source is a ledger, and no shadow row, fork event, lineage link or file
/// byte appears.
#[tokio::test]
async fn a_refused_link_in_a_linked_worktree_forks_nothing() {
    let (_tmp, main, wt, project) = linked_worktree(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    let main_rows = [index_row(&main, NEW), index_row(&main, OLD)];
    let ctx = derived_ctx(project, &main_rows);
    let ledger_copy = "---\nkind: tracker\nentry_prefix: F\n---\n\n# New plan\n";
    std::fs::write(wt.join(NEW), ledger_copy).unwrap();

    let msg = refusal(link(&ctx, "new-plan", "old-plan", "supersedes").await);

    assert!(msg.contains("a ledger"), "{msg}");
    assert_eq!(count(&ctx, "artifact"), 2, "no shadow row");
    assert_eq!(count(&ctx, "events"), 0, "no worktree_fork event");
    assert_eq!(count(&ctx, "artifact_link"), 0, "no edge, no worktree_of");
    assert_eq!(read(&wt.join(NEW)), ledger_copy);
    assert_eq!(read(&wt.join(OLD)), OLD_TEXT, "the destination's status");
    assert_eq!(read(&main.join(NEW)), NEW_TEXT);
}

/// The control: the main checkout's copy is a ledger but the worktree's copy, which the write
/// lands on, is plain: the link is written (and forks, as before).
#[tokio::test]
async fn a_link_in_a_linked_worktree_whose_main_copy_is_a_ledger_is_written() {
    let (_tmp, main, wt, project) = linked_worktree(&[(NEW, LEDGER_TEXT), (OLD, OLD_TEXT)]);
    let main_rows = [index_row(&main, NEW), index_row(&main, OLD)];
    let ctx = derived_ctx(project, &main_rows);
    std::fs::write(wt.join(NEW), NEW_TEXT).unwrap();

    let out = link(&ctx, "new-plan", "old-plan", "implements")
        .await
        .unwrap();

    assert_eq!(out["status"], json!("ok"), "{out}");
    assert!(read(&wt.join(NEW)).contains("**Implements:** [[old-plan]]"));
    assert_eq!(read(&main.join(NEW)), LEDGER_TEXT);
    assert!(
        kinds_of(&ctx, &id_at(&wt, NEW)).contains(&"worktree_fork".to_string()),
        "forked with lineage"
    );
}

/// R17: a row write that fails after the files puts the source back and says so naming its
/// `rel_path`; a `supersedes` link also says the destination was already changed (its status write
/// stays, as on the old arm). No edge is recorded; the rows `ensure_old_row` made stay.
#[tokio::test]
async fn a_failed_row_write_restores_the_source_and_says_the_destination_changed() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    trip_link_inserts(&ctx);

    let msg = refusal(link(&ctx, "new-plan", "old-plan", "supersedes").await);

    assert_eq!(read(&root.join(NEW)), NEW_TEXT, "the source was put back");
    assert!(
        read(&root.join(OLD)).contains("status: superseded"),
        "the destination's status write stays"
    );
    assert!(
        msg.contains(&format!(
            "doc(link) on `{NEW}`: the catalog write failed after "
        )) && msg.contains("link tripwire")
            && msg.contains("The document was put back as it was.")
            && msg.contains(&format!(
                "The destination `{OLD}` was already changed to `status: superseded`"
            )),
        "{msg}"
    );
    assert_eq!(links(&ctx), vec![]);
    assert_eq!(count(&ctx, "artifact"), 2, "the ensured rows stay");

    let msg = refusal(link(&ctx, "new-plan", "old-plan", "implements").await);
    assert_eq!(read(&root.join(NEW)), NEW_TEXT, "the source was put back");
    assert!(
        msg.contains("link tripwire") && !msg.contains("was already changed"),
        "a plain link changes no destination: {msg}"
    );
}

/// I-8: a `supersedes` link to a lifecycle entry is refused with `link.rs`'s words before anything
/// is written, though no row exists for the entry (judged by its path): in the main checkout, and in
/// a worktree whose main checkout has a row for it (no shadow, no fork event, no lineage link).
#[tokio::test]
async fn a_supersedes_link_to_an_entry_is_refused() {
    let refused = |msg: &str| {
        assert!(
            msg.contains("an entry's status is written by doc(action=\"update\")")
                && msg.contains(ENTRY_REMEDY),
            "{msg}"
        );
    };

    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (ENTRY, ENTRY_TEXT)]);
    let snapshot = catalog_snapshot(&ctx, &root);
    refused(&refusal(
        link(&ctx, "new-plan", ENTRY_KEY, "supersedes").await,
    ));
    assert_eq!(read(&root.join(ENTRY)), ENTRY_TEXT);
    assert_eq!(read(&root.join(NEW)), NEW_TEXT);
    assert_eq!(catalog_snapshot(&ctx, &root), snapshot, "no row, no link");
    assert_eq!(count(&ctx, "artifact"), 0);

    let (_wtmp, main, wt, project) = linked_worktree(&[(NEW, NEW_TEXT), (ENTRY, ENTRY_TEXT)]);
    let wctx = derived_ctx(project, &[index_row(&main, NEW), index_row(&main, ENTRY)]);
    let snapshot = catalog_snapshot(&wctx, &main);
    refused(&refusal(
        link(&wctx, "new-plan", ENTRY_KEY, "supersedes").await,
    ));
    for root in [&main, &wt] {
        assert_eq!(read(&root.join(ENTRY)), ENTRY_TEXT);
        assert_eq!(read(&root.join(NEW)), NEW_TEXT);
    }
    assert_eq!(
        catalog_snapshot(&wctx, &main),
        snapshot,
        "no shadow, no worktree_fork event, no worktree_of link"
    );
}

/// M-12, R1: a broken index refuses the link and nothing is written.
#[tokio::test]
async fn a_broken_index_refuses_and_writes_nothing() {
    let (_tmp, root, ctx) = derived(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    break_derived_index(&root);

    for rel in ["implements", "supersedes"] {
        let msg = refusal(link(&ctx, "new-plan", "old-plan", rel).await);
        assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{rel}: {msg}");
    }
    assert_eq!(read(&root.join(NEW)), NEW_TEXT);
    assert_eq!(read(&root.join(OLD)), OLD_TEXT);
    assert_eq!(count(&ctx, "artifact"), 0);
    assert_eq!(count(&ctx, "artifact_link"), 0);
}

/// E4a-R10: no refusal of the derived arm names an absolute path or `reindex`.
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    const FENCED: &str = "docs/fenced.md";
    let (tmp, root, ctx) = derived(&[
        (NEW, NEW_TEXT),
        (OLD, OLD_TEXT),
        (ENTRY, ENTRY_TEXT),
        (FENCED, "---\nkind: spec\n---\n\n# F\n\n```\nunclosed\n"),
        ("docs/x/dup.md", "# X\n"),
        ("docs/y/dup.md", "# Y\n"),
    ]);
    let mut texts = Vec::new();
    for (src, dst, rel) in [
        ("nothing-has-this-key", "old-plan", "implements"),
        ("new-plan", "nothing-has-this-key", "implements"),
        ("dup", "old-plan", "implements"),
        ("new-plan", ENTRY_KEY, "supersedes"),
        ("new-plan", "0123456789abcdef", "implements"),
        ("fenced", "old-plan", "implements"),
        ("fenced", "old-plan", "supersedes"),
    ] {
        texts.push(refusal(link(&ctx, src, dst, rel).await));
    }
    assert_eq!(
        read(&root.join(OLD)),
        OLD_TEXT,
        "the fenced source refused first"
    );
    // A file write that fails: the relation line, and the destination's status.
    for (path, rel) in [
        (root.join(NEW), "implements"),
        (root.join(OLD), "supersedes"),
    ] {
        // A user a read-only file does not bind (root) cannot set this case up; it is skipped.
        if make_read_only(&path) {
            let msg = refusal(link(&ctx, "new-plan", "old-plan", rel).await);
            texts.push(msg);
            make_writable(&path);
        }
    }
    // A row write that fails after the file writes.
    trip_link_inserts(&ctx);
    texts.push(refusal(
        link(&ctx, "new-plan", "old-plan", "supersedes").await,
    ));
    // A broken index.
    break_derived_index(&root);
    texts.push(refusal(
        link(&ctx, "new-plan", "old-plan", "implements").await,
    ));

    assert!(texts.len() >= 9, "{texts:#?}");
    assert_names_no_path(&texts, &[tmp.path(), &root]);
}

/// A checkout that has not opted in, and an opted-in one with the rollback switch set, link as the
/// old arm did: a plain link and a `supersedes` link write alike (files and catalogs, compared by
/// `catalog_snapshot`), and each leg answers as the old arm answers there (by `abs_path` where the
/// checkout has not opted in, by key where it has, E4c2-R6). A linked worktree with the switch set
/// forks the main rows as the old arm does.
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_writes_exactly_as_before() {
    let files = [(NEW, NEW_TEXT), (OLD, OLD_TEXT), (OTHER, OTHER_TEXT)];
    let [not_opted, switch, worktree] = old_arm_legs(&files);
    let fwd = |path: PathBuf| crate::util::fs::to_forward_slash(&path);

    let mut written = Vec::new();
    for leg in [&not_opted, &switch] {
        let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
        let plain_out = link(ctx, "new-plan", "other", "implements")
            .await
            .unwrap_or_else(|e| panic!("{label}: {e:#}"));
        let superseding = link(ctx, "new-plan", "old-plan", "supersedes")
            .await
            .unwrap_or_else(|e| panic!("{label}: {e:#}"));
        let (want_plain, want_superseding) = if std::ptr::eq(leg, &not_opted) {
            (
                json!({"status": "ok", "abs_path": fwd(root.join(NEW)), "rel_path": NEW}),
                json!({"ok": true,
                       "superseded": {"id": id_at(root, OLD), "status": "superseded",
                                      "previous_status": "active"},
                       "text_twin": "written",
                       "abs_path": fwd(root.join(OLD)), "rel_path": OLD}),
            )
        } else {
            (
                json!({"status": "ok", "key": "new-plan", "rel_path": NEW}),
                json!({"ok": true,
                       "superseded": {"key": "old-plan", "rel_path": OLD,
                                      "status": "superseded", "previous_status": "active"},
                       "text_twin": "written", "key": "old-plan", "rel_path": OLD}),
            )
        };
        assert_eq!(plain_out, want_plain, "{label}");
        assert_eq!(superseding, want_superseding, "{label}");
        let texts: Vec<String> = files.iter().map(|(rel, _)| read(&root.join(rel))).collect();
        written.push((texts, catalog_snapshot(ctx, root)));
    }
    assert!(
        written[0].0[0].contains("**Implements:** [[other]]")
            && written[0].0[0].contains("**Supersedes:** [[old-plan]]"),
        "{}",
        written[0].0[0]
    );
    assert_eq!(written[0], written[1], "the two legs write alike");

    let wt_root = worktree
        .ctx
        .current_project
        .as_ref()
        .unwrap()
        .git_root
        .clone();
    let main_before = std::fs::read(worktree.root.join(OLD)).unwrap();
    link(&worktree.ctx, "new-plan", "old-plan", "supersedes")
        .await
        .unwrap();
    assert_eq!(std::fs::read(worktree.root.join(OLD)).unwrap(), main_before);
    assert!(read(&wt_root.join(OLD)).contains("status: superseded"));
    let shadow = artifact::get(&worktree.ctx.catalog.lock(), &id_at(&wt_root, OLD))
        .unwrap()
        .expect("the old arm forks the main row in a worktree");
    assert_eq!(shadow.status, "superseded");
    assert_eq!(
        artifact::get(&worktree.ctx.catalog.lock(), &id_at(&worktree.root, OLD))
            .unwrap()
            .unwrap()
            .status,
        "active",
        "the main row is merge_worktree's to move"
    );
}

/// R26 (T10-C1): the old arm resolves `src_id` and `dst_id` on entry, so keys that reach it
/// unresolved (the gate closed between the door and the verb, or a direct caller of `link::call`)
/// resolve to the rows' ids, never used as given.
#[tokio::test]
async fn link_resolves_keys_that_reach_its_old_arm_unresolved() {
    let [not_opted, switch, _worktree] = old_arm_legs(&[(NEW, NEW_TEXT), (OLD, OLD_TEXT)]);
    for leg in [&not_opted, &switch] {
        let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
        super::link::call(
            ctx,
            json!({"src_id": "new-plan", "dst_id": "[[old-plan]]", "rel": "implements"}),
        )
        .await
        .unwrap_or_else(|e| panic!("{label}: {e:#}"));
        assert_eq!(
            links(ctx),
            vec![link_row(&id_at(root, NEW), &id_at(root, OLD), "implements")],
            "{label}"
        );
    }
}

/// A document inside the checkout that the key space keeps out of the derived index: only the old
/// catalog holds it, so its hex id resolves to the old arm (R2).
const VENDOR: &str = "contrib/vendor.md";
const VENDOR_TEXT: &str = "---\nkind: spec\ntitle: Vendor\nstatus: active\n---\n\n# Vendor\n";
const KEY_SPACE: (&str, &str) = (".codescout/key-space.toml", "exclude = [\"contrib\"]\n");

/// An opted-in checkout holding `files` (the key space excluding `contrib/`), and a session whose
/// old catalog holds the indexer's row of each of `rows`.
fn with_rows(files: &[(&str, &str)], rows: &[&str]) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let (tmp, root) = opted_in(files);
    let rows: Vec<artifact::ArtifactRow> = rows.iter().map(|rel| index_row(&root, rel)).collect();
    let ctx = derived_ctx(plain(&root), &rows);
    (tmp, root, ctx)
}

/// R2: a source only the old catalog holds (a hex id the index does not hold) runs the old arm
/// whole: it resolves the destination key over the old catalog, writes the relation line into the
/// source's file and records the edge on the source's existing row, making no row. With the gate
/// open the dispatcher names no target, so the answer is the old arm's bare `"ok"`.
#[tokio::test]
async fn a_source_only_the_old_catalog_holds_runs_the_old_arm() {
    let (_tmp, root, ctx) = with_rows(
        &[KEY_SPACE, (VENDOR, VENDOR_TEXT), (OLD, OLD_TEXT)],
        &[VENDOR, OLD],
    );
    let vendor = id_at(&root, VENDOR);

    let out = link(&ctx, &vendor, "old-plan", "implements").await.unwrap();

    assert_eq!(out, json!("ok"), "{out}");
    assert_eq!(
        read(&root.join(VENDOR)),
        format!("{VENDOR_TEXT}\n## Relations\n\n**Implements:** [[old-plan]]\n")
    );
    assert_eq!(
        links(&ctx),
        vec![link_row(&vendor, &id_at(&root, OLD), "implements")]
    );
    assert_eq!(count(&ctx, "artifact"), 2, "the old arm makes no row");
    assert_eq!(read(&root.join(OLD)), OLD_TEXT);
}

/// R2: a superseding link whose destination only the old catalog holds runs the old arm whole,
/// which writes that destination's `status: superseded` into its file and its row; the source keeps
/// no line (the destination lies outside the key space, so it has no `[[key]]` form). The derived
/// arm must not take it: with no `WriteTarget` for the destination it would record a `supersedes`
/// edge and leave the destination's status as it was.
#[tokio::test]
async fn a_superseding_link_to_a_destination_only_the_old_catalog_holds_runs_the_old_arm() {
    let (_tmp, root, ctx) = with_rows(
        &[KEY_SPACE, (VENDOR, VENDOR_TEXT), (NEW, NEW_TEXT)],
        &[VENDOR, NEW],
    );
    let (vendor, src) = (id_at(&root, VENDOR), id_at(&root, NEW));

    let out = link(&ctx, "new-plan", &vendor, "supersedes").await.unwrap();

    assert_eq!(
        out,
        json!({
            "ok": true,
            "superseded": {"id": vendor, "status": "superseded", "previous_status": "active",
                           "key": null, "rel_path": VENDOR},
            "text_twin": "skipped: target not nameable: cite refused: `vendor.md` lies outside \
                          the key space (.codescout/key-space.toml), so it has no key to cite",
        }),
        "{out}"
    );
    assert!(
        read(&root.join(VENDOR)).contains("status: superseded"),
        "the destination's file is written"
    );
    assert_eq!(
        artifact::get(&ctx.catalog.lock(), &vendor)
            .unwrap()
            .unwrap()
            .status,
        "superseded",
        "the destination's row is moved"
    );
    assert_eq!(read(&root.join(NEW)), NEW_TEXT, "no line: no form");
    assert_eq!(links(&ctx), vec![link_row(&src, &vendor, "supersedes")]);
    assert_eq!(kinds_of(&ctx, &src), ["superseded_by"]);
    assert_eq!(count(&ctx, "artifact"), 2);
}

/// R2: a plain link to a destination only the old catalog holds (a document of another
/// repository, named in its `.codescout/repo.toml`) stays on the derived arm: the source gets its
/// row, the edge keeps the destination's hex id, and the relation line names the destination in
/// `grammar_form_of`'s form, `[[repo/key]]`.
#[tokio::test]
async fn a_plain_link_to_a_destination_only_the_old_catalog_holds_keeps_its_hex_and_its_grammar_form(
) {
    let (_tmp, root) = opted_in(&[(NEW, NEW_TEXT)]);
    let other_tmp = tempfile::tempdir().unwrap();
    let other = std::fs::canonicalize(other_tmp.path()).unwrap().join("far");
    crate::librarian::derived::testkit::committed_checkout(
        &other,
        &[
            (".codescout/repo.toml", "name = \"far\"\n"),
            ("docs/far-plan.md", OLD_TEXT),
        ],
    );
    let far_row = index_row(&other, "docs/far-plan.md");
    let far = far_row.id.clone();
    let ctx = derived_ctx(plain(&root), &[far_row]);

    let out = link(&ctx, "new-plan", &far, "implements").await.unwrap();

    assert_eq!(
        out,
        json!({"status": "ok", "key": "new-plan", "rel_path": NEW}),
        "{out}"
    );
    assert_eq!(
        read(&root.join(NEW)),
        format!("{NEW_TEXT}\n## Relations\n\n**Implements:** [[far/far-plan]]\n")
    );
    assert_eq!(
        links(&ctx),
        vec![link_row(&id_at(&root, NEW), &far, "implements")],
        "the edge keeps the destination's hex id"
    );
    assert_eq!(count(&ctx, "artifact"), 2, "the source got its row");
    assert_eq!(read(&other.join("docs/far-plan.md")), OLD_TEXT);
}
