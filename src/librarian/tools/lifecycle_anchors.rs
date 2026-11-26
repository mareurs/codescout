//! The writer of a decision's `anchors`: [`write_anchors`] replaces the list in the entry file the
//! document it is given names, through `lifecycle::write::set_anchors`. It is the body of
//! `DocDoor::set_anchors` on the command-line door (`cli::boxes::door::LibrarianDoor`); the `doc`
//! door itself refuses the reserved key `anchors`, and no tool parameter reaches this function.
//!
//! On a checkout that has opted in to the derived index (write gate open, E6a-R1) the document is
//! a key or a hex id, resolved over that index in the session's own checkout: the file is written
//! and an old catalog row at the same path is brought in line with it, and no row is inserted. On
//! any other checkout, and for a hex id only the old catalog holds, the document is the id of an
//! old catalog row, which the writer brings in line with the file as `doc(action="update")` does.
//!
//! It takes no lock of its own: the box verb holds the project write lock across its whole run
//! (`cli::boxes::door`), and a second take in the same process would wait on the first.

use anyhow::Result;
use serde_json::{json, Value};
use std::path::Path;

use super::create_lifecycle::problems_text;
use super::old_row::refresh_old_row_if_present;
use super::write_target::{resolve_for_write, WriteResolution, WriteTarget};
use super::{
    managed_roots, places_as_entry, root_and_rel_path, LibrarianRecoverableError, ToolContext,
};
use crate::librarian::catalog::artifact::{self, ArtifactRow};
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
/// key) and return `{"key", "rel_path", "anchors": <count>}` (the derived arm) or
/// `{"id", "rel_path", "anchors": <count>}` (the old arm).
///
/// Two arms, as every write of the librarian has under E6a (R1, R2, R4):
///
/// - On a checkout whose write gate is open ([`derived_writes_open`](super::derived_writes_open))
///   `doc` is a key (bare or `[[repo/key]]`) or a 16-hex id, resolved over the checkout's derived
///   index by [`resolve_for_write`]: the file is the `<git root>/<rel_path>` of the session's own
///   checkout (in a linked worktree, the worktree's file, and no row is forked). The entry is proven
///   a `decision` from the file, and the file is written; an old row at that same path follows the
///   file ([`refresh_old_row_if_present`]); no row is inserted and no row of another path is read
///   or touched. The answer names the document by `key` and `rel_path`, and by `id` only where no
///   key addresses it. A refusal names `rel_path`, never an absolute path and never `reindex`.
/// - A hex id the derived index does not hold (only the old catalog does), and every call while the
///   gate is closed, run the old arm unchanged: `doc` is the id of an old catalog row.
///
/// Refused, with the file unchanged: a document no row (old arm) or index (derived arm) has; a
/// document that does not place as a lifecycle entry (`places_as_entry`); an entry whose
/// `entry_kind` is not `decision`; an entry that is otherwise unreadable. A list the file holds
/// that does not read is NOT a refusal: it is replaced, since no other lifecycle write can repair
/// it (each starts from the parsed entry).
///
/// The old arm's row `updated_at`, `file_mtime` and `file_sha256` follow the file, as
/// `doc(update)` sets them. The file is written first; a failed row update says the file is written.
pub async fn write_anchors(ctx: &ToolContext, doc: &str, anchors: &[Anchor]) -> Result<Value> {
    if let Some(project) = super::derived_writes_open(ctx)? {
        match resolve_for_write(ctx, project, "id", doc).await? {
            WriteResolution::Derived(target) => return write_derived(ctx, target, anchors),
            // A hex id only the old catalog holds: the old arm runs unchanged.
            WriteResolution::OldArm => {}
        }
    }
    write_old(ctx, doc, anchors)
}

/// The derived arm of [`write_anchors`]: the target is a [`WriteTarget`] of the checkout's derived
/// index. The proof that it is a `decision` is read from its file, as the old arm reads it; the old
/// catalog is touched only by [`refresh_old_row_if_present`], after the file is written.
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

/// The old arm of [`write_anchors`]: `id` is the id of an old catalog row.
fn write_old(ctx: &ToolContext, id: &str, anchors: &[Anchor]) -> Result<Value> {
    let cat = ctx.catalog.lock();
    let row = artifact::get(&cat, id)?
        .ok_or_else(|| refuse(format!("no catalogued document has the id `{id}`")))?;
    let full = row.abs_path.clone();
    let roots = managed_roots(ctx);
    // The write door's refusals come before the read, as in `doc(update)`.
    let original = ReadDoor::new(roots.clone())
        .text_for_write(&full)
        .map_err(ReadError::into_anyhow)?;
    let (root, rel_path) = match root_and_rel_path(&roots, &full)? {
        Some((root, rel)) if places_as_entry(ctx, &full)? => (root, rel),
        _ => {
            return Err(refuse(format!(
                "the document of id `{id}` is not a lifecycle entry, and only an entry of a kind \
                     its box anchors (`{DECISION}` unless the readme sets `anchored_kinds`) holds \
                     anchors; give the id of an entry in a box"
            )))
        }
    };
    let meta = read_entry_ignoring_anchors(&original).map_err(|problems| {
        refuse(format!(
            "{rel_path} does not read as an entry ({}); fix the file by hand, then write its \
                 anchors",
            problems_text(&problems)
        ))
    })?;
    ensure_box_anchors(Some(&root), &rel_path, &meta.entry_kind)?;
    let text = set_anchors(&original, anchors).map_err(|problems| {
        refuse(format!(
            "the anchors of {rel_path} cannot be written: {}; fix the file by hand, then write \
             its anchors",
            problems_text(&problems)
        ))
    })?;
    // A leaf link and a path outside the repository are refused here, before the row is touched.
    crate::librarian::util::write_catalogued_file(&roots, &full, &text)?;

    let now = chrono::Utc::now().timestamp_millis();
    let file_mtime = std::fs::metadata(&full)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(now);
    let updated = ArtifactRow {
        // The row says what the file says, as the entry path of `doc(update)` leaves it: a file
        // edited by hand since the last reindex must not keep a stale status, title or tags once
        // `file_sha256` below matches the disk (the hash is all `doctor` compares).
        status: meta.status,
        title: Some(meta.title),
        tags: meta.tags,
        updated_at: now,
        file_mtime,
        file_sha256: crate::librarian::util::sha_of_bytes(text.as_bytes()),
        ..row
    };
    artifact::upsert_and_mint_slug(&cat, &updated).map_err(|e| {
        anyhow::anyhow!(
            "the anchors of {rel_path} are written, but the catalog row could not be updated \
             ({e:#}); the file is the record, and a reindex brings the row in line with it"
        )
    })?;
    Ok(json!({"id": id, "rel_path": rel_path, "anchors": anchors.len()}))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::write_anchors;
    use crate::librarian::catalog::artifact::{self, ArtifactRow, TestArtifactRowBuilder};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::derived::testkit::{committed_checkout, linked_worktree, opted_in};
    use crate::librarian::lifecycle::anchor::Anchor;
    use crate::librarian::lifecycle::write::read_entry;
    use crate::librarian::tools::testfixture::{
        break_derived_index, derived_ctx, id_at, plain, BROKEN_INDEX_REFUSAL,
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

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(root: &Path, rel: &str) -> String {
        std::fs::read_to_string(root.join(rel)).unwrap()
    }

    /// A temp project with the ledger readme, and a context whose one root is the project.
    fn project() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), README, LEDGER);
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp.path().to_path_buf(),
            })
            .build();
        (tmp, ctx)
    }

    /// Write `text` at `rel` and give it a catalog row stamped `updated_at = 1`, `file_mtime = 1`,
    /// as an old reindex would have left it. Returns the row's id.
    fn seed(ctx: &ToolContext, root: &Path, rel: &str, text: &str) -> String {
        write(root, rel, text);
        let abs = root.join(rel);
        let id = crate::librarian::ids::artifact_id_from_abs(&abs);
        let row = TestArtifactRowBuilder::new(&id)
            .with_abs_path(abs)
            .with_kind("entry")
            .with_status("open")
            .with_title("Pick X")
            .with_updated_at(1)
            .with_file_mtime(1)
            .build();
        artifact::upsert(&ctx.catalog.lock(), &row).unwrap();
        id
    }

    fn row(ctx: &ToolContext, id: &str) -> artifact::ArtifactRow {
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
        let (tmp, ctx) = project();
        let id = seed(&ctx, tmp.path(), DECISION, &entry("decision", ""));
        write(tmp.path(), "docs/trackers/ledgers/bugs/readme.md", "x\n");
        let before = read(tmp.path(), DECISION);

        let why = refusal(write_anchors(&ctx, &id, &anchors()).await.unwrap_err());

        assert!(
            why.contains(crate::librarian::lifecycle::layout::OLD_LAYOUT),
            "{why}"
        );
        assert_eq!(read(tmp.path(), DECISION), before, "nothing written");
        assert_eq!(row(&ctx, &id).updated_at, 1, "the row is untouched");
    }

    #[tokio::test]
    async fn write_anchors_sets_the_list_on_a_decision_and_refuses_another_kind() {
        let (tmp, ctx) = project();
        let id = seed(&ctx, tmp.path(), DECISION, &entry("decision", ""));

        let done = write_anchors(&ctx, &id, &anchors()).await.unwrap();

        assert_eq!(
            done,
            json!({"id": id, "rel_path": DECISION, "anchors": 2}),
            "the answer names the entry and the count"
        );
        let text = read(tmp.path(), DECISION);
        assert_eq!(read_entry(&text).unwrap().anchors, anchors(), "{text}");
        assert!(
            text.ends_with("## Decision\n\nWe pick X.\n"),
            "body kept: {text}"
        );
        // The row follows the file, as `doc(update)` leaves it.
        let r = row(&ctx, &id);
        assert!(r.updated_at > 1, "updated_at is stamped: {}", r.updated_at);
        let on_disk = std::fs::metadata(tmp.path().join(DECISION))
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
        let cleared = write_anchors(&ctx, &id, &[]).await.unwrap();
        assert_eq!(cleared["anchors"], json!(0));
        let text = read(tmp.path(), DECISION);
        assert!(!text.contains("anchors"), "{text}");

        // An entry of another kind is refused, and nothing changes.
        let finding = seed(&ctx, tmp.path(), FINDING, &entry("finding", ""));
        let before = read(tmp.path(), FINDING);
        let why = refusal(write_anchors(&ctx, &finding, &anchors()).await.unwrap_err());
        assert!(
            why.contains("finding") && why.contains("decision"),
            "names the kind it has and the kind it needs: {why}"
        );
        assert_eq!(read(tmp.path(), FINDING), before);
        assert_eq!(row(&ctx, &finding).updated_at, 1);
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
        let (tmp, ctx) = project();
        write(tmp.path(), LAW_README, LAWS);
        let law = seed(&ctx, tmp.path(), LAW, &entry("law", ""));

        let done = write_anchors(&ctx, &law, &anchors()).await.unwrap();

        assert_eq!(done, json!({"id": law, "rel_path": LAW, "anchors": 2}));
        let text = read(tmp.path(), LAW);
        assert_eq!(read_entry(&text).unwrap().anchors, anchors(), "{text}");

        // The box lists `law` alone, so its own `decision` is refused, naming what the box anchors.
        let decision = seed(&ctx, tmp.path(), LAW_DECISION, &entry("decision", ""));
        let before = read(tmp.path(), LAW_DECISION);
        let why = refusal(
            write_anchors(&ctx, &decision, &anchors())
                .await
                .unwrap_err(),
        );
        assert!(
            why.contains("decision") && why.contains("anchors on `law`"),
            "names the kind it has and the kinds the box anchors: {why}"
        );
        assert_eq!(read(tmp.path(), LAW_DECISION), before);
    }

    #[tokio::test]
    async fn a_box_without_anchored_kinds_keeps_decision_beside_a_box_that_sets_them() {
        let (tmp, ctx) = project();
        write(tmp.path(), LAW_README, LAWS);
        let law = seed(&ctx, tmp.path(), LAW, &entry("law", ""));
        // The derived arm is covered by `write_anchors_by_key_writes_the_file_and_no_new_row`; the
        // gate is one helper both arms call, so an old-arm entry in a second box proves it is read
        // from the box of the entry, not from the box `d` of the fixture.
        let finding = seed(&ctx, tmp.path(), FINDING, &entry("finding", ""));

        write_anchors(&ctx, &law, &anchors()).await.unwrap();
        let why = refusal(write_anchors(&ctx, &finding, &anchors()).await.unwrap_err());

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
        let (tmp, ctx) = project();
        let on_disk = entry("decision", "tags: [b, a]\n")
            .replace("status: open", "status: done")
            .replace("title: Pick X", "title: Pick Z");
        let id = seed(&ctx, tmp.path(), DECISION, &on_disk);
        // The row still describes the file as it was: seeded `open`, `Pick X`, no tags.
        let before = row(&ctx, &id);
        assert_eq!(
            (before.status.as_str(), before.title.as_deref()),
            ("open", Some("Pick X"))
        );
        assert!(before.tags.is_empty());

        write_anchors(&ctx, &id, &anchors()).await.unwrap();

        let after = row(&ctx, &id);
        assert_eq!(after.status, "done");
        assert_eq!(after.title.as_deref(), Some("Pick Z"));
        assert_eq!(after.tags, ["b", "a"]);
    }

    #[tokio::test]
    async fn write_anchors_refuses_an_unknown_id_and_a_document_that_is_not_an_entry() {
        let (tmp, ctx) = project();
        let why = refusal(
            write_anchors(&ctx, "no-such-id", &anchors())
                .await
                .unwrap_err(),
        );
        assert!(why.contains("no-such-id"), "{why}");

        // A decision-shaped file outside a ledger does not place as an entry.
        let loose = "docs/issues/2026-11-01-pick-x.md";
        let id = seed(&ctx, tmp.path(), loose, &entry("decision", ""));
        let before = read(tmp.path(), loose);
        let why = refusal(write_anchors(&ctx, &id, &anchors()).await.unwrap_err());
        assert!(why.contains("entry"), "{why}");
        assert_eq!(read(tmp.path(), loose), before);
        assert_eq!(row(&ctx, &id).updated_at, 1);
    }

    /// Every other lifecycle write reads the entry first and refuses a corrupt `anchors` list, so
    /// this writer is the way out: it replaces a list that does not read.
    #[tokio::test]
    async fn a_decision_whose_anchors_hold_a_bad_item_is_repaired_by_write_anchors() {
        let (tmp, ctx) = project();
        let bad = [
            "anchors:\n- 'not an anchor'\n",
            "anchors: 5\n",
            "anchors:\n- 'src/a.rs sha256:XYZ'\n",
        ];
        for (n, front) in bad.iter().enumerate() {
            let rel = format!("docs/boxes/d/d/2026-11-0{}-bad-{n}.md", n + 1);
            let id = seed(&ctx, tmp.path(), &rel, &entry("decision", front));
            assert!(
                read_entry(&read(tmp.path(), &rel)).is_err(),
                "the fixture is corrupt: {front}"
            );

            write_anchors(&ctx, &id, &anchors())
                .await
                .unwrap_or_else(|e| panic!("repair of {front:?}: {e:#}"));

            let text = read(tmp.path(), &rel);
            assert_eq!(read_entry(&text).unwrap().anchors, anchors(), "{text}");
        }
        // A list that is bad is not the only fault: another defect still refuses the write.
        let rel = "docs/boxes/d/d/2026-11-09-two-faults.md";
        let broken = entry("decision", "anchors: 5\n").replace("status: open\n", "");
        let id = seed(&ctx, tmp.path(), rel, &broken);
        let why = refusal(write_anchors(&ctx, &id, &anchors()).await.unwrap_err());
        assert!(why.contains("status"), "{why}");
        assert_eq!(read(tmp.path(), rel), broken);
    }
    // ---- The derived arm (E6a Task 4) -------------------------------------------------------

    const KEY: &str = "2026-11-01-pick-x";

    /// The files of a checkout with one ledger `d`, a decision and a finding.
    fn ledger_files() -> Vec<(&'static str, String)> {
        vec![
            (README, LEDGER.to_string()),
            (DECISION, entry("decision", "")),
            (FINDING, entry("finding", "")),
        ]
    }

    fn as_refs<'a>(files: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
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

    /// A context over `project` whose old catalog holds `rows`; `reads` makes it read the
    /// checkout's derived index, `writes_off` sets the rollback switch.
    fn ctx_over(
        project: CurrentProject,
        rows: &[ArtifactRow],
        reads: bool,
        writes_off: bool,
    ) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        for row in rows {
            artifact::upsert(&cat, row).unwrap();
        }
        let mut builder = TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "r".into(),
                path: project.git_root.clone(),
            })
            .with_current_project(Arc::new(project));
        if reads {
            builder = builder.with_derived_reads();
        }
        if writes_off {
            builder = builder.with_derived_writes_off();
        }
        builder.build()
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
        let ctx = ctx_over(project, std::slice::from_ref(&main_row), true, false);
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
        let ctx = ctx_over(project, &[main_row.clone(), shadow.clone()], true, false);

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
        let ctx = ctx_over(project, &[], true, false);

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

    /// A hex id only the old catalog holds (a decision the key space keeps out of the index, with
    /// a row) runs the old arm unchanged: the answer names `id`, and the row follows the file.
    #[tokio::test]
    async fn a_hex_id_the_index_does_not_hold_runs_the_old_arm() {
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

        let done = write_anchors(&ctx, &row.id, &anchors()).await.unwrap();

        assert_eq!(
            done,
            json!({"id": row.id, "rel_path": kept_out, "anchors": 2}),
            "the old answer"
        );
        assert_eq!(
            read_entry(&read(&root, kept_out)).unwrap().anchors,
            anchors()
        );
        assert_eq!(
            artifact::get(&ctx.catalog.lock(), &row.id)
                .unwrap()
                .unwrap()
                .status,
            "open"
        );
    }

    /// The old arm on `root` through a context whose gate is closed, and what it must leave: the
    /// full answer (`id`, `rel_path`, `anchors`), the full old row (the file's status, title and
    /// tags, its hash; the times are the clock's and the file's) and the file.
    async fn assert_old_arm(variant: &str, root: &Path, ctx: ToolContext, seeded: ArtifactRow) {
        assert!(
            crate::librarian::tools::derived_writes_open(&ctx)
                .unwrap()
                .is_none(),
            "precondition ({variant})"
        );

        let done = write_anchors(&ctx, &seeded.id, &anchors()).await.unwrap();

        assert_eq!(
            done,
            json!({"id": seeded.id, "rel_path": DECISION, "anchors": 2}),
            "{variant}"
        );
        let text = read(root, DECISION);
        let after = artifact::get(&ctx.catalog.lock(), &seeded.id)
            .unwrap()
            .unwrap();
        let expected = ArtifactRow {
            status: "open".into(),
            title: Some("Pick Z".into()),
            tags: vec!["b".into(), "a".into()],
            file_sha256: crate::librarian::util::sha_of_bytes(text.as_bytes()),
            updated_at: after.updated_at,
            file_mtime: after.file_mtime,
            ..seeded
        };
        assert_eq!(after, expected, "{variant}: the full row");
        assert!(after.updated_at > 1, "{variant}");
        assert_eq!(read_entry(&text).unwrap().anchors, anchors(), "{variant}");
        assert_eq!(count(&ctx, "artifact"), 1, "{variant}");
    }

    /// A checkout that has not opted in, and an opted-in one with the rollback switch set, write
    /// as the old arm did (the answer, the row and the file of `assert_old_arm`).
    #[tokio::test]
    async fn a_closed_gate_runs_the_old_write_anchors_unchanged() {
        let files = ledger_files();
        let on_disk = entry("decision", "tags: [b, a]\n").replace("title: Pick X", "title: Pick Z");

        // Not opted in: the checkout has no ignore line, so the context reads no derived index.
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&root, &as_refs(&files));
        std::fs::write(root.join(DECISION), &on_disk).unwrap();
        let seeded = stale_row(&root, DECISION);
        let ctx = ctx_over(plain(&root), std::slice::from_ref(&seeded), false, false);
        assert_old_arm("not opted in", &root, ctx, seeded).await;

        // Opted in, rollback switch set.
        let (_tmp, root) = opted_in(&as_refs(&files));
        std::fs::write(root.join(DECISION), &on_disk).unwrap();
        let seeded = stale_row(&root, DECISION);
        let ctx = ctx_over(plain(&root), std::slice::from_ref(&seeded), true, true);
        assert_old_arm("switch", &root, ctx, seeded).await;
    }
}
