//! The writer of a decision's `anchors`: [`write_anchors`] replaces the list in the entry file the
//! catalog row `id` names, through `lifecycle::write::set_anchors`, and brings the row in line
//! with the file, as `doc(action="update")` does. It is the body of `DocDoor::set_anchors` on the
//! command-line door (`cli::boxes::door::LibrarianDoor`); the `doc` door itself refuses the
//! reserved key `anchors`, and no tool parameter reaches this function.
//!
//! It takes no lock of its own: the box verb holds the project write lock across its whole run
//! (`cli::boxes::door`), and a second take in the same process would wait on the first.

use anyhow::Result;
use serde_json::{json, Value};

use super::create_lifecycle::problems_text;
use super::{
    managed_roots, places_as_entry, root_and_rel_path, LibrarianRecoverableError, ToolContext,
};
use crate::librarian::catalog::artifact::{self, ArtifactRow};
use crate::librarian::lifecycle::anchor::Anchor;
use crate::librarian::lifecycle::write::{read_entry_ignoring_anchors, set_anchors};
use crate::librarian::read_door::{ReadDoor, ReadError};

/// The entry kind that holds anchors.
const DECISION: &str = "decision";

fn refuse(text: impl Into<String>) -> anyhow::Error {
    LibrarianRecoverableError::new(text)
}

/// Replace the `anchors` of the decision the catalog row `id` names with `anchors` (an empty slice
/// removes the key) and return `{"id", "rel_path", "anchors": <count>}`.
///
/// Refused, with the file unchanged: an `id` no row has; a document that does not place as a
/// lifecycle entry (`places_as_entry`); an entry whose `entry_kind` is not `decision`; an entry
/// that is otherwise unreadable. A list the file holds that does not read is NOT a refusal: it is
/// replaced, since no other lifecycle write can repair it (each starts from the parsed entry).
///
/// The row's `updated_at`, `file_mtime` and `file_sha256` follow the file, as `doc(update)` sets
/// them. The file is written first; a failed row update says the file is written.
pub async fn write_anchors(ctx: &ToolContext, id: &str, anchors: &[Anchor]) -> Result<Value> {
    let cat = ctx.catalog.lock();
    let row = artifact::get(&cat, id)?
        .ok_or_else(|| refuse(format!("no catalogued document has the id `{id}`")))?;
    let full = row.abs_path.clone();
    let roots = managed_roots(ctx);
    // The write door's refusals come before the read, as in `doc(update)`.
    let original = ReadDoor::new(roots.clone())
        .text_for_write(&full)
        .map_err(ReadError::into_anyhow)?;
    let rel_path = match root_and_rel_path(&roots, &full)? {
        Some((_, rel)) if places_as_entry(ctx, &full)? => rel,
        _ => {
            return Err(refuse(format!(
                "the document of id `{id}` is not a lifecycle entry, and only an entry of kind \
                 `{DECISION}` holds anchors; give the id of a decision in a box"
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
    if meta.entry_kind != DECISION {
        return Err(refuse(format!(
            "{rel_path} is an entry of kind `{}`, and only an entry of kind `{DECISION}` holds \
             anchors; anchor a decision",
            meta.entry_kind
        )));
    }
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
    use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::lifecycle::anchor::Anchor;
    use crate::librarian::lifecycle::write::read_entry;
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use crate::librarian::workspace::Root;

    const README: &str = "docs/trackers/ledgers/d/readme.md";
    const DECISION: &str = "docs/trackers/ledgers/d/2026-11-01-pick-x.md";
    const FINDING: &str = "docs/trackers/ledgers/d/2026-11-01-a-finding.md";
    const LEDGER: &str = "---\ntitle: Decisions\nentry_kinds: [decision, finding]\n\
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
            let rel = format!("docs/trackers/ledgers/d/2026-11-0{}-bad-{n}.md", n + 1);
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
        let rel = "docs/trackers/ledgers/d/2026-11-09-two-faults.md";
        let broken = entry("decision", "anchors: 5\n").replace("status: open\n", "");
        let id = seed(&ctx, tmp.path(), rel, &broken);
        let why = refusal(write_anchors(&ctx, &id, &anchors()).await.unwrap_err());
        assert!(why.contains("status"), "{why}");
        assert_eq!(read(tmp.path(), rel), broken);
    }
}
