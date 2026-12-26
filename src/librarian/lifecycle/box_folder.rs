//! A box folder `docs/boxes/<box>/`: its readme, and the walk that lists the boxes and the
//! collections under `docs/boxes/`.
//!
//! The box readme carries `kind: box`, a `title` and an optional one-line `summary`; the folders
//! beside it are the list of collections, so the readme does not list them. Every walk of
//! `docs/boxes/` goes through [`box_keys`] and [`collection_addresses`].

use std::path::Path;

use super::address::{Address, CollectionPath};
use super::layout::{
    below_boxes, folder_key, PlacementError, BOXES_DIR, RESERVED_SEGMENTS, SCRIPTS_FOLDER,
};
use crate::librarian::identity::key::{is_folder_index, Key};
use crate::markdown::frontmatter;

/// The `kind` a box readme carries.
pub const BOX_KIND: &str = "box";

/// The keys a box readme may carry.
const BOX_README_KEYS: [&str; 3] = ["kind", "title", "summary"];

/// A box readme that parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoxReadme {
    pub key: Key,
    pub title: String,
    pub summary: Option<String>,
}

/// The box key when `rel_path` is a box readme `docs/boxes/<box>/readme.md`; `Err(BadKey)` when
/// the box folder is not a plain name; `None` for any other path.
pub fn box_readme_of(rel_path: &str) -> Option<Result<Key, PlacementError>> {
    let below = below_boxes(rel_path)?;
    (below.len() == 2 && is_folder_index(rel_path)).then(|| folder_key(&below[0], rel_path))
}

/// Parse the text of the box readme of `key`. It needs `kind: box` and a `title`, and takes no
/// key but `kind`, `title` and `summary`. The error is one line naming every problem.
pub fn parse_box_readme(key: Key, text: &str) -> Result<BoxReadme, String> {
    let fm = match frontmatter::parse(text) {
        Ok((Some(fm), _)) => fm,
        Ok((None, _)) => {
            return Err(
                "has no frontmatter; a box readme starts with kind: box and a title".to_string(),
            )
        }
        Err(e) => return Err(e.to_string()),
    };
    let mut problems = Vec::new();
    if fm.kind.as_deref() != Some(BOX_KIND) {
        problems.push(format!(
            "kind is {:?}, a box readme needs kind: {BOX_KIND}",
            fm.kind.as_deref().unwrap_or("")
        ));
    }
    let title = fm
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    if title.is_none() {
        problems.push("has no title".to_string());
    }
    let mut unknown: Vec<&str> = Vec::new();
    let known = [
        ("id", fm.id.is_some()),
        ("status", fm.status.is_some()),
        ("owners", !fm.owners.is_empty()),
        ("tags", !fm.tags.is_empty()),
        ("topic", fm.topic.is_some()),
        ("time_scope", fm.time_scope.is_some()),
    ];
    unknown.extend(known.iter().filter(|(_, set)| *set).map(|(k, _)| *k));
    unknown.extend(
        fm.extra
            .keys()
            .map(String::as_str)
            .filter(|k| !BOX_README_KEYS.contains(k)),
    );
    if !unknown.is_empty() {
        problems.push(format!(
            "takes only {}, not {}",
            BOX_README_KEYS.join(", "),
            unknown.join(", ")
        ));
    }
    let summary = match fm.extra.get("summary") {
        None => None,
        Some(serde_json::Value::String(s)) => Some(s.trim().to_string()),
        Some(other) => {
            problems.push(format!("summary is {other}, not one line of text"));
            None
        }
    };
    match title {
        Some(title) if problems.is_empty() => Ok(BoxReadme {
            key,
            title,
            summary,
        }),
        _ => Err(problems.join(" | ")),
    }
}

/// True when `dir` holds a readme file, whatever its case, directly in it.
pub(crate) fn has_readme(dir: &Path) -> bool {
    let Ok(read) = std::fs::read_dir(dir) else {
        return false;
    };
    read.flatten().any(|e| {
        e.file_name().to_str().is_some_and(is_folder_index)
            && e.file_type().is_ok_and(|t| !t.is_dir())
    })
}

/// The folders directly in `dir` whose name is a plain name, sorted. A folder of another name
/// is left out here; `check` reports it through `place`.
fn key_folders(dir: &Path) -> Vec<Key> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut keys: Vec<Key> = read
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().to_str().and_then(|n| Key::parse(n).ok()))
        .collect();
    keys.sort();
    keys
}

/// The boxes under `root`: the folders of `docs/boxes/` that hold a readme, sorted.
pub fn box_keys(root: &Path) -> Vec<Key> {
    let boxes = root.join(BOXES_DIR);
    key_folders(&boxes)
        .into_iter()
        .filter(|k| has_readme(&boxes.join(k.as_str())))
        .collect()
}

/// The collections under `root`: the folders `docs/boxes/<box>/<path...>/` that hold a readme,
/// at any depth, sorted by address. A box folder or a group folder needs no readme of its own to
/// be walked; the walk skips the support folders (`scripts`, `files`, hidden) and enters a
/// collection, so a collection inside a collection is listed too. The folder `docs/boxes/scripts/`
/// is the root verbs folder, not a box, and is not walked.
pub fn collection_addresses(root: &Path) -> Vec<Address> {
    let boxes = root.join(BOXES_DIR);
    let mut out = Vec::new();
    for box_key in key_folders(&boxes) {
        // `docs/boxes/scripts/` is the folder of the root verbs, not a box.
        if box_key.as_str() == SCRIPTS_FOLDER {
            continue;
        }
        let box_dir = boxes.join(box_key.as_str());
        walk_collections(&box_dir, &box_key, &mut Vec::new(), &mut out);
    }
    out.sort();
    out
}

/// Why a link that leads nowhere could not be read.
pub(crate) const DANGLING_SYMLINK: &str = "a symlink to a file or folder that does not exist";

/// Why a folder that is there is not listed: no walk of `docs/boxes/` enters a link.
const LINKED_FOLDER: &str =
    "a symlink to a folder, which codescout does not follow; put the folder itself here";

/// Whether `path` itself is a symlink, whatever it leads to.
fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Whether the entry file `path`, whose read found nothing, is a symlink to nothing and not a file
/// that is gone. A hidden name is none: an editor keeps its lock of an open file as such a link.
pub(crate) fn is_dangling_entry(path: &Path) -> bool {
    let hidden = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'));
    !hidden && is_symlink(path)
}

/// A place below `docs/boxes/` where a box or a collection should be and [`box_keys`] and
/// [`collection_addresses`] list none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unlisted {
    pub box_key: Key,
    /// `None` when it is the box folder itself.
    pub collection: Option<CollectionPath>,
    /// Why it is not listed; it names no machine path.
    pub why: String,
    /// Whether nothing below it can be read either; false for a folder with no readme, whose
    /// entries a reader of files still reads.
    pub closed: bool,
}

impl Unlisted {
    /// Its folder, repo-relative.
    pub fn dir(&self) -> String {
        match &self.collection {
            Some(path) => format!("{BOXES_DIR}/{}/{path}", self.box_key),
            None => format!("{BOXES_DIR}/{}", self.box_key),
        }
    }

    /// The address it would have as a collection; `None` for a box folder.
    pub fn address(&self) -> Option<Address> {
        Some(Address {
            box_key: self.box_key.clone(),
            collection: self.collection.clone()?,
        })
    }
}

/// Why `docs/boxes/` itself cannot be listed, though something is there; `None` when it can, and
/// when there is none. No box is known then, so an answer without this reads as "no boxes".
pub fn boxes_dir_problem(root: &Path) -> Option<String> {
    let boxes = root.join(BOXES_DIR);
    let e = std::fs::read_dir(&boxes).err()?;
    if e.kind() != std::io::ErrorKind::NotFound {
        return Some(format!("{BOXES_DIR} cannot be read: {e}"));
    }
    is_symlink(&boxes).then(|| format!("{BOXES_DIR} is {DANGLING_SYMLINK}"))
}

/// What the walk of [`collection_addresses`] passes over without a word: a folder that cannot be
/// listed, a folder with entry files and no readme, and a symlink named like a folder, to nothing
/// or to a folder (no walk enters a link). A link in a collection counts only when it leads to a
/// folder with a readme: a collection may link its other files.
/// Sorted by path. A group folder (no readme, no entry file) is none of them.
pub fn unlisted_folders(root: &Path) -> Vec<Unlisted> {
    let mut out = Vec::new();
    walk_unlisted(&root.join(BOXES_DIR), &mut Vec::new(), &mut out);
    out.sort_by(|a, b| (&a.box_key, &a.collection).cmp(&(&b.box_key, &b.collection)));
    out
}

/// Push what [`unlisted_folders`] names at or below `dir`, whose path below `docs/boxes/` is
/// `path` (empty for `docs/boxes/` itself).
fn walk_unlisted(dir: &Path, path: &mut Vec<Key>, out: &mut Vec<Unlisted>) {
    let listed = match std::fs::read_dir(dir).and_then(Iterator::collect::<Result<Vec<_>, _>>) {
        Ok(listed) => listed,
        Err(e) => {
            out.extend(unlisted(
                path,
                true,
                format!("the folder cannot be read: {e}"),
            ));
            return;
        }
    };
    // Below a box: a file directly in the box folder belongs to no collection.
    let below_box = path.len() > 1;
    let in_collection = below_box && has_readme(dir);
    if below_box && !in_collection {
        let entries = listed
            .iter()
            .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.to_ascii_lowercase().ends_with(".md"))
            })
            .count();
        if entries > 0 {
            let files = if entries == 1 {
                "file belongs"
            } else {
                "files belong"
            };
            out.extend(unlisted(
                path,
                false,
                format!("no readme.md, so its {entries} entry {files} to no collection"),
            ));
        }
    }
    for entry in listed {
        let Some(name) = entry
            .file_name()
            .to_str()
            .and_then(|n| Key::parse(n).ok())
            .filter(|n| !RESERVED_SEGMENTS.contains(&n.as_str()))
        else {
            continue;
        };
        let child = entry.path();
        path.push(name);
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            walk_unlisted(&child, path, out);
        } else if is_symlink(&child) {
            if !child.exists() {
                if !in_collection {
                    out.extend(unlisted(path, true, DANGLING_SYMLINK.to_string()));
                }
            } else if child.is_dir() && (!in_collection || has_readme(&child)) {
                out.extend(unlisted(path, true, LINKED_FOLDER.to_string()));
            }
        }
        path.pop();
    }
}

/// The [`Unlisted`] of `path` below `docs/boxes/`; `None` for `docs/boxes/` itself.
fn unlisted(path: &[Key], closed: bool, why: String) -> Option<Unlisted> {
    let (box_key, rest) = path.split_first()?;
    Some(Unlisted {
        box_key: box_key.clone(),
        collection: CollectionPath::new(rest.to_vec()),
        why,
        closed,
    })
}

/// Push every collection at or below `dir`, whose path below its box is `path`.
fn walk_collections(dir: &Path, box_key: &Key, path: &mut Vec<Key>, out: &mut Vec<Address>) {
    for folder in key_folders(dir) {
        if RESERVED_SEGMENTS.contains(&folder.as_str()) {
            continue;
        }
        let child = dir.join(folder.as_str());
        path.push(folder);
        if has_readme(&child) {
            if let Some(collection) = CollectionPath::new(path.clone()) {
                out.push(Address {
                    box_key: box_key.clone(),
                    collection,
                });
            }
        }
        walk_collections(&child, box_key, path, out);
        path.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::testkit::k;

    #[test]
    fn a_box_readme_needs_kind_box_and_a_title() {
        let ok = parse_box_readme(
            k("runtime"),
            "---\nkind: box\ntitle: Runtime\nsummary: The root ledger.\n---\nBody.\n",
        )
        .unwrap();
        assert_eq!(
            ok,
            BoxReadme {
                key: k("runtime"),
                title: "Runtime".into(),
                summary: Some("The root ledger.".into()),
            }
        );
        let no_summary = parse_box_readme(k("q"), "---\nkind: box\ntitle: Q\n---\n").unwrap();
        assert_eq!(no_summary.summary, None);
        for (text, needle) in [
            ("---\ntitle: Q\n---\n", "kind: box"),
            ("---\nkind: collection\ntitle: Q\n---\n", "kind: box"),
            ("---\nkind: box\n---\n", "no title"),
            ("---\nkind: box\ntitle: \"  \"\n---\n", "no title"),
            (
                "---\nkind: box\ntitle: Q\nlifetime: ledger\n---\n",
                "lifetime",
            ),
            ("---\nkind: box\ntitle: Q\ntags: [a]\n---\n", "tags"),
            ("---\nkind: box\ntitle: Q\nsummary: [a]\n---\n", "summary"),
            ("no frontmatter\n", "no frontmatter"),
        ] {
            let err = parse_box_readme(k("q"), text).unwrap_err();
            assert!(err.contains(needle), "{text:?}: {err}");
        }
    }

    #[test]
    fn box_readme_of_names_only_the_readme_of_a_box_folder() {
        assert_eq!(
            box_readme_of("docs/boxes/quality/readme.md"),
            Some(Ok(k("quality")))
        );
        assert_eq!(
            box_readme_of("docs/boxes/quality/README.md"),
            Some(Ok(k("quality")))
        );
        assert!(matches!(
            box_readme_of("docs/boxes/Bad_Name/readme.md"),
            Some(Err(PlacementError::BadKey { .. }))
        ));
        for other in [
            "docs/boxes/quality/bugs/readme.md",
            "docs/boxes/quality/loose.md",
            "docs/boxes/readme.md",
            "docs/trackers/quality/readme.md",
        ] {
            assert_eq!(box_readme_of(other), None, "{other}");
        }
    }

    #[test]
    fn box_keys_and_collection_addresses_list_the_folders() {
        let t = tempfile::tempdir().unwrap();
        for rel in [
            "docs/boxes/runtime/readme.md",
            "docs/boxes/runtime/inbox/readme.md",
            "docs/boxes/runtime/residuals/README.md",
            "docs/boxes/quality/readme.md",
            "docs/boxes/quality/inbox/readme.md",
            // A collection folder with no readme is no collection.
            "docs/boxes/quality/draft/2026-01-01-x.md",
            // A box folder with no readme holds collections all the same, and is no box.
            "docs/boxes/loose/c/readme.md",
            // A folder that is not a plain name is left out of both lists.
            "docs/boxes/Bad_Name/readme.md",
            "docs/boxes/quality/Bad_Name/readme.md",
            // Collections nest: a group folder (no readme) holds collections at any depth, and a
            // support folder is no collection.
            "docs/boxes/harness/evals/cm/readme.md",
            "docs/boxes/harness/evals/cl/readme.md",
            "docs/boxes/quality/inbox/files/k/readme.md",
            // `docs/boxes/scripts/` is the root verbs folder, not a box: a readme below it
            // (a test fixture of a verb) is no collection.
            "docs/boxes/scripts/tests/fixtures/README.md",
            "docs/boxes/scripts/c/readme.md",
        ] {
            let path = t.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        // A file named like a folder is not a folder.
        std::fs::write(t.path().join("docs/boxes/notabox"), "x").unwrap();
        // The move map lies beside the boxes and lists as neither a box nor a collection.
        std::fs::write(t.path().join(super::super::layout::MOVES_FILE), "x").unwrap();
        assert_eq!(box_keys(t.path()), vec![k("quality"), k("runtime")]);
        let addresses: Vec<String> = collection_addresses(t.path())
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            addresses,
            [
                "harness/evals/cl",
                "harness/evals/cm",
                "loose/c",
                "quality/inbox",
                "runtime/inbox",
                "runtime/residuals"
            ]
        );
        let empty = tempfile::tempdir().unwrap();
        assert!(box_keys(empty.path()).is_empty());
        assert!(collection_addresses(empty.path()).is_empty());
    }
}
