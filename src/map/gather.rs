//! Gathers the sources of the project map from a repository: the memory topics and the box
//! collections. Never fails: a source that cannot be read gives an empty list.

use std::path::Path;

use super::{BoxRow, MapSources};
use crate::cli::boxes::open::collections;
use crate::memory::MemoryStore;

/// The sources of the map of the repository at `root`.
pub fn gather(root: &Path) -> MapSources {
    MapSources {
        memories: memory_topics(root),
        boxes: box_rows(root),
        entry_points: None,
    }
}

/// The memory topic names (file stems of `.codescout/memories/*.md`), sorted.
fn memory_topics(root: &Path) -> Vec<String> {
    let store = MemoryStore::from_dir_readonly(root.join(".codescout/memories"));
    let mut topics = store.list().unwrap_or_default();
    topics.sort();
    topics
}

/// Every live box collection, sorted one path level at a time (box name, then collection name),
/// without repeats.
fn box_rows(root: &Path) -> Vec<BoxRow> {
    let today = chrono::Local::now().date_naive();
    let mut rows: Vec<BoxRow> = collections(root, today)
        .into_iter()
        .map(|c| {
            let address = c.address.to_string();
            let key = address.rsplit('/').next().unwrap_or(&address).to_string();
            BoxRow {
                address,
                key,
                template: c.template,
            }
        })
        .collect();
    rows.sort_by(|a, b| a.address.split('/').cmp(b.address.split('/')));
    rows.dedup_by(|a, b| a.address == b.address);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn readme(extra: &str) -> String {
        format!(
            "---\ntitle: T\nlifetime: ledger\n{extra}entry_kinds: [f]\nstatuses: {{open: open, fixed: terminal}}\ninitial_status: open\n---\nBody.\n"
        )
    }

    fn addresses(s: &MapSources) -> Vec<&str> {
        s.boxes.iter().map(|b| b.address.as_str()).collect()
    }

    #[test]
    fn gathers_memory_topics_from_the_memories_dir() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), ".codescout/memories/gotchas.md", "x");
        write(d.path(), ".codescout/memories/architecture.md", "x");
        write(
            d.path(),
            ".codescout/memories/architecture.anchors.toml",
            "x",
        );
        let s = gather(d.path());
        assert_eq!(s.memories, vec!["architecture", "gotchas"]);
    }

    #[test]
    fn gathers_collections_with_their_template() {
        let d = tempfile::tempdir().unwrap();
        write(
            d.path(),
            "docs/boxes/quality/bugs/readme.md",
            &readme("template: issues\n"),
        );
        write(d.path(), "docs/boxes/knowledge/adr/readme.md", &readme(""));
        let s = gather(d.path());
        assert_eq!(addresses(&s), vec!["knowledge/adr", "quality/bugs"]);
        assert_eq!(s.boxes[0].key, "adr");
        assert_eq!(s.boxes[0].template, None);
        assert_eq!(s.boxes[1].key, "bugs");
        assert_eq!(s.boxes[1].template.as_deref(), Some("issues"));
    }

    #[test]
    fn boxes_sort_one_path_level_at_a_time() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "docs/boxes/a-b/y/readme.md", &readme(""));
        write(d.path(), "docs/boxes/a/x/readme.md", &readme(""));
        let s = gather(d.path());
        // plain string order would put `a-b/y` first; the box name `a` sorts before `a-b`
        assert_eq!(addresses(&s), vec!["a/x", "a-b/y"]);
    }

    #[test]
    fn a_folder_without_a_readme_is_no_collection() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "docs/boxes/quality/bugs/readme.md", &readme(""));
        write(
            d.path(),
            "docs/boxes/quality/loose/note.md",
            "no readme here",
        );
        let s = gather(d.path());
        assert_eq!(addresses(&s), vec!["quality/bugs"]);
    }

    #[test]
    fn a_repository_with_no_boxes_gives_empty_sources() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(gather(d.path()), MapSources::default());
    }

    #[test]
    fn an_unreadable_memories_dir_gives_no_memories() {
        let d = tempfile::tempdir().unwrap();
        // a file where the directory should be
        write(d.path(), ".codescout/memories", "not a directory");
        assert!(gather(d.path()).memories.is_empty());
    }
}
