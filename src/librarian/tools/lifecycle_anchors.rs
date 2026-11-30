//! The writer of a decision's `anchors`: [`write_anchors`] replaces the list in the entry file the
//! document it is given names, through `lifecycle::write::set_anchors`. It is the body of
//! `DocDoor::set_anchors` on the command-line door (`cli::boxes::door::LibrarianDoor`); the `doc`
//! door itself refuses the reserved key `anchors`, and no tool parameter reaches this function.
//!
//! The checkout must have opted in to the derived index (`derived_checkout_for_write` refuses one
//! that has not). The document is a key or a hex id, resolved over that index in the session's own
//! checkout: the file is written and an old catalog row at the same path is brought in line with
//! it, and no row is inserted. A hex id only the old catalog holds is refused.
//!
//! It takes no lock of its own: the box verb holds the project write lock across its whole run
//! (`cli::boxes::door`), and a second take in the same process would wait on the first.

use anyhow::Result;
use serde_json::{json, Value};
use std::path::Path;

use super::create_lifecycle::problems_text;
use super::old_row::refresh_old_row_if_present;
use super::write_target::{resolve_for_write, WriteTarget};
use super::{
    derived_checkout_for_write, managed_roots, root_and_rel_path, LibrarianRecoverableError,
    ToolContext,
};
use crate::librarian::lifecycle::anchor::Anchor;
use crate::librarian::lifecycle::collection::{load_collection_dir_lenient, CollectionLoadError};
use crate::librarian::lifecycle::layout::place;
use crate::librarian::lifecycle::write::{read_entry_ignoring_anchors, set_anchors};
use crate::librarian::read_door::{ReadDoor, ReadError};

/// The entry kind that holds anchors.
const DECISION: &str = crate::librarian::lifecycle::timeline::load::DECISION_KIND;

fn refuse(text: impl Into<String>) -> anyhow::Error {
    LibrarianRecoverableError::new(text)
}

/// Refuses an entry of `kind` unless its box anchors that kind: the kinds `anchored_kinds` of the
/// readme of the box lists, else `decision` (`CollectionSchema::anchored`). `root` is the checkout
/// the entry at `rel_path` lies under. A readme that does not load, or no root, leaves the default,
/// so a damaged box keeps the rule it had before the key existed.
fn ensure_box_anchors(root: Option<&Path>, rel_path: &str, kind: &str) -> Result<()> {
    let loaded = match (root, place(rel_path)) {
        (Some(root), Some(Ok(placed))) => {
            match load_collection_dir_lenient(root, &placed.collection_dir) {
                Ok(loaded) => Some(loaded),
                // Nothing is written on a checkout that still has the old layout.
                Err(e @ CollectionLoadError::OldLayout) => return Err(refuse(e.to_string())),
                Err(_) => None,
            }
        }
        _ => None,
    };
    let anchored: Vec<&str> = match &loaded {
        Some(loaded) => loaded.schema().anchored(),
        None => vec![DECISION],
    };
    if anchored.contains(&kind) {
        return Ok(());
    }
    let kinds = anchored
        .iter()
        .map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(", ");
    Err(refuse(format!(
        "{rel_path} is an entry of kind `{kind}`, and its box holds anchors on {kinds}; anchor an \
         entry of that kind"
    )))
}

/// Replace the `anchors` of the decision `doc` names with `anchors` (an empty slice removes the
/// key) and return `{"key", "rel_path", "anchors": <count>}`, with `"id"` added where no key
/// addresses the document.
///
/// The checkout must have opted in to the derived index ([`derived_checkout_for_write`] refuses one
/// that has not, before any change). `doc` is a key (bare or `[[repo/key]]`) or the 16-hex id of a
/// document the derived index holds, resolved by [`resolve_for_write`]: the file is the
/// `<git root>/<rel_path>` of the session's own checkout (in a linked worktree, the worktree's file,
/// and no row is forked). The entry is proven a `decision` from the file, and the file is written;
/// an old row at that same path follows the file ([`refresh_old_row_if_present`]); no row is
/// inserted and no row of another path is read or touched. A hex id only the old catalog holds is
/// refused (E7c-1, R2). A refusal names `rel_path`, never an absolute path and never `reindex`.
///
/// Refused, with the file unchanged: a document the index does not have; a document that does not
/// place as a lifecycle entry; an entry whose `entry_kind` its box does not anchor (`decision`
/// unless the readme sets `anchored_kinds`); an entry that is otherwise unreadable. A list the file
/// holds that does not read is NOT a refusal: it is replaced, since no other lifecycle write can
/// repair it (each starts from the parsed entry).
pub async fn write_anchors(ctx: &ToolContext, doc: &str, anchors: &[Anchor]) -> Result<Value> {
    let project = derived_checkout_for_write(ctx)?;
    let target = resolve_for_write(ctx, project, "id", doc).await?;
    write_derived(ctx, target, anchors)
}

/// The body of [`write_anchors`]: the target is a [`WriteTarget`] of the checkout's derived index.
/// The proof that it is an entry of an anchored kind is read from its file; the old catalog is
/// touched only by [`refresh_old_row_if_present`], after the file is written.
fn write_derived(ctx: &ToolContext, target: WriteTarget, anchors: &[Anchor]) -> Result<Value> {
    let rel_path = target.rel_path.as_str();
    let roots = managed_roots(ctx);
    // The write door's refusals come before the read, as in `doc(update)`; each names `rel_path`,
    // never the path the door would spell.
    let original = ReadDoor::new(roots.clone())
        .text_for_write(&target.abs_path)
        .map_err(|e| match e {
            ReadError::Refused(_) => refuse(format!(
                "{rel_path} cannot be read for a write (it is a link, lies outside the \
                 repository, or is a file the read door keeps out); its anchors are not written"
            )),
            ReadError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => refuse(format!(
                "the file {rel_path} is not on disk; its anchors are not written"
            )),
            ReadError::Io(e) => {
                anyhow::anyhow!(
                    "reading {rel_path} to write its anchors failed: {:?}",
                    e.kind()
                )
            }
        })?;
    if !matches!(
        place(rel_path),
        Some(Ok(p)) if p.role == crate::librarian::lifecycle::layout::Role::Entry
    ) {
        return Err(refuse(format!(
            "{rel_path} is not a lifecycle entry, and only an entry of a kind its box anchors \
                   (`{DECISION}` unless the readme sets `anchored_kinds`) holds anchors; give the key \
                   of an entry in a box"
            )));
    }
    let meta = read_entry_ignoring_anchors(&original).map_err(|problems| {
        refuse(format!(
            "{rel_path} does not read as an entry ({}); fix the file by hand, then write its \
                   anchors",
            problems_text(&problems)
        ))
    })?;
    let root = root_and_rel_path(&roots, &target.abs_path)?.map(|(root, _)| root);
    ensure_box_anchors(root.as_deref(), rel_path, &meta.entry_kind)?;
    let text = set_anchors(&original, anchors).map_err(|problems| {
        refuse(format!(
            "the anchors of {rel_path} cannot be written: {}; fix the file by hand, then write \
             its anchors",
            problems_text(&problems)
        ))
    })?;
    // A leaf link and a path outside the repository are refused here, before the row is touched.
    crate::librarian::util::write_catalogued_file(&roots, &target.abs_path, &text)?;

    // From here the file has changed: a failure of the catalog half says so.
    refresh_old_row_if_present(ctx, &target).map_err(|e| {
        anyhow::anyhow!(
            "the anchors of {rel_path} are written, but the old catalog's row could not be \
             updated ({e:#}); the file is the record"
        )
    })?;
    let mut out = json!({"key": target.key, "rel_path": target.rel_path, "anchors": anchors.len()});
    if target.key.is_none() {
        out["id"] = json!(target.old_id);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use super::write_anchors;
    use crate::librarian::catalog::artifact;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::derived::testkit::{committed_checkout, linked_worktree, opted_in};
    use crate::librarian::lifecycle::anchor::Anchor;
    use crate::librarian::lifecycle::write::read_entry;
    use crate::librarian::preview::row::{ArtifactRow, TestArtifactRowBuilder};
    use crate::librarian::tools::testfixture::{
        break_derived_index, catalog_snapshot, derived_ctx, id_at, plain, BROKEN_INDEX_REFUSAL,
    };
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use crate::librarian::workspace::Root;
    use std::sync::Arc;

    const README: &str = "docs/boxes/d/d/readme.md";
    const DECISION: &str = "docs/boxes/d/d/2026-11-01-pick-x.md";
    const FINDING: &str = "docs/boxes/d/d/2026-11-01-a-finding.md";
    const LEDGER: &str =
        "---\ntitle: Decisions\nlifetime: ledger\nentry_kinds: [decision, finding]\n\
        statuses: {open: open, done: terminal}\ninitial_status: open\n---\n\n# Decisions\n";

    /// An open entry of `entry_kind`; `more` is added to its frontmatter lines.
    fn entry(entry_kind: &str, more: &str) -> String {
        format!(
            "---\nkind: entry\nentry_kind: {entry_kind}\ntitle: Pick X\nstatus: open\n\
             status_since: 2026-11-01\ncreated: 2026-11-01\n{more}---\n\n## Decision\n\n\
             We pick X.\n"
        )
    }

    fn read(root: &Path, rel: &str) -> String {
        std::fs::read_to_string(root.join(rel)).unwrap()
    }

    /// An opted-in checkout of `files` and a context over it whose old catalog holds a stale row
    /// (`updated_at = 1`) of each path of `rowed`.
    fn project<'a>(
        files: &'a [(&'a str, String)],
        rowed: &[&str],
    ) -> (tempfile::TempDir, PathBuf, ToolContext) {
        let (tmp, root) = opted_in(&as_refs(files));
        let rows: Vec<ArtifactRow> = rowed.iter().map(|rel| stale_row(&root, rel)).collect();
        let ctx = derived_ctx(plain(&root), &rows);
        (tmp, root, ctx)
    }

    fn row(ctx: &ToolContext, id: &str) -> crate::librarian::preview::row::ArtifactRow {
        artifact::get(&ctx.catalog.lock(), id).unwrap().unwrap()
    }

    fn anchors() -> Vec<Anchor> {
        let h = "b".repeat(64);
        ["src/a.rs#f", "scripts/g.sh"]
            .iter()
            .map(|t| Anchor::parse(&format!("{t} sha256:{h}")).unwrap())
            .collect()
    }

    fn refusal(e: anyhow::Error) -> String {
        format!("{e:#}")
    }

    // mutation: swallow the load error of `ensure_box_anchors` with `.ok()`.
    #[tokio::test]
    async fn write_anchors_on_the_old_layout_is_refused_with_the_old_layout_line_and_writes_nothing(
    ) {
        let mut files = ledger_files();
        files.push(("docs/trackers/ledgers/bugs/readme.md", "x\n".to_string()));
        let (_tmp, root, ctx) = project(&files, &[DECISION]);
        let id = id_at(&root, DECISION);
        let before = read(&root, DECISION);

        let why = refusal(write_anchors(&ctx, KEY, &anchors()).await.unwrap_err());

        assert!(
            why.contains(crate::librarian::lifecycle::layout::OLD_LAYOUT),
            "{why}"
        );
        assert_eq!(read(&root, DECISION), before, "nothing written");
        assert_eq!(row(&ctx, &id).updated_at, 1, "the row is untouched");
    }

    #[tokio::test]
    async fn write_anchors_sets_the_list_on_a_decision_and_refuses_another_kind() {
        let (_tmp, root, ctx) = project(&ledger_files(), &[DECISION, FINDING]);
        let id = id_at(&root, DECISION);

        let done = write_anchors(&ctx, KEY, &anchors()).await.unwrap();

        assert_eq!(
            done,
            json!({"key": KEY, "rel_path": DECISION, "anchors": 2}),
            "the answer names the entry and the count"
        );
        let text = read(&root, DECISION);
        assert_eq!(read_entry(&text).unwrap().anchors, anchors(), "{text}");
        assert!(
            text.ends_with("## Decision\n\nWe pick X.\n"),
            "body kept: {text}"
        );
        // The row follows the file, as `doc(update)` leaves it.
        let r = row(&ctx, &id);
        assert!(r.updated_at > 1, "updated_at is stamped: {}", r.updated_at);
        let on_disk = std::fs::metadata(root.join(DECISION))
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        assert_eq!(r.file_mtime, on_disk);
        assert_eq!(
            r.file_sha256,
            crate::librarian::util::sha_of_bytes(text.as_bytes())
        );

        // An empty list removes the key.
        let cleared = write_anchors(&ctx, KEY, &[]).await.unwrap();
        assert_eq!(cleared["anchors"], json!(0));
        let text = read(&root, DECISION);
        assert!(!text.contains("anchors"), "{text}");

        // An entry of another kind is refused, and nothing changes.
        let before = read(&root, FINDING);
        let why = refusal(
            write_anchors(&ctx, "2026-11-01-a-finding", &anchors())
                .await
                .unwrap_err(),
        );
        assert!(
            why.contains("finding") && why.contains("decision"),
            "names the kind it has and the kind it needs: {why}"
        );
        assert_eq!(read(&root, FINDING), before);
        assert_eq!(row(&ctx, &id_at(&root, FINDING)).updated_at, 1);
    }

    const LAW_README: &str = "docs/boxes/l/l/readme.md";
    const LAW: &str = "docs/boxes/l/l/2026-11-01-a-law.md";
    const LAW_DECISION: &str = "docs/boxes/l/l/2026-11-01-a-decision.md";
    /// A box whose readme anchors `law` and not `decision`.
    const LAWS: &str =
        "---\ntitle: Laws\nlifetime: ledger\nentry_kinds: [law, decision]\nanchored_kinds: [law]\n\
        statuses: {open: open, done: terminal}\ninitial_status: open\n---\n\n# Laws\n";

    #[tokio::test]
    async fn write_anchors_sets_the_list_on_a_kind_the_box_anchors_and_refuses_the_others() {
        let mut files = ledger_files();
        files.extend([
            (LAW_README, LAWS.to_string()),
            (LAW, entry("law", "")),
            (LAW_DECISION, entry("decision", "")),
        ]);
        let (_tmp, root, ctx) = project(&files, &[]);

        let done = write_anchors(&ctx, "2026-11-01-a-law", &anchors())
            .await
            .unwrap();

        assert_eq!(
            done,
            json!({"key": "2026-11-01-a-law", "rel_path": LAW, "anchors": 2})
        );
        let text = read(&root, LAW);
        assert_eq!(read_entry(&text).unwrap().anchors, anchors(), "{text}");

        // The box lists `law` alone, so its own `decision` is refused, naming what the box anchors.
        let before = read(&root, LAW_DECISION);
        let why = refusal(
            write_anchors(&ctx, "2026-11-01-a-decision", &anchors())
                .await
                .unwrap_err(),
        );
        assert!(
            why.contains("decision") && why.contains("anchors on `law`"),
            "names the kind it has and the kinds the box anchors: {why}"
        );
        assert_eq!(read(&root, LAW_DECISION), before);
    }

    #[tokio::test]
    async fn a_box_without_anchored_kinds_keeps_decision_beside_a_box_that_sets_them() {
        let mut files = ledger_files();
        files.extend([(LAW_README, LAWS.to_string()), (LAW, entry("law", ""))]);
        let (_tmp, _root, ctx) = project(&files, &[]);

        // The rule is read from the box of the entry: the entry of box `l` is anchored, and the
        // finding of box `d`, which sets no `anchored_kinds`, is not.
        write_anchors(&ctx, "2026-11-01-a-law", &anchors())
            .await
            .unwrap();
        let why = refusal(
            write_anchors(&ctx, "2026-11-01-a-finding", &anchors())
                .await
                .unwrap_err(),
        );

        assert!(
            why.contains("finding") && why.contains("decision"),
            "box `d` sets no anchored_kinds, so it keeps `decision`: {why}"
        );
    }

    /// A file edited by hand since the last reindex: its status, title and tags differ from the
    /// row's. `file_sha256` of the row is stamped to the new disk text by the write, which is all
    /// `doctor` compares, so the write itself must bring the three fields in line.
    #[tokio::test]
    async fn write_anchors_brings_the_row_status_title_and_tags_in_line_with_the_file() {
        let on_disk = entry("decision", "tags: [b, a]\n")
            .replace("status: open", "status: done")
            .replace("title: Pick X", "title: Pick Z");
        let files = vec![(README, LEDGER.to_string()), (DECISION, on_disk)];
        let (_tmp, root, ctx) = project(&files, &[DECISION]);
        let id = id_at(&root, DECISION);
        // The row still describes the file as it was: a stale status and title, no tags.
        let before = row(&ctx, &id);
        assert_eq!(
            (before.status.as_str(), before.title.as_deref()),
            ("stale-status", Some("Stale title"))
        );
        assert!(before.tags.is_empty());

        write_anchors(&ctx, KEY, &anchors()).await.unwrap();

        let after = row(&ctx, &id);
        assert_eq!(after.status, "done");
        assert_eq!(after.title.as_deref(), Some("Pick Z"));
        // The row stores tags sorted, whatever order the file lists them in.
        assert_eq!(after.tags, ["a", "b"]);
    }

    #[tokio::test]
    async fn write_anchors_refuses_an_unknown_id_and_a_document_that_is_not_an_entry() {
        // A decision-shaped file outside a ledger does not place as an entry.
        let loose = "docs/issues/2026-11-01-pick-x.md";
        let files = vec![(README, LEDGER.to_string()), (loose, entry("decision", ""))];
        let (_tmp, root, ctx) = project(&files, &[loose]);
        let why = refusal(
            write_anchors(&ctx, "no-such-id", &anchors())
                .await
                .unwrap_err(),
        );
        assert!(why.contains("no-such-id"), "{why}");

        let before = read(&root, loose);
        let why = refusal(write_anchors(&ctx, KEY, &anchors()).await.unwrap_err());
        assert!(why.contains("is not a lifecycle entry"), "{why}");
        assert_eq!(read(&root, loose), before);
        assert_eq!(row(&ctx, &id_at(&root, loose)).updated_at, 1);
    }

    /// Every other lifecycle write reads the entry first and refuses a corrupt `anchors` list, so
    /// this writer is the way out: it replaces a list that does not read.
    #[tokio::test]
    async fn a_decision_whose_anchors_hold_a_bad_item_is_repaired_by_write_anchors() {
        let bad = [
            "anchors:\n- 'not an anchor'\n",
            "anchors: 5\n",
            "anchors:\n- 'src/a.rs sha256:XYZ'\n",
        ];
        let rels: Vec<String> = (0..bad.len())
            .map(|n| format!("docs/boxes/d/d/2026-11-0{}-bad-{n}.md", n + 1))
            .collect();
        let two_faults = "docs/boxes/d/d/2026-11-09-two-faults.md";
        let broken = entry("decision", "anchors: 5\n").replace("status: open\n", "");
        let mut files = vec![(README, LEDGER.to_string()), (two_faults, broken.clone())];
        for (rel, front) in rels.iter().zip(bad) {
            files.push((rel.as_str(), entry("decision", front)));
        }
        let (_tmp, root, ctx) = project(&files, &[]);
        for (n, front) in bad.iter().enumerate() {
            let rel = &rels[n];
            assert!(
                read_entry(&read(&root, rel)).is_err(),
                "the fixture is corrupt: {front}"
            );

            write_anchors(&ctx, &format!("2026-11-0{}-bad-{n}", n + 1), &anchors())
                .await
                .unwrap_or_else(|e| panic!("repair of {front:?}: {e:#}"));

            let text = read(&root, rel);
            assert_eq!(read_entry(&text).unwrap().anchors, anchors(), "{text}");
        }
        // A list that is bad is not the only fault: another defect still refuses the write.
        let why = refusal(
            write_anchors(&ctx, "2026-11-09-two-faults", &anchors())
                .await
                .unwrap_err(),
        );
        assert!(why.contains("status"), "{why}");
        assert_eq!(read(&root, two_faults), broken);
    }
    // ---- Opted-in checkouts ------------------------------------------------------------

    const KEY: &str = "2026-11-01-pick-x";

    /// The files of a checkout with one ledger `d`, a decision and a finding.
    fn ledger_files() -> Vec<(&'static str, String)> {
        vec![
            (README, LEDGER.to_string()),
            (DECISION, entry("decision", "")),
            (FINDING, entry("finding", "")),
        ]
    }

    fn as_refs<'a>(files: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
        files.iter().map(|(p, t)| (*p, t.as_str())).collect()
    }

    /// The old catalog's row of `rel` under `root`, stamped `updated_at = 1` and with a stale
    /// status, title and hash, as an old reindex would have left it.
    fn stale_row(root: &Path, rel: &str) -> ArtifactRow {
        TestArtifactRowBuilder::new(&id_at(root, rel))
            .with_abs_path(root.join(rel))
            .with_kind("entry")
            .with_status("stale-status")
            .with_title("Stale title")
            .with_file_sha256("stale")
            .with_updated_at(1)
            .build()
    }

    /// A context over `project` whose old catalog holds `rows` and that reads the checkout's
    /// derived index.
    fn ctx_over(project: CurrentProject, rows: &[ArtifactRow]) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        for row in rows {
            artifact::upsert(&cat, row).unwrap();
        }
        TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "r".into(),
                path: project.git_root.clone(),
            })
            .with_current_project(Arc::new(project))
            .build()
    }

    fn count(ctx: &ToolContext, table: &str) -> i64 {
        ctx.catalog
            .lock()
            .conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    /// Review Focus 1: a write by key to an opted-in decision with no old row changes the file,
    /// inserts no row, and names the document by `key` and `rel_path` (never `id`, never a path).
    #[tokio::test]
    async fn write_anchors_by_key_writes_the_file_and_no_new_row() {
        let files = ledger_files();
        let (_tmp, root) = opted_in(&as_refs(&files));
        let ctx = derived_ctx(plain(&root), &[]);

        for handle in [
            KEY.to_string(),
            format!("[[{KEY}]]"),
            id_at(&root, DECISION),
        ] {
            // Each round starts from a file with no anchors.
            std::fs::write(root.join(DECISION), entry("decision", "")).unwrap();
            let done = write_anchors(&ctx, &handle, &anchors())
                .await
                .unwrap_or_else(|e| panic!("{handle}: {e:#}"));
            assert_eq!(
                done,
                json!({"key": KEY, "rel_path": DECISION, "anchors": 2}),
                "{handle}: the answer names key and rel_path only"
            );
            let text = read(&root, DECISION);
            assert_eq!(read_entry(&text).unwrap().anchors, anchors(), "{text}");
            assert!(
                text.ends_with("## Decision\n\nWe pick X.\n"),
                "body kept: {text}"
            );
            assert_eq!(count(&ctx, "artifact"), 0, "{handle}: no row was inserted");
        }

        // An empty list removes the key.
        let cleared = write_anchors(&ctx, KEY, &[]).await.unwrap();
        assert_eq!(cleared["anchors"], json!(0));
        assert!(!read(&root, DECISION).contains("anchors"));
    }

    /// R4: a row at the target's own path follows the file (status, title, hash, time); a row at
    /// another path stays; nothing is inserted.
    #[tokio::test]
    async fn write_anchors_refreshes_an_existing_row() {
        let files = ledger_files();
        let (_tmp, root) = opted_in(&as_refs(&files));
        let (mine, other) = (stale_row(&root, DECISION), stale_row(&root, FINDING));
        let ctx = derived_ctx(plain(&root), &[mine.clone(), other.clone()]);

        write_anchors(&ctx, KEY, &anchors()).await.unwrap();

        let cat = ctx.catalog.lock();
        let after = artifact::get(&cat, &mine.id).unwrap().unwrap();
        let text = read(&root, DECISION);
        assert_eq!(after.status, "open", "the file's status");
        assert_eq!(after.title.as_deref(), Some("Pick X"), "the file's title");
        assert_eq!(
            after.file_sha256,
            crate::librarian::util::sha_of_bytes(text.as_bytes())
        );
        assert!(after.updated_at > 1, "{}", after.updated_at);
        assert_eq!(after.abs_path, mine.abs_path, "the path stays");
        assert_eq!(after.kind, "entry", "the other columns stay");
        assert_eq!(
            artifact::get(&cat, &other.id).unwrap().unwrap(),
            other,
            "the row of another path is not touched"
        );
        let rows: i64 = cat
            .conn
            .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2, "no row was inserted");
    }

    /// The proof that the entry is a decision comes from the file: a finding and a document that
    /// is not an entry are refused with the file and the rows unchanged, naming `rel_path`.
    #[tokio::test]
    async fn write_anchors_refuses_an_entry_that_is_not_a_decision() {
        let loose = "docs/issues/2026-11-01-loose.md";
        let mut files = ledger_files();
        files.push((loose, entry("decision", "")));
        let (_tmp, root) = opted_in(&as_refs(&files));
        let finding_row = stale_row(&root, FINDING);
        let ctx = derived_ctx(plain(&root), std::slice::from_ref(&finding_row));
        let finding_before = read(&root, FINDING);
        let loose_before = read(&root, loose);

        let why = refusal(
            write_anchors(&ctx, "2026-11-01-a-finding", &anchors())
                .await
                .unwrap_err(),
        );
        assert!(
            why.contains("finding") && why.contains("decision") && why.contains(FINDING),
            "names the kind it has, the kind it needs and the file: {why}"
        );
        assert_eq!(read(&root, FINDING), finding_before);
        assert_eq!(
            artifact::get(&ctx.catalog.lock(), &finding_row.id)
                .unwrap()
                .unwrap(),
            finding_row
        );

        // A decision-shaped file outside a ledger does not place as an entry.
        let why = refusal(
            write_anchors(&ctx, "2026-11-01-loose", &anchors())
                .await
                .unwrap_err(),
        );
        assert!(why.contains(loose) && why.contains("entry"), "{why}");
        assert_eq!(read(&root, loose), loose_before);
        assert_eq!(count(&ctx, "artifact"), 1, "no row was inserted");
    }

    /// R3: a write in a linked-worktree session changes the WORKTREE's file; the main checkout's
    /// file and row stay, and no fork row, event or link appears. A hex id (the main path's hash,
    /// which `find` lists in a worktree) reaches the same worktree file.
    #[tokio::test]
    async fn write_anchors_in_a_worktree_writes_the_worktrees_file() {
        let files = ledger_files();
        let (_tmp, main, wt, project) = linked_worktree(&as_refs(&files));
        let main_row = stale_row(&main, DECISION);
        let ctx = ctx_over(project, std::slice::from_ref(&main_row));
        let main_file = read(&main, DECISION);
        let tables = |ctx: &ToolContext| {
            (
                count(ctx, "artifact"),
                count(ctx, "events"),
                count(ctx, "artifact_link"),
            )
        };
        let before = tables(&ctx);

        for handle in [KEY.to_string(), id_at(&main, DECISION)] {
            std::fs::write(wt.join(DECISION), entry("decision", "")).unwrap();
            let done = write_anchors(&ctx, &handle, &anchors())
                .await
                .unwrap_or_else(|e| panic!("{handle}: {e:#}"));
            assert_eq!(
                done,
                json!({"key": KEY, "rel_path": DECISION, "anchors": 2}),
                "{handle}"
            );
            let text = read(&wt, DECISION);
            assert_eq!(read_entry(&text).unwrap().anchors, anchors(), "{handle}");
            assert_eq!(read(&main, DECISION), main_file, "{handle}: main file");
            assert_eq!(
                artifact::get(&ctx.catalog.lock(), &main_row.id)
                    .unwrap()
                    .unwrap(),
                main_row,
                "{handle}: the main checkout's row is not touched"
            );
            assert_eq!(
                tables(&ctx),
                before,
                "{handle}: no shadow row, `worktree_fork` event or link"
            );
        }
    }

    /// A row the worktree already holds (a shadow from before) is the one that follows the file.
    #[tokio::test]
    async fn write_anchors_in_a_worktree_refreshes_a_shadow_row_at_the_worktree_path() {
        let files = ledger_files();
        let (_tmp, main, wt, project) = linked_worktree(&as_refs(&files));
        let (main_row, shadow) = (stale_row(&main, DECISION), stale_row(&wt, DECISION));
        let ctx = ctx_over(project, &[main_row.clone(), shadow.clone()]);

        write_anchors(&ctx, KEY, &anchors()).await.unwrap();

        let cat = ctx.catalog.lock();
        let after = artifact::get(&cat, &shadow.id).unwrap().unwrap();
        assert_eq!(after.status, "open");
        assert!(after.updated_at > 1);
        assert_eq!(
            artifact::get(&cat, &main_row.id).unwrap().unwrap(),
            main_row
        );
    }

    /// E4a-R10: no refusal of the derived arm names an absolute path or `reindex`; the file stays.
    #[tokio::test]
    async fn write_anchors_refusals_name_no_absolute_path() {
        let broken_entry = entry("decision", "").replace("status: open\n", "");
        let dup_a = "docs/boxes/d/d/2026-11-02-dup.md";
        let dup_b = "docs/boxes/e/e/2026-11-02-dup.md";
        let gone = "docs/boxes/d/d/2026-11-03-gone.md";
        let broken = "docs/boxes/d/d/2026-11-04-broken.md";
        let loose = "docs/issues/2026-11-05-loose.md";
        let mut files = ledger_files();
        files.extend([
            (dup_a, entry("decision", "")),
            (dup_b, entry("decision", "")),
            (gone, entry("decision", "")),
            (broken, broken_entry.clone()),
            (loose, entry("decision", "")),
        ]);
        let (tmp, main, wt, project) = linked_worktree(&as_refs(&files));
        std::fs::remove_file(wt.join(gone)).unwrap();
        let ctx = ctx_over(project, &[]);

        let mut texts = Vec::new();
        for handle in [
            "2026-11-02-dup",
            "nothing-has-this",
            "0123456789abcdef",
            "2026-11-03-gone",
            "2026-11-04-broken",
            "2026-11-01-a-finding",
            "2026-11-05-loose",
        ] {
            let why = refusal(write_anchors(&ctx, handle, &anchors()).await.unwrap_err());
            texts.push((handle, why));
        }
        // A broken index.
        let (_tmp2, broken_root) = opted_in(&as_refs(&ledger_files()));
        let broken_ctx = derived_ctx(plain(&broken_root), &[]);
        break_derived_index(&broken_root);
        let why = refusal(
            write_anchors(&broken_ctx, KEY, &anchors())
                .await
                .unwrap_err(),
        );
        assert!(why.contains(BROKEN_INDEX_REFUSAL), "{why}");
        texts.push(("broken index", why));

        assert_eq!(read(&wt, broken), broken_entry, "the file is untouched");
        for (handle, msg) in texts {
            assert!(!msg.contains("reindex"), "{handle}: {msg}");
            for path in [
                tmp.path(),
                main.as_path(),
                wt.as_path(),
                broken_root.as_path(),
            ] {
                assert!(
                    !msg.contains(&path.display().to_string()),
                    "{handle} names a path: {msg}"
                );
            }
            assert!(
                !msg.contains("/tmp") && !msg.contains("/dev/shm"),
                "{handle}: {msg}"
            );
        }
    }

    /// R2 (E7c-1): a hex id only the old catalog holds (a decision the key space keeps out of the
    /// index, with a row) is refused like a key the index does not hold: the file and the row stay.
    #[tokio::test]
    async fn a_hex_id_the_index_does_not_hold_is_refused() {
        let kept_out = "docs/boxes/e/e/2026-11-01-kept-out.md";
        let mut files = ledger_files();
        files.push((
            ".codescout/key-space.toml",
            "exclude = [\"docs/boxes/e/e\"]\n".into(),
        ));
        files.push((kept_out, entry("decision", "")));
        let (_tmp, root) = opted_in(&as_refs(&files));
        let row = stale_row(&root, kept_out);
        let ctx = derived_ctx(plain(&root), std::slice::from_ref(&row));

        let before = read(&root, kept_out);

        let err = write_anchors(&ctx, &row.id, &anchors())
            .await
            .expect_err("an id the index does not hold is refused");

        let msg = format!("{err:#}");
        assert!(
            msg.contains(&crate::librarian::tools::doc_ref::outside_key_space_where_instead())
                && !msg.contains("workspace="),
            "the not-indexed remedy, with no workspace= remedy: {msg}"
        );
        assert_eq!(read(&root, kept_out), before, "the file is unchanged");
        assert_eq!(
            artifact::get(&ctx.catalog.lock(), &row.id)
                .unwrap()
                .unwrap()
                .file_sha256,
            row.file_sha256,
            "the row is unchanged"
        );
    }

    /// R1 (E7c-1): a write in a checkout that has not opted in is refused with the line to commit,
    /// by key and by hex id, before any change: the file's bytes and the catalog are as they were.
    #[tokio::test]
    async fn a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing() {
        let files = ledger_files();
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&root, &as_refs(&files));
        let seeded = stale_row(&root, DECISION);
        let ctx = ctx_over(plain(&root), std::slice::from_ref(&seeded));
        let file_before = read(&root, DECISION);
        let catalog_before = catalog_snapshot(&ctx, &root);
        assert!(
            catalog_before.contains("status=stale-status"),
            "precondition: the snapshot holds the old row: {catalog_before}"
        );

        for handle in [KEY, seeded.id.as_str()] {
            let msg = refusal(write_anchors(&ctx, handle, &anchors()).await.unwrap_err());
            assert!(msg.contains("has not opted in"), "{handle}: {msg}");
            assert!(msg.contains("/.codescout/derived.db*"), "{handle}: {msg}");
            assert!(msg.contains(".gitignore"), "{handle}: {msg}");
            assert!(
                !msg.contains(&root.display().to_string()),
                "{handle} names an absolute path: {msg}"
            );
        }

        assert_eq!(read(&root, DECISION), file_before);
        assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
    }

    /// A checkout whose derived catalog git ignores only through `.git/info/exclude` has not opted in
    /// (the committed `.gitignore` lacks the line), although the derived index can be read there:
    /// the write guard refuses it with its own text, before the resolver, which would accept it.
    /// Mutation: drop `derived_checkout_for_write` from `write_anchors` -> the write succeeds.
    #[tokio::test]
    async fn a_checkout_that_ignores_the_index_only_through_info_exclude_is_refused_by_the_guard() {
        let files = ledger_files();
        let (_tmp, root) =
            crate::librarian::derived::testkit::ignored_only_by_info_exclude(&as_refs(&files));
        let seeded = stale_row(&root, DECISION);
        let ctx = ctx_over(plain(&root), std::slice::from_ref(&seeded));
        let file_before = read(&root, DECISION);
        let catalog_before = catalog_snapshot(&ctx, &root);

        for handle in [KEY, seeded.id.as_str()] {
            let msg = refusal(write_anchors(&ctx, handle, &anchors()).await.unwrap_err());
            assert!(msg.contains("has not opted in"), "{handle}: {msg}");
        }

        assert_eq!(read(&root, DECISION), file_before);
        assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
    }
}
