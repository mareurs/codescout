//! The entries of a loaded box and which of them are live: the listing that `cli::boxes` and
//! `memory::intent` both read, so it sits below both.
//!
//! Pure: it reads an already-loaded collection and touches no file, catalog or server.

use serde_json::json;

use super::collection::{LoadedCollection, Unread};
use super::schema::StatusClass;
use super::tree::EntryNode;

/// One entry of a box and whether it is live.
pub struct Row<'a> {
    pub node: &'a EntryNode,
    /// Not archived, in a collection that has not ended, and its status class is not `terminal`.
    pub live: bool,
}

/// The entries of the collection folder, live and archived, newest `created` first and the key as
/// the tie-break. An entry file that does not parse is not here: `CollectionNode::unparsed`
/// names it.
pub fn rows(loaded: &LoadedCollection) -> Vec<Row<'_>> {
    let node = loaded.node();
    let mut rows: Vec<Row<'_>> = node
        .entries
        .iter()
        .map(|entry| Row {
            node: entry,
            live: !node.ended
                && !entry.archived
                && node.schema.statuses.get(&entry.meta.status) != Some(&StatusClass::Terminal),
        })
        .collect();
    rows.sort_by(|a, b| {
        b.node
            .meta
            .created
            .cmp(&a.node.meta.created)
            .then_with(|| a.node.key.cmp(&b.node.key))
    });
    rows
}

/// The files of `node().unparsed` that `loaded.unread` does not name: an unread file is in both
/// lists, and the read verbs say it once, with its reason, as unread.
pub fn unparsed_only(loaded: &LoadedCollection) -> Vec<&String> {
    loaded
        .node()
        .unparsed
        .iter()
        .filter(|path| !loaded.unread.iter().any(|u| &u.rel_path == *path))
        .collect()
}

/// The `unread` array of a `--json` answer: `{path, reason}` per file.
pub fn unread_json<'a>(unread: impl IntoIterator<Item = &'a Unread>) -> Vec<serde_json::Value> {
    unread
        .into_iter()
        .map(|u| json!({"path": u.rel_path, "reason": u.reason}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::collection::load_collection_dir;

    const DIR: &str = "docs/boxes/k/k";

    /// A box `k` with statuses `open` and `done` (terminal), and the given `(stem, status,
    /// created)` entries.
    fn loaded(entries: &[(&str, &str, &str)]) -> LoadedCollection {
        let t = tempfile::tempdir().unwrap();
        let write = |rel: String, text: &str| {
            let path = t.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            format!("{DIR}/readme.md"),
            "---\ntitle: K\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n",
        );
        for (stem, status, created) in entries {
            write(
                format!("{DIR}/{stem}.md"),
                &format!(
                    "---\nentry_kind: note\ntitle: t\nstatus: {status}\nstatus_since: {created}\ncreated: {created}\n---\n"
                ),
            );
        }
        load_collection_dir(t.path(), DIR).unwrap()
    }

    #[test]
    fn rows_run_newest_created_first_and_key_breaks_a_tie() {
        let l = loaded(&[
            ("b-same", "open", "2026-11-05"),
            ("a-same", "open", "2026-11-05"),
            ("z-newer", "open", "2026-11-06"),
        ]);
        let keys: Vec<&str> = rows(&l).iter().map(|r| r.node.key.as_str()).collect();
        assert_eq!(keys, ["z-newer", "a-same", "b-same"]);
    }

    #[test]
    fn an_entry_in_a_terminal_status_is_not_live() {
        let l = loaded(&[
            ("open-one", "open", "2026-11-05"),
            ("done-one", "done", "2026-11-05"),
        ]);
        let live: Vec<(&str, bool)> = rows(&l)
            .iter()
            .map(|r| (r.node.key.as_str(), r.live))
            .collect();
        assert_eq!(live, [("done-one", false), ("open-one", true)]);
    }
}
