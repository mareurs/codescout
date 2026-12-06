//! `doc(action="get")` on a lifecycle collection readme: the collection's entry table.
//!
//! A row whose path `layout::place` calls a collection readme (`Role::CollectionReadme`) gets its
//! collection loaded by FOLDER (`load_collection_dir`, so an ended collection works) from the
//! session's checkout, and the response gains `table`, the markdown of every entry (archived ones
//! included, marked in the `Archived` column). The same rows, flat, are what `entry_filter`
//! filters. `get::call` decides when the branch runs: a call with no body selector
//! (`Args::body_selected` in `get`: `full`, `heading`, `headings` or a line range) gains `table`,
//! and an `entry_filter` is served from the rows with or without one.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::Value;

use super::{root_and_rel_path, unrooted_placement, LibrarianRecoverableError, ToolContext};
use crate::librarian::lifecycle::collection::{
    load_collection_dir, load_collection_lenient, CollectionLoadError,
};
use crate::librarian::lifecycle::layout::{place, Placement, Role};
use crate::librarian::lifecycle::schema::TABLE_COLUMNS;
use crate::librarian::lifecycle::table::{render_markdown, rows, EntryRow};

/// A collection readme's entries, as a table and as flat rows.
pub(super) struct ReadmeTable {
    /// `table::render_markdown` of every entry, archived ones included.
    pub table: String,
    /// The same entries in the same order, each a flat JSON object: the row's columns, and every
    /// field of the entry lifted to a top-level key (a column wins over a field of its name).
    pub rows: Vec<Value>,
    /// The collection folder's problems, each `<problem>; <remedy>`: an entry that does not parse
    /// is in neither `table` nor `rows`, and this is where the response says so.
    pub problems: Vec<String>,
}

/// The table of the collection whose readme is at `full`, the session's git root joined with the
/// document's index path (`get_derived::subject`). `Ok(None)` when `full` is not a collection
/// readme: `get` answers as it does for any document. Refused: a collection that does not load
/// (never a table; see [`load_refusal`]), and a readme no root of the session holds.
pub(super) fn readme_table(ctx: &ToolContext, full: &Path) -> Result<Option<ReadmeTable>> {
    let Some((root, rel_path)) = load_root_and_rel_path(ctx, full)? else {
        return Ok(None);
    };
    let placement = match place(&rel_path) {
        Some(Ok(p)) if p.role == Role::CollectionReadme => p,
        _ => return Ok(None),
    };
    let loaded = load_collection_dir(&root, &placement.collection_dir)
        .map_err(|e| load_refusal(&e, &placement, &root))?;
    let entries = rows(&loaded.tree, &loaded.address, true).ok_or_else(|| {
        anyhow::anyhow!(
            "load_collection_dir returned a tree without its collection {}",
            loaded.dir
        )
    })?;
    Ok(Some(ReadmeTable {
        table: render_markdown(&entries),
        rows: entries.iter().map(flat_row).collect::<Result<_>>()?,
        problems: loaded
            .tree
            .problems
            .iter()
            .map(|p| format!("{p}; fix the file named"))
            .collect(),
    }))
}

/// The refusal for a collection that does not load, as `<problem>; <remedy>`. A broken readme
/// names the call that reads what to fix (`full=true` with no `entry_filter`); any other load
/// error carries its own remedy. An entry file that cannot be read refuses the table on
/// purpose (a program that reads rows never gets a partial population without knowing); for a
/// live collection that the box verbs can read, the remedy names `box <collection> list`, which
/// reads the rest and names the file. The guard loads the bare collection name the remedy names,
/// as the verb does (`load_collection_lenient`), so a name that the verb refuses (two boxes hold
/// a collection of that name, or an unreadable readme or folder) gets the plain text.
/// `TreeProblem` texts carry no `; ` of their own.
fn load_refusal(e: &CollectionLoadError, placement: &Placement, root: &Path) -> anyhow::Error {
    let text = match e {
        CollectionLoadError::Broken(_) => {
            format!("{e}, reading the readme with full=true and no entry_filter")
        }
        CollectionLoadError::Unreadable(problem)
            if load_collection_lenient(root, placement.address.collection.as_str()).is_ok() =>
        {
            format!(
                "{problem}; `codescout box {} list` reads the rest of the collection and names \
                 the file, or fix the file so that it can be read, a regular file inside the \
                 repository",
                placement.address.collection
            )
        }
        other => other.to_string(),
    };
    LibrarianRecoverableError::new(text)
}

/// The root the collection of the document at `full` is loaded from, and the document's
/// repo-relative path. The roots are the session's checkout (`git_root`), a worktree session's
/// main checkout (`main_root`), then `managed_roots`, matched by `root_and_rel_path`. `get` passes
/// a path below `git_root`, which is first, so the root found is `git_root` or a nested checkout
/// below it; the later roots are reached only by a path outside `git_root`. A root found equal to
/// `main_root` is read from the session's checkout (`git_root`; P-R7, the `match` at the end), but
/// `get`, the only caller, passes the session's `git_root` joined with the index path, which
/// `git_root` holds first, so it does not reach that arm.
///
/// Why `get` does not hold the root and path itself: a document of the derived index can sit
/// below a nested checkout of the session's checkout. The index lists every `.md` blob of the
/// commit and skips no directory of the checkout (no `.worktrees/`, no nested repository; it drops
/// only `.md` files below a box's `scripts/`, `files/` and `.hidden/` folders,
/// `derived::scan::scan_commit`), so a tracked `.worktrees/x/docs/boxes/b/b/readme.md` is a
/// document with that `rel_path`, and when
/// `.worktrees/x` is a repository of its own (it holds a `.git`), `root_and_rel_path` narrows the
/// root to it and the table comes from that checkout's entries. That case is contrived: it arises
/// when a path is committed first and a `.git` is created there later, because git will not add a
/// file below an existing nested repository. With the session's root alone the path does not place
/// (`layout::place` reads `docs/boxes/` at its start) and the readme has no
/// table. A readme no root holds is refused; any other file no root holds is `Ok(None)`.
fn load_root_and_rel_path(ctx: &ToolContext, full: &Path) -> Result<Option<(PathBuf, String)>> {
    let cp = ctx.current_project.as_deref();
    let main_root = cp.and_then(|c| c.main_root.as_ref());
    let mut roots: Vec<PathBuf> = cp
        .map(|c| c.git_root.clone())
        .into_iter()
        .chain(main_root.cloned())
        .collect();
    roots.extend(super::managed_roots(ctx));
    let found = match root_and_rel_path(&roots, full) {
        Ok(found) => found,
        Err(refusal) => {
            let readme = matches!(
                unrooted_placement(full),
                Some(Ok(p)) if p.role == Role::CollectionReadme
            );
            return if readme { Err(refusal) } else { Ok(None) };
        }
    };
    Ok(found.map(|(root, rel_path)| match (cp, main_root) {
        (Some(c), Some(main)) if &root == main => (c.git_root.clone(), rel_path),
        _ => (root, rel_path),
    }))
}

/// `row` as one flat JSON object: its serialised columns without `fields`, and each field as a
/// top-level key unless a column has its name (only an undeclared stray key can: a schema refuses
/// a declared field named like a column).
fn flat_row(row: &EntryRow) -> Result<Value> {
    let Value::Object(mut flat) = serde_json::to_value(row)? else {
        anyhow::bail!("an entry row did not serialise as a JSON object");
    };
    flat.remove("fields");
    for (name, value) in &row.fields {
        if !TABLE_COLUMNS.contains(&name.as_str()) {
            flat.insert(name.clone(), value.clone());
        }
    }
    Ok(Value::Object(flat))
}
