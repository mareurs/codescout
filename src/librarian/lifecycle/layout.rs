//! Where a box file sits under `docs/boxes/<box>/<path>/`, and what that makes it.
//!
//! Path logic only, but for [`old_layout`], the one function that lists folders. Below `docs/boxes/`, `<box>/readme.md` is
//! a box readme (see `box_folder`), `<box>/<path>/readme.md` is a collection readme and
//! `<box>/<path>/<key>.md` is an entry; `<path>` is one or more folder keys, so a markdown
//! file's collection is always its parent folder. The first folder named `scripts`, `files` or
//! `.hidden` below the collection starts a support folder. Any other shape is a placement error.

use super::address::{Address, CollectionPath};
use crate::librarian::identity::key::{components, is_folder_index, Key, KeyError};

/// The root of the box layout, repo-relative: `docs/boxes/<box>/<collection>/`.
pub const BOXES_DIR: &str = "docs/boxes";
/// The move map, repo-relative: the one file below `docs/boxes/` that is no box, no collection and
/// no document (`codescout box mv --apply` appends to it).
pub const MOVES_FILE: &str = "docs/boxes/moves.toml";
/// The root of the old layout `docs/trackers/<lifecycle>/<key>/`, repo-relative, and the folder of
/// the flat trackers that `codescout trackers` moves into boxes. No loader reads it; the
/// old-layout refusal names it.
pub const TRACKERS_DIR: &str = "docs/trackers";
/// The reserved folder of a collection that holds committed entry files.
pub const FILES_DIR: &str = "files";
/// The reserved folder of a collection that holds files git never commits.
pub const HIDDEN_DIR: &str = ".hidden";
/// The folder names no group or collection may take: a box's support folders that are also plain
/// key names (`.hidden` is no key, so it needs no entry).
pub const RESERVED_SEGMENTS: [&str; 2] = [SCRIPTS_FOLDER, FILES_DIR];

/// The refusal on the old layout. The box CLI prints `NOT DONE — {OLD_LAYOUT}` (every command but
/// `migrate` and `help`), `codescout hot-view` prints `NOT SHOWN — {OLD_LAYOUT}`, and the loaders
/// of the library return it bare as `CollectionLoadError::OldLayout`.
pub const OLD_LAYOUT: &str = "the boxes use the old layout (docs/trackers/<lifecycle>/); run codescout box migrate (a dry run) first";

/// The folders `docs/trackers/<lifecycle>/` that held collections in the old layout.
const OLD_LIFECYCLES: [&str; 3] = ["ledgers", "streams", "temp"];

/// The old collection folders: `docs/trackers/{ledgers,streams,temp}/<key>/` that hold a
/// `readme.md` or any other `.md` file directly (an entry a late branch filed after the migration
/// moved the readme), as sorted repository-relative paths with `/`. A flat file, or a folder that
/// holds no markdown file directly, is no collection. A missing `docs/trackers` gives an empty list.
/// A lifecycle folder that cannot be read (other than missing, or a plain file) is listed as
/// itself, and a folder name that is not UTF-8 is listed lossy: neither may read as "no old
/// layout".
pub fn old_layout(root: &std::path::Path) -> Vec<String> {
    let mut found = Vec::new();
    for lifecycle in OLD_LIFECYCLES {
        let rel = format!("{TRACKERS_DIR}/{lifecycle}");
        let entries = match std::fs::read_dir(root.join(&rel)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            // `docs/trackers` or the lifecycle folder is a plain file: no collection folder in it.
            Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => continue,
            Err(_) => {
                found.push(rel);
                continue;
            }
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if std::fs::metadata(&dir).is_ok_and(|m| m.is_dir()) && holds_markdown(&dir) {
                found.push(format!("{rel}/{}", entry.file_name().to_string_lossy()));
            }
        }
    }
    found.sort();
    found
}

/// Whether the folder `dir` holds a `.md` file directly (any case of the extension).
fn holds_markdown(dir: &std::path::Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("md"))
                && std::fs::metadata(e.path()).is_ok_and(|m| m.is_file())
        })
    })
}

/// What a file is within its collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    CollectionReadme,
    Entry,
}

/// A collection file's place in the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub address: Address,
    /// Repo-relative folder of the collection: `docs/boxes/<box>/<path>`.
    pub collection_dir: String,
    pub role: Role,
}

/// Why a file below `docs/boxes/` has no valid place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacementError {
    /// The file is not a markdown file.
    NotMarkdown(String),
    /// The file sits in no collection: directly in `docs/boxes/`, or directly in a box folder
    /// (other than its readme).
    OutsideCollection(String),
    /// A name that must be a key is not one: a box or collection folder name, or an entry
    /// file's stem. `rel_path` is the FILE's repo-relative path in every case, so a problem names
    /// the file to fix; `error` carries the offending name.
    BadKey { rel_path: String, error: KeyError },
    /// A collection folder below a box is named `files` or `scripts`: names that start a support
    /// folder, so no verb can reach a collection of that name. `segment` is the folder name.
    ReservedSegment { rel_path: String, segment: String },
}

/// The segments of `rel_path` below `docs/boxes/`; `None` when it is not below it.
pub(crate) fn below_boxes(rel_path: &str) -> Option<Vec<String>> {
    let segs = components(rel_path);
    let root = components(BOXES_DIR);
    if segs.len() <= root.len() || segs[..root.len()] != root[..] {
        return None;
    }
    Some(segs[root.len()..].to_vec())
}

/// `name` as a folder key, or the `BadKey` that names the file `rel_path`. The name is parsed
/// as written, never lowercased: a folder `Bad_Name` is refused, not read as `bad-name`.
pub(crate) fn folder_key(name: &str, rel_path: &str) -> Result<Key, PlacementError> {
    Key::parse(name).map_err(|error| PlacementError::BadKey {
        rel_path: rel_path.to_string(),
        error,
    })
}

/// The refusal clause of a collection folder named `segment` (`files` or `scripts`), shared by
/// the tree problem, the check finding and the door.
pub fn reserved_text(segment: &str) -> String {
    format!(
        "a folder is named {segment:?}, a folder name reserved for a box's support files; use \
         another name"
    )
}

/// Place a repo-relative path. `None` when it is not below `docs/boxes/` (other docs), for
/// a box readme `docs/boxes/<box>/readme.md`, which belongs to no collection, and for an entry
/// file of a collection (see [`entry_files_of`]). `\` is read as `/`. A path with a trailing
/// separator below `docs/boxes/` names a directory, so it is `PlacementError::NotMarkdown`. A
/// collection folder named `files` (the first folder below a box; deeper, `files` starts the
/// support folder of the collection above it) is `PlacementError::ReservedSegment`.
pub fn place(rel_path: &str) -> Option<Result<Placement, PlacementError>> {
    let below = below_boxes(rel_path)?;
    let file = below.last()?;
    if below.len() == 2 && is_folder_index(rel_path) {
        return None;
    }
    if is_box_support_path(rel_path) {
        return None;
    }
    // A trailing separator names a directory, as in `is_folder_index`, never a box file.
    if rel_path.ends_with(['/', '\\']) || !file.to_ascii_lowercase().ends_with(".md") {
        return Some(Err(PlacementError::NotMarkdown(rel_path.to_string())));
    }
    if below.len() < 3 {
        return Some(Err(PlacementError::OutsideCollection(rel_path.to_string())));
    }
    // The collection of a markdown file is its parent folder: the first folder is the box, the
    // rest the path. `scripts` at any depth and `files` below the first level already start a
    // support folder (`support_split`); a `files` at the first level is a collection folder named
    // like a support folder, which no verb can address, so it is refused here.
    if let Some(segment) = below[1..below.len() - 1]
        .iter()
        .find(|s| RESERVED_SEGMENTS.contains(&s.as_str()))
    {
        return Some(Err(PlacementError::ReservedSegment {
            rel_path: rel_path.to_string(),
            segment: segment.clone(),
        }));
    }
    let mut keys = Vec::with_capacity(below.len() - 1);
    for name in &below[..below.len() - 1] {
        match folder_key(name, rel_path) {
            Ok(key) => keys.push(key),
            Err(e) => return Some(Err(e)),
        }
    }
    let mut keys = keys.into_iter();
    let box_key = keys.next()?;
    let collection = CollectionPath::new(keys.collect())?;
    let address = Address {
        box_key,
        collection,
    };
    let role = if is_folder_index(file) {
        Role::CollectionReadme
    } else {
        Role::Entry
    };
    Some(Ok(Placement {
        collection_dir: address.dir(),
        address,
        role,
    }))
}

/// The reserved folder of the code of a box: `docs/boxes/scripts/`, `docs/boxes/<box>/scripts/`
/// or `docs/boxes/<box>/<path>/scripts/`. Nothing below it is a document.
pub const SCRIPTS_FOLDER: &str = "scripts";

/// Whether `rel_path` is a file below a `scripts/` folder of the box root, a box or a collection.
/// The folder itself (no segment after `scripts`) is not.
pub fn in_scripts_folder(rel_path: &str) -> bool {
    let Some(below) = below_boxes(rel_path) else {
        return false;
    };
    support_split(&below).is_some_and(|(i, name)| name == SCRIPTS_FOLDER && i + 1 < below.len())
}

/// The index and name of the first segment of `below` (a path below `docs/boxes/`) that starts a
/// support folder: `scripts` at any index (the root, a box or a collection), `files` or `.hidden`
/// at index 2 or later (a collection folder sits at index 1 or deeper, so a `files` at index 1 is
/// a collection of that name). The first such segment decides.
fn support_split(below: &[String]) -> Option<(usize, &str)> {
    below.iter().enumerate().find_map(|(i, seg)| {
        let name = seg.as_str();
        let support =
            name == SCRIPTS_FOLDER || (i >= 2 && (name == FILES_DIR || name == HIDDEN_DIR));
        support.then_some((i, name))
    })
}

/// Whether `rel_path` is a file that belongs to a box but is no document: an entry file (see
/// [`entry_files_of`]), a file below a `scripts/` folder (see [`in_scripts_folder`]) or the move
/// map [`MOVES_FILE`].
pub fn is_box_support_path(rel_path: &str) -> bool {
    rel_path == MOVES_FILE || entry_files_of(rel_path).is_some() || in_scripts_folder(rel_path)
}

/// A file below a collection's `files/` or `.hidden/` folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryFilesPath {
    /// Repo-relative folder of the collection: `docs/boxes/<box>/<path>`.
    pub collection_dir: String,
    /// True below `.hidden/`, false below `files/`.
    pub hidden: bool,
    /// The entry folder below `files/` or `.hidden/`; `None` for a file directly in it.
    pub entry_key: Option<String>,
    /// The path below `<entry-key>/`, or the file name when `entry_key` is `None`.
    pub rest: String,
}

/// Read a path as an entry file of a collection: a file below `files/` or `.hidden/` in the
/// collection folder `docs/boxes/<box>/<path>/`. `None` for every other path. The first
/// support segment below the collection folder decides (see `support_split`), so
/// `files/<entry>/readme.md` and `files/<entry>/scripts/x.py` are entry files.
pub fn entry_files_of(rel_path: &str) -> Option<EntryFilesPath> {
    let below = below_boxes(rel_path)?;
    let (i, name) = support_split(&below)?;
    let hidden = match name {
        FILES_DIR => false,
        HIDDEN_DIR => true,
        _ => return None,
    };
    let (entry_key, rest) = match &below[i + 1..] {
        [] => return None,
        [name] => (None, name.clone()),
        [key, rest @ ..] => (Some(key.clone()), rest.join("/")),
    };
    Some(EntryFilesPath {
        collection_dir: format!("{BOXES_DIR}/{}", below[..i].join("/")),
        hidden,
        entry_key,
        rest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(root: &std::path::Path, rel: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x\n").unwrap();
    }

    #[test]
    fn a_missing_docs_trackers_is_an_empty_list() {
        let dir = tempfile::tempdir().unwrap();
        assert!(old_layout(dir.path()).is_empty());
    }

    #[test]
    fn flat_files_and_folders_without_a_markdown_file_do_not_count() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "docs/trackers/temp/note.md");
        touch(dir.path(), "docs/trackers/ledgers/loose/data.txt");
        touch(dir.path(), "docs/trackers/ledgers/deep/sub/entry.md");
        touch(dir.path(), "docs/trackers/other/x/readme.md");
        assert!(old_layout(dir.path()).is_empty());
    }

    // A late branch files an entry in an old folder after the migration: the folder holds an entry
    // and no readme, and it is an old collection folder still, so every box command says to migrate.
    // mutation: count only a folder that holds a readme.
    #[test]
    fn a_folder_with_an_entry_and_no_readme_is_an_old_collection_folder() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "docs/trackers/ledgers/bugs/2026-12-01-late.md");
        assert_eq!(old_layout(dir.path()), ["docs/trackers/ledgers/bugs"]);
    }

    #[test]
    fn old_collections_are_listed_sorted() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "docs/trackers/temp/z/readme.md");
        touch(dir.path(), "docs/trackers/streams/s/readme.md");
        touch(dir.path(), "docs/trackers/ledgers/b/readme.md");
        touch(dir.path(), "docs/trackers/ledgers/a/readme.md");
        assert_eq!(
            old_layout(dir.path()),
            [
                "docs/trackers/ledgers/a",
                "docs/trackers/ledgers/b",
                "docs/trackers/streams/s",
                "docs/trackers/temp/z",
            ]
        );
    }

    // mutation: treat a read error as an empty folder.
    // mutation: list a lifecycle folder that is a plain file as an old collection folder.
    #[test]
    fn a_lifecycle_path_that_is_a_file_is_no_old_collection_folder() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "docs/trackers/streams");
        assert!(old_layout(dir.path()).is_empty());
        let other = tempfile::tempdir().unwrap();
        touch(other.path(), "docs/trackers");
        assert!(old_layout(other.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_non_utf8_folder_name_is_listed_lossy() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let name = std::ffi::OsStr::from_bytes(b"b\xffd");
        let folder = dir.path().join("docs/trackers/ledgers").join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("readme.md"), "x\n").unwrap();
        assert_eq!(old_layout(dir.path()), ["docs/trackers/ledgers/b\u{fffd}d"]);
    }

    fn p(path: &str) -> Placement {
        place(path).expect("in tree").expect("valid")
    }

    #[test]
    fn readmes_and_entries_under_docs_boxes() {
        let r = p("docs/boxes/quality/bugs/readme.md");
        assert_eq!(r.role, Role::CollectionReadme);
        assert_eq!(r.address.to_string(), "quality/bugs");
        assert_eq!(r.collection_dir, "docs/boxes/quality/bugs");
        let e = p("docs/boxes/quality/bugs/2026-11-24-x.md");
        assert_eq!(e.role, Role::Entry);
        assert_eq!(e.address.to_string(), "quality/bugs");
        assert_eq!(
            p("docs/boxes/quality/bugs/README.md").role,
            Role::CollectionReadme
        );
        assert_eq!(
            p(r"docs\boxes\quality\bugs\readme.md").collection_dir,
            "docs/boxes/quality/bugs"
        );
        // A box readme belongs to no collection; the old layout is not read at all.
        assert!(place("docs/boxes/quality/readme.md").is_none());
        assert!(place("docs/boxes/quality/README.md").is_none());
        assert!(place("docs/trackers/ledgers/bugs/readme.md").is_none());
        assert!(place("docs/issues/2026-01-01-x.md").is_none());
        assert!(place("docs/boxes").is_none());
    }

    #[test]
    fn misplaced_files_under_docs_boxes_are_errors() {
        for path in ["docs/boxes/loose.md", "docs/boxes/quality/loose.md"] {
            assert_eq!(
                place(path),
                Some(Err(PlacementError::OutsideCollection(path.to_string()))),
                "{path}"
            );
        }
        // A folder name that is not a plain name is refused as written, never lowercased.
        for path in [
            "docs/boxes/Bad_Name/bugs/readme.md",
            "docs/boxes/quality/Bad_Name/readme.md",
            "docs/boxes/quality/Bad_Name/2026-01-01-x.md",
            "docs/boxes/.hidden/bugs/readme.md",
            "docs/boxes/quality/.hidden/readme.md",
            "docs/boxes/Quality/bugs/readme.md",
        ] {
            assert!(
                matches!(
                    place(path),
                    Some(Err(PlacementError::BadKey { ref rel_path, .. })) if rel_path == path
                ),
                "{path}: {:?}",
                place(path)
            );
        }
        assert!(matches!(
            place("docs/boxes/quality/bugs/data.json"),
            Some(Err(PlacementError::NotMarkdown(_)))
        ));
    }

    // mutation: the move map is placed, as a placement problem, or counts as no support path.
    #[test]
    fn the_move_map_is_placed_nowhere() {
        assert!(place(MOVES_FILE).is_none());
        assert!(is_box_support_path(MOVES_FILE));
        // Only that path: a file of the same name elsewhere is placed (and refused) as ever.
        assert!(matches!(
            place("docs/boxes/quality/moves.toml"),
            Some(Err(PlacementError::NotMarkdown(_)))
        ));
        assert!(place("docs/boxes/moves.toml.bak").is_some());
    }

    #[test]
    fn a_trailing_separator_is_not_a_box_file() {
        for path in [
            "docs/boxes/quality/bugs/2026-01-01-a.md/",
            r"docs\boxes\quality\bugs\2026-01-01-a.md\",
            "docs/boxes/quality/bugs/readme.md/",
        ] {
            assert_eq!(
                place(path),
                Some(Err(PlacementError::NotMarkdown(path.to_string()))),
                "{path}"
            );
        }
        // Outside the tree a path is still `None`, trailing separator or not.
        assert!(place("docs/issues/2026-01-01-x.md/").is_none());
    }

    #[test]
    fn nested_entries_place_in_their_parent_folder() {
        let e = p("docs/boxes/h/evals/cm/2026-01-01-x.md");
        assert_eq!(e.role, Role::Entry);
        assert_eq!(e.address.to_string(), "h/evals/cm");
        assert_eq!(e.collection_dir, "docs/boxes/h/evals/cm");
        let r = p("docs/boxes/h/evals/cm/readme.md");
        assert_eq!(r.role, Role::CollectionReadme);
        assert_eq!(r.address.to_string(), "h/evals/cm");
        let two = p("docs/boxes/quality/bugs/x.md");
        assert_eq!(two.address.to_string(), "quality/bugs");
        assert_eq!(two.collection_dir, "docs/boxes/quality/bugs");
        // A folder below a collection is a collection of its own, whatever its name.
        let sub = p("docs/boxes/quality/bugs/sub/x.md");
        assert_eq!(sub.address.to_string(), "quality/bugs/sub");
        assert_eq!(
            p("docs/boxes/quality/bugs/archive/2026-01-01-old.md").collection_dir,
            "docs/boxes/quality/bugs/archive"
        );
        assert_eq!(
            p("docs/boxes/quality/bugs/sub/readme.md").role,
            Role::CollectionReadme
        );
        // A folder name that is not a plain name is refused at any depth.
        assert!(matches!(
            place("docs/boxes/h/Bad_Name/cm/x.md"),
            Some(Err(PlacementError::BadKey { .. }))
        ));
    }

    // A collection folder named `files` or `scripts` is no collection: `files` at the first level
    // below a box is not a support folder (`support_split`), so `place` names it a placement
    // error, whatever sits below it, and no door creates what no verb can reach.
    // mutation: drop the reserved-segment check of `place`.
    #[test]
    fn a_collection_folder_named_files_is_a_placement_error() {
        for path in [
            "docs/boxes/b/files/readme.md",
            "docs/boxes/b/files/2026-01-01-x.md",
            "docs/boxes/b/files/c/readme.md",
        ] {
            let got = place(path);
            assert_eq!(
                got,
                Some(Err(PlacementError::ReservedSegment {
                    rel_path: path.to_string(),
                    segment: "files".to_string(),
                })),
                "{path}"
            );
        }
        // Below the first level, `files` starts a support folder of the collection above it.
        assert!(place("docs/boxes/b/g/files/d/readme.md").is_none());
        // A box named `files` is a box key, not a collection folder; a collection's own support
        // folders keep their place.
        assert_eq!(
            p("docs/boxes/files/c/readme.md").address.to_string(),
            "files/c"
        );
        assert!(entry_files_of("docs/boxes/b/c/files/k/readme.md").is_some());
        assert!(place("docs/boxes/b/c/files/k/readme.md").is_none());
        assert!(in_scripts_folder("docs/boxes/b/scripts/v.py"));
        assert!(place("docs/boxes/scripts/tests/readme.md").is_none());
        assert!(place("docs/boxes/b/scripts/c/readme.md").is_none());
    }

    #[test]
    fn support_folders_decide_at_their_first_segment() {
        let f = entry_files_of("docs/boxes/h/evals/cm/files/k/readme.md").unwrap();
        assert_eq!(f.collection_dir, "docs/boxes/h/evals/cm");
        assert!(!f.hidden);
        assert_eq!(f.entry_key.as_deref(), Some("k"));
        assert_eq!(f.rest, "readme.md");
        let h = entry_files_of("docs/boxes/h/evals/cm/.hidden/k/x.txt").unwrap();
        assert!(h.hidden);
        assert_eq!(h.collection_dir, "docs/boxes/h/evals/cm");
        assert!(!in_scripts_folder(
            "docs/boxes/h/evals/cm/files/k/scripts/x.py"
        ));
        let nested = entry_files_of("docs/boxes/h/evals/cm/files/k/scripts/x.py").unwrap();
        assert_eq!(nested.entry_key.as_deref(), Some("k"));
        assert_eq!(nested.rest, "scripts/x.py");
        assert!(in_scripts_folder("docs/boxes/h/evals/cm/scripts/v.py"));
        assert!(entry_files_of("docs/boxes/h/evals/cm/scripts/v.py").is_none());
        for path in [
            "docs/boxes/h/evals/cm/files/k/readme.md",
            "docs/boxes/h/evals/cm/files/k/scripts/x.py",
            "docs/boxes/h/evals/cm/scripts/v.py",
        ] {
            assert!(place(path).is_none(), "{path}");
        }
    }

    #[test]
    fn a_backslash_path_places_as_a_slash_path() {
        assert_eq!(
            place("docs\\boxes\\h\\evals\\cm\\x.md"),
            place("docs/boxes/h/evals/cm/x.md")
        );
        assert_eq!(
            entry_files_of("docs\\boxes\\h\\evals\\cm\\files\\k\\a.py"),
            entry_files_of("docs/boxes/h/evals/cm/files/k/a.py")
        );
    }

    #[test]
    fn place_skips_the_files_and_hidden_folders_of_a_collection() {
        for path in [
            "docs/boxes/quality/bugs/files/2026-11-24-x/a.pdf",
            "docs/boxes/quality/bugs/files/2026-11-24-x/notes.md",
            "docs/boxes/quality/bugs/.hidden/2026-11-24-x/scan.pdf",
            "docs/boxes/quality/bugs/.hidden/loose.txt",
        ] {
            assert!(place(path).is_none(), "{path}");
        }
        // A first-level folder named `files` is no collection: its readme is a placement error.
        assert!(matches!(
            place("docs/boxes/quality/files/readme.md"),
            Some(Err(PlacementError::ReservedSegment { .. }))
        ));
    }

    #[test]
    fn place_skips_the_scripts_folders_of_the_root_a_box_and_a_collection() {
        for p in [
            "docs/boxes/scripts/measure.py",
            "docs/boxes/scripts/tests/test_measure.py",
            "docs/boxes/eval/scripts/score.py",
            "docs/boxes/eval/scripts/README.md",
            "docs/boxes/eval/cases/scripts/check.py",
            "docs/boxes/eval/cases/scripts/readme.md",
            "docs/boxes/eval/cases/scripts/prompts/one.md",
        ] {
            assert!(in_scripts_folder(p), "{p}");
            assert_eq!(place(p), None, "{p}");
        }
        assert!(!in_scripts_folder("docs/boxes/eval/cases/2026-11-27-a.md"));
        assert!(!in_scripts_folder("docs/boxes/eval/scripts")); // the folder itself, no file
    }

    #[test]
    fn entry_files_of_names_the_collection_the_entry_and_the_state() {
        let f = entry_files_of("docs/boxes/quality/bugs/files/k/sub/a.py").unwrap();
        assert_eq!(f.collection_dir, "docs/boxes/quality/bugs");
        assert!(!f.hidden);
        assert_eq!(f.entry_key.as_deref(), Some("k"));
        assert_eq!(f.rest, "sub/a.py");
        let h = entry_files_of("docs/boxes/quality/bugs/.hidden/loose.txt").unwrap();
        assert!(h.hidden);
        assert_eq!(h.entry_key, None);
        assert_eq!(h.rest, "loose.txt");
        assert!(entry_files_of("docs/issues/x.md").is_none());
        assert!(entry_files_of("docs/boxes/quality/files/readme.md").is_none());
        // The old layout is not read.
        assert!(entry_files_of("docs/trackers/ledgers/bugs/files/k/a.py").is_none());
    }
}
