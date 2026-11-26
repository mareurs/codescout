//! A document key where `doc` takes a document id.
//!
//! `id`, `src_id` and `dst_id`, where the action reads them ([`key_fields`]), take a 16-hex id, a
//! bare key (`conventions`) or a key in the citation grammar (`[[conventions]]`); so does
//! `artifact_id`, the internal spelling of `id` for `event_list` and `state_at` ([`id_aliases`]).
//! [`resolve_doc_refs`] turns the second and third into the id before any verb runs, so a verb
//! only ever sees an id and a hex id is read exactly as it was. The key is resolved in the
//! repository of the session's current project, from the old catalog's rows
//! (`cite_text::document_id_of`), for every action and every context but two: when the call reads
//! the checkout's derived index ([`derived_checkout`](super::derived_checkout) is `Some`), the
//! derived-read actions' `id` ([`DERIVED_READ_ACTIONS`]) is left as given and the action resolves
//! it itself (E4a-R14, E4b2-R3); and the key fields of the write actions
//! ([`DERIVED_WRITE_ACTIONS`]) are always left as given, for the verb to resolve over the index.
//!
//! [`resolve_for_read`] resolves a key field over a checkout's derived index instead, and
//! [`old_id_for`] gives the id by which the old catalog's facts about a derived document are read
//! (E4a-R8). Both share [`classify`], the validation half of the old resolver.

use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::artifact;
use crate::librarian::catalog::cite_text::{
    another_repository_refusal, chosen_rows_under, document_id_of, document_id_of_with_remedy,
    outside_key_space_refusal, KeyUse,
};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::build::NAME_COMMITTED;
use crate::librarian::derived::diff::{scope_of, Scope};
use crate::librarian::derived::query;
use crate::librarian::derived::reader::Fresh;
use crate::librarian::identity::grammar::{parse_target, Reference};
use crate::librarian::identity::key::Key;
use crate::librarian::identity::repo_name::{is_hex16, RepoName};
use crate::librarian::ids::artifact_id_from_abs;
use anyhow::Result;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The actions that read the checkout's derived index when the call does (E4a-R14, E4b2-R3): their
/// `id` is left as given by [`resolve_doc_refs`] and resolved over the index by the action (`get`
/// in `get_derived::subject`, the others through `derived_read::with_subject`).
///
/// An action joins this list in the commit that makes its tool call `with_subject`, not before: an
/// action listed whose tool does not yet read the derived index would receive an unresolved key for
/// a document the old catalog holds.
const DERIVED_READ_ACTIONS: [&str; 4] = ["get", "event_list", "graph", "state_at"];

/// The actions whose verb resolves its own key fields ([`key_fields`]) over the checkout's derived
/// index (E6a-R2): [`resolve_doc_refs`] leaves them as given, in every context
/// (`write_target::resolve_for_write`, `resolve_many`). A write action joins this list in the
/// commit that gives its verb the derived write guard, not before: a listed action whose verb has
/// none would receive an unresolved key.
pub(crate) const DERIVED_WRITE_ACTIONS: [&str; 7] = [
    "update",
    "delete",
    "append_entry",
    "event_create",
    "link",
    "augment",
    "update_entry",
];

/// The top-level `doc` arguments of `action` that name a document and so take a key: `id` for
/// the actions the schema's `id` description lists, `src_id` and `dst_id` for `link`, and none for
/// any other action. A field an action does not read is passed on as it came, so a stray one
/// changes nothing about the call (`create` and `find` drop an undeclared key).
pub(crate) fn key_fields(action: &str) -> &'static [&'static str] {
    match action {
        "get" | "update" | "move" | "delete" | "graph" | "state_at" | "append_entry"
        | "update_entry" | "rekey_prefix" | "event_create" | "event_list" | "gather"
        | "augment" => &["id"],
        "link" => &["src_id", "dst_id"],
        _ => &[],
    }
}

/// Replace each key in the fields `args["action"]` reads ([`key_fields`]) by the id of the
/// document it names; with no `action` string no field is read.
///
/// A field is read only when it is a non-empty string; a missing field, a value of another type
/// and `""` are left for the verb's own error. Outer ASCII whitespace is trimmed, and a 16-hex id
/// comes back trimmed with the catalog not read. Otherwise one `[[` ... `]]` pair is removed if
/// there is one and the rest is read as a citation target:
///
/// - a document key resolves in the session's repository: for a plain session in its git root,
///   for a linked-worktree session in the main checkout overlaid by the worktree (so the id is the
///   one `find` lists there, see `document_id_of`);
/// - an entry (`[[key:TOKEN]]`), anything the grammar does not read, and a key with no active
///   project to resolve it in are refused, each with the correction.
///
/// A refusal is a [`LibrarianRecoverableError`] that names the field and does not start with
/// "cite refused:". `args` is changed only when every field resolves.
///
/// When the call reads the checkout's derived index ([`derived_checkout`](super::derived_checkout)
/// is `Some`), the `id` of a derived-read action ([`DERIVED_READ_ACTIONS`]) is left as given: the
/// action resolves it over the index (E4a-R14, E4b2-R3). The key fields of a derived-write action
/// ([`DERIVED_WRITE_ACTIONS`]) are left as given in every context, with `event_create`'s nested
/// document fields (E6a-R2, E6b-R26).
///
/// The catalog lock is held only inside the resolver and released before this returns: the verbs
/// lock the catalog themselves and the mutex is not reentrant.
pub(crate) fn resolve_doc_refs(ctx: &ToolContext, args: &mut Value) -> Result<()> {
    let Some(fields) = args.as_object_mut() else {
        return Ok(());
    };
    let action = fields
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut resolved: Vec<(&str, String)> = Vec::new();
    for &field in key_fields(&action).iter().chain(id_aliases(&action)) {
        let Some(text) = fields.get(field).and_then(Value::as_str) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        // E4a-R14, E4b2-R3: with the derived read active, a derived-read action resolves its own
        // `id` (`get::call`; the others through `derived_read::with_subject`), and so its alias.
        if (field == "id" || id_aliases(&action).contains(&field))
            && DERIVED_READ_ACTIONS.contains(&action.as_str())
            && super::derived_checkout(ctx)?.is_some()
        {
            continue;
        }
        // E6a-R2, E6b-R26: a derived-write action resolves its own key fields over the index
        // (`write_target::resolve_for_write`, `resolve_many`; `link`'s `src_id` and `dst_id` too),
        // and refuses a hex id the index does not hold (R2). On a checkout that has not opted in
        // the verb refuses first (`derived_checkout_for_write`), so no key is resolved here.
        if key_fields(&action).contains(&field) && DERIVED_WRITE_ACTIONS.contains(&action.as_str())
        {
            continue;
        }
        resolved.push((field, resolve_one(ctx, field, text, key_use_of(&action))?));
    }
    // The document fields nested in `event_create`'s `event` are left as typed: the verb resolves
    // them over the index with its `id` (E6b-R26).
    for (field, id) in resolved {
        fields.insert(field.to_string(), Value::String(id));
    }
    Ok(())
}

/// The internal spellings of `id` that `action` reads as the document it names, beside
/// [`key_fields`]: `artifact_id` for `event_list` and `state_at` (the door copies `id` into it,
/// `state_at::Args` takes `id` as its alias, and `timeline` and `state_at` read it). The schema does
/// not advertise it, but a key there takes the rule `id` has: with the old catalog serving the call,
/// a key left as given was read as a raw id, so `event_list` answered an empty page and `state_at`
/// "artifact not found" (bug `2026-11-22-event-list-with-a-document-key-in-artifact-id-answers-count`).
fn id_aliases(action: &str) -> &'static [&'static str] {
    match action {
        "event_list" | "state_at" => &["artifact_id"],
        _ => &[],
    }
}

/// Whether `action` reads the document its key names or writes it. The actions of [`key_fields`]
/// that read are `get`, `graph`, `state_at`, `event_list` and `gather`; every other one writes or
/// previews a write (`delete`, `rekey_prefix`), and `document_id_of` refuses it a row whose file
/// is gone (bug 9cc05c1207754967).
fn key_use_of(action: &str) -> KeyUse {
    match action {
        "get" | "graph" | "state_at" | "event_list" | "gather" => KeyUse::Read,
        _ => KeyUse::Write,
    }
}

/// The id `text` names, for the argument `field`, read from the old catalog: [`classify`], then
/// the session's view of the repository (`document_id_of`), for a read or a write (`key_use`). On a
/// checkout whose old-catalog rows are not kept (`row_upkeep::old_rows_maintained`), a refusal that
/// a new row can clear names the remedy of a checkout that keeps no rows
/// (`old_row::ROWS_STOPPED_REMEDY`, E6b-R25).
pub(crate) fn resolve_one(
    ctx: &ToolContext,
    field: &str,
    text: &str,
    key_use: KeyUse,
) -> Result<String> {
    let reference = match classify(field, text)? {
        Input::Hex(id) => return Ok(id),
        Input::Document(reference) => reference,
    };
    let Some(project) = ctx.current_project.as_deref() else {
        let trimmed = trimmed(text);
        return Err(refused(format!(
            "`{field}` is {trimmed:?}, a document key, but there is no active project, so there \
             is no repository to resolve it in. Pass the 16-hex id, or activate the project; \
             from the CLI, run inside the project, or pass --project <root>."
        )));
    };
    // The lock is taken for the resolver alone: the block ends before anything else runs.
    let resolve = |remedy: Option<&str>| {
        let cat = ctx.catalog.lock();
        let (main_root, worktree_root) = match project.main_root.as_deref() {
            None => (project.git_root.as_path(), None),
            Some(main_root) => (main_root, Some(project.git_root.as_path())),
        };
        match remedy {
            None => document_id_of(&cat.conn, main_root, worktree_root, &reference, key_use),
            Some(remedy) => document_id_of_with_remedy(
                &cat.conn,
                main_root,
                worktree_root,
                &reference,
                key_use,
                remedy,
            ),
        }
    };
    let resolved = match resolve(None) {
        // E6b-R25: on a checkout whose rows are not kept, a reindex makes no row (it skips its old
        // phase there, `ROWS_NOT_MAINTAINED`), so a refusal a new row can clear names the step that
        // needs none. The upkeep rule (it opens git) is asked on a refusal only, with no catalog
        // lock held, never on a resolution that succeeds (M-7).
        Err(_) if !super::row_upkeep::old_rows_maintained(ctx, &project.git_root) => {
            resolve(Some(super::old_row::ROWS_STOPPED_REMEDY))
        }
        other => other,
    };
    resolved.map_err(|e| name_the_field(field, e))
}

/// What the text of a key field names, once its form is checked ([`classify`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Input {
    /// A 16-hex id, trimmed.
    Hex(String),
    /// A whole document: always a [`Reference::File`], `[[key]]` or `[[repo/key]]`.
    Document(Reference),
}

/// The validation half of resolving `text` for the argument `field`; it reads neither the
/// context nor a catalog. Outer ASCII whitespace is trimmed; a 16-hex id is [`Input::Hex`];
/// otherwise one `[[` ... `]]` pair is removed if there is one and the rest is read as a
/// citation target. A bracketed or uppercase hex id, an entry (`[[key:TOKEN]]`, qualified or
/// not), a path and anything else the grammar does not read as a whole document are refused,
/// each with the correction, as a [`LibrarianRecoverableError`] that names the field.
pub(crate) fn classify(field: &str, text: &str) -> Result<Input> {
    let trimmed = trimmed(text);
    if is_hex16(trimmed) {
        return Ok(Input::Hex(trimmed.to_string()));
    }
    let inner = trimmed
        .strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
        .unwrap_or(trimmed);
    let lowercase = inner.trim().to_ascii_lowercase();
    if is_hex16(&lowercase) {
        return Err(refused(format!(
            "`{field}` is {trimmed:?}, a 16-hex id; pass it bare and lowercase: \
             {field}=\"{lowercase}\"."
        )));
    }
    let reference = parse_target(inner);
    match &reference {
        Reference::File { .. } => Ok(Input::Document(reference)),
        Reference::Entry {
            repo: Some(repo),
            key,
            token,
        } => {
            let document = qualified(Some(repo), key);
            Err(refused(format!(
                "`{field}` is {trimmed:?}, which names entry `{token}` of `[[{document}]]`, not a \
                 document. A document of another repository cannot be addressed here: across \
                 repositories a citation is report-only. For a document of this repository, \
                 pass its key: {field}=\"[[{key}]]\", and for doc(action=\"update_entry\") the \
                 entry in entry_id=\"{token}\"."
            )))
        }
        Reference::Entry {
            repo: None,
            key,
            token,
        } => Err(refused(format!(
            "`{field}` is {trimmed:?}, which names entry `{token}` of `[[{key}]]`, not a \
             document. Pass {field}=\"[[{key}]]\" for the document, and for \
             doc(action=\"update_entry\") pass the entry in entry_id=\"{token}\"."
        ))),
        Reference::Bare { .. } | Reference::Malformed { .. } => {
            let did_you_mean = match Key::parse(&lowercase) {
                Ok(key) if lowercase != inner.trim() => {
                    format!(" A key is lowercase: did you mean `{key}`?")
                }
                _ => String::new(),
            };
            Err(refused(format!(
                "`{field}` is {trimmed:?}, which is neither a document key nor a 16-hex id. Paths \
                 are not accepted: doc(action=\"find\", rel_path=\"...\") returns the key of the \
                 document at a path, and its id where a key cannot name it.{did_you_mean}"
            )))
        }
    }
}

/// `text` without its outer ASCII whitespace.
fn trimmed(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_ascii_whitespace())
}

/// A document of this checkout's derived index that a read names ([`resolve_for_read`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadTarget {
    /// The document's repository-relative path, as the derived index holds it.
    pub rel_path: String,
    /// The id the old catalog's facts about the document are read by (E4a-R8, [`old_id_for`]).
    pub old_id: String,
    /// The input was a 16-hex id, not a key.
    pub hex_input: bool,
}

/// Where a read that a key field names is served from ([`resolve_for_read`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadResolution {
    /// A document of this checkout's derived index.
    Checkout(ReadTarget),
    /// A 16-hex id whose old-catalog row lies outside this checkout: in another repository, or
    /// in another worktree of this one. The caller serves this call from the old catalog with
    /// `id`, as for a context that does not read the derived index (E4a-R18), so an id from
    /// `scope=umbrella|all` stays valid.
    OldCatalog { id: String },
}

/// Resolve the text of the key field `field` for a read over `fresh`, the derived index of
/// `project`'s checkout ([`derived_checkout`](super::derived_checkout) is `Some(project)`).
///
/// [`classify`] first, with its refusals. Then:
///
/// - a key reads the index's documents with that key: one resolves; several are refused naming
///   each path; none is refused with E3's outside-key-space text when the key space keeps a file
///   with that key out of the index, else as unknown to this checkout. `[[repo/key]]` is
///   accepted only when `repo` is the name the commit gives the repository (`name_source`
///   committed), with E3's refusal otherwise;
/// - a 16-hex id with an old-catalog row reads the row's path relative to the git root, or to
///   the main checkout in a linked-worktree session: a path the index holds resolves; a path the
///   index keeps in `skipped` (a file of the checkout with no document: outside the key space, a
///   symlink, not UTF-8) and a row outside both roots are [`ReadResolution::OldCatalog`], so a
///   hex id keeps working (E4a-R18); any other path is refused as not in this checkout's
///   derived index;
/// - a 16-hex id with no old-catalog row is matched against the old id of every document of the
///   index (an id copied from a derived `find`); with no match it is refused with the same text.
///
/// The old id of a resolved document is [`old_id_for`]'s, read once per call. Every refusal is
/// a [`LibrarianRecoverableError`] led by `field` that names no absolute path and never names
/// `reindex` (E4a-R10). Takes the catalog lock only inside each old-catalog read; it does not
/// refresh `fresh`.
pub(crate) fn resolve_for_read(
    ctx: &ToolContext,
    project: &CurrentProject,
    fresh: &Fresh,
    field: &str,
    text: &str,
) -> Result<ReadResolution> {
    let resolution = match classify(field, text)? {
        Input::Document(reference) => read_by_reference(ctx, project, fresh, &reference),
        Input::Hex(id) => read_by_hex(ctx, project, fresh, id),
    };
    resolution.map_err(|e| name_the_field(field, e))
}

/// [`resolve_for_read`] for a whole-document reference.
fn read_by_reference(
    ctx: &ToolContext,
    project: &CurrentProject,
    fresh: &Fresh,
    reference: &Reference,
) -> Result<ReadResolution> {
    let Reference::File { repo, key } = reference else {
        return Err(anyhow::anyhow!(
            "internal: classify passes only a whole-document reference"
        ));
    };
    if let Some(qualifier) = repo {
        let (name, source) = query::checkout_name(&fresh.conn)?;
        if source != NAME_COMMITTED || name != qualifier.as_str() {
            return Err(another_repository_refusal(qualifier, key));
        }
    }
    let paths = query::documents_with_key(&fresh.conn, key.as_str())?;
    match paths.as_slice() {
        [rel_path] => Ok(ReadResolution::Checkout(ReadTarget {
            old_id: old_id_for(ctx, project, rel_path)?,
            rel_path: rel_path.clone(),
            hex_input: false,
        })),
        [] if !query::skipped_with_key(&fresh.conn, key.as_str())?.is_empty() => {
            Err(outside_key_space_refusal(key))
        }
        [] => Err(refused(format!(
            "no committed or working-tree document of this checkout has the key `{key}`; \
             doc(action=\"find\") lists the keys"
        ))),
        several => {
            let named: Vec<String> = several.iter().map(|path| format!("`{path}`")).collect();
            Err(refused(format!(
                "the key `{key}` does not name one document in this checkout: {} share it; \
                 rename one of them",
                named.join(", ")
            )))
        }
    }
}

/// What a refused hex id is told to do instead, after the refusal says what it is not. An id that
/// names no file of this checkout: a document of this checkout is named by its key, and another
/// checkout's document is called in that checkout.
pub(crate) const HEX_NOT_HELD_WHERE_INSTEAD: &str = "name a document of this checkout by its key \
     (`doc(find)` lists them), or repeat the call with `workspace=<the checkout that holds it>`";

/// The same for an id whose old-catalog row names a path that the derived index holds no document
/// for and does not skip, and that no other checkout is known to hold: the file may be deleted,
/// git-ignored or behind a link out of the repository, and the one step that is true for each is to
/// name a document of the index.
pub(crate) const HEX_FILE_NOT_INDEXED_WHERE_INSTEAD: &str = "the file at its path may be deleted, \
     git-ignored or behind a link out of the repository, so name a document of this checkout by \
     its key (`doc(find)` lists them)";

/// The refusal of a hex id the derived index holds no document for, as [`resolve_for_read`] gives
/// it, for a test that pins another module's text: `id` and the where-instead `instead`.
#[cfg(test)]
pub(crate) fn hex_not_in_index_refusal(id: &str, instead: &str) -> String {
    format!("`id`: the document with id `{id}` is not in this checkout's derived index: {instead}")
}

/// [`resolve_for_read`] for a 16-hex id.
fn read_by_hex(
    ctx: &ToolContext,
    project: &CurrentProject,
    fresh: &Fresh,
    id: String,
) -> Result<ReadResolution> {
    let not_held = |id: &str, instead: &str| {
        refused(format!(
            "the document with id `{id}` is not in this checkout's derived index: {instead}"
        ))
    };
    let stored = {
        let cat = ctx.catalog.lock();
        artifact::get(&cat, &id)?.map(|row| row.abs_path)
    };
    let Some(abs_path) = stored else {
        // In a linked-worktree session a document with no row is also named by the hash of its
        // session path, the id `ensure_old_row` inserts for it (R19) and a rowless `create`
        // answers (T12-I1).
        let old_ids = old_ids(ctx, project)?;
        for document in query::documents(&fresh.conn)? {
            let session_id = project
                .main_root
                .is_some()
                .then(|| artifact_id_from_abs(&project.git_root.join(&document.rel_path)));
            if old_ids.id_for(&document.rel_path) == id || session_id.as_deref() == Some(&id) {
                return Ok(ReadResolution::Checkout(ReadTarget {
                    rel_path: document.rel_path,
                    old_id: id,
                    hex_input: true,
                }));
            }
        }
        return Err(not_held(&id, HEX_NOT_HELD_WHERE_INSTEAD));
    };
    // The row's path under this checkout, or, in a linked-worktree session, under the main
    // checkout (`in_main`): the remedy of a refusal differs between the two.
    let inside = abs_path.to_str().and_then(|abs_path| {
        std::iter::once((project.git_root.as_path(), false))
            .chain(project.main_root.as_deref().map(|main| (main, true)))
            .find_map(|(root, in_main)| match scope_of(root, abs_path) {
                Scope::Inside(rel) => Some((rel, in_main)),
                Scope::OtherRoot | Scope::Worktree => None,
            })
    });
    let Some((rel_path, in_main)) = inside else {
        return Ok(ReadResolution::OldCatalog { id });
    };
    if query::document_at(&fresh.conn, &rel_path)?.is_none() {
        // A file of this checkout the index keeps no document for (outside the key space, a
        // symlink, not UTF-8) is still the old catalog's to serve: it is in the checkout.
        if query::is_skipped(&fresh.conn, &rel_path)? {
            return Ok(ReadResolution::OldCatalog { id });
        }
        // A file of the main checkout that this worktree has no document for may be held there, and
        // the call can be made there; a path of this checkout the index neither holds nor skips, or
        // a main path with no file, has no such remedy.
        let main_has_the_file = in_main
            && project.main_root.as_deref().is_some_and(|main| {
                std::fs::symlink_metadata(main.join(&rel_path))
                    .is_ok_and(|meta| meta.file_type().is_file())
            });
        let instead = if main_has_the_file {
            HEX_NOT_HELD_WHERE_INSTEAD
        } else {
            HEX_FILE_NOT_INDEXED_WHERE_INSTEAD
        };
        return Err(not_held(&id, instead));
    }
    Ok(ReadResolution::Checkout(ReadTarget {
        old_id: old_id_for(ctx, project, &rel_path)?,
        rel_path,
        hex_input: true,
    }))
}

/// The old ids of a session's documents, from one read of the old catalog (E4a-R8):
/// [`OldIds::id_for`] gives each.
pub(crate) struct OldIds {
    /// The main checkout of a linked-worktree session, else the git root.
    root: PathBuf,
    /// The worktree's own rows of a linked-worktree session, path to id (as E3 chooses one per
    /// path); empty for a plain session.
    worktree: BTreeMap<String, String>,
}

impl OldIds {
    /// The old ids of the documents of the checkout at `root`, read without a worktree map: each is
    /// `artifact_id_from_abs(<root>/<rel_path>)`. For a member checkout of a wider scope
    /// (E4b2-R9), whose rows the session's own worktree map does not describe.
    pub(crate) fn for_root(root: &Path) -> OldIds {
        OldIds {
            root: root.to_path_buf(),
            worktree: BTreeMap::new(),
        }
    }

    /// The old id of the document at `rel_path`: the worktree's row where the old catalog holds
    /// one, else the id of `<root>/<rel_path>`, whatever row the old catalog holds there.
    pub(crate) fn id_for(&self, rel_path: &str) -> String {
        match self.worktree.get(rel_path) {
            Some(id) => id.clone(),
            None => artifact_id_from_abs(&self.root.join(rel_path)),
        }
    }
}

/// [`OldIds`] for `project`'s session: in a linked-worktree session one read of the rows under
/// the worktree (`chosen_rows_under`, as `document_id_of` reads them), no read otherwise. The
/// batched form of [`old_id_for`], for a caller that needs the old id of many documents.
pub(crate) fn old_ids(ctx: &ToolContext, project: &CurrentProject) -> Result<OldIds> {
    let worktree = match project.main_root.as_deref() {
        None => BTreeMap::new(),
        Some(_) => {
            let cat = ctx.catalog.lock();
            chosen_rows_under(&cat.conn, &project.git_root)?
        }
    };
    Ok(OldIds {
        root: project
            .main_root
            .clone()
            .unwrap_or_else(|| project.git_root.clone()),
        worktree,
    })
}

/// The id by which the old catalog's facts about the document at `rel_path` are read (E4a-R8):
/// in a linked-worktree session the worktree's row where the old catalog holds one for the path,
/// else `artifact_id_from_abs(<root>/<rel_path>)` with the main checkout as the root when there
/// is one, else the git root.
pub(crate) fn old_id_for(
    ctx: &ToolContext,
    project: &CurrentProject,
    rel_path: &str,
) -> Result<String> {
    Ok(old_ids(ctx, project)?.id_for(rel_path))
}

/// `repo/key` for a qualified reference, `key` otherwise.
fn qualified(repo: Option<&RepoName>, key: &Key) -> String {
    match repo {
        Some(repo) => format!("{}/{key}", repo.as_str()),
        None => key.to_string(),
    }
}

fn refused(message: String) -> anyhow::Error {
    LibrarianRecoverableError::new(message)
}

/// A recoverable refusal from the resolver, led by the argument it is about; any other error
/// (an internal one) passes through unchanged.
fn name_the_field(field: &str, e: anyhow::Error) -> anyhow::Error {
    match e.downcast::<LibrarianRecoverableError>() {
        Ok(refusal) => {
            let message = format!("`{field}`: {}", refusal.message);
            match refusal.hint {
                Some(hint) => LibrarianRecoverableError::with_hint(message, hint),
                None => LibrarianRecoverableError::new(message),
            }
        }
        Err(other) => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::tools::artifact::Artifact;
    use crate::librarian::tools::{
        derived_checkout, LibrarianRecoverableError, TestToolContextBuilder,
    };
    use crate::librarian::tools::{Tool, ToolContext};
    use crate::librarian::workspace::Root;
    use serde_json::json;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    const HEX: &str = "0123456789abcdef";

    /// A git root (it holds `.git/`) under `base`.
    fn git_root(base: &Path, name: &str) -> PathBuf {
        let root = base.join(name);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        root
    }

    fn plain(root: &Path) -> CurrentProject {
        CurrentProject {
            abs_path: root.to_path_buf(),
            git_root: root.to_path_buf(),
            main_root: None,
            umbrella: None,
        }
    }

    /// A catalog with one row per `(id, rel)` under `root`, the file of each on disk, and a context
    /// whose session is plain in `root` (no active project when `project` is false). The files are
    /// there because a write by key refuses a row whose file is gone (bug 9cc05c1207754967).
    fn ctx_with_rows(root: &Path, rows: &[(&str, &str)], project: bool) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        for (id, rel) in rows {
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(id)
                    .with_abs_path(format!("{}/{rel}", root.display()))
                    .build(),
            )
            .unwrap();
            let file = root.join(rel);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "# Doc\n").unwrap();
        }
        let builder = TestToolContextBuilder::new(cat);
        if project {
            builder.with_current_project(Arc::new(plain(root))).build()
        } else {
            builder.build()
        }
    }

    fn resolved(ctx: &ToolContext, mut args: Value) -> Result<Value> {
        resolve_doc_refs(ctx, &mut args).map(|()| args)
    }

    /// The message of the recoverable refusal `resolve_doc_refs` gave.
    fn refusal(ctx: &ToolContext, args: Value) -> String {
        let err = resolved(ctx, args).expect_err("the reference must be refused");
        err.downcast::<LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("a refusal must be recoverable, got: {e:#}"))
            .message
    }

    #[test]
    fn hex_passes_through_without_a_catalog_read() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        // No row at all, and (second pass) no active project: only a hex id can pass.
        for project in [true, false] {
            let ctx = ctx_with_rows(&root, &[], project);
            let out = resolved(
                &ctx,
                json!({"action": "event_list", "id": HEX, "artifact_id": format!(" {HEX}\n")}),
            )
            .unwrap();
            assert_eq!(out["id"], HEX);
            assert_eq!(
                out["artifact_id"], HEX,
                "the outer whitespace is trimmed off a hex id"
            );
            let out = resolved(&ctx, json!({"action": "get", "id": format!("\t{HEX} ")})).unwrap();
            assert_eq!(out["id"], HEX);
        }
    }

    #[test]
    fn a_bare_key_and_its_grammar_form_resolve_alike() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(
            &root,
            &[
                ("id-conv", "docs/conventions.md"),
                ("id-other", "docs/other.md"),
            ],
            true,
        );

        for text in ["conventions", "[[conventions]]"] {
            let out = resolved(&ctx, json!({"action": "get", "id": text})).unwrap();
            assert_eq!(out["id"], "id-conv", "{text}");
        }
        let out = resolved(
            &ctx,
            json!({"action": "event_list", "id": "other", "artifact_id": "[[conventions]]",
                   "limit": 5}),
        )
        .unwrap();
        assert_eq!(
            (
                out["id"].as_str(),
                out["artifact_id"].as_str(),
                out["limit"].as_u64()
            ),
            (Some("id-other"), Some("id-conv"), Some(5)),
            "id and artifact_id resolve, and nothing else is touched"
        );
    }

    #[test]
    fn an_entry_reference_is_refused_naming_entry_id() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for text in ["[[conventions:F-3]]", "conventions:F-3"] {
            let msg = refusal(&ctx, json!({"action": "move", "id": text}));
            assert!(
                msg.contains("`id`")
                    && msg.contains("entry_id=\"F-3\"")
                    && msg.contains("id=\"[[conventions]]\""),
                "{msg}"
            );
        }
    }

    #[test]
    fn a_path_is_refused_naming_find() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for text in [
            "docs/conventions.md",
            "/abs/docs/conventions.md",
            "F-3",
            "[[a b]]",
        ] {
            let msg = refusal(&ctx, json!({"action": "get", "id": text}));
            assert!(
                msg.contains("`id`") && msg.contains("neither a document key nor a 16-hex id"),
                "{text}: {msg}"
            );
            assert!(
                msg.contains("Paths are not accepted")
                    && msg.contains("doc(action=\"find\", rel_path=")
                    && msg.contains("returns the key of the document at a path"),
                "{text}: {msg}"
            );
        }
    }

    #[test]
    fn an_uppercase_key_is_refused_naming_the_lowercase_key() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for text in ["Conventions", "[[CONVENTIONS]]"] {
            let msg = refusal(&ctx, json!({"action": "get", "id": text}));
            assert!(msg.contains("`conventions`"), "{text}: {msg}");
        }
    }

    #[test]
    fn outer_and_inner_whitespace_is_trimmed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for text in [
            " [[ conventions ]] ",
            "\tconventions\n",
            "[[conventions]]  ",
        ] {
            let out = resolved(&ctx, json!({"action": "get", "id": text})).unwrap();
            assert_eq!(out["id"], "id-conv", "{text:?}");
        }
    }

    #[test]
    fn no_active_project_refuses_a_key_and_passes_hex() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], false);

        let msg = refusal(&ctx, json!({"action": "get", "id": "conventions"}));
        assert!(
            msg.contains("no active project") && msg.contains("16-hex id"),
            "{msg}"
        );
        assert_eq!(
            resolved(&ctx, json!({"action": "get", "id": HEX})).unwrap()["id"],
            HEX
        );
    }
    /// E4c2-R9: a key with no active project names both remedies, the MCP one (activate the
    /// project) and the CLI one (run inside the project, or `--project`), and keeps the 16-hex id
    /// as the form that needs no project; a second key field is refused under its own name.
    #[test]
    fn the_no_project_refusal_names_the_cli_remedy_and_keeps_16_hex() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], false);

        for (args, field) in [
            (json!({"action": "get", "id": "conventions"}), "`id`"),
            (
                json!({"action": "event_list", "id": HEX, "artifact_id": "conventions"}),
                "`artifact_id`",
            ),
        ] {
            let msg = refusal(&ctx, args);
            assert!(msg.starts_with(field), "{msg}");
            for needle in [
                "no active project",
                "16-hex id",
                "activate the project",
                "run inside the project",
                "--project",
            ] {
                assert!(msg.contains(needle), "{needle}: {msg}");
            }
        }
    }

    #[test]
    fn missing_and_non_string_fields_are_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[], true);

        for args in [
            json!({"action": "get"}),
            json!({"action": "get", "id": 7}),
            json!({"action": "get", "id": null}),
            json!({"action": "get", "id": ""}),
            json!({"action": "get", "id": ["conventions"]}),
            json!("not an object"),
        ] {
            assert_eq!(resolved(&ctx, args.clone()).unwrap(), args);
        }
    }

    #[test]
    fn a_refused_key_names_its_field_and_does_not_say_cite_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        // A key no document has, another repository's qualifier, an entry, a path.
        let cases = [
            ("artifact_id", "nothing-has-this-key"),
            ("id", "[[other/conventions]]"),
            ("id", "[[conventions:F-3]]"),
            ("id", "docs/conventions.md"),
        ];
        for (field, text) in cases {
            let action = if field == "id" { "get" } else { "event_list" };
            let msg = refusal(&ctx, json!({ "action": action, field: text }));
            assert!(msg.starts_with(&format!("`{field}`")), "{msg}");
            assert!(!msg.contains("cite refused"), "{msg}");
        }
        let unknown = refusal(&ctx, json!({"action": "get", "id": "nothing-has-this-key"}));
        assert!(
            unknown.contains("catalog") && unknown.contains("16-hex"),
            "{unknown}"
        );

        // A key two documents share.
        let shared = ctx_with_rows(
            &root,
            &[("id-a", "docs/a/notes.md"), ("id-b", "docs/b/notes.md")],
            true,
        );
        let msg = refusal(&shared, json!({"action": "get", "id": "notes"}));
        assert!(
            msg.contains("docs/a/notes.md") && !msg.contains("cite refused"),
            "{msg}"
        );
    }

    #[test]
    fn the_catalog_lock_is_free_when_resolution_returns() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        resolved(&ctx, json!({"action": "get", "id": "conventions"})).unwrap();
        assert!(ctx.catalog.try_lock().is_some(), "held after a resolution");
        resolved(&ctx, json!({"action": "get", "id": "nothing-has-this-key"})).unwrap_err();
        assert!(ctx.catalog.try_lock().is_some(), "held after a refusal");
    }

    #[test]
    fn a_failed_field_leaves_the_others_unresolved() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        let mut args = json!({"action": "event_list", "id": "conventions",
                              "artifact_id": "nothing-has-this-key"});
        let msg = resolve_doc_refs(&ctx, &mut args).unwrap_err().to_string();
        assert!(msg.starts_with("`artifact_id`"), "{msg}");
        assert_eq!(args["id"], "conventions", "no half-resolved arguments");
    }

    /// `create` and `find` read no document argument, and their `Args` drop a key they do not
    /// declare: a stray `id` there, or a stray `dst_id` on `move`, is passed on untouched, as
    /// the verb would have received it with no resolver in front of it.
    #[test]
    fn a_key_in_a_field_the_action_does_not_read_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for args in [
            json!({"action": "create", "id": "my-plan", "rel_path": "docs/p.md"}),
            json!({"action": "create", "id": "docs/p.md"}),
            json!({"action": "find", "id": "nothing-has-this-key"}),
            json!({"action": "find", "src_id": "conventions", "dst_id": "[[x:F-1]]"}),
            json!({"action": "list_stale", "id": "conventions"}),
            json!({"action": "move", "id": HEX, "dst_id": "docs/not-a-key.md",
                   "src_id": "nothing-has-this-key"}),
            json!({"action": "link", "id": "nothing-has-this-key", "src_id": HEX, "dst_id": HEX}),
            json!({"id": "conventions"}),
        ] {
            assert_eq!(resolved(&ctx, args.clone()).unwrap(), args);
        }
        // The fields an action reads still resolve beside a stray one.
        let out = resolved(
            &ctx,
            json!({"action": "move", "id": "conventions", "dst_id": "conventions"}),
        )
        .unwrap();
        assert_eq!(
            (out["id"].as_str(), out["dst_id"].as_str()),
            (Some("id-conv"), Some("conventions"))
        );
    }

    /// The actions that read a key in `id` are exactly the ones the schema's `id` description
    /// names, and no other advertised action reads one; only `link` reads `src_id`/`dst_id`.
    #[test]
    fn the_actions_that_read_a_key_in_id_are_the_ones_the_schema_names() {
        let schema = Artifact.input_schema();
        let described = schema["properties"]["id"]["description"]
            .as_str()
            .expect("`id` is described");
        let (named, _) = described
            .split_once(':')
            .expect("the description leads with the actions it serves");
        let named: Vec<&str> = named.split('/').collect();
        assert!(named.len() >= 13, "{named:?}");
        for action in crate::librarian::tools::schema_actions(&schema) {
            let expected: &[&str] = if named.contains(&action.as_str()) {
                &["id"]
            } else if action == "link" {
                &["src_id", "dst_id"]
            } else {
                &[]
            };
            assert_eq!(key_fields(&action), expected, "{action}");
        }
    }

    /// A 16-hex id written in brackets or in uppercase is an id, not a malformed key: the refusal
    /// names the spelling that is accepted.
    #[test]
    fn a_bracketed_or_uppercase_hex_id_is_refused_naming_the_bare_lowercase_id() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for text in [
            "[[0123456789abcdef]]",
            " [[ 0123456789abcdef ]] ",
            "0123456789ABCDEF",
            "[[0123456789ABCDEF]]",
        ] {
            let msg = refusal(&ctx, json!({"action": "get", "id": text}));
            assert!(
                msg.starts_with("`id`") && msg.contains("id=\"0123456789abcdef\""),
                "{text:?}: {msg}"
            );
            assert!(
                !msg.contains("neither a document key nor a 16-hex id"),
                "{text:?}: {msg}"
            );
        }
    }

    /// An entry of a document qualified with a repository name: the correction does not prescribe
    /// the qualified document, which another repository's name makes a refused value.
    #[test]
    fn a_qualified_entry_is_refused_without_prescribing_the_qualified_document() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "conventions.md")], true);

        for text in ["[[other/conventions:F-3]]", "other/conventions:F-3"] {
            let msg = refusal(&ctx, json!({"action": "move", "id": text}));
            assert!(msg.starts_with("`id`"), "{msg}");
            assert!(!msg.contains("id=\"[[other/conventions]]\""), "{msg}");
            assert!(
                msg.contains("report-only")
                    && msg.contains("id=\"[[conventions]]\"")
                    && msg.contains("entry_id=\"F-3\""),
                "{msg}"
            );
            // The bare key it names for this repository's document is one that resolves.
            assert_eq!(
                resolved(&ctx, json!({"action": "move", "id": "[[conventions]]"})).unwrap()["id"],
                "id-conv"
            );
        }
    }

    // ---- through `Artifact::call` -------------------------------------------------------

    /// A plain session in `root`, which is also the one catalog root `r`.
    fn session_ctx(root: &Path) -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.to_path_buf(),
            })
            .with_current_project(Arc::new(plain(root)))
            .build()
    }

    /// Write `rel` (kind note) in the session's checkout with the old-catalog row the old indexer
    /// makes for it (`ensure_old_row`: in a linked-worktree session its own row at the worktree
    /// path), and return its id. These sessions have not opted in, so the door resolves a key over
    /// old-catalog rows; a `doc(create)` needs an opted-in checkout and writes no row there.
    async fn make(ctx: &ToolContext, rel: &str, body: &str) -> String {
        let root = ctx.current_project.as_deref().unwrap().git_root.clone();
        let full = root.join(rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        let fm = crate::librarian::frontmatter::Frontmatter {
            kind: Some("note".into()),
            status: Some("draft".into()),
            title: Some(rel.into()),
            ..Default::default()
        };
        std::fs::write(
            &full,
            crate::librarian::frontmatter::write(
                &fm,
                &crate::librarian::frontmatter::render_body(body),
            ),
        )
        .unwrap_or_else(|e| panic!("write {rel}: {e}"));
        let facts = super::super::old_row::OldRowFacts::read(ctx, &full, rel, "generated")
            .unwrap_or_else(|e| panic!("read {rel}: {e:#}"));
        super::super::old_row::ensure_old_row(&mut ctx.catalog.lock(), ctx, &facts)
            .unwrap_or_else(|e| panic!("row of {rel}: {e:#}"))
            .id
    }

    fn fixture() -> (tempfile::TempDir, PathBuf, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = session_ctx(&root);
        (tmp, root, ctx)
    }

    #[tokio::test]
    async fn get_by_key_equals_get_by_hex() {
        let (_tmp, _root, ctx) = fixture();
        let id = make(&ctx, "probe.md", "## Probe\n\noriginal\n").await;

        let by_hex = Artifact
            .call(
                &ctx,
                json!({"action": "get", "id": id, "include_links": true}),
            )
            .await
            .unwrap();
        for text in ["probe", "[[probe]]", " [[ probe ]] "] {
            let by_key = Artifact
                .call(
                    &ctx,
                    json!({"action": "get", "id": text, "include_links": true}),
                )
                .await
                .unwrap();
            assert_eq!(by_key, by_hex, "{text}");
        }
        assert_eq!(by_hex["id"], json!(id));
    }

    /// Two documents in a fresh directory; returns the context and both ids.
    async fn two_docs() -> (tempfile::TempDir, PathBuf, ToolContext, String, String) {
        let (tmp, root, ctx) = fixture();
        let src = make(&ctx, "src.md", "## Src\n\nsource\n").await;
        let dst = make(&ctx, "dst.md", "## Dst\n\ndestination\n").await;
        (tmp, root, ctx, src, dst)
    }

    /// An opted-in checkout holding the committed `files` and a session over its derived index, the
    /// state a write of E7c-1 needs: the door leaves the keys of a write for the verb (E6b-R26).
    fn derived_session(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, ToolContext) {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(files);
        let ctx = crate::librarian::tools::testfixture::derived_ctx(
            crate::librarian::tools::testfixture::plain(&root),
            &[],
        );
        (tmp, root, ctx)
    }

    /// The text of a committed document `rel` for [`derived_session`].
    fn note_text(rel: &str, body: &str) -> String {
        format!("---\nkind: note\ntitle: {rel}\nstatus: active\n---\n\n{body}")
    }

    /// [`two_docs`] on an opted-in checkout: `src.md` and `dst.md`, and their ids.
    fn derived_two_docs() -> (tempfile::TempDir, PathBuf, ToolContext, String, String) {
        let (src_text, dst_text) = (
            note_text("src.md", "## Src\n\nsource\n"),
            note_text("dst.md", "## Dst\n\ndestination\n"),
        );
        let (tmp, root, ctx) = derived_session(&[("src.md", &src_text), ("dst.md", &dst_text)]);
        let ids = (
            crate::librarian::tools::testfixture::id_at(&root, "src.md"),
            crate::librarian::tools::testfixture::id_at(&root, "dst.md"),
        );
        (tmp, root, ctx, ids.0, ids.1)
    }

    /// `(src path, dst path, rel)` of every link row, paths relative to `root`.
    fn link_rows(ctx: &ToolContext, root: &Path) -> Vec<(String, String, String)> {
        let cat = ctx.catalog.lock();
        let mut stmt = cat
            .conn
            .prepare(
                "SELECT s.abs_path, d.abs_path, l.rel FROM artifact_link l \
                 JOIN artifact s ON s.id = l.src_id JOIN artifact d ON d.id = l.dst_id \
                 ORDER BY 1, 2, 3",
            )
            .unwrap();
        let prefix = format!("{}/", root.display());
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?.replace(&prefix, ""),
                    r.get::<_, String>(1)?.replace(&prefix, ""),
                    r.get::<_, String>(2)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    }

    #[tokio::test]
    async fn link_by_keys_equals_link_by_hex() {
        for rel in ["implements", "supersedes"] {
            let (_a, root_a, ctx_a, src_a, dst_a) = derived_two_docs();
            let (_b, root_b, ctx_b, _src_b, dst_b) = derived_two_docs();

            let by_hex = Artifact
                .call(
                    &ctx_a,
                    json!({"action": "link", "src_id": src_a, "dst_id": dst_a, "rel": rel}),
                )
                .await
                .unwrap();
            let by_key = Artifact
                .call(
                    &ctx_b,
                    json!({"action": "link", "src_id": "src", "dst_id": "[[dst]]", "rel": rel}),
                )
                .await
                .unwrap();
            // The answer names the file written and, for `supersedes`, the document it changed:
            // a directory and an id that belong to this fixture.
            let in_fixture = |answer: &Value, root: &Path, dst: &str| {
                answer
                    .to_string()
                    .replace(&root.display().to_string(), "<root>")
                    .replace(dst, "<dst>")
            };
            assert_eq!(
                in_fixture(&by_key, &root_b, &dst_b),
                in_fixture(&by_hex, &root_a, &dst_a),
                "{rel}: the answer"
            );
            // The frontmatter carries the id, which is derived from the path: the two fixtures'
            // ids differ, and nothing else may.
            let without_id = |text: String| {
                text.lines()
                    .filter(|line| !line.starts_with("id:"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            for file in ["src.md", "dst.md"] {
                assert_eq!(
                    without_id(std::fs::read_to_string(root_b.join(file)).unwrap()),
                    without_id(std::fs::read_to_string(root_a.join(file)).unwrap()),
                    "{rel}: {file} bytes"
                );
            }
            let rows = link_rows(&ctx_a, &root_a);
            assert!(!rows.is_empty(), "{rel}: the link left no row");
            assert_eq!(link_rows(&ctx_b, &root_b), rows, "{rel}: link rows");
        }
    }

    #[tokio::test]
    async fn event_create_and_event_list_accept_a_key() {
        let probe = note_text("probe.md", "## Probe\n\noriginal\n");
        let (_tmp, root, ctx) = derived_session(&[("probe.md", &probe)]);
        let id = crate::librarian::tools::testfixture::id_at(&root, "probe.md");

        Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": "[[probe]]",
                       "event": {"kind": "note", "payload": {"text": "by-key-marker"}}}),
            )
            .await
            .unwrap();
        for text in ["probe", id.as_str()] {
            let listed = Artifact
                .call(&ctx, json!({"action": "event_list", "id": text}))
                .await
                .unwrap();
            assert!(
                listed.to_string().contains("by-key-marker"),
                "{text}: {listed}"
            );
        }
    }

    /// Everything a refused write must leave alone: the file, the artifact rows, the audit rows
    /// and the audit verb.
    fn trace(ctx: &ToolContext, file: &Path) -> (String, String, i64, String) {
        let cat = ctx.catalog.lock();
        let mut stmt = cat
            .conn
            .prepare(
                "SELECT id, abs_path, status, title, updated_at, file_sha256 \
                 FROM artifact ORDER BY id",
            )
            .unwrap();
        let rows = stmt
            .query_map([], |r| {
                Ok(format!(
                    "{:?}",
                    (
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, Option<String>>(5)?,
                    )
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
            .join("\n");
        let audit: i64 = cat
            .conn
            .query_row("SELECT count(*) FROM catalog_audit", [], |r| r.get(0))
            .unwrap();
        let verb: String = cat
            .conn
            .query_row("SELECT coalesce(verb, '') FROM audit_ctx", [], |r| r.get(0))
            .unwrap();
        (std::fs::read_to_string(file).unwrap(), rows, audit, verb)
    }

    #[tokio::test]
    async fn a_refused_key_on_a_write_changes_nothing() {
        let (_tmp, root, ctx) = fixture();
        make(&ctx, "probe.md", "## Probe\n\noriginal\n").await;
        ctx.catalog.lock().set_audit_verb("sentinel").unwrap();
        let before = trace(&ctx, &root.join("probe.md"));
        assert_eq!(before.3, "sentinel");

        // The three refusals of the door's resolver (`move` still resolves its key there): a key
        // no document has, a path, and an entry.
        for args in [
            json!({"action": "move", "id": "nothing-has-this-key", "new_rel_path": "x.md"}),
            json!({"action": "move", "id": "docs/not-a-key.md", "new_rel_path": "x.md"}),
            json!({"action": "move", "id": "[[probe:F-1]]", "new_rel_path": "x.md"}),
        ] {
            let err = Artifact
                .call(&ctx, args.clone())
                .await
                .expect_err("must refuse");
            let rec = err
                .downcast_ref::<LibrarianRecoverableError>()
                .unwrap_or_else(|| panic!("not recoverable: {err:#}"));
            assert!(!rec.message.contains("cite refused"), "{}", rec.message);
            assert_eq!(trace(&ctx, &root.join("probe.md")), before, "{args}");
        }
    }

    /// The `dst_artifact_id` of every `mutates` edge, in order.
    fn mutates_edges(ctx: &ToolContext) -> Vec<String> {
        let cat = ctx.catalog.lock();
        let mut stmt = cat
            .conn
            .prepare(
                "SELECT dst_artifact_id FROM event_edges WHERE rel = 'mutates' \
                 ORDER BY dst_artifact_id",
            )
            .unwrap();
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    }

    /// The number of event rows.
    fn event_count(ctx: &ToolContext) -> i64 {
        ctx.catalog
            .lock()
            .conn
            .query_row("SELECT count(*) FROM events", [], |r| r.get(0))
            .unwrap()
    }

    /// E4c2-R8 (bug 75cf05ec401150d3): each string of `event.also_mutates` of `event_create` names
    /// a document through the verb, in place: a key writes the `mutates` edge to the document it
    /// names.
    #[tokio::test]
    async fn a_key_in_also_mutates_resolves_to_the_document() {
        let (_tmp, _root, ctx, _src, dst) = derived_two_docs();
        Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": "src",
                       "event": {"kind": "note", "payload": {"text": "x"},
                                 "also_mutates": ["[[dst]]"]}}),
            )
            .await
            .unwrap_or_else(|e| panic!("a key in also_mutates: {e:#}"));
        assert_eq!(mutates_edges(&ctx), vec![dst]);
    }

    /// E4c2-R8: the `target_artifact_id` of a `superseded_by` payload names a document through the
    /// verb: the event writes the `supersedes` link to the document the key names.
    #[tokio::test]
    async fn a_key_in_a_superseded_by_target_resolves() {
        let (_tmp, root, ctx, _src, _dst) = derived_two_docs();
        Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": "src",
                       "event": {"kind": "superseded_by",
                                 "payload": {"target_artifact_id": "dst"}}}),
            )
            .await
            .unwrap_or_else(|e| panic!("a key in target_artifact_id: {e:#}"));
        assert!(
            link_rows(&ctx, &root).contains(&(
                "src.md".to_string(),
                "dst.md".to_string(),
                "supersedes".to_string()
            )),
            "{:?}",
            link_rows(&ctx, &root)
        );

        // In the payload of any other kind it names no document and is left as given.
        for kind in ["note", "reviewed"] {
            Artifact
                .call(
                    &ctx,
                    json!({"action": "event_create", "id": "src",
                           "event": {"kind": kind,
                                     "payload": {"target_artifact_id": "nothing-has-this-key",
                                                 "text": "x"}}}),
                )
                .await
                .unwrap_or_else(|e| panic!("{kind}: a payload target is not a document: {e:#}"));
        }
    }

    /// Bug 9cc05c1207754967 (ruling P17): a file moved without `doc(move)` and before a reindex
    /// leaves one old-catalog row with its key, at the old path. A key-resolving write by that key
    /// (`move`: the writers resolve over the derived index and never read the old row) is refused
    /// with the `reindex` remedy and records nothing. A read by the key still reaches the row
    /// (`get` reports the missing file in `body_error`). Once a file is at the row's path again,
    /// the key resolves for a write too.
    #[tokio::test]
    async fn a_write_by_a_key_whose_one_old_row_has_no_file_is_refused_with_the_reindex_remedy() {
        let (_tmp, root, ctx) = fixture();
        make(&ctx, "src.md", "## Src\n\nx\n").await;
        let stale = make(&ctx, "old/plan.md", "## P\n\nx\n").await;
        std::fs::rename(root.join("old/plan.md"), root.join("plan.md")).unwrap();
        let links_before = link_rows(&ctx, &root);

        let move_plan = json!({"action": "move", "id": "plan", "new_rel_path": "docs/plan.md"});
        let err = Artifact
            .call(&ctx, move_plan.clone())
            .await
            .expect_err("a write by the key of a row with no file must be refused");
        let rec = err
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("not recoverable: {err:#}"));
        assert_eq!(
            rec.message,
            "`id`: the key `plan` names a catalogued document whose file old/plan.md is not on \
             disk; if it was moved or deleted, run librarian(action=\"reindex\") and retry, or \
             pass the 16-hex id of the document you mean"
        );
        assert_eq!(event_count(&ctx), 0, "no event was recorded");
        assert_eq!(mutates_edges(&ctx), Vec::<String>::new());
        assert_eq!(link_rows(&ctx, &root), links_before, "no link was written");

        // A read by the key still reaches the row, as before the guard.
        let got = Artifact
            .call(&ctx, json!({"action": "get", "id": "plan"}))
            .await
            .unwrap_or_else(|e| panic!("get by key: {e:#}"));
        assert_eq!(got["id"], json!(stale), "{got}");
        assert!(
            got["body_error"]
                .as_str()
                .is_some_and(|e| e.contains("No such file")),
            "{got}"
        );

        // Control: with a file at the row's path again, the door resolves the key for a write.
        std::fs::rename(root.join("plan.md"), root.join("old/plan.md")).unwrap();
        let door = resolved(&ctx, move_plan)
            .unwrap_or_else(|e| panic!("a write by key once the file is back: {e:#}"));
        assert_eq!(door["id"], json!(stale), "{door}");
    }

    /// M11: an `event` that is not an object, an `also_mutates` that is not an array, and an item
    /// or a target that is not a non-empty string reach the verb as they came, for its own error;
    /// so does a well-formed sibling (the verb resolves it). An action other than `event_create`
    /// does not read `event`.
    #[tokio::test]
    async fn a_malformed_event_is_left_for_the_verbs_own_error() {
        let tmp = tempfile::tempdir().unwrap();
        let root = git_root(tmp.path(), "mine");
        let ctx = ctx_with_rows(&root, &[("id-conv", "docs/conventions.md")], true);

        for args in [
            json!({"action": "event_create", "id": HEX,
                   "event": {"kind": "note", "payload": {"text": "x"},
                             "also_mutates": [7, null, "", ["conventions"], "conventions"]}}),
            json!({"action": "event_create", "id": HEX, "event": "conventions"}),
            json!({"action": "event_create", "id": HEX, "event": ["conventions"]}),
            json!({"action": "event_create", "id": HEX,
                   "event": {"kind": "note", "payload": {}, "also_mutates": "conventions"}}),
            json!({"action": "event_create", "id": HEX,
                   "event": {"kind": "superseded_by", "payload": "conventions"}}),
            json!({"action": "event_create", "id": HEX,
                   "event": {"kind": "superseded_by", "payload": {"target_artifact_id": 7}}}),
            json!({"action": "event_create", "id": HEX,
                   "event": {"kind": "superseded_by", "payload": {"target_artifact_id": ""}}}),
            json!({"action": "event_create", "id": HEX,
                   "event": {"kind": 7, "payload": {"target_artifact_id": "conventions"}}}),
            json!({"action": "update", "id": HEX,
                   "event": {"kind": "superseded_by",
                             "payload": {"target_artifact_id": "conventions"},
                             "also_mutates": ["conventions"]}}),
        ] {
            assert_eq!(resolved(&ctx, args.clone()).unwrap(), args, "{args}");
        }

        // Through `doc`, the verb's own refusals answer.
        let (_tmp, _root, ctx, _src, _dst) = two_docs().await;
        let refusal_of = |e: anyhow::Error| e.to_string();
        let not_an_object = Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": "src", "event": "x"}),
            )
            .await
            .map_err(refusal_of)
            .unwrap_err();
        assert!(
            not_an_object.contains("requires an `event` object"),
            "{not_an_object}"
        );
        let wrong_item = Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": "src",
                       "event": {"kind": "note", "payload": {"text": "x"}, "also_mutates": [7]}}),
            )
            .await
            .map_err(refusal_of)
            .unwrap_err();
        assert!(
            wrong_item.contains("doc(action=\"event_create\")")
                && wrong_item.contains("invalid type"),
            "{wrong_item}"
        );
    }
    /// The id of the `mutates` edges that `event_id` wrote, from the catalog.
    fn mutates_targets(ctx: &ToolContext, event_id: &str) -> Vec<String> {
        let cat = ctx.catalog.lock();
        crate::librarian::catalog::event_edges::outgoing(&cat, event_id)
            .unwrap()
            .into_iter()
            .filter(|edge| edge.rel == "mutates")
            .filter_map(|edge| edge.dst_artifact_id)
            .collect()
    }

    /// `event.also_mutates` names documents, so it takes a key like `id` does: `[[dst]]`, `dst`
    /// and the hex id write the same `mutates` edge.
    #[tokio::test]
    async fn an_also_mutates_key_writes_the_same_edge_as_its_hex_id() {
        let (_tmp, _root, ctx, src, dst) = derived_two_docs();
        for target in ["[[dst]]", "dst", dst.as_str()] {
            let written = Artifact
                .call(
                    &ctx,
                    json!({"action": "event_create", "id": src,
                           "event": {"kind": "note", "payload": {"text": "m"},
                                     "also_mutates": [target]}}),
                )
                .await
                .unwrap_or_else(|e| panic!("also_mutates={target:?} was refused: {e:#}"));
            let event_id = written["event_id"].as_str().unwrap();
            assert_eq!(
                mutates_targets(&ctx, event_id),
                std::slice::from_ref(&dst),
                "{target}"
            );
        }
    }

    /// The `target_artifact_id` of a `superseded_by` event names a document too.
    #[tokio::test]
    async fn a_superseded_by_target_key_writes_the_same_link_as_its_hex_id() {
        let (_tmp, root, ctx, src, _dst) = derived_two_docs();
        Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": src,
                       "event": {"kind": "superseded_by",
                                 "payload": {"target_artifact_id": "[[dst]]"}}}),
            )
            .await
            .unwrap_or_else(|e| panic!("target_artifact_id=\"[[dst]]\" was refused: {e:#}"));
        let links = link_rows(&ctx, &root);
        assert!(
            links.iter().any(|(s, d, _)| s == "src.md" && d == "dst.md"),
            "no link src.md -> dst.md in {links:?}"
        );
    }

    /// A key that names no document is refused by the field that holds it, as a recoverable
    /// error, and the refused call records no event.
    #[tokio::test]
    async fn an_unknown_nested_key_is_refused_by_field_name_and_records_nothing() {
        let (_tmp, _root, ctx, src, _dst) = derived_two_docs();
        let events_before = Artifact
            .call(&ctx, json!({"action": "event_list", "id": src}))
            .await
            .unwrap()
            .to_string();
        for (event, field) in [
            (
                json!({"kind": "note", "payload": {"text": "m"},
                       "also_mutates": ["dst", "no-such-key"]}),
                "event.also_mutates[1]",
            ),
            (
                json!({"kind": "superseded_by",
                       "payload": {"target_artifact_id": "no-such-key"}}),
                "event.payload.target_artifact_id",
            ),
        ] {
            let refusal = Artifact
                .call(
                    &ctx,
                    json!({"action": "event_create", "id": src, "event": event}),
                )
                .await
                .expect_err("an unknown key must be refused")
                .to_string();
            assert!(refusal.contains(field), "{field}: {refusal}");
            assert!(!refusal.contains("FOREIGN KEY"), "{field}: {refusal}");
        }
        let events_after = Artifact
            .call(&ctx, json!({"action": "event_list", "id": src}))
            .await
            .unwrap()
            .to_string();
        assert_eq!(
            events_before, events_after,
            "a refused call records nothing"
        );
    }

    /// `artifact_id` is the internal spelling of `id` for `event_list` and `state_at` (`timeline`
    /// and `state_at` read it; the door copies `id` into it). A key there takes the rule `id` has
    /// ([`id_aliases`]): before that, `event_list` answered an empty page and `state_at` answered
    /// "artifact not found" for a key that names a document with events.
    #[tokio::test]
    async fn a_key_in_artifact_id_answers_like_the_hex_id_for_event_list_and_state_at() {
        let probe = note_text("probe.md", "## Probe\n\noriginal\n");
        let (_tmp, root, ctx) = derived_session(&[("probe.md", &probe)]);
        let id = crate::librarian::tools::testfixture::id_at(&root, "probe.md");
        Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": id,
                       "event": {"kind": "note", "payload": {"text": "by-alias-marker"}}}),
            )
            .await
            .unwrap();

        for action in ["event_list", "state_at"] {
            let args = |field: &str, value: &str| json!({"action": action, field: value, "timestamp": i64::MAX});
            let by_hex = Artifact.call(&ctx, args("id", &id)).await.unwrap();
            for value in ["probe", "[[probe]]"] {
                let by_key = Artifact
                    .call(&ctx, args("artifact_id", value))
                    .await
                    .unwrap_or_else(|e| {
                        panic!("{action} artifact_id={value:?} was refused: {e:#}")
                    });
                assert_eq!(by_key.to_string(), by_hex.to_string(), "{action} {value}");
            }
        }
        let listed = Artifact
            .call(
                &ctx,
                json!({"action": "event_list", "artifact_id": "probe"}),
            )
            .await
            .unwrap();
        assert!(listed.to_string().contains("by-alias-marker"), "{listed}");
    }

    /// A key that names no document in `artifact_id` is refused by that field, as `id` is.
    #[tokio::test]
    async fn an_unknown_key_in_artifact_id_is_refused_by_field_name() {
        let (_tmp, _root, ctx) = fixture();
        for action in ["event_list", "state_at"] {
            let refusal = Artifact
                .call(
                    &ctx,
                    json!({"action": action, "artifact_id": "no-such-key", "timestamp": 1}),
                )
                .await
                .expect_err("an unknown key must be refused")
                .to_string();
            assert!(refusal.contains("`artifact_id`"), "{action}: {refusal}");
        }
    }

    /// `doc(find, rel_path="probe.md")` with the fields of `extra` added.
    async fn find_probe(ctx: &ToolContext, extra: Value) -> Value {
        let mut args = json!({"action": "find", "rel_path": "probe.md"});
        if let (Some(args), Some(extra)) = (args.as_object_mut(), extra.as_object()) {
            args.extend(extra.clone());
        }
        Artifact
            .call(ctx, args)
            .await
            .unwrap_or_else(|e| panic!("find: {e:#}"))
    }

    /// A stray key-shaped `id` on `create` or `find` changes nothing about the call: each answers
    /// as the same call without the stray field.
    #[tokio::test]
    async fn a_stray_key_on_an_action_that_does_not_read_it_changes_nothing() {
        // `create`, on two opted-in checkouts: the answer and the file's bytes are the same.
        let (_c, root_c) = crate::librarian::derived::testkit::opted_in(&[]);
        let (_d, root_d) = crate::librarian::derived::testkit::opted_in(&[]);
        let ctx_c = crate::librarian::tools::testfixture::derived_ctx(plain(&root_c), &[]);
        let ctx_d = crate::librarian::tools::testfixture::derived_ctx(plain(&root_d), &[]);
        let create = json!({"action": "create", "rel_path": "probe.md", "kind": "note",
                            "title": "probe.md", "body": "## Probe\n\noriginal\n"});
        let mut stray = create.clone();
        stray["id"] = json!("my-plan");
        let without = Artifact
            .call(&ctx_c, create)
            .await
            .unwrap_or_else(|e| panic!("create: {e:#}"));
        let with = Artifact
            .call(&ctx_d, stray)
            .await
            .unwrap_or_else(|e| panic!("create with a stray key in id: {e:#}"));
        assert_eq!(with, without, "create answer");
        assert_eq!(
            std::fs::read_to_string(root_d.join("probe.md")).unwrap(),
            std::fs::read_to_string(root_c.join("probe.md")).unwrap(),
            "create bytes"
        );

        // `find`, over a session whose door reads old-catalog rows.
        let (_a, _root_a, ctx_a) = fixture();
        let made_a = make(&ctx_a, "probe.md", "## Probe\n\noriginal\n").await;
        let plain = find_probe(&ctx_a, json!({})).await;
        let stray = find_probe(&ctx_a, json!({"id": "nothing-has-this-key"})).await;
        assert_eq!(stray, plain, "find");
        assert_eq!(plain["items"][0]["id"], json!(made_a), "{plain}");
    }
    /// The ids `doc(find)` lists for the document at `rel`, in a session.
    async fn found_ids(ctx: &ToolContext, rel: &str) -> Vec<String> {
        let out = Artifact
            .call(ctx, json!({"action": "find", "rel_path": rel}))
            .await
            .unwrap_or_else(|e| panic!("find {rel}: {e:#}"));
        out["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item["id"].as_str().unwrap().to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The id a key resolves to in the session of `ctx`.
    fn key_id(ctx: &ToolContext, key: &str) -> Result<String> {
        resolved(ctx, json!({"action": "get", "id": key}))
            .map(|args| args["id"].as_str().unwrap().to_string())
    }

    /// A main checkout `repo`, one linked worktree of it (`repo/.worktrees/feat`), and a session
    /// that is first plain in `repo` (to create documents there) and then moved into the worktree
    /// by [`enter_the_worktree`]. Documents in `rels` exist in both checkouts, as a worktree
    /// holds git's checkout copy of each file.
    async fn worktree_fixture(
        rels: &[&str],
    ) -> (
        tempfile::TempDir,
        PathBuf,
        PathBuf,
        ToolContext,
        Vec<String>,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let repo = git_root(tmp.path(), "repo");
        std::fs::create_dir_all(repo.join(".git/worktrees/feat")).unwrap();
        let wt = repo.join(".worktrees/feat");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", repo.display()),
        )
        .unwrap();
        let mut ctx = session_ctx(&repo);
        let mut ids = Vec::new();
        for rel in rels {
            ids.push(make(&ctx, rel, "## Probe\n\noriginal\n").await);
            let copy = wt.join(rel);
            std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
            std::fs::copy(repo.join(rel), copy).unwrap();
        }
        ctx.current_project = Some(Arc::new(CurrentProject {
            abs_path: wt.clone(),
            git_root: wt.clone(),
            main_root: Some(repo.clone()),
            umbrella: None,
        }));
        (tmp, repo, wt, ctx, ids)
    }

    /// In a linked-worktree session a key and `doc(find, rel_path=...)` name the same row. The
    /// session reads the main checkout's rows overlaid by its own: before a write the key gives the
    /// main id, as `find` lists it; a document created in the session is found by its key.
    #[tokio::test]
    async fn a_key_in_a_worktree_session_resolves_to_the_id_find_returns_there() {
        let (_tmp, _repo, _wt, ctx, ids) = worktree_fixture(&["docs/plan.md"]).await;
        let plan_main = ids[0].clone();

        // Before any write: the main row, from both readings.
        assert_eq!(
            found_ids(&ctx, "docs/plan.md").await,
            vec![plan_main.clone()]
        );
        assert_eq!(key_id(&ctx, "plan").unwrap(), plan_main);

        // The document created in the session is found by its key, and find lists the same id.
        let fresh = make(&ctx, "docs/fresh.md", "## Fresh\n\nnew\n").await;
        assert_eq!(key_id(&ctx, "fresh").unwrap(), fresh);
        assert_eq!(found_ids(&ctx, "docs/fresh.md").await, vec![fresh]);
    }

    // --- E4a: a read target over the derived index -------------------------------------------

    use crate::librarian::derived::testkit::{linked_worktree, opted_in};

    /// A context plain in `root` whose old catalog holds `rows` (`id`, stored `abs_path`); it reads
    /// the derived index when `derived` is true.
    fn ctx_at(root: &Path, rows: &[(&str, String)], derived: bool) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        for (id, abs_path) in rows {
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(id)
                    .with_abs_path(abs_path.clone())
                    .build(),
            )
            .unwrap();
        }
        let builder = TestToolContextBuilder::new(cat).with_current_project(Arc::new(plain(root)));
        if derived {
            builder.with_derived_reads().build()
        } else {
            builder.build()
        }
    }

    /// The stored path of `rel` under `root`, spelled as the indexer stores it.
    fn abs(root: &Path, rel: &str) -> String {
        format!("{}/{rel}", root.display())
    }

    /// The id the old catalog gives the file `rel` under `root`.
    fn id_at(root: &Path, rel: &str) -> String {
        crate::librarian::ids::artifact_id_from_abs(&root.join(rel))
    }

    fn read_at(
        ctx: &ToolContext,
        fresh: &crate::librarian::derived::reader::Fresh,
        text: &str,
    ) -> Result<ReadResolution> {
        let project = ctx.current_project.as_deref().unwrap();
        resolve_for_read(ctx, project, fresh, "id", text)
    }

    /// The message of the recoverable refusal `resolve_for_read` gave.
    fn read_refusal(
        ctx: &ToolContext,
        fresh: &crate::librarian::derived::reader::Fresh,
        text: &str,
    ) -> String {
        let err = read_at(ctx, fresh, text).expect_err("the reference must be refused");
        err.downcast::<LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("a refusal must be recoverable, got: {e:#}"))
            .message
    }

    fn in_checkout(rel: &str, old_id: &str, hex_input: bool) -> ReadResolution {
        ReadResolution::Checkout(ReadTarget {
            rel_path: rel.to_string(),
            old_id: old_id.to_string(),
            hex_input,
        })
    }

    fn fresh_of(root: &Path) -> crate::librarian::derived::reader::Fresh {
        crate::librarian::derived::reader::open_fresh(root)
            .unwrap_or_else(|e| panic!("open the derived index: {e:#}"))
    }

    /// A committed document the old catalog has no row for resolves by its key, bare or in the
    /// grammar, to its path and to the id E3's rule gives it; a file only the working tree holds
    /// resolves too. The old path refuses the same key: only the derived index knows it.
    #[test]
    fn a_key_resolves_to_a_committed_document_the_old_catalog_lacks() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        std::fs::write(root.join("docs/draft.md"), "# Draft\n").unwrap();
        let ctx = ctx_at(&root, &[], true);
        let fresh = fresh_of(&root);

        for text in ["plan", "[[plan]]", " [[plan]]\n"] {
            assert_eq!(
                read_at(&ctx, &fresh, text).unwrap(),
                in_checkout("docs/plan.md", &id_at(&root, "docs/plan.md"), false),
                "{text:?}"
            );
        }
        assert_eq!(
            read_at(&ctx, &fresh, "draft").unwrap(),
            in_checkout("docs/draft.md", &id_at(&root, "docs/draft.md"), false),
            "a working-tree document resolves by its key"
        );
        let old = ctx_at(&root, &[], false);
        assert!(
            refusal(&old, json!({"action": "get", "id": "plan"}))
                .contains("no catalogued document"),
            "precondition: the old catalog does not know the document"
        );
    }
    /// Review Focus 6 (E4c2-R6): a key of a verb that still resolves it over the old catalog
    /// (`move`) is refused when the old catalog holds a stale row with that key beside the live
    /// one, holds no row with it, or holds one row whose file is gone (bug 9cc05c1207754967), even
    /// when the derived index holds the key once. Each refusal is the old resolver's, with the
    /// remedy of a checkout that keeps no rows and the 16-hex id. The key fields of every action
    /// of `DERIVED_WRITE_ACTIONS` reach their verb unresolved.
    #[test]
    fn a_write_by_a_derived_unique_key_is_refused_while_its_old_rows_are_two_none_or_gone() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let live = id_at(&root, "docs/plan.md");
        let stale = id_at(&root, "docs/old/plan.md");
        assert!(
            !root.join("docs/old/plan.md").exists(),
            "precondition: the stale row's file is gone"
        );

        let with_stale = ctx_at(
            &root,
            &[
                (&live, abs(&root, "docs/plan.md")),
                (&stale, abs(&root, "docs/old/plan.md")),
            ],
            true,
        );
        let no_row = ctx_at(&root, &[], true);
        let lone_stale = ctx_at(&root, &[(&stale, abs(&root, "docs/old/plan.md"))], true);
        for ctx in [&with_stale, &no_row, &lone_stale] {
            assert!(derived_checkout(ctx).unwrap().is_some(), "precondition");
            assert_eq!(
                read_at(ctx, &fresh_of(&root), "plan").unwrap(),
                in_checkout("docs/plan.md", &live, false),
                "precondition: the derived index holds the key once"
            );
            for action in DERIVED_WRITE_ACTIONS {
                for &field in key_fields(action) {
                    let mut args = json!({"action": action});
                    args[field] = json!("plan");
                    assert_eq!(
                        resolved(ctx, args).unwrap()[field],
                        json!("plan"),
                        "{action} {field}: reaches the verb unresolved"
                    );
                }
            }
        }

        // E6b-R25: this solo checkout keeps no old-catalog rows, so the remedy a new row can
        // clear names the step that needs none.
        let remedy = crate::librarian::tools::old_row::ROWS_STOPPED_REMEDY;
        assert_eq!(
            refusal(&with_stale, json!({"action": "move", "id": "plan"})),
            format!(
                "`id`: the key `plan` does not name one document: the key plan is held by \
                 2 documents (docs/old/plan.md, docs/plan.md); rename all but one, or \
                 exclude a subtree in .codescout/key-space.toml; name the one you mean by \
                 its 16-hex id instead, and if one of these files was moved or deleted, \
                 {remedy}"
            ),
        );
        assert_eq!(
            refusal(&no_row, json!({"action": "move", "id": "plan"})),
            format!(
                "`id`: no catalogued document of this repository has the key `plan`; if \
                 the file exists, {remedy}, or pass its 16-hex id"
            ),
        );
        assert_eq!(
            refusal(&lone_stale, json!({"action": "move", "id": "plan"})),
            format!(
                "`id`: the key `plan` names a catalogued document whose file \
                 docs/old/plan.md is not on disk; if it was moved or deleted, {remedy}, \
                 or pass the 16-hex id of the document you mean"
            ),
        );
        // `gather` reads, and it resolves over the old catalog on the derived path too: a read is
        // not refused for the gone file.
        assert_eq!(
            resolved(&lone_stale, json!({"action": "gather", "id": "plan"})).unwrap()["id"],
            json!(stale)
        );
    }

    /// The `doc` tool's answer to `args`, as an agent's call reaches it (the door, then the verb).
    async fn doc_tool(ctx: &ToolContext, args: Value) -> Result<Value> {
        use crate::librarian::tools::Tool;
        crate::librarian::tools::artifact::Artifact
            .call(ctx, args)
            .await
    }

    /// The recoverable refusal `doc_tool` gave, as `(message, hint)`.
    async fn doc_refusal(ctx: &ToolContext, args: Value) -> (String, Option<String>) {
        let err = doc_tool(ctx, args.clone())
            .await
            .expect_err("the call must be refused");
        let rec = err
            .downcast::<LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("{args}: a refusal must be recoverable, got: {e:#}"));
        (rec.message, rec.hint)
    }

    /// E6b-R25: on a checkout whose old-catalog rows are not kept, the R14 verbs that resolve a key
    /// through the old resolver (`move`, `rekey_prefix`, `gather`) refuse a key with no row naming
    /// the step that needs no row, never "run reindex and retry" alone: a reindex makes no row
    /// there. Nothing is written.
    // mutation: drop the `old_rows_maintained` arm of `resolve_one` (the remedy is then reindex's).
    #[tokio::test]
    async fn move_rekey_and_gather_by_key_on_a_stopped_checkout_name_a_step_not_reindex() {
        use crate::librarian::tools::old_row::ROWS_STOPPED_REMEDY;
        use crate::librarian::tools::testfixture::{catalog_snapshot, derived_ctx, plain};

        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = derived_ctx(plain(&root), &[]);
        assert!(
            !crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
            "precondition: a checkout whose rows are not kept"
        );
        let before = catalog_snapshot(&ctx, &root);

        for args in [
            json!({"action": "move", "id": "plan", "new_rel_path": "docs/moved.md"}),
            json!({"action": "rekey_prefix", "id": "plan", "from": "T", "to": "U"}),
            json!({"action": "rekey_prefix", "id": "plan", "from": "T", "to": "U", "force": true}),
            json!({"action": "gather", "id": "[[plan]]"}),
        ] {
            let (message, _) = doc_refusal(&ctx, args.clone()).await;
            assert_eq!(
                message,
                format!(
                    "`id`: no catalogued document of this repository has the key `plan`; if the \
                     file exists, {ROWS_STOPPED_REMEDY}, or pass its 16-hex id"
                ),
                "{args}"
            );
            assert!(
                message.contains("edit the files directly"),
                "{args}: {message}"
            );
            assert!(
                !message.contains("run librarian(action=\"reindex\") and retry"),
                "{message}"
            );
        }
        assert_eq!(catalog_snapshot(&ctx, &root), before, "nothing is written");
        assert!(root.join("docs/plan.md").exists() && !root.join("docs/moved.md").exists());
    }

    /// E6b-R25, E7c-1 R4: on a checkout whose old-catalog rows are not kept, a hex id with no row
    /// is refused by `move`, `graft` (its `from_id`, dry run and force), `gather` and
    /// `rekey_prefix` (preview and apply: no report) with the plain reason and a step that needs
    /// no row, and nothing is written: no row for the graft's `into_id` either. The step is named
    /// per verb.
    // mutation: make `old_row::refuse_rowless_if_stopped` answer `Ok(())` always.
    #[tokio::test]
    async fn move_graft_gather_and_rekey_by_hex_with_no_row_on_a_stopped_checkout_name_a_step() {
        use crate::librarian::tools::old_row::ROWS_STOPPED_REMEDY;
        use crate::librarian::tools::testfixture::{catalog_snapshot, derived_ctx, plain};

        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n"), ("docs/other.md", "# O\n")]);
        let (hex, other) = (id_at(&root, "docs/plan.md"), id_at(&root, "docs/other.md"));
        let ctx = derived_ctx(plain(&root), &[]);
        let before = catalog_snapshot(&ctx, &root);

        for (action, args) in [
            (
                "move",
                json!({"action": "move", "id": hex, "new_rel_path": "docs/moved.md"}),
            ),
            (
                "graft",
                json!({"action": "graft", "from_id": hex, "into_id": other}),
            ),
            (
                "graft",
                json!({"action": "graft", "from_id": hex, "into_id": other, "force": true}),
            ),
            ("gather", json!({"action": "gather", "id": hex})),
            (
                "rekey_prefix",
                json!({"action": "rekey_prefix", "id": hex, "from": "T", "to": "U"}),
            ),
            (
                "rekey_prefix",
                json!({"action": "rekey_prefix", "id": hex, "from": "T", "to": "U", "force": true}),
            ),
        ] {
            let (message, hint) = doc_refusal(&ctx, args.clone()).await;
            assert_eq!(
                message,
                format!(
                    "doc(action=\"{action}\"): the old catalog has no row for the id `{hex}`, and \
                     this checkout's rows are not kept: every checkout of its umbrellas reads its \
                     derived index"
                ),
                "{args}"
            );
            assert_eq!(
                hint,
                Some(format!(
                    "`{action}` needs an old-catalog row, and a reindex makes none here: \
                     {ROWS_STOPPED_REMEDY}. Nothing has been written."
                )),
                "{args}"
            );
            let hint = hint.expect("the refusal has a hint");
            assert!(hint.contains("edit the files directly"), "{action}: {hint}");
            assert!(hint.contains("`git mv`") && hint.contains("`codescout box repoint`"));
        }
        assert_eq!(catalog_snapshot(&ctx, &root), before, "nothing is written");
        assert!(root.join("docs/plan.md").exists() && !root.join("docs/moved.md").exists());
    }

    /// E6b-R25 applies only where rows are not kept: on a checkout that keeps them (an opted-in
    /// member of a mixed umbrella) and on a checkout that has not opted in, the R14 verbs'
    /// answers to a document with no row are today's, by key and by hex, and nothing is written.
    // mutation: drop the `old_rows_maintained` check from `refuse_rowless_if_stopped` (refuse
    // whenever the row is missing).
    #[tokio::test]
    async fn the_r14_refusals_are_unchanged_on_a_maintained_checkout() {
        use crate::librarian::tools::testfixture::{catalog_snapshot, mixed_umbrella};

        const REINDEX: &str = "run librarian(action=\"reindex\") and retry";
        let no_key = |key: &str| {
            format!(
                "`id`: no catalogued document of this repository has the key `{key}`; if the file \
                 exists, {REINDEX}, or pass its 16-hex id"
            )
        };
        // The answers to a hex id `hex` with no row, by action.
        async fn hex_answers(ctx: &ToolContext, hex: &str) -> Vec<String> {
            let mut out = Vec::new();
            for args in [
                json!({"action": "move", "id": hex, "new_rel_path": "docs/moved.md"}),
                json!({"action": "graft", "from_id": hex, "into_id": "fedcba9876543210"}),
                json!({"action": "graft", "from_id": hex, "into_id": "fedcba9876543210",
                       "force": true}),
                json!({"action": "gather", "id": hex}),
            ] {
                out.push(doc_refusal(ctx, args).await.0);
            }
            let preview = doc_tool(
                ctx,
                json!({"action": "rekey_prefix", "id": hex, "from": "T", "to": "U"}),
            )
            .await
            .expect("a rekey preview of an id with no row answers a report");
            out.push(format!("applied={}", preview["applied"]));
            out
        }
        let expected_hex = |hex: &str| {
            vec![
                format!("unknown id `{hex}`"),
                format!("unknown from_id `{hex}`"),
                format!("graft: unknown from_id `{hex}`"),
                format!(
                    "no augmentation for artifact '{hex}' — call doc(action=\"augment\") first"
                ),
                "applied=false".to_string(),
            ]
        };

        // A mixed umbrella's opted-in member: opted in, rows kept.
        let (_tmp, root, ctx) = mixed_umbrella(&[("docs/plan.md", "# Plan\n")]);
        assert!(crate::librarian::tools::derived_checkout(&ctx)
            .unwrap()
            .is_some());
        assert!(crate::librarian::tools::row_upkeep::old_rows_maintained(
            &ctx, &root
        ));
        let before = catalog_snapshot(&ctx, &root);
        for args in [
            json!({"action": "move", "id": "plan", "new_rel_path": "docs/moved.md"}),
            json!({"action": "rekey_prefix", "id": "plan", "from": "T", "to": "U"}),
            json!({"action": "gather", "id": "plan"}),
        ] {
            assert_eq!(
                doc_refusal(&ctx, args.clone()).await.0,
                no_key("plan"),
                "{args}"
            );
        }
        let hex = id_at(&root, "docs/plan.md");
        assert_eq!(hex_answers(&ctx, &hex).await, expected_hex(&hex));
        assert_eq!(catalog_snapshot(&ctx, &root), before, "nothing is written");

        // A checkout that has not opted in keeps its rows too: its answers are the same, and
        // nothing is written.
        let tmp = tempfile::tempdir().unwrap();
        let plain_root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        crate::librarian::derived::testkit::committed_checkout(
            &plain_root,
            &[("docs/plan.md", "# Plan\n")],
        );
        let ctx = ctx_at(
            &plain_root,
            &[(
                id_at(&plain_root, "docs/plan.md").as_str(),
                abs(&plain_root, "docs/plan.md"),
            )],
            true,
        );
        assert!(
            derived_checkout(&ctx).unwrap().is_none(),
            "precondition: not opted in"
        );
        assert!(crate::librarian::tools::row_upkeep::old_rows_maintained(
            &ctx,
            &plain_root
        ));
        let before = catalog_snapshot(&ctx, &plain_root);
        assert_eq!(
            doc_refusal(
                &ctx,
                json!({"action": "move", "id": "nothing-has-this", "new_rel_path": "x.md"})
            )
            .await
            .0,
            no_key("nothing-has-this"),
        );
        let hex = "0123456789abcdef";
        assert_eq!(hex_answers(&ctx, hex).await, expected_hex(hex));
        assert_eq!(
            catalog_snapshot(&ctx, &plain_root),
            before,
            "nothing is written"
        );
    }

    /// E6a-R2: a key (or a bracketed key, or a hex id) in the key fields of every write action of
    /// `DERIVED_WRITE_ACTIONS` reaches the verb as typed, with no old row to resolve it, on an
    /// opted-in checkout and in a context that does not read the derived index (the verb refuses
    /// that one, `derived_checkout_for_write`); an action outside the list is still resolved by the
    /// door.
    #[test]
    fn a_write_by_key_reaches_the_verb_unresolved() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let live = id_at(&root, "docs/plan.md");
        let rows = [(live.as_str(), abs(&root, "docs/plan.md"))];

        let open = ctx_at(&root, &rows, true);
        assert!(derived_checkout(&open).unwrap().is_some());
        // Each action's key fields: `id`, or `link`'s `src_id` and `dst_id`.
        let args_of = |action: &str, field: &str, typed: &str| {
            let mut args = json!({"action": action});
            args[field] = json!(typed);
            args
        };
        for action in DERIVED_WRITE_ACTIONS {
            for &field in key_fields(action) {
                for typed in ["plan", "[[plan]]", " plan ", live.as_str()] {
                    let args = resolved(&open, args_of(action, field, typed)).unwrap();
                    assert_eq!(
                        args[field],
                        json!(typed),
                        "{action} {field} {typed}: left as typed"
                    );
                }
                // No row at all: the door still has nothing to refuse.
                let no_row = ctx_at(&root, &[], true);
                assert_eq!(
                    resolved(&no_row, args_of(action, field, "plan")).unwrap()[field],
                    json!("plan"),
                    "{action} {field}"
                );
            }
        }
        assert_eq!(
            DERIVED_WRITE_ACTIONS.as_slice(),
            [
                "update",
                "delete",
                "append_entry",
                "event_create",
                "link",
                "augment",
                "update_entry"
            ]
        );
        // An action outside the list resolves at the door (`move` stays on the old resolver).
        assert_eq!(
            resolved(&open, json!({"action": "move", "id": "plan"})).unwrap()["id"],
            json!(live)
        );

        // A context that does not read the derived index leaves them to the verb too.
        let reads_old = ctx_at(&root, &rows, false);
        for action in DERIVED_WRITE_ACTIONS {
            for &field in key_fields(action) {
                assert_eq!(
                    resolved(&reads_old, args_of(action, field, "plan")).unwrap()[field],
                    json!("plan"),
                    "{action} {field}"
                );
            }
        }
    }

    /// E6b Task 9, R26: `append_entry`'s `id` reaches the verb as typed (a key, a bracketed key, a
    /// hex id), with or without an old row, and in a context that does not read the derived index.
    #[test]
    fn append_entry_keys_reach_the_verb_unresolved() {
        let (_tmp, root) = opted_in(&[("docs/log.md", "# Log\n")]);
        let live = id_at(&root, "docs/log.md");
        let rows = [(live.as_str(), abs(&root, "docs/log.md"))];

        for ctx in [
            ctx_at(&root, &rows, true),
            ctx_at(&root, &[], true),
            ctx_at(&root, &rows, false),
        ] {
            for typed in ["log", "[[log]]", " log ", live.as_str()] {
                let args = resolved(&ctx, json!({"action": "append_entry", "id": typed})).unwrap();
                assert_eq!(args["id"], json!(typed), "{typed}: left as typed");
            }
        }
    }

    /// E6b Task 10, R26: `event_create`'s `id`, each `also_mutates` item and a `superseded_by`
    /// target reach the verb as typed, with or without an old row, and in a context that does not
    /// read the derived index.
    #[test]
    fn event_create_nested_keys_reach_the_verb_unresolved() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n"), ("docs/other.md", "# O\n")]);
        let plan = id_at(&root, "docs/plan.md");
        let other = id_at(&root, "docs/other.md");
        let rows = [
            (plan.as_str(), abs(&root, "docs/plan.md")),
            (other.as_str(), abs(&root, "docs/other.md")),
        ];
        let args = |id: &str, target: &str, mutates: [&str; 2]| {
            json!({"action": "event_create", "id": id,
                   "event": {"kind": "superseded_by",
                             "payload": {"target_artifact_id": target},
                             "also_mutates": mutates}})
        };

        for ctx in [
            ctx_at(&root, &rows, true),
            ctx_at(&root, &[], true),
            ctx_at(&root, &rows, false),
        ] {
            let typed = args("[[plan]]", "other", ["[[other]]", plan.as_str()]);
            assert_eq!(
                resolved(&ctx, typed.clone()).unwrap(),
                typed,
                "left as typed"
            );
        }
    }

    /// E6b Task 11, R26: both of `link`'s key fields (`src_id` and `dst_id`, not only `id`) reach
    /// the verb as typed, with or without an old row, and in a context that does not read the
    /// derived index.
    #[test]
    fn link_keys_reach_the_verb_unresolved() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n"), ("docs/other.md", "# O\n")]);
        let plan = id_at(&root, "docs/plan.md");
        let other = id_at(&root, "docs/other.md");
        let rows = [
            (plan.as_str(), abs(&root, "docs/plan.md")),
            (other.as_str(), abs(&root, "docs/other.md")),
        ];
        let args = |src: &str, dst: &str| json!({"action": "link", "src_id": src, "dst_id": dst, "rel": "supersedes"});

        for ctx in [
            ctx_at(&root, &rows, true),
            ctx_at(&root, &[], true),
            ctx_at(&root, &rows, false),
        ] {
            for (src, dst) in [
                ("plan", "[[other]]"),
                (" [[plan]] ", other.as_str()),
                (plan.as_str(), "other"),
            ] {
                let typed = args(src, dst);
                assert_eq!(
                    resolved(&ctx, typed.clone()).unwrap(),
                    typed,
                    "left as typed"
                );
            }
        }
    }

    #[test]
    fn a_key_two_documents_share_is_refused_naming_both_and_not_reindex() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# A\n"), ("notes/plan.md", "# B\n")]);
        let ctx = ctx_at(&root, &[], true);
        let fresh = fresh_of(&root);

        let msg = read_refusal(&ctx, &fresh, "[[plan]]");
        assert_eq!(
            msg,
            "`id`: the key `plan` does not name one document in this checkout: `docs/plan.md`, \
         `notes/plan.md` share it; rename one of them"
        );
        assert!(!msg.contains("reindex"), "{msg}");
    }

    #[test]
    fn an_unknown_key_is_refused_naming_the_checkout() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = ctx_at(&root, &[], true);
        let fresh = fresh_of(&root);

        assert_eq!(
            read_refusal(&ctx, &fresh, "nothing"),
            "`id`: no committed or working-tree document of this checkout has the key `nothing`; \
         doc(action=\"find\") lists the keys"
        );
    }

    /// A file the key space keeps out of the index is refused with E3's text, not as unknown.
    #[test]
    fn a_key_outside_the_key_space_is_refused() {
        let (_tmp, root) = opted_in(&[
            (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
            ("contrib/vendor.md", "# Vendor\n"),
            ("docs/plan.md", "# Plan\n"),
        ]);
        let ctx = ctx_at(&root, &[], true);
        let fresh = fresh_of(&root);

        assert_eq!(
            read_refusal(&ctx, &fresh, "vendor"),
            "`id`: the key `vendor` belongs to a document that lies outside the key space \
         (.codescout/key-space.toml), so it has no key; use its 16-hex id instead"
        );
    }

    /// A qualified key is this checkout's only under the name its commit gives it.
    #[test]
    fn a_qualified_key_resolves_only_under_the_committed_name() {
        let (_tmp, root) = opted_in(&[
            (".codescout/repo.toml", "name = \"home\"\n"),
            ("docs/plan.md", "# Plan\n"),
        ]);
        let ctx = ctx_at(&root, &[], true);
        let fresh = fresh_of(&root);

        assert_eq!(
            read_at(&ctx, &fresh, "[[home/plan]]").unwrap(),
            in_checkout("docs/plan.md", &id_at(&root, "docs/plan.md"), false)
        );
        assert_eq!(
            read_refusal(&ctx, &fresh, "[[other/plan]]"),
            "`id`: `[[other/plan]]` names another repository; across repositories a citation is \
         report-only, so only a key of this repository can address a document here"
        );

        // With no committed name the index calls the repository `repo`, which names nothing.
        let (_tmp2, unnamed) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let ctx = ctx_at(&unnamed, &[], true);
        let fresh = fresh_of(&unnamed);
        assert!(
            read_refusal(&ctx, &fresh, "[[repo/plan]]").contains("names another repository"),
            "an unconfirmed name is not a committed one"
        );
    }

    /// A hex id with an old row reads the row's path; the old id is E3's for that path, which is
    /// the input for a row stored as the indexer spells it and not for a `//` spelling.
    #[test]
    fn a_hex_id_resolves_through_its_old_row_to_the_same_document() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let hex = id_at(&root, "docs/plan.md");
        let doubled = format!("{}//docs/plan.md", root.display());
        let ctx = ctx_at(
            &root,
            &[(&hex, abs(&root, "docs/plan.md")), (HEX, doubled)],
            true,
        );
        let fresh = fresh_of(&root);

        assert_eq!(
            read_at(&ctx, &fresh, &format!(" {hex}\t")).unwrap(),
            in_checkout("docs/plan.md", &hex, true)
        );
        assert_eq!(
            read_at(&ctx, &fresh, "plan").unwrap(),
            in_checkout("docs/plan.md", &hex, false),
            "the key and the hex id name one document"
        );
        assert_eq!(
            read_at(&ctx, &fresh, HEX).unwrap(),
            in_checkout("docs/plan.md", &hex, true),
            "the old id follows the path, not the row a `//` spelling holds"
        );
    }

    /// A hex id this checkout does not hold is refused naming the checkout and never `reindex`
    /// (E4a-R10): an old row inside the checkout for a file it does not hold, and an id that neither
    /// the old catalog nor any derived document's old id matches. The old path keeps its own text.
    #[tokio::test]
    async fn a_hex_id_this_checkout_does_not_hold_is_refused() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let gone = id_at(&root, "docs/gone.md");
        let ctx = ctx_at(&root, &[(&gone, abs(&root, "docs/gone.md"))], true);
        let fresh = fresh_of(&root);

        // An id naming no file of the checkout: a key, or the checkout that holds it. A row for a
        // file of this checkout that the index holds nothing for: neither names it.
        for (id, instead) in [
            (gone.as_str(), HEX_FILE_NOT_INDEXED_WHERE_INSTEAD),
            (HEX, HEX_NOT_HELD_WHERE_INSTEAD),
        ] {
            let msg = read_refusal(&ctx, &fresh, id);
            assert_eq!(
                msg,
                format!(
                    "`id`: the document with id `{id}` is not in this checkout's derived index: \
                     {instead}"
                )
            );
            assert!(!msg.contains("reindex"), "{msg}");
        }
        let gone_msg = read_refusal(&ctx, &fresh, gone.as_str());
        assert!(
            !gone_msg.contains("workspace="),
            "no remedy that cannot work: {gone_msg}"
        );

        // The old catalog's refusal of the same id is unchanged.
        let old = ctx_at(&root, &[], false);
        let old_text = crate::librarian::tools::get::call(&old, json!({"id": HEX}))
            .await
            .expect_err("the old catalog has no row")
            .downcast::<LibrarianRecoverableError>()
            .unwrap()
            .message;
        assert!(
            old_text.starts_with(&format!("unknown artifact id '{HEX}'")),
            "{old_text}"
        );
    }

    /// The refusal of a hex id whose row names a path the index holds no document for and does
    /// not skip depends on the root the path lies under, and is pinned by its full text. Under this
    /// checkout (the file is absent, committed and deleted from the working tree, or git-ignored)
    /// no other checkout holds it: the step is to name a document by its key. Under the main
    /// checkout of a worktree session (a file only main has) the main checkout may hold it, so the
    /// text also says to call it there.
    /// Mutation: swap the two constants at the `in_main` branch of `read_by_hex`.
    #[test]
    fn a_hex_id_of_a_path_the_index_holds_nothing_for_is_told_what_is_true_for_its_root() {
        let refused_with = |id: &str, instead: &str| {
            format!(
                "`id`: the document with id `{id}` is not in this checkout's derived index: \
                 {instead}"
            )
        };
        let own = "the file at its path may be deleted, git-ignored or behind a link out of the \
                   repository, so name a document of this checkout by its key (`doc(find)` lists \
                   them)";
        let main_only = "name a document of this checkout by its key (`doc(find)` lists them), or \
                         repeat the call with `workspace=<the checkout that holds it>`";

        // This checkout's own root: a row for a file that never existed, one committed and deleted
        // from the working tree, and one git ignores.
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n"), ("docs/del.md", "# Del\n")]);
        std::fs::remove_file(root.join("docs/del.md")).unwrap();
        std::fs::write(root.join("docs/ign.md"), "# Ign\n").unwrap();
        std::fs::create_dir_all(root.join(".git/info")).unwrap();
        std::fs::write(root.join(".git/info/exclude"), "docs/ign.md\n").unwrap();
        let rels = ["docs/gone.md", "docs/del.md", "docs/ign.md"];
        let rows: Vec<(String, String)> = rels
            .iter()
            .map(|rel| (id_at(&root, rel), abs(&root, rel)))
            .collect();
        let borrowed: Vec<(&str, String)> =
            rows.iter().map(|(i, a)| (i.as_str(), a.clone())).collect();
        let ctx = ctx_at(&root, &borrowed, true);
        let fresh = fresh_of(&root);
        for ((id, _), rel) in rows.iter().zip(rels) {
            assert_eq!(
                read_refusal(&ctx, &fresh, id),
                refused_with(id, own),
                "{rel}"
            );
        }

        // The main checkout's path in a worktree session: a file only main has, where the call can
        // be made, and a row of main for a file main does not have either, where it cannot.
        let (_tmp, main, wt, project) = linked_worktree(&[("docs/plan.md", "# Plan\n")]);
        std::fs::write(main.join("docs/only.md"), "# Only\n").unwrap();
        let id = id_at(&main, "docs/only.md");
        let stale = id_at(&main, "docs/stale.md");
        let ctx = worktree_ctx(
            &project,
            &[
                (&id, abs(&main, "docs/only.md")),
                (&stale, abs(&main, "docs/stale.md")),
            ],
        );
        let fresh = fresh_of(&wt);
        assert_eq!(
            read_refusal(&ctx, &fresh, &id),
            refused_with(&id, main_only)
        );
        assert_eq!(
            read_refusal(&ctx, &fresh, &stale),
            refused_with(&stale, own)
        );
    }

    /// E4a-R8: the worktree's row where the old catalog holds one for the path (its plain
    /// spelling chosen over a `//` one, as E3 chooses), else the id of the path under the main
    /// checkout, or under the git root of a plain session, whatever row the old catalog holds there.
    #[test]
    fn the_old_id_is_the_worktree_row_when_one_exists_else_the_main_id() {
        let tmp = tempfile::tempdir().unwrap();
        let main = git_root(tmp.path(), "repo");
        let wt = main.join(".worktrees/feat");
        let cat = Catalog::open_in_memory().unwrap();
        for (id, abs_path) in [
            ("wt-a", abs(&wt, "docs/a.md")),
            ("wt-a-doubled", format!("{}//docs/a.md", wt.display())),
            ("main-a", abs(&main, "docs/a.md")),
            ("main-b", abs(&main, "docs/b.md")),
        ] {
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(id)
                    .with_abs_path(abs_path)
                    .build(),
            )
            .unwrap();
        }
        let worktree = CurrentProject {
            abs_path: wt.clone(),
            git_root: wt.clone(),
            main_root: Some(main.clone()),
            umbrella: None,
        };
        let ctx = TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(worktree.clone()))
            .build();

        assert_eq!(old_id_for(&ctx, &worktree, "docs/a.md").unwrap(), "wt-a");
        assert_eq!(
            old_id_for(&ctx, &worktree, "docs/b.md").unwrap(),
            id_at(&main, "docs/b.md")
        );
        assert_eq!(
            old_id_for(&ctx, &worktree, "docs/new.md").unwrap(),
            id_at(&main, "docs/new.md")
        );
        let ids = old_ids(&ctx, &worktree).unwrap();
        assert_eq!(
            (ids.id_for("docs/a.md"), ids.id_for("docs/b.md")),
            ("wt-a".to_string(), id_at(&main, "docs/b.md")),
            "the batched form gives what the single one gives"
        );

        let session = plain(&main);
        assert_eq!(
            old_id_for(&ctx, &session, "docs/a.md").unwrap(),
            id_at(&main, "docs/a.md"),
            "a plain session has no worktree row to prefer"
        );
    }

    /// E4a-R14: `get` resolves its own `id` when the derived read is active, so `resolve_doc_refs`
    /// leaves it as given there, and only there (and in `update`, which has a derived arm): the `id`
    /// of an action with neither is still resolved through the old catalog, and a context without
    /// the derived read, or in a repository that has not opted in, resolves `get`'s key as E3 did.
    #[test]
    fn resolve_doc_refs_leaves_gets_id_alone_only_when_the_derived_read_is_active() {
        use crate::librarian::derived::testkit::committed_checkout;

        let (_tmp, root) = opted_in(&[("docs/conventions.md", "# C\n")]);
        let rows = [("id-conv", abs(&root, "docs/conventions.md"))];
        let derived = ctx_at(&root, &rows, true);
        assert!(
            derived_checkout(&derived).unwrap().is_some(),
            "precondition: the context reads this checkout's derived index"
        );
        for text in ["conventions", " [[conventions]]", "nothing"] {
            let out = resolved(&derived, json!({"action": "get", "id": text})).unwrap();
            assert_eq!(out["id"], text, "get's id is left as given: {text:?}");
        }
        // `update` and `append_entry` have a derived arm: their key is left to the verb (E6a-R2,
        // E6b Task 9).
        for text in ["conventions", " [[conventions]]"] {
            let out = resolved(&derived, json!({"action": "update", "id": text})).unwrap();
            assert_eq!(out["id"], text, "update {text:?}");
            let out = resolved(&derived, json!({"action": "append_entry", "id": text})).unwrap();
            assert_eq!(out["id"], text, "append_entry {text:?}");
        }

        // Without the derived read, the same repository resolves get's key as E3 did.
        let old = ctx_at(&root, &rows, false);
        assert_eq!(
            resolved(&old, json!({"action": "get", "id": "conventions"})).unwrap()["id"],
            "id-conv"
        );

        // A repository that has not opted in (no ignore line) resolves it as E3 did too.
        let tmp = tempfile::tempdir().unwrap();
        let plain_repo = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&plain_repo, &[("docs/conventions.md", "# C\n")]);
        let not_opted_in = ctx_at(
            &plain_repo,
            &[("id-conv", abs(&plain_repo, "docs/conventions.md"))],
            true,
        );
        assert!(
            derived_checkout(&not_opted_in).unwrap().is_none(),
            "precondition: the repository has not opted in"
        );
        assert_eq!(
            resolved(&not_opted_in, json!({"action": "get", "id": "conventions"})).unwrap()["id"],
            "id-conv"
        );
    }
    /// `artifact_id` ([`id_aliases`]) takes `id`'s derived-read exemption: with the derived read
    /// active, `event_list` and `state_at` leave it as given (`with_subject` resolves it over the
    /// index), and without it the old catalog resolves it, as it resolves `id`.
    // mutation: drop the `id_aliases(&action).contains(&field)` half of the exemption.
    #[test]
    fn artifact_id_is_left_as_given_only_when_the_derived_read_is_active() {
        let (_tmp, root) = opted_in(&[("docs/conventions.md", "# C\n")]);
        let rows = [("id-conv", abs(&root, "docs/conventions.md"))];
        let derived = ctx_at(&root, &rows, true);
        assert!(
            derived_checkout(&derived).unwrap().is_some(),
            "precondition: the context reads this checkout's derived index"
        );
        let old = ctx_at(&root, &rows, false);
        for action in ["event_list", "state_at"] {
            for text in ["conventions", "[[conventions]]", "nothing"] {
                let out =
                    resolved(&derived, json!({"action": action, "artifact_id": text})).unwrap();
                assert_eq!(out["artifact_id"], text, "{action} {text:?}");
            }
            let out = resolved(
                &old,
                json!({"action": action, "artifact_id": "conventions"}),
            )
            .unwrap();
            assert_eq!(out["artifact_id"], "id-conv", "{action}");
        }
    }

    /// E4b2-R3: every action of `DERIVED_READ_ACTIONS` takes its `id` as given when the call reads
    /// the derived index, where the old resolver refuses a key of a document it has no row for. An
    /// action that is not in the list is resolved by the old resolver in a derived context too: that
    /// holds for `move`; the actions that have a derived arm are in `DERIVED_WRITE_ACTIONS`. An action joins the list in the commit that makes its call `with_subject`
    /// (the pin below then fails, and its author moves the action's assertion to the listed half).
    #[test]
    fn only_the_listed_actions_keep_their_id_as_given_in_a_derived_context() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let derived = ctx_at(&root, &[], true);
        let old = ctx_at(&root, &[], false);
        assert!(
            derived_checkout(&derived).unwrap().is_some()
                && derived_checkout(&old).unwrap().is_none(),
            "precondition: one context reads the derived index, the other does not"
        );

        for action in DERIVED_READ_ACTIONS {
            for text in ["plan", " [[plan]]"] {
                let out = resolved(&derived, json!({"action": action, "id": text})).unwrap();
                assert_eq!(out["id"], text, "{action}: the key is left as given");

                let msg = refusal(&old, json!({"action": action, "id": text}));
                assert!(
                    msg.contains("no catalogued document"),
                    "{action} {text:?}: the old resolver refuses a key it has no row for: {msg}"
                );
            }
            // A missing `id` is left for the verb's own error.
            let out = resolved(&derived, json!({"action": action})).unwrap();
            assert!(out.get("id").is_none(), "{action}");
        }

        // `event_list` (E4b-2 Task 4), `graph` (Task 5) and `state_at` (Task 6) are listed: their
        // tools resolve the key over the index; the loop above shows the old resolver refusing it
        // without a derived checkout, which is the contrast of the exemption.
        for listed in ["event_list", "graph", "state_at"] {
            assert!(
                DERIVED_READ_ACTIONS.contains(&listed),
                "{listed} reads the derived index through with_subject"
            );
        }

        // Not in the list: the tool does not read the index, so it must still get an id. With a
        // row for the document, the old resolver gives it in a derived context too.
        let row = [("id-plan", abs(&root, "docs/plan.md"))];
        let derived_with_row = ctx_at(&root, &row, true);
        let action = "move";
        assert!(
            !DERIVED_READ_ACTIONS.contains(&action) && !DERIVED_WRITE_ACTIONS.contains(&action),
            "{action} is listed: move its assertion here to the listed half, with its own test"
        );
        assert!(
            refusal(&derived, json!({"action": action, "id": "plan"}))
                .contains("no catalogued document"),
            "{action}: a key the old catalog lacks is refused by the old resolver"
        );
        let out = resolved(&derived_with_row, json!({"action": action, "id": "plan"})).unwrap();
        assert_eq!(
            out["id"], "id-plan",
            "{action}: the old resolver resolves the key"
        );
    }

    /// What the exemption leaves as given resolves over the index: `with_subject` takes a key, bare
    /// or in the grammar, of a document the old catalog has no row for (action-independent: the
    /// tool that calls it is not part of the call).
    #[tokio::test]
    async fn with_subject_resolves_a_key_the_old_catalog_lacks() {
        use crate::librarian::tools::derived_read::{with_subject, Read};

        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let derived = ctx_at(&root, &[], true);
        for text in ["plan", "[[plan]]"] {
            let got = with_subject(&derived, text, |_, _, _| Ok(()))
                .await
                .unwrap();
            let Read::Derived { target, .. } = got else {
                panic!("{text:?} reads the index: {got:?}");
            };
            assert_eq!(
                (
                    target.rel_path.as_str(),
                    target.old_id.as_str(),
                    target.hex_input
                ),
                ("docs/plan.md", id_at(&root, "docs/plan.md").as_str(), false)
            );
        }
    }

    #[test]
    fn a_project_that_is_not_a_git_repository_has_no_derived_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
        std::fs::create_dir_all(&root).unwrap();
        let ctx = ctx_at(&root, &[], true);
        assert!(derived_checkout(&ctx).unwrap().is_none());

        // A `.git` directory that holds no repository, the shape of the old-path fixtures: git2
        // reports it as not found, so it reads the old catalog rather than failing the call.
        std::fs::create_dir_all(root.join(".git")).unwrap();
        assert!(derived_checkout(&ctx).unwrap().is_none());

        // No current project at all.
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_derived_reads()
            .build();
        assert!(derived_checkout(&ctx).unwrap().is_none());

        // An opted-in repository, read by a context built without the derived read.
        let (_tmp2, repo) = opted_in(&[("docs/a.md", "# A\n")]);
        assert!(derived_checkout(&ctx_at(&repo, &[], false))
            .unwrap()
            .is_none());
        assert_eq!(
            derived_checkout(&ctx_at(&repo, &[], true))
                .unwrap()
                .map(|p| p.git_root.clone()),
            Some(repo),
            "positive control: the same repository with the derived read"
        );
    }

    /// A member checkout's old ids are the ids of its own paths: no worktree map is read.
    // mutation: join the rel path to another root; read a worktree map.
    #[test]
    fn old_ids_for_a_root_are_the_ids_of_its_paths() {
        let root = Path::new("/srv/member");
        let ids = OldIds::for_root(root);
        assert_eq!(
            ids.id_for("docs/plan.md"),
            artifact_id_from_abs(&root.join("docs/plan.md"))
        );
        assert_ne!(ids.id_for("docs/plan.md"), ids.id_for("docs/other.md"));
    }

    /// A repository opts in by the line committed in its root `.gitignore` at `HEAD` (E4a-R17, I-1),
    /// not by what git ignores: a line only in the working tree, a broader committed rule that also
    /// ignores the four names, or a near miss of the line does not opt it in. None of these cases
    /// asks libgit2's ignore rules, so the answer does not depend on the machine's global excludes.
    // mutation: decide by `is_path_ignored`; read the working-tree `.gitignore`; compare a line
    // untrimmed; refuse an unborn `HEAD` instead of reading the old catalog.
    #[test]
    fn a_repository_opts_in_only_by_the_line_committed_in_its_gitignore() {
        use crate::librarian::derived::guard::IGNORE_LINE;
        use crate::librarian::derived::testkit::{committed_checkout, git};

        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let opted = |root: &Path| {
            derived_checkout(&ctx_at(root, &[], true))
                .unwrap()
                .is_some()
        };
        let commit_gitignore = |root: &Path, text: &str| {
            std::fs::write(root.join(".gitignore"), text).unwrap();
            git(root, &["add", ".gitignore"]);
            git(
                root,
                &[
                    "-c",
                    "user.name=T",
                    "-c",
                    "user.email=t@example.invalid",
                    "commit",
                    "--quiet",
                    "-m",
                    "gitignore",
                ],
            );
        };

        let root = base.join("no-line");
        committed_checkout(&root, &[("docs/a.md", "# A\n")]);
        assert!(!opted(&root), "no .gitignore at all");

        std::fs::write(root.join(".gitignore"), format!("{IGNORE_LINE}\n")).unwrap();
        assert!(
            !opted(&root),
            "the line is only in the working tree, not committed"
        );

        let root = base.join("broader-rule");
        committed_checkout(
            &root,
            &[(".gitignore", "/.codescout/*\n"), ("docs/a.md", "# A\n")],
        );
        assert!(
            git2::Repository::open(&root)
                .unwrap()
                .is_path_ignored(".codescout/derived.db-wal")
                .unwrap(),
            "precondition: the broader rule makes git ignore the catalog's names"
        );
        assert!(!opted(&root), "a broader committed rule is not the line");

        let root = base.join("catalog-only");
        committed_checkout(
            &root,
            &[
                (".gitignore", "/.codescout/derived.db\n"),
                ("docs/a.md", "# A\n"),
            ],
        );
        assert!(
            !opted(&root),
            "a line for the catalog alone is not the line"
        );

        commit_gitignore(&root, &format!("target/\n{IGNORE_LINE}  \r\n"));
        assert!(
            opted(&root),
            "positive control: the committed line, with trailing whitespace and a CRLF ending"
        );
        std::fs::write(root.join(".gitignore"), "target/\n").unwrap();
        assert!(
            opted(&root),
            "a working-tree edit that drops the line does not opt out until it is committed"
        );

        let root = base.join("unborn");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "--quiet"]);
        std::fs::write(root.join(".gitignore"), format!("{IGNORE_LINE}\n")).unwrap();
        assert!(
            !opted(&root),
            "an unborn HEAD has no committed .gitignore: the old catalog answers"
        );
    }

    /// An id copied from a derived `find` (the old id of a document the old catalog has no row
    /// for) resolves to that document.
    #[test]
    fn a_hex_id_with_no_old_row_resolves_through_old_id_for() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n"), ("docs/other.md", "# O\n")]);
        let ctx = ctx_at(&root, &[], true);
        let fresh = fresh_of(&root);

        let hex = id_at(&root, "docs/plan.md");
        assert_eq!(
            read_at(&ctx, &fresh, &hex).unwrap(),
            in_checkout("docs/plan.md", &hex, true)
        );
    }

    /// E4a-R18: a row of another repository, or of another worktree of this one, is served by the
    /// old path for the call (ids from `scope=umbrella|all` stay valid).
    #[test]
    fn a_hex_id_of_an_old_row_outside_this_checkout_uses_the_old_path() {
        let (_tmp, root) = opted_in(&[("docs/plan.md", "# Plan\n")]);
        let elsewhere = root.parent().unwrap().join("other-repo");
        let other_worktree = root.join(".worktrees/feat");
        let wt_id = "fedcba9876543210";
        let ctx = ctx_at(
            &root,
            &[
                (HEX, abs(&elsewhere, "docs/plan.md")),
                (wt_id, abs(&other_worktree, "docs/plan.md")),
            ],
            true,
        );
        let fresh = fresh_of(&root);

        for (text, id) in [(format!(" {HEX}\n"), HEX), (wt_id.to_string(), wt_id)] {
            assert_eq!(
                read_at(&ctx, &fresh, &text).unwrap(),
                ReadResolution::OldCatalog { id: id.to_string() },
                "{text:?}"
            );
        }
    }

    /// A file the index keeps in `skipped` has no document, but it is a file of this checkout, so
    /// its hex id is served by the old path (E4a-R18: a hex id keeps working), for every reason a
    /// file is skipped. Refusing it as "not in this checkout's derived index" would be false.
    #[test]
    fn a_hex_id_of_a_document_the_index_skips_uses_the_old_path() {
        let (_tmp, root) = opted_in(&[
            (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
            ("contrib/vendor.md", "# Vendor\n"),
            ("docs/plan.md", "# Plan\n"),
        ]);
        #[cfg(unix)]
        {
            use crate::librarian::derived::testkit::git;
            std::os::unix::fs::symlink("plan.md", root.join("docs/link.md")).unwrap();
            git(&root, &["add", "-A"]);
            git(
                &root,
                &[
                    "-c",
                    "user.name=T",
                    "-c",
                    "user.email=t@example.invalid",
                    "commit",
                    "--quiet",
                    "-m",
                    "a symlink",
                ],
            );
        }
        let mut skipped = vec!["contrib/vendor.md"];
        if cfg!(unix) {
            skipped.push("docs/link.md");
        }
        let rows: Vec<(String, String)> = skipped
            .iter()
            .map(|rel| (id_at(&root, rel), abs(&root, rel)))
            .collect();
        let rows: Vec<(&str, String)> = rows
            .iter()
            .map(|(id, p)| (id.as_str(), p.clone()))
            .collect();
        let ctx = ctx_at(&root, &rows, true);
        let fresh = fresh_of(&root);

        for rel in skipped {
            assert!(
                query::document_at(&fresh.conn, rel).unwrap().is_none()
                    && query::is_skipped(&fresh.conn, rel).unwrap(),
                "precondition: the index skips {rel}"
            );
            let id = id_at(&root, rel);
            assert_eq!(
                read_at(&ctx, &fresh, &id).unwrap(),
                ReadResolution::OldCatalog { id: id.clone() },
                "{rel}"
            );
        }
    }

    /// A derived-reading context for `project`, its old catalog holding `rows`.
    fn worktree_ctx(project: &CurrentProject, rows: &[(&str, String)]) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        for (id, abs_path) in rows {
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(id)
                    .with_abs_path(abs_path.clone())
                    .build(),
            )
            .unwrap();
        }
        TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(project.clone()))
            .with_derived_reads()
            .build()
    }

    /// In a linked-worktree session the old row of a hex id is most often the main checkout's: it
    /// resolves through `main_root`, and its old id is the worktree's row where one exists.
    #[test]
    fn a_hex_id_of_a_main_row_resolves_in_a_worktree_session() {
        let (_tmp, main, wt, project) =
            linked_worktree(&[("docs/plan.md", "# Plan\n"), ("docs/b.md", "# B\n")]);
        let plan_main = id_at(&main, "docs/plan.md");
        let b_main = id_at(&main, "docs/b.md");
        let b_wt = id_at(&wt, "docs/b.md");
        let ctx = worktree_ctx(
            &project,
            &[
                (&plan_main, abs(&main, "docs/plan.md")),
                (&b_main, abs(&main, "docs/b.md")),
                (&b_wt, abs(&wt, "docs/b.md")),
            ],
        );
        let fresh = fresh_of(&wt);

        assert_eq!(
            read_at(&ctx, &fresh, &plan_main).unwrap(),
            in_checkout("docs/plan.md", &plan_main, true),
            "a main row resolves through main_root"
        );
        for id in [&b_main, &b_wt] {
            assert_eq!(
                read_at(&ctx, &fresh, id).unwrap(),
                in_checkout("docs/b.md", &b_wt, true),
                "the worktree's row is the old id of a document it forked"
            );
        }
    }

    /// In a linked-worktree session an id with no old row matches the old id E4a-R8 gives: the id
    /// of the path under the main checkout, for a committed document and for one only the
    /// worktree's working tree holds. It also matches the id of the worktree's own path, the id
    /// `ensure_old_row` inserts there and a rowless `create` answers (T12-I1). An id of no
    /// document's path is refused.
    #[test]
    fn a_hex_id_with_no_old_row_resolves_through_old_id_for_in_a_worktree_session() {
        let (_tmp, main, wt, project) = linked_worktree(&[("docs/plan.md", "# Plan\n")]);
        std::fs::write(wt.join("docs/draft.md"), "# Draft\n").unwrap();
        let ctx = worktree_ctx(&project, &[]);
        let fresh = fresh_of(&wt);

        for rel in ["docs/plan.md", "docs/draft.md"] {
            for id in [id_at(&main, rel), id_at(&wt, rel)] {
                assert_eq!(
                    read_at(&ctx, &fresh, &id).unwrap(),
                    in_checkout(rel, &id, true),
                    "{rel} {id}"
                );
            }
        }
        assert!(
            read_refusal(&ctx, &fresh, &id_at(&wt, "docs/missing.md"))
                .contains("is not in this checkout's derived index"),
            "an id of no document's path is refused"
        );
    }

    /// A repository git cannot open (here its config does not parse) is a recoverable refusal,
    /// never the old path, and its text is fixed: no absolute path, nothing git2 wrote.
    #[test]
    fn a_repository_git_cannot_open_is_refused_naming_no_path() {
        let (_tmp, root) = opted_in(&[("docs/a.md", "# A\n")]);
        std::fs::write(
            root.join(".git/config"),
            "[core\n\trepositoryformatversion = x\n",
        )
        .unwrap();
        let ctx = ctx_at(&root, &[], true);

        let err = derived_checkout(&ctx).expect_err("an unreadable repository is not the old path");
        let msg = err
            .downcast::<LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("the refusal must be recoverable, got: {e:#}"))
            .message;
        assert!(
            msg.starts_with("git cannot open the repository of this checkout (git2 error class "),
            "{msg}"
        );
        assert!(!msg.contains('/'), "no path in the refusal: {msg}");
    }
}
