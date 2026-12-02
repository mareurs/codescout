//! Gathers the sources of the project map from a repository: the memory topics and the box
//! collections. Never fails: a source that cannot be read gives an empty list.

use std::path::Path;

use super::{BoxRow, MapSources};
use crate::cli::boxes::root::ROOT_LEDGER;
use crate::librarian::frontmatter;
use crate::librarian::identity::key::is_folder_index;
use crate::librarian::lifecycle::box_folder::collection_addresses;
use crate::librarian::lifecycle::collection::is_live_collection;
use crate::librarian::lifecycle::schema::parse_schema;

/// The sources of the map of the repository checked out at `root`: it reads `root` as given, so
/// a linked worktree reads its own boxes. No box entry is read.
pub fn gather(root: &Path) -> MapSources {
    MapSources {
        memories: memory_topics(root),
        boxes: box_rows(root),
        entry_points: None,
        root_ledger: is_live_collection(root, ROOT_LEDGER),
    }
}

/// The memory topic names: the file stems of the top-level `*.md` files of
/// `.codescout/memories`, sorted. An unreadable directory gives none.
fn memory_topics(root: &Path) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(root.join(".codescout/memories")) else {
        return Vec::new();
    };
    let mut topics: Vec<String> = read
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "md" {
                return None;
            }
            Some(path.file_stem()?.to_str()?.to_string())
        })
        .collect();
    topics.sort();
    topics
}

/// The most bytes of a collection readme `gather` reads; a larger one is read as one that does not parse.
// cap-class: NOT_A_CAP — bounds how many bytes of an INPUT file are read; a file over it is treated as unreadable, no result is shortened and nothing is presented as complete
const MAX_README_BYTES: u64 = 64 * 1024;

/// The readme frontmatter of the collection folder `dir`; `None` when it has none or cannot be read.
/// A readme that is a link (its target can be any file, an endless one included) is skipped, and
/// the read is bounded by [`MAX_README_BYTES`].
fn readme_frontmatter(dir: &Path) -> Option<frontmatter::Frontmatter> {
    let name = std::fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        let n = e.file_name().into_string().ok()?;
        (is_folder_index(&n) && e.file_type().is_ok_and(|t| t.is_file())).then_some(n)
    })?;
    let text = crate::util::fs::read_regular_text(&dir.join(name), MAX_README_BYTES).ok()?;
    frontmatter::parse(&text).ok()?.0
}

/// The number of `.md` files directly in the collection folder `dir`, the readme not counted.
/// Only the directory listing is read; a link is not followed, so it is not counted.
fn entry_count(dir: &Path) -> usize {
    let Ok(read) = std::fs::read_dir(dir) else {
        return 0;
    };
    read.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| {
            e.path().extension().is_some_and(|x| x == "md")
                && !e.file_name().to_str().is_some_and(is_folder_index)
        })
        .count()
}

/// Every live box collection: a folder with a readme, its `template:` from the readme
/// frontmatter. An ended collection is dropped; a readme that does not parse keeps the collection
/// with no template. Sorted one path level at a time (box name, then collection name).
fn box_rows(root: &Path) -> Vec<BoxRow> {
    let mut rows: Vec<BoxRow> = collection_addresses(root)
        .into_iter()
        .filter_map(|a| {
            let dir = root.join(a.dir());
            let schema = readme_frontmatter(&dir).and_then(|fm| parse_schema(&fm).ok());
            if schema.as_ref().is_some_and(|s| s.ended.is_some()) {
                return None;
            }
            Some(BoxRow {
                address: a.to_string(),
                key: a.collection.to_string(),
                template: schema.and_then(|s| s.template_name),
                entries: entry_count(&dir),
            })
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
    fn counts_the_entry_files_directly_in_a_collection() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "docs/boxes/work/a/README.md", &readme(""));
        for rel in ["one.md", "two.md", "notes.txt", "noext", "sub/nested.md"] {
            write(d.path(), &format!("docs/boxes/work/a/{rel}"), "x");
        }
        std::fs::create_dir_all(d.path().join("docs/boxes/work/a/dir.md")).unwrap();
        write(d.path(), "docs/boxes/work/b/readme.md", &readme(""));
        let s = gather(d.path());
        let counts: Vec<usize> = s.boxes.iter().map(|b| b.entries).collect();
        assert_eq!(counts, [2, 0]);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_entry_is_not_counted() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "docs/boxes/work/a/readme.md", &readme(""));
        write(d.path(), "outside/x.md", "x");
        let dir = d.path().join("docs/boxes/work/a");
        std::os::unix::fs::symlink(d.path().join("outside/x.md"), dir.join("file.md")).unwrap();
        std::os::unix::fs::symlink(d.path().join("outside"), dir.join("folder.md")).unwrap();
        assert_eq!(gather(d.path()).boxes[0].entries, 0);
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
    fn the_root_ledger_is_reported_only_when_its_collection_exists() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "docs/boxes/quality/bugs/readme.md", &readme(""));
        assert!(!gather(d.path()).root_ledger);
        write(
            d.path(),
            "docs/boxes/runtime/runtime/readme.md",
            &readme(""),
        );
        assert!(gather(d.path()).root_ledger);
    }

    #[cfg(unix)]
    #[test]
    fn a_readme_linked_to_an_endless_file_is_skipped_and_the_collection_kept() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("docs/boxes/work/odd");
        std::fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink("/dev/zero", dir.join("readme.md")).unwrap();
        let started = std::time::Instant::now();
        let s = gather(d.path());
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert_eq!(addresses(&s), vec!["work/odd"]);
        assert_eq!(s.boxes[0].template, None);
    }

    #[cfg(unix)]
    #[test]
    fn a_readme_over_the_bound_is_treated_as_one_that_does_not_parse() {
        let d = tempfile::tempdir().unwrap();
        let text = format!("{}{}", readme("template: issues\n"), "x".repeat(70 * 1024));
        write(d.path(), "docs/boxes/work/big/readme.md", &text);
        let s = gather(d.path());
        assert_eq!(addresses(&s), vec!["work/big"]);
        assert_eq!(s.boxes[0].template, None);
    }

    #[test]
    fn a_memories_path_that_is_a_file_gives_no_memories() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), ".codescout/memories", "not a directory");
        assert!(gather(d.path()).memories.is_empty());
    }

    #[test]
    fn a_nested_memory_topic_is_ignored() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), ".codescout/memories/gotchas.md", "x");
        write(d.path(), ".codescout/memories/research/x.md", "x");
        assert_eq!(gather(d.path()).memories, vec!["gotchas"]);
    }

    #[test]
    fn a_file_that_is_not_markdown_is_no_memory_topic() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), ".codescout/memories/gotchas.md", "x");
        write(d.path(), ".codescout/memories/notes.txt", "x");
        write(d.path(), ".codescout/memories/gotchas.anchors.toml", "x");
        assert_eq!(gather(d.path()).memories, vec!["gotchas"]);
    }

    #[test]
    fn an_ended_collection_is_dropped() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "docs/boxes/work/live/readme.md", &readme(""));
        write(
            d.path(),
            "docs/boxes/work/done/readme.md",
            &readme("exit_when: it ships\nended: 2026-11-01\n").replace("ledger", "stream"),
        );
        assert_eq!(addresses(&gather(d.path())), vec!["work/live"]);
    }

    #[test]
    fn a_collection_whose_readme_does_not_parse_is_kept_without_a_template() {
        let d = tempfile::tempdir().unwrap();
        write(
            d.path(),
            "docs/boxes/work/odd/readme.md",
            "no frontmatter at all\n",
        );
        let s = gather(d.path());
        assert_eq!(addresses(&s), vec!["work/odd"]);
        assert_eq!(s.boxes[0].template, None);
    }
}
