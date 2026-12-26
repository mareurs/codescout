//! Load one collection from disk: its readme, its template and the entries in its folder.
//!
//! `scan::load_docs` reads the whole checkout through git; a tool that works on one collection
//! must not pay for that, nor fail on a file of another collection. `load_collection_dir` reads
//! the files of one folder through the read door, builds a [`LifecycleTree`] from those files
//! alone, and hands back the collection with that tree. [`resolve`] turns a target (an address
//! `<box>/<collection>` or a bare collection name) into the address of one collection.
//!
//! The folder is walked with `std::fs`, not git, so it works from any checkout root, a worktree
//! included. A subfolder that is a symbolic link is not entered; a file that is one is offered to
//! the door, which refuses a link that leaves the repository.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::address::{parse_target, Address, Target};
use super::box_folder::{collection_addresses, has_readme, is_dangling_entry, DANGLING_SYMLINK};
use super::layout::{place, Role};
use super::schema::{parse_schema, CollectionSchema, SchemaError, SCHEMA_KEYS};
use super::tree::{CollectionNode, DocInput, LifecycleTree, TreeProblem};
use super::write::entry_template;
use crate::librarian::identity::key::{components, folder_of, is_folder_index, Key};
use crate::librarian::read_door::{self, ReadError};
use crate::markdown::frontmatter::{self, Frontmatter};

/// An entry file of a collection that the lenient loaders could not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unread {
    /// Repo-relative path of the file, `/`-separated.
    pub rel_path: String,
    /// Why the read failed, as [`CollectionLoadError::Unreadable`] carries it after `<path>: `:
    /// on one line, with no checkout root and no `; ` in it.
    pub reason: String,
}

/// What a load does with a file it cannot read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Any unreadable file refuses the load.
    Strict,
    /// An unreadable entry file (as `place` classes it) is loaded with empty text and named in
    /// `LoadedCollection::unread`, and is in `node().unparsed`; an unreadable readme, any other
    /// unreadable file, or a folder that cannot be listed refuses the load.
    Lenient,
}

/// One collection and the tree built from its folder alone.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedCollection {
    /// Built from this one folder: its `collections` hold exactly this collection, and its
    /// `problems` are the folder's (an entry that does not parse, a second readme) and do not
    /// keep the collection from loading.
    pub tree: LifecycleTree,
    pub address: Address,
    /// Repo-relative folder of the collection, `/`-separated, no trailing slash.
    pub dir: String,
    /// The `## Entry template` section of the readme, when it has a non-empty one.
    pub template: Option<String>,
    /// The entry files that could not be read, in path order. Always empty from the strict
    /// loaders, which refuse the collection instead; the lenient loaders put each such file in
    /// the tree with empty text, in `node().unparsed`, and name it here. The loader drops the
    /// missing-fields problem that the empty text of an unread file would give; the problems that
    /// come from the file's name stay (an unread entry whose name is not a valid key still has
    /// its `Placement` problem).
    pub unread: Vec<Unread>,
    /// The entry files that are a symlink to nothing, in path order. Every loader leaves them out of
    /// the tree, as it does a file that is gone, and a write goes on beside them: a writer reads
    /// [`Self::unread`], an answer that lists entries names [`Self::not_read`].
    pub dangling: Vec<Unread>,
}

impl LoadedCollection {
    /// Every entry file whose text no reader has: the unread files, then the dangling ones.
    pub fn not_read(&self) -> Vec<&Unread> {
        self.unread.iter().chain(&self.dangling).collect()
    }

    /// The collection's node in [`Self::tree`]: live and archived entries both.
    pub fn node(&self) -> &CollectionNode {
        self.tree
            .collections
            .iter()
            .find(|c| c.dir == self.dir)
            .expect("a LoadedCollection is only built from a tree that holds its collection")
    }

    pub fn schema(&self) -> &CollectionSchema {
        &self.node().schema
    }
}

/// Why a collection could not be loaded. Each text is `<problem>; <remedy>`.
#[derive(Debug, thiserror::Error)]
pub enum CollectionLoadError {
    /// The target is neither an address `<box>/<collection>` nor a bare name: refused before
    /// anything is read.
    #[error("{0:?} names no collection; pass <box>/<collection> or a bare collection name, lowercase letters and digits with a single '-' between runs, such as `quality/bugs` or `bugs`")]
    BadKey(String),
    /// No collection folder with a readme answers to the target.
    #[error("no collection {0:?} has a readme under docs/boxes/<box>/; pass the address or the name of an existing collection, as `codescout box` lists them")]
    NotFound(String),
    /// A bare name that two or more boxes hold; `addresses` are sorted.
    #[error("{key:?} names {} collections ({}); pass the address of the one you mean", .addresses.len(), .addresses.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "))]
    Ambiguous {
        key: String,
        addresses: Vec<Address>,
    },
    /// The folder is not the folder of a collection readme, or holds none.
    #[error("{0:?} is not the folder of a collection readme; give a folder such as docs/boxes/<box>/<collection> that holds a readme.md")]
    NotACollectionDir(String),
    /// A file of the folder, or the folder, could not be read: `<path>: <reason>`.
    #[error(
        "{0}; fix the file or folder so that it can be read, a regular file inside the repository"
    )]
    Unreadable(String),
    /// The readme gave no collection: the `Display` of each `TreeProblem` of the folder.
    #[error("the collection cannot be loaded: {}; fix each problem named", .0.join(" | "))]
    Broken(Vec<String>),

    /// The repository still has the old tracker layout: nothing is read in both layouts.
    #[error("{}", super::layout::OLD_LAYOUT)]
    OldLayout,
}

impl CollectionLoadError {
    /// Whether the failure says that the collection is not there: no folder answers to the target,
    /// or the target is no key. Any other failure is a collection that exists and cannot be read.
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::NotFound(_) | Self::BadKey(_))
    }
}

/// The box whose collections are the default: a bare name that it holds goes to it, even when
/// another box holds the same name. It is the root box, where `codescout box add` files what no
/// other box takes.
pub const DEFAULT_BOX: &str = "runtime";

/// The address `target` names. An address `<box>/<path>` whose folder holds a readme names that
/// collection. Any other address is read as the end of an address: every collection whose box and
/// path end with the typed keys is a candidate (`evals/cm` names `harness/evals/cm`). A bare name
/// names the collections whose last key it is; when none has it, it is read once more as the
/// readme key `<box>-<path>` that `codescout box` prints and a citation uses, so the key opens
/// the collection it names; a collection name always wins over a key. More than one candidate is
/// `Ambiguous` and lists every address, unless exactly one of them is in [`DEFAULT_BOX`]: the
/// default wins.
pub fn resolve(root: &Path, target: &str) -> Result<Address, CollectionLoadError> {
    let mut found: Vec<Address> =
        match parse_target(target).map_err(|_| CollectionLoadError::BadKey(target.to_string()))? {
            Target::Address(address) => {
                if has_readme(&root.join(address.dir())) {
                    return Ok(address);
                }
                let typed: Vec<Key> = address.segments().into_iter().cloned().collect();
                collection_addresses(root)
                    .into_iter()
                    .filter(|a| a.ends_with(&typed))
                    .collect()
            }
            Target::Bare(name) => {
                let all = collection_addresses(root);
                let mut found: Vec<Address> = all
                    .iter()
                    .filter(|a| *a.collection.leaf() == name)
                    .cloned()
                    .collect();
                if found.is_empty() {
                    found = all.into_iter().filter(|a| a.readme_key() == name).collect();
                }
                found
            }
        };
    match found.len() {
        0 => Err(CollectionLoadError::NotFound(target.to_string())),
        1 => Ok(found.remove(0)),
        _ => {
            let mut default = found.iter().filter(|a| a.box_key.as_str() == DEFAULT_BOX);
            match (default.next(), default.next()) {
                (Some(only), None) => Ok(only.clone()),
                _ => Err(CollectionLoadError::Ambiguous {
                    key: target.to_string(),
                    addresses: found,
                }),
            }
        }
    }
}

/// Load the collection `target` names (see [`resolve`]): `docs/boxes/<box>/<collection>/`.
///
/// The target is checked before any file is touched. Any file that cannot be read refuses the
/// load: this is the loader for a writer, which must see every file. A reader that can work
/// without an unreadable entry file uses [`load_collection_lenient`].
pub fn load_collection(root: &Path, target: &str) -> Result<LoadedCollection, CollectionLoadError> {
    load_collection_in(root, target, Mode::Strict)
}

/// [`load_collection`] for a reader: an entry file that cannot be read does not refuse the
/// load. It is in the tree with empty text, in `node().unparsed`, and named, with the reason, in
/// `unread`. An unreadable readme, an unreadable file that `place` does not class as an entry
/// file, and a folder that cannot be listed still refuse the load.
pub fn load_collection_lenient(
    root: &Path,
    target: &str,
) -> Result<LoadedCollection, CollectionLoadError> {
    load_collection_in(root, target, Mode::Lenient)
}

fn load_collection_in(
    root: &Path,
    target: &str,
    mode: Mode,
) -> Result<LoadedCollection, CollectionLoadError> {
    // Before `resolve`, which would read the new layout and answer `NotFound` for a name that the
    // old layout holds.
    refuse_old_layout(root)?;
    let address = resolve(root, target)?;
    read_collection_dir(root, &address.dir(), mode)
}

/// The text of the readme of the collection `address`, read from that one file: no entry file is
/// opened. The first in name order, as the tree takes it when a folder holds two. `None` when the
/// folder holds no readme that can be read.
fn readme_text(root: &Path, address: &Address) -> Option<String> {
    let dir = root.join(address.dir());
    let name = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| is_folder_index(name))
        .min()?;
    read_door::for_project(root).text(&dir.join(name)).ok()
}

/// The schema the readme of the collection `address` declares, read from that one file: no entry
/// file is opened, so one that cannot be read changes nothing. `None` when the folder holds no
/// readme that can be read, or the readme gives no schema.
pub fn readme_schema(root: &Path, address: &Address) -> Option<CollectionSchema> {
    parse_schema(&frontmatter::parse(&readme_text(root, address)?).ok()?.0?).ok()
}

/// What keeps the readme of the collection `address` from giving a schema, one sentence each and
/// empty when it gives one (or holds none that can be read): the collection cannot be loaded while
/// any is left. Read from that one file, as [`readme_schema`] reads it.
pub fn readme_problems(root: &Path, address: &Address) -> Vec<String> {
    let Some(text) = readme_text(root, address) else {
        return Vec::new();
    };
    let Ok((Some(fm), _)) = frontmatter::parse(&text) else {
        return Vec::new();
    };
    match parse_schema(&fm) {
        Ok(_) => Vec::new(),
        Err(found) => found.iter().map(ToString::to_string).collect(),
    }
}

/// `OldLayout` while the checkout has `docs/trackers/<lifecycle>/<key>/` collections: nothing is
/// read in both layouts. `codescout box migrate` validates what it writes without these loaders,
/// which refuse on exactly the checkout it works on.
pub fn refuse_old_layout(root: &Path) -> Result<(), CollectionLoadError> {
    if super::layout::old_layout(root).is_empty() {
        Ok(())
    } else {
        Err(CollectionLoadError::OldLayout)
    }
}

/// Whether `target` names one collection: the test [`load_collection`] makes before it reads an
/// entry, without reading one. A target that does not parse, or that is ambiguous, names none.
pub fn is_live_collection(root: &Path, target: &str) -> bool {
    resolve(root, target).is_ok()
}

/// The text of a read error without the machine's paths, on one line with no `; ` in it (the
/// caller appends a remedy after one). The file's own `<root>/<rel_path>: ` prefix goes, and any
/// other path under a root loses its `<root>/`.
fn portable_reason(text: &str, roots: &[&Path], rel_path: &str) -> String {
    let mut text = text.to_string();
    for root in roots {
        let root = root.display();
        text = text.replace(&format!("{root}/{rel_path}: "), "");
        text = text.replace(&format!("{root}/"), "");
    }
    text.replace("; ", ", ")
}

/// Every file below `dir` (repo-relative) as a repo-relative `/` path, into `out`. A name that is
/// not UTF-8 cannot be a repo-relative path and is left out.
fn list_files(
    root: &Path,
    dir: &str,
    roots: &[&Path],
    out: &mut Vec<String>,
) -> Result<(), CollectionLoadError> {
    let unreadable = |e: std::io::Error| {
        CollectionLoadError::Unreadable(format!(
            "{dir}: {}",
            portable_reason(&e.to_string(), roots, dir)
        ))
    };
    for entry in std::fs::read_dir(root.join(dir)).map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let rel = format!("{dir}/{name}");
        let kind = entry.file_type().map_err(unreadable)?;
        if kind.is_dir() {
            list_files(root, &rel, roots, out)?;
        } else if kind.is_symlink() && std::fs::metadata(entry.path()).is_ok_and(|m| m.is_dir()) {
            // A linked folder is not entered: it may lead anywhere.
        } else {
            out.push(rel);
        }
    }
    Ok(())
}

/// What [`read_docs`] read below one folder; each list is in path order.
struct FolderDocs {
    docs: Vec<DocInput>,
    /// Empty in [`Mode::Strict`].
    unread: Vec<Unread>,
    /// The entry files that are a symlink to nothing, in both modes.
    dangling: Vec<Unread>,
}

/// Read every file below `dir` through the read door, as `scan::load_docs_with` does for a
/// checkout: a Markdown file gets its text, any other file gets none (`place` refuses it by
/// name), and a file gone between the listing and the read is skipped. Any other failed read is
/// an error, not a skip: a collection read without one of its files would be a wrong one.
///
/// In [`Mode::Lenient`] a Markdown file that `place` classes as an entry file of the collection
/// `dir` itself (not of one nested below it), and that is not a
/// folder index (`is_folder_index`: a readme, a nested one included), and that cannot be read is
/// not an error: it gets empty text and is named in [`FolderDocs::unread`].
fn read_docs(root: &Path, dir: &str, mode: Mode) -> Result<FolderDocs, CollectionLoadError> {
    let canonical_root = root.canonicalize().ok();
    let roots: Vec<&Path> = std::iter::once(root)
        .chain(canonical_root.as_deref())
        .collect();
    let mut paths = Vec::new();
    list_files(root, dir, &roots, &mut paths)?;
    paths.sort();
    let door = read_door::for_project(root);
    let mut docs = Vec::with_capacity(paths.len());
    let mut unread = Vec::new();
    let mut dangling = Vec::new();
    // An entry of this collection only: a file of a collection nested below it is that
    // collection's, and refuses this load when it cannot be read.
    let is_entry_file = |rel_path: &str| {
        !is_folder_index(rel_path)
            && matches!(place(rel_path), Some(Ok(p))
                if p.role == Role::Entry && p.collection_dir == dir)
    };
    for rel_path in paths {
        if !rel_path.to_ascii_lowercase().ends_with(".md") {
            docs.push(DocInput {
                rel_path,
                text: String::new(),
            });
            continue;
        }
        match door.text(&root.join(&rel_path)) {
            Ok(text) => docs.push(DocInput { rel_path, text }),
            Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                if is_entry_file(&rel_path) && is_dangling_entry(&root.join(&rel_path)) {
                    dangling.push(Unread {
                        rel_path,
                        reason: DANGLING_SYMLINK.to_string(),
                    });
                }
            }
            Err(e) => {
                let reason = portable_reason(&e.to_string(), &roots, &rel_path);
                if mode == Mode::Lenient && is_entry_file(&rel_path) {
                    docs.push(DocInput {
                        rel_path: rel_path.clone(),
                        text: String::new(),
                    });
                    unread.push(Unread { rel_path, reason });
                } else {
                    return Err(CollectionLoadError::Unreadable(format!(
                        "{rel_path}: {reason}"
                    )));
                }
            }
        }
    }
    Ok(FolderDocs {
        docs,
        unread,
        dangling,
    })
}

/// Load the collection whose folder is `dir` (repo-relative; `\` is read as `/`, a trailing
/// separator is dropped): `docs/boxes/<box>/<collection>`, as `layout::place` reads it.
///
/// Only the files below `dir` are read. A problem with an entry, or a second readme, is in
/// `tree.problems` and does not fail the load; a readme that gives no collection is `Broken`.
/// Any file that cannot be read refuses the load, as for [`load_collection`]; a reader uses
/// [`load_collection_dir_lenient`].
pub fn load_collection_dir(
    root: &Path,
    dir: &str,
) -> Result<LoadedCollection, CollectionLoadError> {
    load_collection_dir_in(root, dir, Mode::Strict)
}

/// [`load_collection_dir`] for a reader, with the leniency of [`load_collection_lenient`].
pub fn load_collection_dir_lenient(
    root: &Path,
    dir: &str,
) -> Result<LoadedCollection, CollectionLoadError> {
    load_collection_dir_in(root, dir, Mode::Lenient)
}

/// [`read_collection_dir`] behind the old-layout gate: the entry of the loaders that name a folder.
/// The loaders that resolve a name check the gate before `resolve` and call [`read_collection_dir`]
/// themselves, so one load scans for the old layout once.
fn load_collection_dir_in(
    root: &Path,
    dir: &str,
    mode: Mode,
) -> Result<LoadedCollection, CollectionLoadError> {
    refuse_old_layout(root)?;
    read_collection_dir(root, dir, mode)
}

fn read_collection_dir(
    root: &Path,
    dir: &str,
    mode: Mode,
) -> Result<LoadedCollection, CollectionLoadError> {
    let not_a_collection = || CollectionLoadError::NotACollectionDir(dir.to_string());
    let probe = format!("{}/readme.md", components(dir).join("/"));
    let placement = match place(&probe) {
        Some(Ok(p)) if p.role == Role::CollectionReadme => p,
        _ => return Err(not_a_collection()),
    };
    let dir = placement.collection_dir.clone();
    if !has_readme(&root.join(&dir)) {
        return Err(not_a_collection());
    }
    let FolderDocs {
        docs,
        unread,
        dangling,
    } = read_docs(root, &dir, mode)?;
    // The readme is the first in path order, as `LifecycleTree::build` reads it.
    let template = docs
        .iter()
        .filter(|d| is_folder_index(&d.rel_path) && folder_of(&d.rel_path) == dir)
        .min_by(|a, b| a.rel_path.cmp(&b.rel_path))
        .and_then(|readme| frontmatter::parse(&readme.text).ok())
        .and_then(|(_, body)| entry_template(body));
    let mut tree = LifecycleTree::build(docs);
    // The tree of one folder holds no box readme: its box problems are not the collection's.
    tree.problems.retain(|p| {
        !matches!(
            p,
            TreeProblem::BoxReadme { .. } | TreeProblem::EmptyBox { .. }
        )
    });
    if mode == Mode::Lenient {
        // The empty text of an unread file reads as an entry with no fields, so the tree files an
        // `Entry` problem of missing fields for it: an artifact of the empty text, dropped here.
        // The file is named, with the real reason, in `unread`.
        tree.problems.retain(|p| {
            !matches!(p, TreeProblem::Entry { rel_path, .. }
                if unread.iter().any(|u| &u.rel_path == rel_path))
        });
    }
    if !tree.collections.iter().any(|c| c.dir == dir) {
        let mut problems: Vec<String> = tree.problems.iter().map(ToString::to_string).collect();
        if problems.is_empty() {
            problems.push(format!("{dir}: the readme gives no collection"));
        }
        return Err(CollectionLoadError::Broken(problems));
    }
    Ok(LoadedCollection {
        tree,
        address: placement.address,
        dir,
        template,
        unread,
        dangling,
    })
}
/// The `kind` a collection readme carries.
const README_KIND: &str = "collection";

/// Render the text of a collection readme: a frontmatter block holding `kind: collection`, the
/// `title` and the schema keys of `extra`, then `body`. It carries no `id:`.
///
/// `extra` may hold only the keys of [`SCHEMA_KEYS`]; any other key (an `id`, a `kind` and a
/// misspelt key alike) is `Malformed` with the key in `detail`, because `frontmatter::write`
/// would drop a reserved key without a word. The rendered text is read back with
/// [`parse_schema`], so a text that returns `Ok` is a readme whose schema parses; every problem
/// found is returned, the unknown keys first.
pub fn collection_readme(
    title: &str,
    extra: &BTreeMap<String, Value>,
    body: &str,
) -> Result<String, Vec<SchemaError>> {
    // `Malformed.key` is a `&'static str`: an unknown key is dynamic, so the error is filed
    // under the `extra` map and carries the key in `detail`.
    let mut errs: Vec<SchemaError> = extra
        .keys()
        .filter(|k| !SCHEMA_KEYS.contains(&k.as_str()))
        .map(|k| SchemaError::Malformed {
            key: "extra",
            detail: format!(
                "unknown key {k:?}; a collection readme takes only {}",
                SCHEMA_KEYS.join(", ")
            ),
        })
        .collect();
    let fm = Frontmatter {
        kind: Some(README_KIND.to_string()),
        title: Some(title.trim().to_string()),
        extra: extra
            .iter()
            .filter(|(k, _)| SCHEMA_KEYS.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        ..Frontmatter::default()
    };
    let body = if body.trim().is_empty() {
        String::new()
    } else {
        frontmatter::render_body(body)
    };
    let text = frontmatter::write(&fm, &body);
    match frontmatter::parse(&text) {
        Ok((Some(reread), _)) => {
            if let Err(found) = parse_schema(&reread) {
                errs.extend(found);
            }
        }
        Ok((None, _)) => errs.push(SchemaError::Malformed {
            key: "extra",
            detail: "the rendered readme has no frontmatter; pass schema values that render as YAML"
                .to_string(),
        }),
        Err(e) => errs.push(SchemaError::Malformed {
            key: "extra",
            detail: format!(
                "the rendered readme does not read back ({e}); pass schema values that render as YAML"
            ),
        }),
    }
    if errs.is_empty() {
        Ok(text)
    } else {
        Err(errs)
    }
}

#[cfg(test)]
mod tests;
