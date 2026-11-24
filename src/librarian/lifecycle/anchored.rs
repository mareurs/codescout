//! The live entries of every box that anchors a file: the lookup a tool call that names a file
//! uses to say which decisions rest on it.
//!
//! The index is built from every collection folder directly under
//! `docs/trackers/{ledgers,streams,temp}/` (not `archive/`) and cached per root. Each call stats
//! the `.md` files of those folders and compares a fingerprint of `(path, mtime, len)`; only a
//! mismatch reads and parses them again.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use super::collection::load_collection_dir_lenient;
use super::layout::{Lifecycle, ARCHIVE_DIR, TRACKERS_DIR};
use super::listing::rows;

/// A live entry that anchors a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchoredEntry {
    /// The key of the box that holds the entry.
    pub box_key: String,
    /// The key of the entry.
    pub key: String,
    /// The entry's title.
    pub title: String,
}

/// File (repo-relative, `/`) to the live entries anchored at it, in `(box_key, key)` order.
type Index = HashMap<String, Vec<AnchoredEntry>>;

/// The index of each root seen, with the fingerprint of the files it was built from.
static INDEX: Mutex<Option<HashMap<PathBuf, (u64, Index)>>> = Mutex::new(None);

const LIFECYCLES: [Lifecycle; 3] = [Lifecycle::Ledger, Lifecycle::Stream, Lifecycle::Temp];

/// Live entries of every box with an anchor on `rel_path` (forward slashes, relative to `root`),
/// sorted by `(box_key, key)`. Never errors: an unreadable folder or file contributes nothing.
pub fn anchored_at(root: &Path, rel_path: &str) -> Vec<AnchoredEntry> {
    let boxes = box_dirs(root);
    let fingerprint = fingerprint(root, &boxes);
    let mut cache = INDEX.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    match cache.get(root) {
        Some((seen, index)) if *seen == fingerprint => {
            index.get(rel_path).cloned().unwrap_or_default()
        }
        _ => {
            let index = build(root, &boxes);
            let found = index.get(rel_path).cloned().unwrap_or_default();
            cache.insert(root.to_path_buf(), (fingerprint, index));
            found
        }
    }
}

/// The collection folders (repo-relative) directly under the three live lifecycle folders, in
/// path order. A folder without a readme is listed too: the loader refuses it and it adds nothing.
fn box_dirs(root: &Path) -> Vec<String> {
    let mut dirs = Vec::new();
    for lifecycle in LIFECYCLES {
        let parent = format!("{TRACKERS_DIR}/{}", lifecycle.dir_name());
        let Ok(read) = std::fs::read_dir(root.join(&parent)) else {
            continue;
        };
        for entry in read.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if name != ARCHIVE_DIR && entry.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push(format!("{parent}/{name}"));
            }
        }
    }
    dirs.sort();
    dirs
}

/// A hash of `(path, mtime, len)` of every `.md` file below the box folders, an `archive/` folder
/// left out (an entry moved into one leaves its old path, which the hash sees). Stat only.
fn fingerprint(root: &Path, boxes: &[String]) -> u64 {
    let mut files: Vec<(String, u128, u64)> = Vec::new();
    for dir in boxes {
        stat_markdown(root, dir, &mut files);
    }
    files.sort();
    let mut hasher = DefaultHasher::new();
    files.hash(&mut hasher);
    hasher.finish()
}

fn stat_markdown(root: &Path, dir: &str, out: &mut Vec<(String, u128, u64)>) {
    let Ok(read) = std::fs::read_dir(root.join(dir)) else {
        return;
    };
    for entry in read.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let rel = format!("{dir}/{name}");
        if kind.is_dir() {
            if name != ARCHIVE_DIR {
                stat_markdown(root, &rel, out);
            }
        } else if name.to_ascii_lowercase().ends_with(".md") {
            if let Ok(meta) = entry.metadata() {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                out.push((rel, mtime, meta.len()));
            }
        }
    }
}

/// Load every box folder and index its live entries by the files they anchor.
fn build(root: &Path, boxes: &[String]) -> Index {
    let mut index = Index::new();
    for dir in boxes {
        let loaded = match load_collection_dir_lenient(root, dir) {
            Ok(loaded) => loaded,
            Err(e) => {
                tracing::debug!(dir, error = %e, "anchored_at: box skipped");
                continue;
            }
        };
        if !loaded.unread.is_empty() {
            let files: Vec<&str> = loaded.unread.iter().map(|u| u.rel_path.as_str()).collect();
            tracing::debug!(dir, ?files, "anchored_at: entry files unread");
        }
        for row in rows(&loaded).into_iter().filter(|r| r.live) {
            let entry = AnchoredEntry {
                box_key: loaded.key.as_str().to_string(),
                key: row.node.key.as_str().to_string(),
                title: row.node.meta.title.clone(),
            };
            for anchor in &row.node.meta.anchors {
                let at = index.entry(anchor.target.path().to_string()).or_default();
                if !at.contains(&entry) {
                    at.push(entry.clone());
                }
            }
        }
    }
    for entries in index.values_mut() {
        entries.sort_by(|a, b| (&a.box_key, &a.key).cmp(&(&b.box_key, &b.key)));
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A box `key` under `lifecycle_dir` with statuses `open` and `done` (terminal); a stream or a
    /// temp box names its exit.
    fn write_box(root: &Path, lifecycle_dir: &str, key: &str) {
        let (lifetime, exit) = if lifecycle_dir == "ledgers" {
            ("ledger", "")
        } else {
            ("stream", "exit_when: it ships\n")
        };
        write(
            root,
            &format!("docs/trackers/{lifecycle_dir}/{key}/readme.md"),
            &format!("---\ntitle: K\nlifetime: {lifetime}\nentry_kinds: [note]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\n{exit}---\n"),
        );
    }

    /// An entry file with `anchors` (each `<target>`, hashed with a fixed hash).
    fn entry_text(status: &str, anchors: &[&str]) -> String {
        let list: String = anchors
            .iter()
            .map(|t| format!("  - \"{t} sha256:{HASH}\"\n"))
            .collect();
        let anchors = if anchors.is_empty() {
            String::new()
        } else {
            format!("anchors:\n{list}")
        };
        format!(
            "---\nentry_kind: note\ntitle: T\nstatus: {status}\nstatus_since: 2026-11-05\ncreated: 2026-11-05\n{anchors}---\n"
        )
    }

    fn found(box_key: &str, key: &str) -> AnchoredEntry {
        AnchoredEntry {
            box_key: box_key.to_string(),
            key: key.to_string(),
            title: "T".to_string(),
        }
    }

    #[test]
    fn a_live_entry_anchored_at_the_file_is_found() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/trackers/ledgers/notes/e1.md",
            &entry_text("open", &["src/a.rs"]),
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), [found("notes", "e1")]);
        assert_eq!(anchored_at(t.path(), "src/b.rs"), []);
    }

    #[test]
    fn a_symbol_anchor_matches_its_file() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/trackers/ledgers/notes/e1.md",
            &entry_text("open", &["src/a.rs#f"]),
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), [found("notes", "e1")]);
    }

    #[test]
    fn a_terminal_or_archived_entry_is_not_found() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/trackers/ledgers/notes/done-one.md",
            &entry_text("done", &["src/a.rs"]),
        );
        write(
            t.path(),
            "docs/trackers/ledgers/notes/archive/old-one.md",
            &entry_text("open", &["src/a.rs"]),
        );
        // The positive control: the box loaded, so the empty answer below is the status rule's.
        write(
            t.path(),
            "docs/trackers/ledgers/notes/live-one.md",
            &entry_text("open", &["src/b.rs"]),
        );
        assert_eq!(
            anchored_at(t.path(), "src/b.rs"),
            [found("notes", "live-one")]
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), []);
    }

    #[test]
    fn entries_of_every_lifecycle_are_found_in_box_then_key_order() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "b");
        write_box(t.path(), "streams", "a");
        write(
            t.path(),
            "docs/trackers/ledgers/b/e2.md",
            &entry_text("open", &["x.md"]),
        );
        write(
            t.path(),
            "docs/trackers/streams/a/e1.md",
            &entry_text("open", &["x.md"]),
        );
        assert_eq!(
            anchored_at(t.path(), "x.md"),
            [found("a", "e1"), found("b", "e2")]
        );
    }

    #[test]
    fn a_changed_entry_file_is_seen_on_the_next_call() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/trackers/ledgers/notes/e1.md",
            &entry_text("open", &[]),
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), []);
        write(
            t.path(),
            "docs/trackers/ledgers/notes/e1.md",
            &entry_text("open", &["src/a.rs"]),
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), [found("notes", "e1")]);
    }

    #[test]
    fn an_unparsable_entry_file_contributes_nothing_and_the_rest_is_found() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/trackers/ledgers/notes/bad.md",
            "---\nthis is: [not closed\n---\n",
        );
        write(
            t.path(),
            "docs/trackers/ledgers/notes/good.md",
            &entry_text("open", &["src/a.rs"]),
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), [found("notes", "good")]);
    }

    /// An instrument, not a check: what the lookup costs on this repository (run it in release).
    /// Prints the cold build, the warm (fingerprint only) call over 100 calls, and the counts.
    #[test]
    #[ignore]
    fn measure_anchored_at_on_this_repository() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let boxes = box_dirs(root);
        let mut files = Vec::new();
        for dir in &boxes {
            stat_markdown(root, dir, &mut files);
        }
        let start = std::time::Instant::now();
        let _ = anchored_at(root, "src/librarian/lifecycle/anchor.rs");
        let cold = start.elapsed();
        let start = std::time::Instant::now();
        for _ in 0..100 {
            let _ = anchored_at(root, "src/librarian/lifecycle/anchor.rs");
        }
        let warm = start.elapsed() / 100;
        let entries: usize = {
            let cache = INDEX.lock().unwrap();
            cache.as_ref().unwrap()[root].1.values().map(Vec::len).sum()
        };
        assert!(!files.is_empty(), "the instrument measured no files");
        println!("boxes: {}", boxes.len());
        println!("markdown files stat'ed: {}", files.len());
        println!("anchored (file, entry) pairs: {entries}");
        println!("cold build: {:.3} ms", cold.as_secs_f64() * 1e3);
        println!(
            "warm call (mean of 100): {:.3} ms",
            warm.as_secs_f64() * 1e3
        );
    }
}
