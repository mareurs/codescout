//! The live box entries and the live specs and plans that anchor a file: the lookup a tool call
//! that names a file uses to say which decisions and documents rest on it.
//!
//! The index is built from every collection folder `docs/boxes/<box>/<collection>/` that has a
//! readme and from the Markdown files under `docs/superpowers/specs` and `plans`, and cached per
//! root. Each call stats those files and compares a fingerprint of `(path, mtime, len)`; only a
//! mismatch reads and parses them again.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use super::anchor::document::{in_scope, read_doc_anchors, DOC_ROOTS, ENDED_STATUSES};
use super::box_folder::collection_addresses;
use super::collection::{load_collection_dir_lenient, readme_schema, refuse_old_layout};
use super::layout::{place, Role};
use super::listing::rows;
use super::schema::{CollectionSchema, StatusClass};
use crate::librarian::derived::guard::opted_in;
use crate::librarian::derived::reader::open_fresh;
use crate::markdown::frontmatter;

/// A live entry or document that anchors a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchoredEntry {
    /// The address `<box>/<collection>` of the collection that holds the entry. Empty for a
    /// document.
    pub box_key: String,
    /// The key of the entry. Empty for a document.
    pub key: String,
    /// The entry's or the document's title.
    pub title: String,
    /// The document's path (repo-relative, `/`-separated) when this is a spec or plan, `None`
    /// for a box entry.
    pub doc: Option<String>,
}

impl AnchoredEntry {
    /// The spec or plan at `path`, titled `title`.
    pub fn document(path: &str, title: &str) -> Self {
        Self {
            box_key: String::new(),
            key: String::new(),
            title: title.to_string(),
            doc: Some(path.to_string()),
        }
    }

    /// Whether this is a spec or plan, not a box entry.
    pub fn is_document(&self) -> bool {
        self.doc.is_some()
    }
}

/// File (repo-relative, `/`) to the live entries and documents anchored at it: box entries by
/// `(box_key, key)`, then documents by path.
type Index = HashMap<String, Vec<AnchoredEntry>>;

/// The index of each root seen, with the fingerprint of the files it was built from.
static INDEX: Mutex<Option<HashMap<PathBuf, (u64, Index)>>> = Mutex::new(None);

/// Live box entries and documents with an anchor on `rel_path` (forward slashes, relative to
/// `root`): box entries sorted by `(box_key, key)`, then documents sorted by path. Never errors:
/// an unreadable folder or file contributes nothing.
///
/// Routes through `.codescout/derived.db`'s `anchor` table whenever `derived.db` exists and opens
/// fresh for `root`; falls back to the in-memory scan when `derived.db` is absent (for example in
/// non-git temporary directories).
pub fn anchored_at(root: &Path, rel_path: &str) -> Vec<AnchoredEntry> {
    if let Some(found) = anchored_at_from_derived(root, rel_path) {
        return found;
    }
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

/// Query `.codescout/derived.db`'s `anchor` table directly when `root` is opted in to the derived
/// index (including fresh linked worktrees, which seed from the main checkout via `open_fresh`).
fn anchored_at_from_derived(root: &Path, rel_path: &str) -> Option<Vec<AnchoredEntry>> {
    type DerivedAnchorDocRow = (String, Option<String>, String, Option<String>, Option<bool>);
    if !opted_in(root).unwrap_or(false) {
        return None;
    }
    let fresh = open_fresh(root).ok()?;
    let old_layout = refuse_old_layout(&fresh.root).is_err();
    let rows: Vec<DerivedAnchorDocRow> = fresh
        .conn
        .prepare_cached(
            "SELECT DISTINCT a.src_rel_path, d.\"key\", d.status, d.title, \
             (SELECT json_extract(pc.facts_json, '$.entry_archived') \
              FROM parse_cache pc WHERE pc.rel_path = d.rel_path AND pc.sha256 = d.sha256 LIMIT 1) \
             FROM anchor a JOIN document d ON d.rel_path = a.src_rel_path \
             WHERE a.target_path = ?1 ORDER BY a.src_rel_path",
        )
        .ok()?
        .query_map([rel_path], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get::<_, Option<i64>>(4)?.map(|n| n != 0),
            ))
        })
        .ok()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .ok()?;

    let mut schemas: BTreeMap<String, Option<CollectionSchema>> = BTreeMap::new();
    let mut out: Vec<AnchoredEntry> = Vec::new();

    for (src_rel_path, key_opt, status, title_opt, archived_opt) in rows {
        if in_scope(&src_rel_path) {
            if ENDED_STATUSES.contains(&status.trim().to_ascii_lowercase().as_str()) {
                continue;
            }
            let title = title_opt
                .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| {
                    let name = src_rel_path.rsplit('/').next().unwrap_or(&src_rel_path);
                    name.strip_suffix(".md").unwrap_or(name).to_string()
                });
            let item = AnchoredEntry::document(&src_rel_path, &title);
            if !out.contains(&item) {
                out.push(item);
            }
        } else if !old_layout {
            let Some(Ok(pl)) = place(&src_rel_path) else {
                continue;
            };
            if pl.role != Role::Entry {
                continue;
            }
            let Some(key) = key_opt else {
                continue;
            };
            let box_addr = pl.address.to_string();
            let schema = schemas
                .entry(box_addr.clone())
                .or_insert_with(|| readme_schema(&fresh.root, &pl.address));
            let Some(schema) = schema.as_ref() else {
                continue;
            };
            if schema.ended.is_some()
                || schema.statuses.get(&status) == Some(&StatusClass::Terminal)
            {
                continue;
            }
            let archived = archived_opt.unwrap_or_else(|| {
                let Ok(t) = crate::librarian::read_door::for_project(&fresh.root)
                    .text(&fresh.root.join(&src_rel_path))
                else {
                    return false;
                };
                let Ok((Some(fm), _)) = frontmatter::parse(&t) else {
                    return false;
                };
                !matches!(
                    fm.extra.get("archived"),
                    None | Some(serde_json::Value::Null)
                )
            });
            if archived {
                continue;
            }
            let item = AnchoredEntry {
                box_key: box_addr,
                key,
                title: title_opt.unwrap_or_default(),
                doc: None,
            };
            if !out.contains(&item) {
                out.push(item);
            }
        }
    }

    out.sort_by(|a, b| {
        (a.is_document(), &a.box_key, &a.key, &a.doc).cmp(&(
            b.is_document(),
            &b.box_key,
            &b.key,
            &b.doc,
        ))
    });
    Some(out)
}

/// The collection folders (repo-relative) under `docs/boxes/`, in address order.
fn box_dirs(root: &Path) -> Vec<String> {
    collection_addresses(root).iter().map(|a| a.dir()).collect()
}

/// A hash of `(path, mtime, len)` of every `.md` file below the collection folders and of every
/// in-scope spec and plan. Stat only.
fn fingerprint(root: &Path, boxes: &[String]) -> u64 {
    let mut files: Vec<(String, u128, u64)> = Vec::new();
    for dir in boxes {
        stat_markdown(root, dir, &mut files);
    }
    for dir in DOC_ROOTS {
        stat_documents(root, dir, &mut files);
    }
    files.sort();
    let mut hasher = DefaultHasher::new();
    files.hash(&mut hasher);
    hasher.finish()
}

/// The `(path, mtime, len)` of every in-scope spec and plan below `dir`. A folder whose name
/// starts with `.` is not entered, so `.buddy/` and `.claude/` cost nothing.
fn stat_documents(root: &Path, dir: &str, out: &mut Vec<(String, u128, u64)>) {
    let Ok(read) = std::fs::read_dir(root.join(dir)) else {
        return;
    };
    for entry in read.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let rel = format!("{dir}/{name}");
        if kind.is_dir() {
            stat_documents(root, &rel, out);
        } else if in_scope(&rel) {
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

/// The title of a document: its frontmatter `title`, else the first `# ` line of its body, else the
/// stem of its file name.
fn document_title(text: &str, rel: &str) -> String {
    let (fm, body) = match frontmatter::parse(text) {
        Ok((fm, body)) => (fm, body),
        Err(_) => (None, text),
    };
    if let Some(title) = fm
        .and_then(|f| f.title)
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
    {
        if !title.is_empty() {
            return title;
        }
    }
    if let Some(heading) = body
        .lines()
        .find_map(|l| l.trim_end().strip_prefix("# "))
        .map(str::trim)
        .filter(|h| !h.is_empty())
    {
        return heading.to_string();
    }
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

/// Index the live specs and plans by the files they anchor. A document that cannot be read, has
/// no frontmatter, has an ended status or has no anchor that reads contributes nothing. The files
/// are read and parsed by a few worker threads; the results merge in path order, so the index is
/// the one a sequential walk builds.
fn build_documents(root: &Path, index: &mut Index) {
    let mut files: Vec<(String, u128, u64)> = Vec::new();
    for dir in DOC_ROOTS {
        stat_documents(root, dir, &mut files);
    }
    files.sort();
    let door = crate::librarian::read_door::for_project(root);
    let read = parallel_map(&files, |(rel, _, _)| read_document(root, &door, rel));
    for (entry, targets) in read.into_iter().flatten() {
        for target in targets {
            let at = index.entry(target).or_default();
            if !at.contains(&entry) {
                at.push(entry.clone());
            }
        }
    }
}

/// The document at `rel` as an index entry with the files it anchors, or `None` when it
/// contributes nothing.
fn read_document(
    root: &Path,
    door: &crate::librarian::read_door::ReadDoor,
    rel: &str,
) -> Option<(AnchoredEntry, Vec<String>)> {
    let text = door.text(&root.join(rel)).ok()?;
    if !text.contains("anchors:") {
        return None;
    }
    let doc = read_doc_anchors(&text);
    if !doc.live || doc.anchors.is_empty() {
        return None;
    }
    let targets = doc
        .anchors
        .iter()
        .map(|a| a.target.path().to_string())
        .collect();
    Some((
        AnchoredEntry::document(rel, &document_title(&text, rel)),
        targets,
    ))
}

/// The most worker threads one build uses.
// cap-class: NOT_A_CAP — bounds the worker threads of parallel_map, not what the index holds; every item is processed and no result is shortened
const MAX_WORKERS: usize = 8;

/// `work` of every item, in the order of `items`, on up to [`MAX_WORKERS`] threads (the caller's
/// among them) that take the next item as they finish one. A thread the OS refuses is not needed:
/// the others take its share. A panic in `work` is re-raised only after the other threads have
/// finished the items they take (the first joined panic wins), where a plain loop stops at the
/// item that panicked.
fn parallel_map<I: Sync, T: Send>(items: &[I], work: impl Fn(&I) -> T + Sync) -> Vec<T> {
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MAX_WORKERS)
        .min(items.len());
    if workers <= 1 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let run = || {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(i) else {
                return done;
            };
            done.push((i, work(item)));
        }
    };
    let mut done = std::thread::scope(|scope| {
        let helpers: Vec<_> = (1..workers)
            .filter_map(|_| std::thread::Builder::new().spawn_scoped(scope, run).ok())
            .collect();
        let mut done = run();
        for helper in helpers {
            match helper.join() {
                Ok(part) => done.extend(part),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        done
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, t)| t).collect()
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
            stat_markdown(root, &rel, out);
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

/// Load every box folder and index its live entries by the files they anchor. The folders load
/// on a few threads, so a cold build costs the slowest share, not the sum; the results merge in
/// the order of `boxes`.
fn build(root: &Path, boxes: &[String]) -> Index {
    let loaded = parallel_map(boxes, |dir| load_box(root, dir));
    let mut index = Index::new();
    for (target, entry) in loaded.into_iter().flatten() {
        let at = index.entry(target).or_default();
        if !at.contains(&entry) {
            at.push(entry);
        }
    }
    build_documents(root, &mut index);
    for entries in index.values_mut() {
        entries.sort_by(|a, b| {
            (a.is_document(), &a.box_key, &a.key, &a.doc).cmp(&(
                b.is_document(),
                &b.box_key,
                &b.key,
                &b.doc,
            ))
        });
    }
    index
}

/// The live entries of one box folder, each with the path it anchors; empty when the folder
/// cannot be loaded.
fn load_box(root: &Path, dir: &str) -> Vec<(String, AnchoredEntry)> {
    let loaded = match load_collection_dir_lenient(root, dir) {
        Ok(loaded) => loaded,
        Err(e) => {
            tracing::debug!(dir, error = %e, "anchored_at: box skipped");
            return Vec::new();
        }
    };
    if !loaded.unread.is_empty() {
        let files: Vec<&str> = loaded.unread.iter().map(|u| u.rel_path.as_str()).collect();
        tracing::debug!(dir, ?files, "anchored_at: entry files unread");
    }
    let mut out = Vec::new();
    for row in rows(&loaded).into_iter().filter(|r| r.live) {
        let entry = AnchoredEntry {
            box_key: loaded.address.to_string(),
            key: row.node.key.as_str().to_string(),
            title: row.node.meta.title.clone(),
            doc: None,
        };
        for anchor in &row.node.meta.anchors {
            out.push((anchor.target.path().to_string(), entry.clone()));
        }
    }
    out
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

    /// The collection `<key>/<key>`, a ledger or (for any other `lifecycle_dir`) a stream, with
    /// statuses `open` and `done` (terminal); a stream names its exit.
    fn write_box(root: &Path, lifecycle_dir: &str, key: &str) {
        let (lifetime, exit) = if lifecycle_dir == "ledgers" {
            ("ledger", "")
        } else {
            ("stream", "exit_when: it ships\n")
        };
        write(
            root,
            &format!("docs/boxes/{key}/{key}/readme.md"),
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
            doc: None,
        }
    }

    #[test]
    fn a_live_entry_anchored_at_the_file_is_found() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/boxes/notes/notes/e1.md",
            &entry_text("open", &["src/a.rs"]),
        );
        assert_eq!(
            anchored_at(t.path(), "src/a.rs"),
            [found("notes/notes", "e1")]
        );
        assert_eq!(anchored_at(t.path(), "src/b.rs"), []);
    }

    #[test]
    fn a_symbol_anchor_matches_its_file() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/boxes/notes/notes/e1.md",
            &entry_text("open", &["src/a.rs#f"]),
        );
        assert_eq!(
            anchored_at(t.path(), "src/a.rs"),
            [found("notes/notes", "e1")]
        );
    }

    #[test]
    fn a_terminal_or_archived_entry_is_not_found() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/boxes/notes/notes/done-one.md",
            &entry_text("done", &["src/a.rs"]),
        );
        write(
            t.path(),
            "docs/boxes/notes/notes/old-one.md",
            &entry_text("open", &["src/a.rs"])
                .replace("status_since:", "archived: 2026-11-06\nstatus_since:"),
        );
        // The positive control: the box loaded, so the empty answer below is the status rule's.
        write(
            t.path(),
            "docs/boxes/notes/notes/live-one.md",
            &entry_text("open", &["src/b.rs"]),
        );
        assert_eq!(
            anchored_at(t.path(), "src/b.rs"),
            [found("notes/notes", "live-one")]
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
            "docs/boxes/b/b/e2.md",
            &entry_text("open", &["x.md"]),
        );
        write(
            t.path(),
            "docs/boxes/a/a/e1.md",
            &entry_text("open", &["x.md"]),
        );
        assert_eq!(
            anchored_at(t.path(), "x.md"),
            [found("a/a", "e1"), found("b/b", "e2")]
        );
    }

    #[test]
    fn a_changed_entry_file_is_seen_on_the_next_call() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/boxes/notes/notes/e1.md",
            &entry_text("open", &[]),
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), []);
        write(
            t.path(),
            "docs/boxes/notes/notes/e1.md",
            &entry_text("open", &["src/a.rs"]),
        );
        assert_eq!(
            anchored_at(t.path(), "src/a.rs"),
            [found("notes/notes", "e1")]
        );
    }

    #[test]
    fn an_unparsable_entry_file_contributes_nothing_and_the_rest_is_found() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/boxes/notes/notes/bad.md",
            "---\nthis is: [not closed\n---\n",
        );
        write(
            t.path(),
            "docs/boxes/notes/notes/good.md",
            &entry_text("open", &["src/a.rs"]),
        );
        assert_eq!(
            anchored_at(t.path(), "src/a.rs"),
            [found("notes/notes", "good")]
        );
    }

    #[test]
    fn the_index_is_the_same_whatever_order_the_boxes_load_in() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "a");
        write_box(t.path(), "streams", "b");
        write_box(t.path(), "ledgers", "c");
        write(
            t.path(),
            "docs/boxes/a/a/e2.md",
            &entry_text("open", &["x.md", "only-a.md"]),
        );
        write(
            t.path(),
            "docs/boxes/a/a/e1.md",
            &entry_text("open", &["x.md"]),
        );
        write(
            t.path(),
            "docs/boxes/b/b/e1.md",
            &entry_text("open", &["x.md"]),
        );
        write(
            t.path(),
            "docs/boxes/c/c/e0.md",
            &entry_text("open", &["x.md", "only-c.md"]),
        );
        let forward = box_dirs(t.path());
        assert_eq!(forward.len(), 3);
        let mut reversed = forward.clone();
        reversed.reverse();
        let (one, two) = (build(t.path(), &forward), build(t.path(), &reversed));
        assert_eq!(one, two);
        assert_eq!(
            one["x.md"],
            [
                found("a/a", "e1"),
                found("a/a", "e2"),
                found("b/b", "e1"),
                found("c/c", "e0"),
            ]
        );
        assert_eq!(one["only-a.md"], [found("a/a", "e2")]);
        assert_eq!(one["only-c.md"], [found("c/c", "e0")]);
    }

    const SPEC: &str = "docs/superpowers/specs/s.md";

    /// A spec or plan: frontmatter with `status`, an optional `title`, and `anchors` (each
    /// `<target>`, hashed with a fixed hash), then a heading.
    fn doc_text(status: &str, title: Option<&str>, anchors: &[&str]) -> String {
        let title = title.map_or(String::new(), |t| format!("title: {t}\n"));
        let list: String = anchors
            .iter()
            .map(|t| format!("- {t} sha256:{HASH}\n"))
            .collect();
        let anchors = if anchors.is_empty() {
            String::new()
        } else {
            format!("anchors:\n{list}")
        };
        format!("---\nstatus: {status}\n{title}{anchors}---\n# Spec heading\n")
    }

    fn doc_found(path: &str, title: &str) -> AnchoredEntry {
        AnchoredEntry::document(path, title)
    }

    #[test]
    fn a_live_spec_anchored_at_the_file_is_found() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            SPEC,
            &doc_text("draft", Some("Lifetimes"), &["src/a.rs#f", "src/b.rs"]),
        );
        assert_eq!(
            anchored_at(t.path(), "src/a.rs"),
            [doc_found(SPEC, "Lifetimes")]
        );
        assert_eq!(
            anchored_at(t.path(), "src/b.rs"),
            [doc_found(SPEC, "Lifetimes")]
        );
        assert_eq!(anchored_at(t.path(), "src/c.rs"), []);
    }

    #[test]
    fn a_plan_is_found_too() {
        let t = tempfile::tempdir().unwrap();
        let plan = "docs/superpowers/plans/p.md";
        write(
            t.path(),
            plan,
            &doc_text("active", Some("P"), &["src/a.rs"]),
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), [doc_found(plan, "P")]);
    }

    #[test]
    fn an_ended_document_is_not_found() {
        let t = tempfile::tempdir().unwrap();
        for (i, status) in crate::librarian::lifecycle::anchor::document::ENDED_STATUSES
            .iter()
            .enumerate()
        {
            write(
                t.path(),
                &format!("docs/superpowers/specs/ended{i}.md"),
                &doc_text(status, Some("E"), &["src/a.rs"]),
            );
        }
        // The positive control: the walk read the folder, so the empty answer is the status rule's.
        write(t.path(), SPEC, &doc_text("draft", Some("L"), &["src/b.rs"]));
        assert_eq!(anchored_at(t.path(), "src/b.rs"), [doc_found(SPEC, "L")]);
        assert_eq!(anchored_at(t.path(), "src/a.rs"), []);
    }

    #[test]
    fn a_document_in_a_hidden_folder_is_not_found() {
        let t = tempfile::tempdir().unwrap();
        for rel in [
            "docs/superpowers/plans/.buddy/x/p.md",
            "docs/superpowers/specs/.claude/q.md",
        ] {
            write(t.path(), rel, &doc_text("draft", Some("H"), &["src/a.rs"]));
        }
        write(t.path(), SPEC, &doc_text("draft", Some("L"), &["src/b.rs"]));
        assert_eq!(anchored_at(t.path(), "src/b.rs"), [doc_found(SPEC, "L")]);
        assert_eq!(anchored_at(t.path(), "src/a.rs"), []);
    }

    #[test]
    fn a_file_outside_the_two_folders_is_not_found() {
        let t = tempfile::tempdir().unwrap();
        for rel in [
            "docs/superpowers/notes/n.md",
            "docs/superpowers/specs/s.txt",
        ] {
            write(t.path(), rel, &doc_text("draft", Some("O"), &["src/a.rs"]));
        }
        write(t.path(), SPEC, &doc_text("draft", Some("L"), &["src/b.rs"]));
        assert_eq!(anchored_at(t.path(), "src/b.rs"), [doc_found(SPEC, "L")]);
        assert_eq!(anchored_at(t.path(), "src/a.rs"), []);
    }

    #[test]
    fn an_unreadable_document_contributes_nothing_and_the_rest_is_found() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            "docs/superpowers/specs/none.md",
            "# No frontmatter\n",
        );
        write(
            t.path(),
            "docs/superpowers/specs/bad.md",
            "---\nanchors: [not closed\n---\n",
        );
        write(
            t.path(),
            "docs/superpowers/specs/item.md",
            "---\nstatus: draft\nanchors:\n- not an anchor\n---\n",
        );
        write(t.path(), SPEC, &doc_text("draft", Some("L"), &["src/a.rs"]));
        assert_eq!(anchored_at(t.path(), "src/a.rs"), [doc_found(SPEC, "L")]);
    }

    #[test]
    fn the_title_falls_back_to_the_first_heading_then_the_stem() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), SPEC, &doc_text("draft", None, &["src/a.rs"]));
        assert_eq!(
            anchored_at(t.path(), "src/a.rs"),
            [doc_found(SPEC, "Spec heading")]
        );
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            SPEC,
            &format!("---\nstatus: draft\nanchors:\n- src/a.rs sha256:{HASH}\n---\nno heading\n"),
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), [doc_found(SPEC, "s")]);
    }

    #[test]
    fn a_title_on_several_lines_is_one_line() {
        let t = tempfile::tempdir().unwrap();
        write(
            t.path(),
            SPEC,
            &format!(
                "---\nstatus: draft\ntitle: |\n  line one\n  - line two\nanchors:\n- src/a.rs sha256:{HASH}\n---\n"
            ),
        );
        let found = anchored_at(t.path(), "src/a.rs");
        assert_eq!(found, [doc_found(SPEC, "line one - line two")]);
    }

    #[test]
    fn box_entries_come_before_documents() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/boxes/notes/notes/e1.md",
            &entry_text("open", &["src/a.rs"]),
        );
        write(t.path(), SPEC, &doc_text("draft", Some("T"), &["src/a.rs"]));
        assert_eq!(
            anchored_at(t.path(), "src/a.rs"),
            [found("notes/notes", "e1"), doc_found(SPEC, "T")]
        );
    }

    #[test]
    fn a_changed_document_is_seen_on_the_next_call() {
        let t = tempfile::tempdir().unwrap();
        write(t.path(), SPEC, &doc_text("draft", Some("L"), &["src/a.rs"]));
        assert_eq!(anchored_at(t.path(), "src/a.rs"), [doc_found(SPEC, "L")]);
        write(
            t.path(),
            SPEC,
            &doc_text("draft", Some("L"), &["src/b.rs", "src/c.rs"]),
        );
        assert_eq!(anchored_at(t.path(), "src/a.rs"), []);
        assert_eq!(anchored_at(t.path(), "src/b.rs"), [doc_found(SPEC, "L")]);
    }

    #[test]
    fn a_crlf_document_is_found() {
        let t = tempfile::tempdir().unwrap();
        let text = doc_text("draft", Some("L"), &["src/a.rs"]).replace('\n', "\r\n");
        write(t.path(), SPEC, &text);
        assert_eq!(anchored_at(t.path(), "src/a.rs"), [doc_found(SPEC, "L")]);
    }

    /// Thirty specs and plans (more than one worker's share): live ones that all anchor
    /// `src/shared.rs` and one file of their own, ones with no anchors, an unparsable one and one
    /// that is not UTF-8. The whole index is what the files say, whatever the split into workers.
    #[test]
    fn many_documents_build_the_index_the_files_say() {
        let t = tempfile::tempdir().unwrap();
        let mut live = Vec::new();
        for i in 0..30 {
            let dir = if i % 2 == 0 { "specs" } else { "plans" };
            let path = format!("docs/superpowers/{dir}/d{i:02}.md");
            let title = format!("D{i:02}");
            if i % 6 == 0 {
                write(t.path(), &path, &doc_text("draft", Some(&title), &[]));
            } else if i == 7 {
                write(t.path(), &path, "---\nanchors: [not closed\n---\n");
            } else if i == 9 {
                let full = t.path().join(&path);
                std::fs::create_dir_all(full.parent().unwrap()).unwrap();
                std::fs::write(full, [0xff, 0xfe, 0x00]).unwrap();
            } else {
                let own = format!("src/own{i:02}.rs");
                write(
                    t.path(),
                    &path,
                    &doc_text("draft", Some(&title), &["src/shared.rs", &own]),
                );
                live.push((path, title, own));
            }
        }
        live.sort();
        let mut expected = Index::new();
        for (path, title, own) in &live {
            for target in ["src/shared.rs", own.as_str()] {
                expected
                    .entry(target.to_string())
                    .or_default()
                    .push(doc_found(path, title));
            }
        }
        assert!(live.len() > 20 && expected["src/shared.rs"].len() == live.len());
        assert_eq!(build(t.path(), &[]), expected);
    }

    #[test]
    fn an_entry_with_two_anchors_on_one_file_appears_once_there() {
        let t = tempfile::tempdir().unwrap();
        write_box(t.path(), "ledgers", "notes");
        write(
            t.path(),
            "docs/boxes/notes/notes/e1.md",
            &entry_text("open", &["src/a.rs", "src/a.rs#f"]),
        );
        write(
            t.path(),
            SPEC,
            &doc_text("draft", Some("T"), &["src/a.rs", "src/a.rs#f"]),
        );
        assert_eq!(
            anchored_at(t.path(), "src/a.rs"),
            [found("notes/notes", "e1"), doc_found(SPEC, "T")]
        );
    }

    #[test]
    fn parallel_map_returns_every_result_in_the_order_of_the_items() {
        let items: Vec<usize> = (0..200).collect();
        let doubled = parallel_map(&items, |i| {
            if i % 7 == 0 {
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            i * 2
        });
        assert_eq!(doubled, (0..200).map(|i| i * 2).collect::<Vec<_>>());
        assert_eq!(parallel_map(&[5usize], |i| i + 1), [6]);
        assert!(parallel_map(&[] as &[usize], |i| *i).is_empty());
    }

    #[test]
    fn anchored_at_routes_through_derived_db_when_present_and_filters_closed_or_archived() {
        use crate::librarian::derived::schema::derived_catalog_in;
        use crate::librarian::derived::testkit::linked_worktree;

        let readme = "---\ntitle: K\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n";
        let live_entry = entry_text("open", &["src/a.rs#run@signature"]);
        let done_entry = entry_text("done", &["src/a.rs"]);
        let archived_entry = entry_text("open", &["src/a.rs"])
            .replace("status_since:", "archived: 2026-11-06\nstatus_since:");
        let live_spec = doc_text("draft", Some("Live Spec"), &["src/a.rs"]);
        let ended_spec = doc_text("done", Some("Ended Spec"), &["src/a.rs"]);

        let (_tmp, main_root, wt_root, _proj) = linked_worktree(&[
            ("docs/boxes/notes/notes/readme.md", readme),
            ("docs/boxes/notes/notes/e-live.md", &live_entry),
            ("docs/boxes/notes/notes/e-done.md", &done_entry),
            ("docs/boxes/notes/notes/e-arch.md", &archived_entry),
            ("docs/superpowers/specs/live.md", &live_spec),
            ("docs/superpowers/specs/ended.md", &ended_spec),
        ]);
        // Build `derived.db` on `main_root`, leaving `wt_root` without `derived.db` on disk yet.
        let _ = open_fresh(&main_root).unwrap();
        assert!(!derived_catalog_in(&wt_root).exists());
        if let Some(map) = INDEX.lock().unwrap().as_mut() {
            map.remove(&wt_root);
        }

        // Calling `anchored_at` on the fresh opted-in linked worktree must answer via `derived.db`
        // (seeding `wt_root/.codescout/derived.db`) WITHOUT populating the fallback `INDEX` cache!
        let expected = [
            found("notes/notes", "e-live"),
            doc_found("docs/superpowers/specs/live.md", "Live Spec"),
        ];
        let got = anchored_at(&wt_root, "src/a.rs");
        assert_eq!(got, expected);
        assert!(
            derived_catalog_in(&wt_root).is_file(),
            "opted-in linked worktree seeded derived.db"
        );
        assert!(
            !INDEX
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|m| m.contains_key(&wt_root)),
            "fallback INDEX cache must stay untouched when derived.db answers"
        );
        assert_eq!(
            anchored_at_from_derived(&wt_root, "src/a.rs").as_deref(),
            Some(expected.as_slice())
        );
        assert_eq!(
            anchored_at_from_derived(&wt_root, "src/other.rs").as_deref(),
            Some(&[][..])
        );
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
        let _ = anchored_at(root, "src/librarian/lifecycle/anchor/mod.rs");
        let cold = start.elapsed();
        let start = std::time::Instant::now();
        for _ in 0..100 {
            let _ = anchored_at(root, "src/librarian/lifecycle/anchor/mod.rs");
        }
        let warm = start.elapsed() / 100;
        let entries: usize = {
            let cache = INDEX.lock().unwrap();
            cache.as_ref().unwrap()[root].1.values().map(Vec::len).sum()
        };
        assert!(!files.is_empty(), "the instrument measured no files");
        for file in [
            "src/cli/boxes/templates.rs",
            "src/librarian/lifecycle/layout.rs",
        ] {
            for e in anchored_at(root, file).iter().filter(|e| e.is_document()) {
                println!("{file} <- {} ({})", e.doc.as_deref().unwrap_or(""), e.title);
            }
        }
        let mut documents = Vec::new();
        for dir in DOC_ROOTS {
            stat_documents(root, dir, &mut documents);
        }
        println!("spec and plan files stat'ed: {}", documents.len());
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
