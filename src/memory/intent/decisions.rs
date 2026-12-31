//! The decision verbs of the box core: `supersede`, `reaffirm`, and the `--anchor` of `add`.
//!
//! A decision is an entry of kind `decision` in a box whose readme declares that kind and the
//! status `superseded` with the class `terminal`. These functions write through the same
//! [`DocDoor`] as the other box functions, so the guards of `doc` apply unchanged, and they are
//! command-line verbs: the anchors reach the file through [`DocDoor::set_anchors`], which only
//! the command-line door implements.
//!
//! Every pre-check of a verb runs before its first write, so a refusal leaves every file as it
//! was. Only the writes themselves can leave a half-done state, and then the error names the
//! entry that was written and the command that finishes the job.
//!
//! No verb commits. The caller prints the one `git` line that commits every file written
//! (`cli::boxes::write`), so a cross-box supersession is one commit and never publishes the new
//! decision before its target is closed.

use std::collections::BTreeSet;

use anyhow::Result;
use serde_json::{json, Value};

use super::boxes::{
    box_declarations, entry_section, file_entry_in, locate_entry, refuse, rewrite_entry,
    AddContext, Declared, DocDoor, LiveDuplicate, NearVerb, NewBoxEntry,
};
use super::text::append_to_section;
use crate::error::RecoverableError;
use crate::librarian::identity::key::Key;
use crate::librarian::kg::repo_graph::RepoGraph;
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::anchor::{
    prepare_exact, prepare_with_notes, PrepareError, PreparedAnchors,
};
use crate::librarian::lifecycle::collection::{load_collection_dir, resolve};
use crate::librarian::lifecycle::entry::parse_entry;
use crate::librarian::lifecycle::file_contract::PlannedFile;
use crate::librarian::lifecycle::layout::{place, Role};
use crate::librarian::lifecycle::timeline::load::{
    is_missing_on_disk, load_for_box_in, repo_markdown, superseded_by_line, DocSet, KeyIndex,
    Resolution,
};
use crate::librarian::lifecycle::timeline::{has_left_force, in_force, is_proposed};
use crate::librarian::lifecycle::write::read_entry_ignoring_anchors;
use crate::librarian::read_door;
use crate::markdown::frontmatter;

/// The entry kind of a decision.
const DECISION: &str = crate::librarian::lifecycle::timeline::load::DECISION_KIND;
/// The status a decision ends in when a successor replaces it.
pub(crate) const SUPERSEDED: &str = "superseded";

/// The message of a refusal, or the one-line text of any other failure.
fn reason_of(e: &anyhow::Error) -> String {
    match e.downcast_ref::<RecoverableError>() {
        Some(r) => r.message.clone(),
        None => e.to_string(),
    }
    .lines()
    .map(str::trim)
    .filter(|l| !l.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

/// `targets` as anchors, hashed from the files as they are in `HEAD`. Refused, with no write made,
/// at the first target that cannot be anchored (the refusal names it). When `exact` is true (re-hashing
/// already-stored anchors), symbol lookup is exact-only so a deleted top-level symbol never silently
/// rebinds to a nested method of the same name. `hint_for` supplies an optional hint matched to the
/// specific [`PrepareError`].
fn prepared(
    root: &std::path::Path,
    targets: &[String],
    exact: bool,
    hint_for: impl FnOnce(&PrepareError) -> Option<String>,
) -> Result<PreparedAnchors> {
    let result = if exact {
        prepare_exact(root, targets).map(|anchors| PreparedAnchors {
            anchors,
            resolved: Vec::new(),
        })
    } else {
        prepare_with_notes(root, targets)
    };
    result.map_err(|e| match hint_for(&e) {
        Some(hint) => refuse(e.to_string(), hint),
        None => RecoverableError::new(e.to_string()).into(),
    })
}

/// Format resolved `(given, resolved)` anchor pairs into `"understood"` lines matching the box
/// convention (`<field>: <given> read as <resolved>`).
fn anchor_understood_notes(resolved: &[(String, String)]) -> Vec<String> {
    resolved
        .iter()
        .map(|(given, canonical)| format!("anchor: {given} read as {canonical}"))
        .collect()
}

/// Append `extra` notes to `answer["understood"]` (preserving existing entries and order, without
/// duplicates). Does nothing when `extra` is empty.
fn attach_understood(answer: &mut Value, extra: Vec<String>) {
    if extra.is_empty() {
        return;
    }
    let mut combined: Vec<String> = answer["understood"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    for note in extra {
        if !combined.contains(&note) {
            combined.push(note);
        }
    }
    answer["understood"] = json!(combined);
}

/// The hint of an anchor that cannot be written because the file is not committed as it is.
const COMMIT_THE_TARGET: &str =
    "an anchor names a file that is committed as it is: commit the file first, then repeat the call";

/// Attach [`COMMIT_THE_TARGET`] only when the refusal is about uncommitted git state
/// (`Untracked` or `Differs`). When the file already equals `HEAD` (e.g. symbol/heading/segment
/// not found or ambiguous), leave the commit hint out.
fn commit_hint_if_needed(err: &PrepareError) -> Option<String> {
    err.needs_commit().then(|| COMMIT_THE_TARGET.to_string())
}

/// Hint for a stored anchor that could not be re-hashed during `reaffirm`:
/// - `Untracked` / `Differs`: commit first, or replace the stored anchors.
/// - `Anchor` / `Missing` / `Outside` / `Ignored`: the stored target itself needs replacing.
/// - `Unwatched` / `Git` / `Unreadable`: the error text already states the cause/fix; omit
///   misleading commit or replacement advice.
fn stored_anchor_hint(box_key: &str, entry_key: &str, err: &PrepareError) -> Option<String> {
    if err.needs_commit() {
        Some(format!(
            "commit the target, then repeat the call; or replace the stored anchors with those \
             the entry should keep: codescout box {box_key} reaffirm {entry_key} --anchor \
             <target>; a target is hashed from a file committed as it is"
        ))
    } else if matches!(
        err,
        PrepareError::Anchor { .. }
            | PrepareError::Missing { .. }
            | PrepareError::Outside { .. }
            | PrepareError::Ignored { .. }
    ) {
        Some(format!(
            "replace the stored anchors with those the entry should keep: codescout box \
             {box_key} reaffirm {entry_key} --anchor <target>"
        ))
    } else {
        None
    }
}

/// That the box `key`, which declares `declared`, does not take entries of `kind`, or `None`.
fn undeclared_kind(key: &str, declared: &Declared, kind: &str) -> Option<String> {
    (!declared.entry_kinds.iter().any(|k| k == kind)).then(|| {
        format!(
            "box `{key}` does not declare the entry kind `{kind}` (it declares: {})",
            declared.entry_kinds.join(", ")
        )
    })
}

/// The refusal of `--anchor` for an entry of `kind` in a box that anchors other kinds, or `None`.
fn unanchored(declared: &Declared, kind: &str) -> Option<anyhow::Error> {
    if declared.anchored_kinds.iter().any(|k| k == kind) {
        return None;
    }
    let anchored = declared
        .anchored_kinds
        .iter()
        .map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(", ");
    Some(refuse(
        format!("`--anchor` is only for a kind this box anchors ({anchored}), and this entry is of kind `{kind}`"),
        format!("leave --anchor out, or file an entry of kind {anchored}"),
    ))
}

/// Why no entry of the box `key`, which declares `declared`, can end as superseded, or `None`. The
/// box of the new entry and the box of each old one are asked the same. The text names the line of
/// the readme to add.
fn undeclared_status(key: &str, declared: &Declared) -> Option<String> {
    let readme = format!("{}/readme.md", declared.dir);
    match declared.statuses.get(SUPERSEDED).map(String::as_str) {
        Some("terminal") => None,
        Some(class) => Some(format!(
            "box `{key}` declares `{SUPERSEDED}` as a `{class}` status, not a terminal one; make \
             the line `{SUPERSEDED}: terminal` under `statuses:` in {readme}"
        )),
        None => Some(format!(
            "box `{key}` does not declare the status `{SUPERSEDED}`; add the line \
             `{SUPERSEDED}: terminal` under `statuses:` in {readme}"
        )),
    }
}

/// An entry that a supersession replaces: where its file is and which box holds it.
struct Old {
    key: String,
    /// The kind of the entry, which the entry that replaces it takes.
    kind: String,
    /// The names of the declared fields it has a value for.
    fields: Vec<String>,
    rel_path: String,
    /// The key of the collection that holds the file (an archived stream folder included).
    box_key: String,
    /// The catalog id of the file.
    id: String,
}

/// Each of `olds` (an entry key) as the one entry it names, in any box of the repository,
/// archived stream folders included. Refused, naming the key: a key that names no file or more
/// than one (an ambiguous key names every file it fits), a file that is not an entry of a box, an
/// entry of a kind its box does not supersede (`CollectionSchema::superseded_kinds`), an entry that
/// has left force, a box that does not declare
/// `superseded: terminal`, and a file the catalog has no row for (`doc` could not close it).
/// Reads only: nothing is written.
async fn resolve_olds(door: &dyn DocDoor, olds: &[&str], new_dir: &str) -> Result<Vec<Old>> {
    let root = door.root();
    let listed = repo_markdown(root)?;
    let mut index = KeyIndex::from_paths(listed.clone());
    index.prune_missing_many(|rel_path| is_missing_on_disk(&root.join(rel_path)));
    // The folder of each old, so that one load reads each box once.
    let mut placed = Vec::new();
    for old in olds {
        let key = Key::parse(old).map_err(|_| {
            refuse(
                format!("`{old}` is not an entry key (lowercase letters, digits and dashes)"),
                "name the decision by its full key: the file name without `.md`",
            )
        })?;
        let path = match index.resolve(&key) {
            Resolution::One(path) => path.to_string(),
            Resolution::Many(paths) => {
                return Err(refuse(
                    format!(
                        "the key `{old}` names {} files: {}; a supersession needs a key that \
                         names one",
                        paths.len(),
                        paths.join(", ")
                    ),
                    "rename one of the files so that its key is its own, then repeat the call",
                ))
            }
            Resolution::None => {
                return Err(refuse(
                    format!("no entry of this repository has the key `{old}`"),
                    "name the decision by its full key (the file name without `.md`); \
                     `codescout box <key> decisions` lists the keys of a box",
                ))
            }
        };
        match place(&path) {
            Some(Ok(p)) if p.role == Role::Entry => placed.push((key, path, p)),
            _ => {
                return Err(refuse(
                    format!("`{old}` ({path}) is not an entry of a box"),
                    "a supersession replaces an entry of a box",
                ))
            }
        }
    }
    let dirs: BTreeSet<String> = placed
        .iter()
        .map(|(_, _, p)| p.collection_dir.clone())
        .chain(std::iter::once(new_dir.to_string()))
        .collect();
    let dirs: Vec<String> = dirs.into_iter().collect();
    let set: DocSet = load_for_box_in(&RepoGraph::new(root), listed, &dirs)?;
    let mut resolved = Vec::new();
    for (key, path, placement) in placed {
        let doc = set.doc_of(&key).map_err(|_| {
            refuse(
                format!("`{key}` ({path}) could not be read as a document"),
                "fix the file, then repeat the call",
            )
        })?;
        let meta = doc.meta.as_ref().ok_or_else(|| {
            refuse(
                format!("`{key}` ({path}) does not read as an entry"),
                format!(
                    "run `codescout box {} check` to see what is wrong with it",
                    placement.address.hint_target()
                ),
            )
        })?;
        let collection = load_collection_dir(root, &placement.collection_dir).map_err(|e| {
            refuse(
                format!("the box of `{key}` cannot be loaded: {e}"),
                "fix the box",
            )
        })?;
        let schema = collection.schema();
        let kinds = schema.superseded_kinds();
        let kind = meta.entry_kind.as_str();
        if schema.entry_kinds.iter().any(|k| k == kind) && !kinds.contains(&kind) {
            let kinds = kinds
                .iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(refuse(
                format!(
                    "`{key}` is an entry of kind `{kind}`, and its box supersedes only entries of \
                     kind {kinds}"
                ),
                format!(
                    "file the new entry with `add`, then `codescout box {} close {key} {SUPERSEDED}`",
                    placement.address.hint_target()
                ),
            ));
        }
        if is_proposed(meta) {
            return Err(refuse(
                format!(
                    "`{key}` is not in force yet: its status is `{}`",
                    meta.status
                ),
                "a proposed decision has not entered force; `accept` or `drop` it instead of superseding it",
            ));
        }
        // `done` and `adopted` close a decision that still holds. Any other kind that is closed is
        // over, and its outcome (`fixed`, `retracted`) stays.
        let over = kind != DECISION
            && schema.statuses.get(&meta.status).map(|class| class.word()) == Some("terminal");
        if over || !in_force(meta) {
            let list = if kind == DECISION {
                "decisions"
            } else {
                "list"
            };
            return Err(refuse(
                format!(
                    "`{key}` has left force already: its status is `{}`",
                    meta.status
                ),
                format!(
                    "name an entry in force; `codescout box {} {list}` lists them",
                    placement.address.hint_target()
                ),
            ));
        }
        let declared = Declared {
            dir: placement.collection_dir.clone(),
            entry_kinds: schema.entry_kinds.clone(),
            default_kind: schema.default_kind().map(String::from),
            anchored_kinds: schema.anchored().into_iter().map(String::from).collect(),
            statuses: schema
                .statuses
                .iter()
                .map(|(word, class)| (word.clone(), class.word().to_string()))
                .collect(),
        };
        let box_name = placement.address.hint_target();
        let why = undeclared_kind(&box_name, &declared, kind)
            .map(|why| {
                format!(
                    "{why}; add `{kind}` to `entry_kinds:` in {}/readme.md",
                    declared.dir
                )
            })
            .or_else(|| undeclared_status(&box_name, &declared));
        if let Some(why) = why {
            return Err(refuse(
                format!("`{key}` cannot be superseded: {why}"),
                "a box whose entries can be superseded declares `superseded: terminal`",
            ));
        }
        // `doc` reads the entry by its key before anything is written: a file it cannot address
        // is refused here, with its remedy.
        let id = super::boxes::entry_handle(&root.join(&path));
        door.call(json!({ "action": "get", "id": id })).await?;
        resolved.push(Old {
            key: key.to_string(),
            kind: kind.to_string(),
            fields: meta
                .fields
                .keys()
                .filter(|name| schema.fields.contains_key(*name))
                .cloned()
                .collect(),
            rel_path: path,
            box_key: lookup_key_of(root, &placement.address),
            id,
        });
    }
    Ok(resolved)
}

/// The key a closed decision's box is looked up by: the bare name of its collection (`j`), as
/// every message of the verb prints it, unless that name does not read back as this collection
/// (two boxes hold a collection of the name), then the full address (`j/c`).
fn lookup_key_of(root: &std::path::Path, address: &Address) -> String {
    let bare = address.hint_target();
    match resolve(root, &bare) {
        Ok(found) if found == *address => bare,
        _ => address.to_string(),
    }
}

/// The repo-relative path of the file `abs` names.
fn rel_of(root: &std::path::Path, abs: &str) -> String {
    std::path::Path::new(abs)
        .strip_prefix(root)
        .map(crate::util::fs::to_forward_slash)
        .unwrap_or_else(|_| abs.to_string())
}

/// The key of a created entry: the answer's `key`, else the stem of its file.
fn key_of_created(created: &Value, rel: &str) -> String {
    created["key"].as_str().map_or_else(
        || {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            name.strip_suffix(".md").unwrap_or(name).to_string()
        },
        str::to_string,
    )
}

/// What the caller may not expect of the new entry: the kind it took when `olds` have several, and
/// the declared fields of an old that it does not have (a `paths` that is lost makes a rule global).
fn notes_of(
    box_key: &str,
    new_key: &str,
    kind: &str,
    given: Option<&Value>,
    olds: &[Old],
) -> Vec<String> {
    let mut notes = Vec::new();
    if olds.iter().any(|o| o.kind != kind) {
        notes.push(format!(
            "filed as `{kind}`, the kind of `{}`, the first entry named",
            olds[0].key
        ));
    }
    for old in olds {
        let lost: Vec<&str> = old
            .fields
            .iter()
            .map(String::as_str)
            .filter(|name| given.and_then(|g| g.get(*name)).is_none())
            .collect();
        if !lost.is_empty() {
            notes.push(format!(
                "`{}` had {}, and the new entry does not; to set it: codescout box {box_key} edit \
                 {new_key} '{{\"fields\":{{\"{}\":…}}}}'",
                old.key,
                lost.join(", "),
                lost[0]
            ));
        }
    }
    notes
}

/// The commands that close each of `olds` by hand, one per line.
fn close_commands(olds: &[&Old]) -> String {
    olds.iter()
        .map(|o| format!("codescout box {} close {} superseded", o.box_key, o.key))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The box and the repo-relative path of each of `olds` that [`box_supersede_tracked`] would close, read
/// before it writes, so that a caller can take the blob each file holds now. Reads only. An error is
/// the one `box_supersede_tracked` gives for the same input.
pub(crate) async fn supersede_reach(
    door: &dyn DocDoor,
    box_key: &str,
    olds: &[&str],
) -> Result<Vec<(String, String)>> {
    let declared = box_declarations(door, box_key).await?;
    let resolved = resolve_olds(door, olds, &declared.dir).await?;
    Ok(resolved
        .into_iter()
        .map(|o| (o.box_key, o.rel_path))
        .collect())
}

/// The files a decision verb ([`box_supersede_tracked`], [`box_reaffirm_tracked`]) has written, as a
/// box key and a repo-relative path, kept up to date as the verb goes, so that a caller still reads
/// them when the verb fails after its first write. A file counts once its door call returned: a call
/// that fails is not listed, so a caller that must not miss a file a door wrote before it failed (the
/// real doors write the file and can then fail on the catalog) also compares each file it may change
/// with its pre-image, and picks up the ones that differ.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Written {
    /// The decision the verb filed: a file that did not exist before.
    pub(crate) new: Option<(String, String)>,
    /// The child entries of a new entry that was split at the cap of its box.
    pub(crate) children: Vec<(String, String)>,
    /// The files that existed, in the order the verb wrote them.
    pub(crate) changed: Vec<(String, String)>,
}

/// Files an entry in the box `box_key` that replaces each of `olds` (an entry key, in any box),
/// and closes each as `superseded`. The new entry has the kind of the first of `olds`: a decision
/// replaces a decision, a memory a memory.
///
/// Before any write: every old is resolved through the key index of the repository and checked
/// ([`resolve_olds`]), the box `box_key` must declare that kind and `superseded: terminal`, and `anchors` (targets, as `--anchor` gives them) are hashed at `HEAD`
/// ([`prepare`]). Then the entry is filed with one `**Supersedes:** [[<old>]]` line per old above
/// its body, its anchors are written, and each old gets the status `superseded` and the line
/// `**Superseded by:** [[<new>]]` at the end of its section `## Closed` (created when missing; a
/// reason already there stays). Nothing is committed.
///
/// A failure after the entry is filed leaves a decision whose target may still be in force: the
/// error names the new key, what was closed and the command that closes the rest. `written` lists
/// each file the call wrote, whether it succeeds or fails. Answers
/// `{"key", "rel_path", "anchors": <count>, "closed": [{"key", "rel_path", "collection"}]}`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn box_supersede_tracked(
    door: &dyn DocDoor,
    box_key: &str,
    olds: &[&str],
    entry: &NewBoxEntry<'_>,
    anchors: &[String],
    distinct_from: &[String],
    written: &mut Written,
) -> Result<Value> {
    let root = door.root();
    let mut distinct: Vec<&str> = Vec::new();
    for old in olds {
        if !distinct.contains(old) {
            distinct.push(old);
        }
    }
    if distinct.is_empty() {
        return Err(refuse(
            "`supersede` needs the key of the entry it replaces",
            "codescout box <key> supersede <old>... --title T --text body -",
        ));
    }
    let declared = box_declarations(door, box_key).await?;
    let resolved = resolve_olds(door, &distinct, &declared.dir).await?;
    // `distinct` is not empty, so there is a first old.
    let kind = resolved[0].kind.as_str();
    if let Some(given) = entry.kind.filter(|k| *k != kind) {
        return Err(refuse(
            format!("the new entry has the kind of the one it replaces, `{kind}`, not `{given}`"),
            "leave the kind out",
        ));
    }
    if let Some(why) = undeclared_kind(box_key, &declared, kind) {
        return Err(refuse(
            format!("`supersede` cannot file a {kind} in box `{box_key}`: {why}"),
            format!(
                "the new entry has the kind of the one it replaces: run it on a box that takes \
                 that kind, such as `codescout box {} supersede`",
                resolved[0].box_key
            ),
        ));
    }
    if let Some(why) = undeclared_status(box_key, &declared) {
        return Err(refuse(
            format!("`supersede` cannot file a {kind} in box `{box_key}`: {why}"),
            "a box whose entries can be superseded declares `superseded: terminal`",
        ));
    }
    if let Some(refusal) = unanchored(&declared, kind).filter(|_| !anchors.is_empty()) {
        return Err(refusal);
    }
    let prep = prepared(root, anchors, false, commit_hint_if_needed)?;
    let hashed = prep.anchors;
    let anchor_understood = anchor_understood_notes(&prep.resolved);
    let canonical_anchors: Vec<String> = hashed.iter().map(|a| a.target.to_string()).collect();

    let mut body = String::new();
    for old in &resolved {
        body.push_str(&format!("**Supersedes:** [[{}]]\n", old.key));
    }
    if !entry.body.trim().is_empty() {
        body.push('\n');
        body.push_str(entry.body.trim_start_matches('\n'));
    }
    let overlay_ctx = super::boxes::door_overlay_ctx(door);
    let (resolved_distinct, distinct_understood) =
        crate::librarian::kg::hydrate::resolve_distinct_from_targets(
            root,
            distinct_from,
            Some(&overlay_ctx),
        )?;
    if !resolved_distinct.is_empty() {
        body = crate::librarian::kg::hydrate::splice_distinct_from_relations(
            root,
            &body,
            &resolved_distinct,
            Some(&overlay_ctx),
        );
    }
    let new = NewBoxEntry {
        kind: Some(kind),
        title: entry.title,
        body: &body,
        status: entry.status,
        fields: entry.fields,
        tags: entry.tags,
    };
    let replaces: Vec<&str> = resolved.iter().map(|o| o.key.as_str()).collect();
    let sup_ctx = AddContext {
        anchors: &canonical_anchors,
        distinct_from: &resolved_distinct,
        replaces: &replaces,
        ..AddContext::default()
    };
    let created = file_entry_in(door, box_key, &new, &sup_ctx)
        .await
        .map_err(|e| match e.downcast::<LiveDuplicate>() {
            Ok(dup) => refuse(
                format!(
                    "box `{box_key}` already has a live entry with the title `{}`: {}",
                    dup.title,
                    rel_of(root, &dup.path)
                ),
                "the new entry needs a title of its own: give one with --title",
            ),
            Err(e) => e,
        })?;
    // From here on a write was made.
    // The derived path of an opted-in checkout names the file by `rel_path` and leaves out `id`
    // and `abs_path` where the key addresses it (E4c-2); the anchors are written by the key, or by
    // the id the answer gives a document no key addresses.
    let abs = super::boxes::created_path(root, &created);
    let new_rel = rel_of(root, &abs);
    written.new = Some((box_key.to_string(), new_rel.clone()));
    written.children = created["children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|child| child["path"].as_str())
        .map(|path| (box_key.to_string(), rel_of(root, path)))
        .collect();
    let new_key = key_of_created(&created, &new_rel);
    let id = super::boxes::created_anchor_handle(&created);
    let id = id.as_str();
    let all: Vec<&Old> = resolved.iter().collect();
    if !hashed.is_empty() {
        door.set_anchors(id, &hashed).await.map_err(|e| {
            refuse(
                format!(
                    "the new entry `{new_key}` ({new_rel}) is written, but its anchors are \
                     not: {}; no entry it replaces is closed yet",
                    reason_of(&e)
                ),
                format!(
                    "write its anchors with `codescout box {box_key} reaffirm {new_key} --anchor \
                     <target>`, then close each entry it replaces: {}",
                    close_commands(&all)
                ),
            )
        })?;
    }
    // The label goes at the end of the old decision's `## Closed` section (the section is created
    // when it is missing), so a reason that `close` wrote there stays.
    let label = superseded_by_line(&new_key);
    let mut closed = Vec::new();
    for (i, old) in resolved.iter().enumerate() {
        let done = rewrite_entry(
            door,
            &old.box_key,
            &old.id,
            &old.rel_path,
            Some(SUPERSEDED),
            None,
            |body| Ok(append_to_section(body, &entry_section(body, "Closed"), &label)?.content),
        )
        .await;
        if let Err(e) = done {
            let rest: Vec<&Old> = resolved[i..].iter().collect();
            let closed_so_far = if closed.is_empty() {
                "none".to_string()
            } else {
                resolved[..i]
                    .iter()
                    .map(|o| o.key.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return Err(refuse(
                format!(
                    "the new entry `{new_key}` ({new_rel}) is written, but `{}` could not be \
                     closed: {}; closed so far: {closed_so_far}",
                    old.key,
                    reason_of(&e)
                ),
                format!(
                    "the new entry and the old one are both in force until each entry it \
                     replaces is closed: {}",
                    close_commands(&rest)
                ),
            ));
        }
        written
            .changed
            .push((old.box_key.clone(), old.rel_path.clone()));
        closed.push(json!({
            "key": old.key,
            "rel_path": old.rel_path,
            "collection": old.box_key,
        }));
        let _ = crate::librarian::kg::overlay::remove_decision(root, &old.key, &overlay_ctx);
    }
    let mut ans = json!({
        "key": new_key,
        "rel_path": new_rel,
        "anchors": hashed.len(),
        "closed": closed,
        "notes": notes_of(box_key, &new_key, kind, entry.fields, &resolved),
    });
    if let Some(from_create) = created["understood"].as_array() {
        let existing: Vec<String> = from_create
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        attach_understood(&mut ans, existing);
    }
    super::boxes::append_understood(&mut ans, &distinct_understood);
    attach_understood(&mut ans, anchor_understood);
    Ok(ans)
}

/// [`box_supersede_tracked`] for a caller that does not need to know what a failed call wrote. The
/// tests use it; the command line reads `written`.
#[cfg(test)]
pub(crate) async fn box_supersede(
    door: &dyn DocDoor,
    box_key: &str,
    olds: &[&str],
    entry: &NewBoxEntry<'_>,
    anchors: &[String],
) -> Result<Value> {
    box_supersede_tracked(
        door,
        box_key,
        olds,
        entry,
        anchors,
        &[],
        &mut Written::default(),
    )
    .await
}

/// The refusal for a decision whose stored `anchors` list does not read.
fn corrupt_list(box_key: &str, key: &str) -> anyhow::Error {
    refuse(
        format!("the `anchors` list of `{key}` does not read, so there are no targets to re-hash"),
        format!(
            "replace the list with the anchors the decision should keep: codescout box \
             {box_key} reaffirm {key} --anchor <target>"
        ),
    )
}

/// The refusal of a `reaffirm` whose status step failed. The anchors are written before the status,
/// so they are re-hashed only when the entry had some to write; the reason of the status step says
/// what to fix, because a repeat of the same call fails the same way until that is fixed.
fn status_unconfirmed(box_key: &str, key: &str, rehashed: bool, why: &str) -> anyhow::Error {
    let what = if rehashed {
        format!("the anchors of `{key}` are re-hashed, but its status was not confirmed")
    } else {
        format!("the status of `{key}` was not confirmed")
    };
    refuse(
        format!("{what}: {why}"),
        format!(
            "fix what that names, then repeat the call: codescout box {box_key} reaffirm {key}"
        ),
    )
}

/// Records that the entry `subject` of the box `box_key` still holds. `subject` is the key of
/// an entry, or its title. Refused, with nothing written: an entry of a kind the box does not anchor
/// (`anchored_kinds` of its readme, else `decision`), an entry that has left force, a blocked or
/// deferred entry whose `revisit_by` has passed, a
/// corrupt stored `anchors` list when no `anchors` are given, and an anchor that cannot be hashed
/// at `HEAD`.
///
/// `anchors` (targets, as `--anchor` gives them) replace the stored list, which also repairs one
/// that does not read; without them the stored targets are hashed again. Then the status is
/// confirmed through `doc(update)` with the status the decision has (a `confirmed` log item, and
/// `status_since` today), and a `reason` is added as a dated paragraph at the end of the section
/// `## Reaffirmed` (the section is created at the end of the body when it is missing). Nothing is
/// committed.
///
/// The anchors are written first and the status second, so a failure of the status write leaves
/// the anchors re-hashed; the same call again finishes the job. `written` lists the file once the
/// anchors are written, so a caller that records it on a failure keeps the pre-image it read before
/// this call. Answers `{"key", "rel_path", "status", "anchors": <count>}`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn box_reaffirm_tracked(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    anchors: Option<&[String]>,
    distinct_from: &[String],
    reason: Option<&str>,
    written: &mut Written,
) -> Result<Value> {
    let root = door.root();
    let at = locate_entry(door, box_key, subject).await?;
    let text = read_door::for_project(root)
        .text(&root.join(&at.rel_path))
        .map_err(crate::librarian::read_door::ReadError::into_anyhow)?;
    let meta = read_entry_ignoring_anchors(&text).map_err(|problems| {
        refuse(
            format!(
                "`{}` does not read as an entry: {}",
                at.key,
                problems
                    .iter()
                    .map(|p| p.to_string().replace("; ", ", "))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ),
            format!("run `codescout box {box_key} check` to see what is wrong with it"),
        )
    })?;
    let declared = box_declarations(door, box_key).await?;
    if !declared.anchored_kinds.contains(&meta.entry_kind) {
        let kinds = declared
            .anchored_kinds
            .iter()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(refuse(
            format!(
                "`{}` is an entry of kind `{}`, and box {box_key} reaffirms only entries of kind \
                 {kinds}",
                at.key, meta.entry_kind
            ),
            "name an entry of one of those kinds",
        ));
    }
    if has_left_force(&meta) {
        return Err(refuse(
            format!(
                "`{}` has left force: its status is `{}`, and only an entry in force is \
                 reaffirmed",
                at.key, meta.status
            ),
            if meta.entry_kind == DECISION {
                format!(
                    "file a decision that replaces it with `codescout box {box_key} supersede` or \
                     `add --kind decision`"
                )
            } else {
                format!(
                    "file an entry that replaces it with `codescout box {box_key} add --kind {}`",
                    meta.entry_kind
                )
            },
        ));
    }
    // The status step refuses a blocked or deferred decision whose `revisit_by` has passed. It
    // comes after the anchors are written, so refuse here, before the first write: a repeat of the
    // call cannot succeed until the date moves.
    if let Some(due) = meta
        .revisit_by
        .filter(|due| *due < chrono::Utc::now().date_naive())
    {
        let class = declared.statuses.get(&meta.status).map(String::as_str);
        if matches!(class, Some("blocked" | "deferred")) {
            return Err(refuse(
                format!(
                    "`{}` is `{}` and its revisit_by {due} has passed, so its status cannot be \
                         confirmed",
                    at.key, meta.status
                ),
                format!(
                    "move the date first: codescout box {box_key} edit {} \
                         '{{\"fields\":{{\"revisit_by\":\"YYYY-MM-DD\"}}}}', then reaffirm",
                    at.key
                ),
            ));
        }
    }
    let given = anchors.unwrap_or(&[]);
    let (targets, stored) = if given.is_empty() {
        let stored = match frontmatter::parse(&text) {
            Ok((Some(fm), _)) => parse_entry(&fm).map(|m| m.anchors).ok(),
            _ => None,
        };
        let stored = stored.ok_or_else(|| corrupt_list(box_key, &at.key))?;
        (stored.iter().map(|a| a.target.to_string()).collect(), true)
    } else {
        (given.to_vec(), false)
    };
    let prep = prepared(root, &targets, stored, |err| {
        if stored {
            stored_anchor_hint(box_key, &at.key, err)
        } else {
            commit_hint_if_needed(err)
        }
    })?;
    let hashed = prep.anchors;
    let anchor_understood = anchor_understood_notes(&prep.resolved);
    let canonical_targets: Vec<String> = hashed.iter().map(|a| a.target.to_string()).collect();

    let overlay_ctx_pre = super::boxes::door_overlay_ctx(door);
    let (resolved_distinct, distinct_understood) =
        crate::librarian::kg::hydrate::resolve_distinct_from_targets(
            root,
            distinct_from,
            Some(&overlay_ctx_pre),
        )?;
    let distinct_from = resolved_distinct.as_slice();
    if !canonical_targets.is_empty() {
        if let Ok(coll) = load_collection_dir(root, &declared.dir) {
            let box_addr = declared.dir.strip_prefix("docs/boxes/").unwrap_or(box_key);
            let current_body = frontmatter::parse(&text).map(|(_, b)| b).unwrap_or("");
            let clashes = crate::librarian::kg::hydrate::check_judged_anchor_clashes_with_overlay(
                root,
                box_addr,
                coll.schema(),
                Some(&at.key),
                &meta.entry_kind,
                &meta.status,
                &canonical_targets,
                current_body,
                distinct_from,
                &[],
                Some(&overlay_ctx_pre),
            );
            if !clashes.is_empty() {
                let matches = clashes
                    .into_iter()
                    .map(|c| super::boxes::NearMatch {
                        key: c.key,
                        collection: (c.collection != box_addr).then_some(c.collection),
                        kind: c.entry_kind,
                        title: c.title,
                        anchors: c.anchors,
                    })
                    .collect();
                let can_supersede_in_box = declared.entry_kinds.iter().any(|k| k == DECISION)
                    && declared.statuses.get(SUPERSEDED).map(String::as_str) == Some("terminal");
                return Err(super::boxes::NearDuplicate {
                    box_key: box_key.to_owned(),
                    verb: NearVerb::Reaffirm,
                    subject: Some(at.key),
                    target_status: None,
                    can_supersede_in_box,
                    has_proposed: declared.statuses.contains_key("proposed"),
                    matches,
                }
                .into());
            }
        }
    }

    if !hashed.is_empty() {
        door.set_anchors(&at.id, &hashed).await?;
        written
            .changed
            .push((box_key.to_string(), at.rel_path.clone()));
    }
    let paragraph = reason.map(|r| format!("{}: {}", chrono::Utc::now().date_naive(), r.trim()));
    let mut final_body = String::new();
    rewrite_entry(
        door,
        box_key,
        &at.id,
        &at.rel_path,
        Some(&meta.status),
        None,
        |body| {
            let after_reaffirm = match &paragraph {
                Some(p) => append_to_section(body, &entry_section(body, "Reaffirmed"), p)?.content,
                None => body.to_string(),
            };
            let next = if distinct_from.is_empty() {
                after_reaffirm
            } else {
                crate::librarian::kg::hydrate::splice_distinct_from_relations(
                    root,
                    &after_reaffirm,
                    distinct_from,
                    Some(&overlay_ctx_pre),
                )
            };
            final_body = next.clone();
            Ok(next)
        },
    )
    .await
    .map_err(|e| status_unconfirmed(box_key, &at.key, !hashed.is_empty(), &reason_of(&e)))?;
    if written.changed.is_empty() {
        written
            .changed
            .push((box_key.to_string(), at.rel_path.clone()));
    }
    let mut ans = json!({
        "key": at.key,
        "rel_path": at.rel_path,
        "status": meta.status,
        "anchors": hashed.len(),
    });
    super::boxes::append_understood(&mut ans, &distinct_understood);
    attach_understood(&mut ans, anchor_understood);
    let overlay_ctx = overlay_ctx_pre;
    if let Ok(coll) = load_collection_dir(root, &declared.dir) {
        let box_addr = declared.dir.strip_prefix("docs/boxes/").unwrap_or(box_key);
        let is_judged_kind = coll.schema().judged().contains(&meta.entry_kind.as_str());
        if is_judged_kind && !matches!(meta.status.as_str(), "dropped" | "superseded" | "promoted")
        {
            let custom_rels: BTreeSet<String> = coll.schema().relations.keys().cloned().collect();
            let conflicts = super::boxes::extract_conflicts_with_keys(&final_body, &custom_rels);
            let merged_distinct =
                super::boxes::merge_distinct_keys(&final_body, &custom_rels, distinct_from);
            let _ = crate::librarian::kg::overlay::upsert_decision(
                root,
                &crate::librarian::kg::overlay::UpsertDecision {
                    entry_key: &at.key,
                    box_key: box_addr,
                    entry_kind: &meta.entry_kind,
                    status: &meta.status,
                    title: &meta.title,
                    anchors: &canonical_targets,
                    conflicts_with: &conflicts,
                    distinct_from: &merged_distinct,
                },
                &overlay_ctx,
            );
        }
        let mut exclude_keys: BTreeSet<String> = distinct_from
            .iter()
            .map(|s| {
                s.trim()
                    .strip_prefix("[[")
                    .and_then(|r| r.strip_suffix("]]"))
                    .unwrap_or(s.trim())
                    .to_owned()
            })
            .collect();
        exclude_keys.insert(at.key.clone());
        let shortlist = crate::librarian::kg::shortlist::compute_write_shortlist_with_overlay(
            root,
            &crate::librarian::kg::shortlist::ShortlistQuery {
                self_collection: box_addr,
                self_key: &at.key,
                self_rel_path: Some(&at.rel_path),
                self_is_judged: is_judged_kind,
                title: &meta.title,
                body: &final_body,
                anchors: &canonical_targets,
                exclude_keys: &exclude_keys,
            },
            Some(&overlay_ctx),
        );
        shortlist.attach_json(&mut ans);
    }
    Ok(ans)
}

/// [`box_reaffirm_tracked`] for a caller that does not need to know what a failed call wrote. The
/// tests use it; the command line reads `written`.
#[cfg(test)]
pub(crate) async fn box_reaffirm(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    anchors: Option<&[String]>,
    reason: Option<&str>,
) -> Result<Value> {
    box_reaffirm_tracked(
        door,
        box_key,
        subject,
        anchors,
        &[],
        reason,
        &mut Written::default(),
    )
    .await
}

/// Files the decision `entry` in the box `box_key` with `anchors` (targets, as `--anchor` gives
/// them), the `add` of a decision. Refused, with nothing written: an entry of a kind the box does
/// not anchor (`anchored_kinds` of its readme, else `decision`; an entry that names no kind takes
/// the box's default kind), an anchor that a live entry of the box already holds
/// ([`NearDuplicate`](super::boxes::NearDuplicate)), and an anchor that cannot be hashed at `HEAD`.
/// A held anchor does not refuse the add when that entry's key is in `distinct_from`, or when the
/// readme lists the new entry's kind in `shared_anchor_kinds`: the entry is then filed and the holder
/// is listed under `"related"`. Answers what [`file_entry`] answers, with the count of
/// anchors written under `"anchors"`. The entry is not committed.
///
/// A failure of the anchor write leaves the entry filed without them: the error names its key and
/// the command that writes them.
pub(crate) async fn file_decision(
    door: &dyn DocDoor,
    box_key: &str,
    entry: &NewBoxEntry<'_>,
    anchors: &[String],
    distinct_from: &[String],
    planned: &[PlannedFile],
) -> Result<Value> {
    let given = super::boxes::AddContext {
        anchors,
        distinct_from,
        planned,
        ..super::boxes::AddContext::default()
    };
    file_decision_in(door, box_key, entry, &given).await
}

/// The entry of the answer `created` is filed, but its anchors are not written: the context of that
/// refusal of [`file_decision_in`], for a caller that goes on with the entry.
#[derive(Debug)]
pub(crate) struct FiledWithoutAnchors {
    pub(crate) created: Value,
}

impl std::fmt::Display for FiledWithoutAnchors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the entry is filed, but its anchors are not written")
    }
}

/// [`file_decision`] for an add that says more than its anchors, as
/// [`file_entry_in`](super::boxes::file_entry_in) is to `file_entry`: `given.anchors` are the
/// targets, and the entries `given` replaces and its fixed key stem reach the filing as they are.
pub(crate) async fn file_decision_in(
    door: &dyn DocDoor,
    box_key: &str,
    entry: &NewBoxEntry<'_>,
    given: &super::boxes::AddContext<'_>,
) -> Result<Value> {
    let declared = box_declarations(door, box_key).await?;
    let kind = match entry.kind.or(declared.default_kind.as_deref()) {
        Some(kind) => kind,
        None => {
            return Err(refuse(
                format!(
                    "`--anchor` needs a kind this box anchors, and no kind was given: box \
                           `{box_key}` declares {}",
                    declared.entry_kinds.join(", ")
                ),
                format!(
                    "pass --kind {}",
                    declared.anchored_kinds.join(" or --kind ")
                ),
            ))
        }
    };
    if let Some(refusal) = unanchored(&declared, kind) {
        return Err(refusal);
    }
    let prep = prepared(door.root(), given.anchors, false, commit_hint_if_needed)?;
    let hashed = prep.anchors;
    let anchor_understood = anchor_understood_notes(&prep.resolved);
    let canonical_anchors: Vec<String> = hashed.iter().map(|a| a.target.to_string()).collect();
    let overlay_ctx = super::boxes::door_overlay_ctx(door);
    let (resolved_distinct, distinct_understood) =
        crate::librarian::kg::hydrate::resolve_distinct_from_targets(
            door.root(),
            given.distinct_from,
            Some(&overlay_ctx),
        )?;
    let distinct_from = resolved_distinct.as_slice();
    let ctx = super::boxes::AddContext {
        anchors: &canonical_anchors,
        distinct_from,
        ..*given
    };
    let mut created = super::boxes::file_entry_in(door, box_key, entry, &ctx).await?;
    super::boxes::append_understood(&mut created, &distinct_understood);
    if !hashed.is_empty() {
        // The key, or the id of a document no key addresses: the derived path leaves `id` out
        // where the key addresses the document (E4c-2).
        let id = super::boxes::created_anchor_handle(&created);
        let key = created["key"].as_str().unwrap_or_default().to_string();
        door.set_anchors(&id, &hashed).await.map_err(|e| {
            refuse(
                format!(
                    "the entry `{key}` is filed, but its anchors are not written: {}",
                    reason_of(&e)
                ),
                format!(
                    "write them with: codescout box {box_key} reaffirm {key} --anchor <target>"
                ),
            )
            .context(FiledWithoutAnchors {
                created: created.clone(),
            })
        })?;
    }
    created["anchors"] = json!(hashed.len());
    attach_understood(&mut created, anchor_understood);
    if let Ok(coll) = load_collection_dir(door.root(), &declared.dir) {
        let schema = coll.schema();
        if schema.judged().contains(&kind) {
            let box_addr = declared.dir.strip_prefix("docs/boxes/").unwrap_or(box_key);
            let eff_status = entry
                .status
                .map(|raw| schema.status_named(raw).map_or(raw, |(target, _)| target))
                .unwrap_or_else(|| schema.initial_for(kind));
            if !matches!(eff_status, "dropped" | "superseded" | "promoted") {
                let overlay_ctx = super::boxes::door_overlay_ctx(door);
                let custom_rels: BTreeSet<String> = schema.relations.keys().cloned().collect();
                let conflicts = super::boxes::extract_conflicts_with_keys(entry.body, &custom_rels);
                let merged_distinct =
                    super::boxes::merge_distinct_keys(entry.body, &custom_rels, distinct_from);
                let key = created["key"].as_str().unwrap_or_default();
                if !key.is_empty() {
                    let _ = crate::librarian::kg::overlay::upsert_decision(
                        door.root(),
                        &crate::librarian::kg::overlay::UpsertDecision {
                            entry_key: key,
                            box_key: box_addr,
                            entry_kind: kind,
                            status: eff_status,
                            title: entry.title,
                            anchors: &canonical_anchors,
                            conflicts_with: &conflicts,
                            distinct_from: &merged_distinct,
                        },
                        &overlay_ctx,
                    );
                }
            }
        }
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use tempfile::TempDir;

    use super::*;
    use crate::cli::boxes::door::LibrarianDoor;
    use crate::librarian::current_project;
    use crate::librarian::lifecycle::anchor::{hash_text, parse_target, target_text, Anchor};
    use crate::librarian::lifecycle::timeline::load::{hash_in_worktree, load_all_decision_boxes};
    use crate::librarian::lifecycle::timeline::{assess, supersedes_target_live, State};
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use crate::librarian::workspace::{Root, WorkspaceConfig};
    use crate::memory::intent::boxes::box_add;

    const LIB_RS: &str = "pub fn alpha() -> u32 {\n    1\n}\n\npub fn beta() -> u32 {\n    2\n}\n";
    const ALPHA_TARGET: &str = "src/lib.rs#alpha";

    /// A readme of a box that holds decisions (and findings, which are not).
    fn readme(superseded: bool) -> String {
        let superseded = if superseded {
            ", superseded: terminal"
        } else {
            ""
        };
        format!(
            "---\nkind: collection\ntitle: Box\nlifetime: ledger\nentry_kinds: [decision, finding]\n\
             statuses: {{open: open, done: terminal, dropped: terminal{superseded}}}\n\
             initial_status: open\n---\nA box.\n"
        )
    }

    struct Checkout {
        _tmp: TempDir,
        root: PathBuf,
        ctx: ToolContext,
    }

    fn git(root: &Path, args: &[&str]) -> String {
        let mut cmd = std::process::Command::new("git");
        cmd.args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .arg("-C")
        .arg(root)
        .args(args);
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "git {args:?}: {:?}", out.stderr);
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A git checkout of a tempdir with `src/lib.rs` committed, the boxes `a` and `b` (both declare
    /// `decision` and `superseded: terminal`) and `n` (no `superseded`) on disk, and a librarian
    /// context whose current project is the checkout.
    fn checkout() -> Checkout {
        let tmp = TempDir::new().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        git(&root, &["init", "-q"]);
        put(&root, "src/lib.rs", LIB_RS);
        for key in ["a", "b"] {
            put(
                &root,
                &format!("docs/boxes/{key}/{key}/readme.md"),
                &readme(true),
            );
        }
        put(&root, "docs/boxes/n/n/readme.md", &readme(false));
        // The checkout has opted in to the derived index: every `doc` write needs it (E7c-1).
        put(
            &root,
            ".gitignore",
            &format!("{}\n", crate::librarian::derived::guard::IGNORE_LINE),
        );
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "state"]);
        let project = current_project::resolve(&root, &WorkspaceConfig::default()).unwrap();
        let ctx = TestToolContextBuilder::new()
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(project))
            .build();
        Checkout {
            _tmp: tmp,
            root,
            ctx,
        }
    }

    fn put(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(root: &Path, rel: &str) -> String {
        std::fs::read_to_string(root.join(rel)).unwrap()
    }

    fn commit_all(root: &Path) {
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "-m", "more"]);
    }

    /// Every file under `docs/` and `src/`, by path, with its bytes.
    fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
        fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            let Ok(read) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in read.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(base, &path, out);
                } else {
                    let rel = path
                        .strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned();
                    out.insert(rel, std::fs::read(&path).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        for dir in ["docs", "src"] {
            walk(root, &root.join(dir), &mut out);
        }
        out
    }

    /// Files a decision in box `key` through `box_add` and returns its key and repo-relative path.
    async fn add_decision(door: &LibrarianDoor<'_>, key: &str, title: &str) -> (String, String) {
        let added = box_add(door, key, "decision", title, "We chose it.\n", None)
            .await
            .unwrap_or_else(|e| panic!("add {title}: {e:#}"));
        let rel = rel_in(door.root(), added["entry"]["path"].as_str().unwrap());
        (added["entry"]["key"].as_str().unwrap().to_string(), rel)
    }

    /// `text`, a path an answer names, below `root`: a derived answer names a file by its path below
    /// the checkout already, an old one by its absolute path.
    fn rel_in(root: &Path, text: &str) -> String {
        text.strip_prefix(&format!("{}/", root.display()))
            .unwrap_or(text)
            .to_string()
    }

    fn new_entry<'a>(title: &'a str, body: &'a str) -> NewBoxEntry<'a> {
        NewBoxEntry {
            kind: None,
            title,
            body,
            status: None,
            fields: None,
            tags: &[],
        }
    }

    fn refusal_text(e: &anyhow::Error) -> String {
        match e.downcast_ref::<RecoverableError>() {
            Some(r) => format!(
                "{} {}",
                r.message,
                r.guidance.as_ref().map_or("", |g| g.text())
            ),
            None => format!("{e:#}"),
        }
    }

    /// The frontmatter lines of an entry file, each with its line end.
    fn frontmatter_of(text: &str) -> &str {
        let end = text[3..].find("\n---\n").expect("a frontmatter") + 3;
        &text[..=end]
    }

    /// The body of an entry file, without the blank lines that `doc` puts above it.
    fn body_of(text: &str) -> &str {
        text[text[3..].find("\n---\n").expect("a frontmatter") + 3 + 5..].trim_start_matches('\n')
    }

    fn today() -> String {
        chrono::Utc::now().date_naive().to_string()
    }

    fn anchor_line(target: &str, source: &str) -> String {
        let hash = hash_text(&target_text(source, &parse_target(target).unwrap()).unwrap());
        format!("  - \"{target} sha256:{hash}\"\n")
    }

    /// A door that fails the `doc(update)` of one entry and passes everything else through.
    struct FailUpdateOf<'d, 'c> {
        inner: &'d LibrarianDoor<'c>,
        id: String,
    }

    #[async_trait::async_trait]
    impl DocDoor for FailUpdateOf<'_, '_> {
        async fn call(&self, input: Value) -> Result<Value> {
            if input["action"] == "update" && input["id"] == self.id.as_str() {
                return Err(refuse("the catalog is read-only today", "try later"));
            }
            self.inner.call(input).await
        }

        fn root(&self) -> &Path {
            self.inner.root()
        }

        async fn set_anchors(&self, id: &str, anchors: &[Anchor]) -> Result<Value> {
            self.inner.set_anchors(id, anchors).await
        }
    }

    #[tokio::test]
    async fn supersede_across_two_boxes_writes_the_line_closes_the_old_and_commits_nothing() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (old, old_rel) = add_decision(&door, "a", "Use the old cache").await;
        let head = git(&c.root, &["rev-parse", "HEAD"]);

        let done = box_supersede(
            &door,
            "b",
            &[old.as_str()],
            &new_entry("Use the new cache", "Because it is faster.\n"),
            &[ALPHA_TARGET.to_string()],
        )
        .await
        .unwrap_or_else(|e| panic!("supersede: {e:#}"));

        let new = done["key"].as_str().unwrap();
        let new_rel = done["rel_path"].as_str().unwrap();
        assert!(new_rel.starts_with("docs/boxes/b/b/"), "{done}");
        assert_eq!(
            done["closed"],
            json!([{"key": old, "rel_path": old_rel, "collection": "a"}]),
            "{done}"
        );
        assert_eq!(done["anchors"], json!(1), "{done}");
        // The new entry: the line on top of its body, the anchor in its frontmatter.
        let new_text = read(&c.root, new_rel);
        assert!(
            body_of(&new_text).starts_with(&format!(
                "**Supersedes:** [[{old}]]\n\nBecause it is faster."
            )),
            "{new_text}"
        );
        assert!(
            frontmatter_of(&new_text).contains(&format!("{ALPHA_TARGET} sha256:")),
            "{new_text}"
        );
        // The old entry: superseded, the successor link in `## Closed`, a log item.
        let old_text = read(&c.root, &old_rel);
        assert!(
            frontmatter_of(&old_text).contains("\nstatus: superseded\n"),
            "{old_text}"
        );
        assert!(
            body_of(&old_text).contains(&format!("## Closed\n\n**Superseded by:** [[{new}]]\n")),
            "{old_text}"
        );
        assert!(
            frontmatter_of(&old_text).contains("-> superseded"),
            "{old_text}"
        );
        assert!(
            body_of(&old_text).starts_with("We chose it."),
            "the rest of the body stays: {old_text}"
        );
        // Nothing was committed or staged, and the reader sees the supersession whole.
        assert_eq!(git(&c.root, &["rev-parse", "HEAD"]), head);
        assert_eq!(git(&c.root, &["diff", "--cached", "--name-only"]), "");
        let set = load_all_decision_boxes(&RepoGraph::new(&c.root)).unwrap();
        let key = Key::parse(new).unwrap();
        assert!(supersedes_target_live(&set, set.doc_of(&key).unwrap()).is_empty());
        let old_doc = set.doc_of(&Key::parse(&old).unwrap()).unwrap();
        assert!(!in_force(old_doc.meta.as_ref().unwrap()));
        assert_eq!(
            crate::librarian::lifecycle::timeline::successor(old_doc),
            Some(key)
        );
    }

    #[tokio::test]
    async fn supersede_within_one_box_and_of_a_decision_in_an_ended_stream() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        // One box: the old and the new decision are both in `a`.
        let (old, old_rel) = add_decision(&door, "a", "Pick sqlite").await;
        let done = box_supersede(
            &door,
            "a",
            &[old.as_str()],
            &new_entry("Pick duckdb", "Faster.\n"),
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("supersede in one box: {e:#}"));
        assert_eq!(done["closed"][0]["collection"], json!("a"), "{done}");
        assert!(read(&c.root, &old_rel).contains("\nstatus: superseded\n"));
        assert!(read(&c.root, done["rel_path"].as_str().unwrap())
            .contains(&format!("**Supersedes:** [[{old}]]")));

        // An ended stream (`ended:` on its readme): its decision is in force, resolvable, and
        // closable where it stands.
        let stream = readme(true)
            .replace("lifetime: ledger\n", "lifetime: stream\n")
            .replace(
                "initial_status: open\n",
                "initial_status: open\nexit_when: the work is done\n",
            );
        put(&c.root, "docs/boxes/z/z/readme.md", &stream);
        let (kept, kept_rel) = add_decision(&door, "z", "Keep the queue").await;
        put(
            &c.root,
            "docs/boxes/z/z/readme.md",
            &stream.replace(
                "lifetime: stream\n",
                "lifetime: stream\nended: 2026-11-20\n",
            ),
        );
        assert_eq!(kept_rel, format!("docs/boxes/z/z/{kept}.md"));
        assert!(c.root.join(&kept_rel).exists());

        let done = box_supersede(
            &door,
            "b",
            &[kept.as_str()],
            &new_entry("Drop the queue", "No more.\n"),
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("supersede of an archived decision: {e:#}"));

        assert_eq!(done["closed"][0]["collection"], json!("z"), "{done}");
        assert_eq!(done["closed"][0]["rel_path"], json!(kept_rel), "{done}");
        let text = read(&c.root, &kept_rel);
        assert!(
            frontmatter_of(&text).contains("\nstatus: superseded\n"),
            "{text}"
        );
        assert!(
            body_of(&text).contains(&format!(
                "## Closed\n\n**Superseded by:** [[{}]]",
                done["key"].as_str().unwrap()
            )),
            "{text}"
        );
    }

    #[tokio::test]
    async fn supersede_of_a_closed_decision_keeps_its_closed_text_and_the_sections_after_it() {
        let c = checkout();
        // A decision closed `done` with a reason, and a `## Notes` section after `## Closed`.
        put(
            &c.root,
            "docs/boxes/a/a/2026-11-01-shipped.md",
            "---\nentry_kind: decision\ntitle: Shipped\nstatus: done\nstatus_since: 2026-11-05\ncreated: 2026-11-01\nclosed: 2026-11-05\nlog:\n  - \"2026-11-01 open created me\"\n  - \"2026-11-05 open -> done me\"\n---\nWe chose it.\n\n## Closed\n\nShipped in the November release.\n\n## Notes\n\nKeep this note.\n",
        );
        let door = LibrarianDoor::new(&c.ctx).unwrap();

        let done = box_supersede(
            &door,
            "a",
            &["2026-11-01-shipped"],
            &new_entry("Ship it again", "Because.\n"),
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("supersede of a done decision: {e:#}"));

        let new = done["key"].as_str().unwrap();
        let text = read(&c.root, "docs/boxes/a/a/2026-11-01-shipped.md");
        assert!(
            frontmatter_of(&text).contains("\nstatus: superseded\n"),
            "{text}"
        );
        assert!(
            body_of(&text).contains(&format!(
                "## Closed\n\nShipped in the November release.\n\n**Superseded by:** [[{new}]]\n\n## Notes\n\nKeep this note.\n"
            )),
            "the reason stays, the label follows it, `## Notes` stays: {text}"
        );
        assert!(
            body_of(&text).starts_with("We chose it.\n\n## Closed"),
            "the rest of the body is unchanged: {text}"
        );
        // The label is at column 0, so the relation parser reads it.
        let set = load_all_decision_boxes(&RepoGraph::new(&c.root)).unwrap();
        let old_doc = set
            .doc_of(&Key::parse("2026-11-01-shipped").unwrap())
            .unwrap();
        assert_eq!(
            crate::librarian::lifecycle::timeline::successor(old_doc),
            Some(Key::parse(new).unwrap())
        );
    }

    #[tokio::test]
    async fn supersede_refuses_with_nothing_written() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (live, _) = add_decision(&door, "a", "Live decision").await;
        let (gone, _) = add_decision(&door, "a", "Gone decision").await;
        let (in_n, _) = add_decision(&door, "n", "Decision in a box without superseded").await;
        let finding = box_add(&door, "a", "finding", "A finding", "Seen.\n", None)
            .await
            .unwrap();
        let finding = finding["entry"]["key"].as_str().unwrap().to_string();
        // `gone` leaves force through a first supersession.
        box_supersede(
            &door,
            "a",
            &[gone.as_str()],
            &new_entry("Its successor", "x\n"),
            &[],
        )
        .await
        .unwrap();
        // A box that declares `superseded: terminal` but not the kind `decision`, holding a
        // decision written by hand and indexed: `doc` could not close it, so it is refused up front.
        put(
            &c.root,
            "docs/boxes/k/k/readme.md",
            &readme(true).replace("[decision, finding]", "[finding]"),
        );
        put(
            &c.root,
            "docs/boxes/k/k/2026-01-03-stray.md",
            "---\nentry_kind: decision\ntitle: Stray\nstatus: open\nstatus_since: 2026-01-03\ncreated: 2026-01-03\n---\nBody.\n",
        );
        // The same key in two boxes, and a key that names no file.
        put(
            &c.root,
            "docs/boxes/a/a/2026-01-01-twin.md",
            "---\nentry_kind: decision\n---\n",
        );
        put(
            &c.root,
            "docs/boxes/b/b/2026-01-01-twin.md",
            "---\nentry_kind: decision\n---\n",
        );
        // An old with no catalog row: written by hand and not indexed.
        put(
            &c.root,
            "docs/boxes/a/a/2026-01-02-handmade.md",
            "---\nentry_kind: decision\ntitle: Handmade\nstatus: open\nstatus_since: 2026-01-02\ncreated: 2026-01-02\n---\nBody.\n",
        );
        // An anchored file that differs from HEAD.
        put(&c.root, "src/lib.rs", &LIB_RS.replace("1", "11"));

        /// A refused call: its name, the box, the olds, the anchors and what the refusal says.
        type Case<'a> = (&'a str, &'a str, Vec<&'a str>, Vec<String>, &'a str);
        let cases: Vec<Case<'_>> = vec![
            (
                "an ambiguous key",
                "b",
                vec!["2026-01-01-twin"],
                vec![],
                "names 2 files",
            ),
            (
                "a key that names nothing",
                "b",
                vec!["2026-01-01-nothing"],
                vec![],
                "no entry of this repository has the key",
            ),
            (
                "a finding",
                "b",
                vec![finding.as_str()],
                vec![],
                "kind `finding`",
            ),
            (
                "a decision that left force",
                "b",
                vec![gone.as_str()],
                vec![],
                "has left force already",
            ),
            (
                "an old in a box without superseded",
                "b",
                vec![in_n.as_str()],
                vec![],
                "docs/boxes/n/n/readme.md",
            ),
            (
                "an old in a box that does not declare the kind decision",
                "b",
                vec!["2026-01-03-stray"],
                vec![],
                "docs/boxes/k/k/readme.md",
            ),
            (
                "a new box without superseded",
                "n",
                vec![live.as_str()],
                vec![],
                "docs/boxes/n/n/readme.md",
            ),
            (
                "an anchor that differs from HEAD",
                "b",
                vec![live.as_str()],
                vec![ALPHA_TARGET.to_string()],
                "differs from HEAD",
            ),
            ("no old", "b", vec![], vec![], "needs the key of the entry"),
            (
                "a second old that is refused",
                "b",
                vec![live.as_str(), gone.as_str()],
                vec![],
                "has left force already",
            ),
        ];
        for (name, box_key, olds, anchors, says) in cases {
            let before = snapshot(&c.root);
            let err = box_supersede(
                &door,
                box_key,
                &olds,
                &new_entry("A new decision", "Because.\n"),
                &anchors,
            )
            .await
            .expect_err(name);
            let text = refusal_text(&err);
            assert!(text.contains(says), "{name}: {text}");
            assert!(
                !text.contains(c.root.to_str().unwrap()),
                "{name}: no machine path: {text}"
            );
            assert_eq!(snapshot(&c.root), before, "{name}: nothing was written");
        }
        // The line to add is named for the old whose box lacks the kind.
        let err = box_supersede(
            &door,
            "b",
            &["2026-01-03-stray"],
            &new_entry("T", "b\n"),
            &[],
        )
        .await
        .unwrap_err();
        assert!(
            refusal_text(&err)
                .contains("add `decision` to `entry_kinds:` in docs/boxes/k/k/readme.md"),
            "{err:#}"
        );
        // The readme line is named for the box without `superseded: terminal`.
        let err = box_supersede(&door, "b", &[in_n.as_str()], &new_entry("T", "b\n"), &[])
            .await
            .unwrap_err();
        assert!(
            refusal_text(&err).contains("`superseded: terminal` under `statuses:`"),
            "{err:#}"
        );
    }

    /// The new entry has the kind of the first one it replaces, so a box that does not take that kind
    /// is refused, and so is an anchor on a kind the box does not anchor: both before any write.
    // mutation: check the kind of the new box against `decision` alone, or drop the anchor check.
    #[tokio::test]
    async fn supersede_refuses_a_kind_or_an_anchor_the_new_box_does_not_take() {
        let c = checkout();
        let rule_box =
            "---\nkind: collection\ntitle: Rules\nlifetime: ledger\nentry_kinds: [rule]\n\
             statuses: {active: open, superseded: terminal}\ninitial_status: active\n---\nA box.\n";
        put(&c.root, "docs/boxes/r/r/readme.md", rule_box);
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (decision, _) = add_decision(&door, "a", "A decision").await;
        let rule = box_add(&door, "r", "rule", "A rule", "Do it.\n", None)
            .await
            .unwrap();
        let rule = rule["entry"]["key"].as_str().unwrap().to_string();
        let anchor = [ALPHA_TARGET.to_string()];
        let cases: [(&str, &str, &[String], &str); 3] = [
            (
                "a",
                rule.as_str(),
                &[],
                "does not declare the entry kind `rule`",
            ),
            (
                "r",
                decision.as_str(),
                &[],
                "does not declare the entry kind `decision`",
            ),
            (
                "r",
                rule.as_str(),
                &anchor,
                "`--anchor` is only for a kind this box anchors",
            ),
        ];
        for (box_key, old, anchors, says) in cases {
            let before = snapshot(&c.root);
            let err = box_supersede(&door, box_key, &[old], &new_entry("New", "x\n"), anchors)
                .await
                .expect_err(says);
            let text = refusal_text(&err);
            assert!(text.contains(says), "{box_key} {old}: {text}");
            assert_eq!(snapshot(&c.root), before, "{says}: nothing was written");
        }
        let done = box_supersede(&door, "r", &[rule.as_str()], &new_entry("New", "x\n"), &[])
            .await
            .unwrap_or_else(|e| panic!("supersede a rule: {e:#}"));
        assert!(read(&c.root, done["rel_path"].as_str().unwrap()).contains("entry_kind: rule\n"));
    }

    /// A closed entry of a kind other than `decision` keeps its outcome, and olds of two kinds are
    /// taken with a note of the kind the new entry got.
    // mutation: take a terminal finding as in force, or take the kind of the last old.
    #[tokio::test]
    async fn supersede_keeps_the_outcome_of_a_closed_entry_and_says_which_of_two_kinds_it_took() {
        let c = checkout();
        let laws =
            "---\nkind: collection\ntitle: Laws\nlifetime: ledger\nentry_kinds: [law, gotcha]\n\
             judged_kinds: [law, gotcha]\nanchored_kinds: [law, gotcha]\n\
             statuses: {open: open, retracted: terminal, superseded: terminal}\n\
             initial_status: open\n---\nA box.\n";
        put(&c.root, "docs/boxes/w/w/readme.md", laws);
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let mut keys = Vec::new();
        for (kind, title) in [("law", "Was wrong"), ("gotcha", "A trap"), ("law", "A law")] {
            let added = box_add(&door, "w", kind, title, "Text.\n", None)
                .await
                .unwrap_or_else(|e| panic!("add {title}: {e:#}"));
            keys.push(added["entry"]["key"].as_str().unwrap().to_string());
        }
        let wrong = format!("docs/boxes/w/w/{}.md", keys[0]);
        let closed = read(&c.root, &wrong).replace("status: open\n", "status: retracted\n");
        assert!(closed.contains("status: retracted\n"), "{closed}");
        put(&c.root, &wrong, &closed);

        let before = snapshot(&c.root);
        let err = box_supersede(&door, "w", &[&keys[0]], &new_entry("New", "x\n"), &[])
            .await
            .unwrap_err();
        let text = refusal_text(&err);
        assert!(text.contains("has left force already"), "{text}");
        assert!(text.contains("codescout box w list"), "{text}");
        assert_eq!(snapshot(&c.root), before, "nothing was written");

        let olds = [keys[1].as_str(), keys[2].as_str()];
        let done = box_supersede(&door, "w", &olds, &new_entry("New", "x\n"), &[])
            .await
            .unwrap_or_else(|e| panic!("supersede a gotcha and a law: {e:#}"));
        let text = read(&c.root, done["rel_path"].as_str().unwrap());
        assert!(text.contains("entry_kind: gotcha\n"), "{text}");
        assert_eq!(done["notes"].as_array().unwrap().len(), 1, "{done}");
        assert!(
            done["notes"][0]
                .as_str()
                .unwrap()
                .contains("filed as `gotcha`"),
            "{done}"
        );
    }

    /// A supersede files its new decision through the add, which the file contract of the new box
    /// gates: a contract that binds the initial status refuses it before any write.
    // mutation: remove the gate from `file_entry_in`.
    #[tokio::test]
    async fn supersede_into_a_box_whose_decision_contract_binds_the_initial_status_is_refused() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (old, _) = add_decision(&door, "a", "Old decision").await;
        put(
            &c.root,
            "docs/boxes/b/b/readme.md",
            &readme(true).replace(
                "---\nA box.\n",
                "files:\n  decision:\n    required: [why.txt]\n    hidden: []\n---\nA box.\n",
            ),
        );
        let before = snapshot(&c.root);
        let err = box_supersede(
            &door,
            "b",
            &[old.as_str()],
            &new_entry("A new decision", "Because.\n"),
            &[],
        )
        .await
        .expect_err("the contract of the new box is not kept");
        assert!(refusal_text(&err).contains("why.txt"), "{err:#}");
        assert_eq!(snapshot(&c.root), before, "nothing was filed or closed");
    }

    #[tokio::test]
    async fn supersede_takes_two_olds_and_closes_both() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (one, one_rel) = add_decision(&door, "a", "First of two").await;
        let (two, two_rel) = add_decision(&door, "b", "Second of two").await;

        // A key given twice is closed once.
        let done = box_supersede(
            &door,
            "b",
            &[one.as_str(), two.as_str(), one.as_str()],
            &new_entry("The merged decision", "Both are replaced.\n"),
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("supersede two: {e:#}"));

        let new = done["key"].as_str().unwrap();
        assert_eq!(done["closed"].as_array().unwrap().len(), 2, "{done}");
        let text = read(&c.root, done["rel_path"].as_str().unwrap());
        assert!(
            body_of(&text).starts_with(&format!(
                "**Supersedes:** [[{one}]]\n**Supersedes:** [[{two}]]\n\n"
            )),
            "{text}"
        );
        for rel in [one_rel, two_rel] {
            let old = read(&c.root, &rel);
            assert!(
                frontmatter_of(&old).contains("\nstatus: superseded\n"),
                "{old}"
            );
            assert!(
                body_of(&old).contains(&format!("**Superseded by:** [[{new}]]")),
                "{old}"
            );
        }
    }

    #[tokio::test]
    async fn a_close_that_fails_after_the_create_names_the_new_key_and_the_repair_command() {
        let c = checkout();
        let inner = LibrarianDoor::new(&c.ctx).unwrap();
        let (first, first_rel) = add_decision(&inner, "a", "Closes fine").await;
        let (second, second_rel) = add_decision(&inner, "b", "Fails to close").await;
        let door = FailUpdateOf {
            inner: &inner,
            id: second.clone(),
        };

        let err = box_supersede(
            &door,
            "a",
            &[first.as_str(), second.as_str()],
            &new_entry("The replacement", "Both go.\n"),
            &[],
        )
        .await
        .expect_err("the second close fails");

        let text = refusal_text(&err);
        let new_rel = std::fs::read_dir(c.root.join("docs/boxes/a/a"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.contains("the-replacement"))
            .expect("the new decision is written");
        let new_key = new_rel.trim_end_matches(".md");
        assert!(text.contains(new_key), "names the new key: {text}");
        assert!(
            text.contains(&format!("codescout box b close {second} superseded")),
            "names the repair command of the old that stayed: {text}"
        );
        assert!(
            !text.contains(&format!("close {first} superseded")),
            "the closed one is not repeated: {text}"
        );
        assert!(text.contains(&format!("closed so far: {first}")), "{text}");
        assert!(read(&c.root, &first_rel).contains("\nstatus: superseded\n"));
        assert!(
            read(&c.root, &second_rel).contains("\nstatus: open\n"),
            "the failed close wrote nothing"
        );
    }

    /// A decision anchored on `alpha` through `file_decision`, in box `key`.
    async fn anchored(door: &LibrarianDoor<'_>, key: &str, title: &str) -> (String, String) {
        let created = file_decision(
            door,
            key,
            &NewBoxEntry {
                kind: Some("decision"),
                ..new_entry(title, "We rely on alpha.\n")
            },
            &[ALPHA_TARGET.to_string()],
            &[],
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("file {title}: {e:#}"));
        let rel = {
            let said = &created;
            rel_in(
                door.root(),
                said["rel_path"]
                    .as_str()
                    .or(said["abs_path"].as_str())
                    .unwrap(),
            )
        }
        .to_string();
        (created["key"].as_str().unwrap().to_string(), rel)
    }

    fn state_of(c: &Checkout, key: &str) -> State {
        let set = load_all_decision_boxes(&RepoGraph::new(&c.root)).unwrap();
        assess(&set, set.doc_of(&Key::parse(key).unwrap()).unwrap(), &|t| {
            hash_in_worktree(&c.root, t)
        })
    }

    #[tokio::test]
    async fn reaffirm_rehashes_reconfirms_and_clears_reason_1_and_2() {
        let c = checkout();
        // A base decision superseded on 2026-11-10, and a decision that rests on it, anchored on
        // `alpha` as it was, written on 2026-11-01.
        put(
            &c.root,
            "docs/boxes/a/a/2026-11-02-base.md",
            "---\nentry_kind: decision\ntitle: Base\nstatus: superseded\nstatus_since: 2026-11-10\ncreated: 2026-11-02\nclosed: 2026-11-10\nlog:\n  - \"2026-11-02 open created me\"\n  - \"2026-11-10 open -> superseded me\"\n---\nBase.\n",
        );
        put(
            &c.root,
            "docs/boxes/a/a/2026-11-01-rests.md",
            &format!(
                "---\nentry_kind: decision\ntitle: Rests\nstatus: open\nstatus_since: 2026-11-01\ncreated: 2026-11-01\nlog:\n  - \"2026-11-01 open created me\"\nanchors:\n{}---\n**Rests on:** [[2026-11-02-base]]\n",
                anchor_line(ALPHA_TARGET, LIB_RS)
            ),
        );
        // `alpha` changes and the change is committed: reason 1. The base ended later: reason 2.
        put(
            &c.root,
            "src/lib.rs",
            &LIB_RS.replace("    1\n", "    100\n"),
        );
        commit_all(&c.root);
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let State::Suspect(reasons) = state_of(&c, "2026-11-01-rests") else {
            panic!("the decision is suspect before it is reaffirmed");
        };
        let said: Vec<String> = reasons.iter().map(ToString::to_string).collect();
        assert!(
            said.iter()
                .any(|r| r.contains("anchor src/lib.rs#alpha changed")),
            "{said:?}"
        );
        assert!(
            said.iter()
                .any(|r| r.contains("rests on [[2026-11-02-base]]")),
            "{said:?}"
        );

        let done = box_reaffirm(&door, "a", "2026-11-01-rests", None, None)
            .await
            .unwrap_or_else(|e| panic!("reaffirm: {e:#}"));

        assert_eq!(done["status"], json!("open"), "{done}");
        assert_eq!(done["anchors"], json!(1), "{done}");
        let text = read(&c.root, "docs/boxes/a/a/2026-11-01-rests.md");
        assert!(
            frontmatter_of(&text).contains(&format!("\nstatus_since: {}\n", today())),
            "{text}"
        );
        assert!(
            frontmatter_of(&text).contains(&format!("{} open confirmed", today())),
            "a confirmed log item: {text}"
        );
        let new_hash = hash_text(
            &target_text(
                &read(&c.root, "src/lib.rs"),
                &parse_target(ALPHA_TARGET).unwrap(),
            )
            .unwrap(),
        );
        assert!(
            frontmatter_of(&text).contains(&new_hash),
            "the anchor is hashed again: {text}"
        );
        assert!(
            body_of(&text).starts_with("**Rests on:** [[2026-11-02-base]]"),
            "the body is untouched: {text}"
        );
        assert_eq!(
            state_of(&c, "2026-11-01-rests"),
            State::Fresh,
            "both reasons are cleared"
        );
    }

    #[tokio::test]
    async fn reaffirm_twice_on_one_day_succeeds() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (key, rel) = anchored(&door, "a", "Rely on alpha").await;
        let first = box_reaffirm(&door, "a", &key, None, None)
            .await
            .unwrap_or_else(|e| panic!("first: {e:#}"));
        assert_eq!(first["anchors"], json!(1));

        // Same day, same actor: the status step changes no frontmatter. The anchors changed, so the
        // run still succeeds and writes them.
        put(
            &c.root,
            "src/lib.rs",
            &LIB_RS.replace("    1\n", "    100\n"),
        );
        commit_all(&c.root);
        let second = box_reaffirm(&door, "a", &key, None, None)
            .await
            .unwrap_or_else(|e| panic!("a second reaffirm on one day: {e:#}"));

        assert_eq!(second["anchors"], json!(1), "{second}");
        let text = read(&c.root, &rel);
        let new_hash = hash_text(
            &target_text(
                &read(&c.root, "src/lib.rs"),
                &parse_target(ALPHA_TARGET).unwrap(),
            )
            .unwrap(),
        );
        assert!(
            frontmatter_of(&text).contains(&new_hash),
            "the second run re-hashed: {text}"
        );
        assert_eq!(
            frontmatter_of(&text).matches("open confirmed").count(),
            1,
            "an equal log item is not appended twice: {text}"
        );
        assert_eq!(state_of(&c, &key), State::Fresh);

        // Nothing changed at all: the third run succeeds too, and the file is as it was.
        let before = read(&c.root, &rel);
        box_reaffirm(&door, "a", &key, None, None)
            .await
            .unwrap_or_else(|e| panic!("a third reaffirm that changes nothing: {e:#}"));
        assert_eq!(read(&c.root, &rel), before);
    }

    // mutation: `status_unconfirmed` says "re-hashed" for an entry that had no anchor to write, or
    // advises the same call again with no word on what to fix.
    #[test]
    fn a_failed_status_step_says_the_anchors_are_rehashed_only_when_there_were_some() {
        let with = refusal_text(&status_unconfirmed(
            "a",
            "2026-11-01-x",
            true,
            "the catalog is read-only",
        ));
        assert!(
            with.contains("the anchors of `2026-11-01-x` are re-hashed, but its status was not confirmed: the catalog is read-only"),
            "{with}"
        );
        let without = refusal_text(&status_unconfirmed(
            "a",
            "2026-11-01-x",
            false,
            "the catalog is read-only",
        ));
        assert!(
            without.contains(
                "the status of `2026-11-01-x` was not confirmed: the catalog is read-only"
            ) && !without.contains("re-hashed"),
            "{without}"
        );
        for text in [&with, &without] {
            assert!(
                text.contains("fix what that names, then repeat the call: codescout box a reaffirm 2026-11-01-x"),
                "{text}"
            );
        }
    }

    // Probe of the residual `reaffirm-of-a-blocked-or-deferred-decision-past-its-revisit`: a
    // blocked decision whose `revisit_by` has passed re-hashes its anchors, then fails at the status
    // step, and the repeat fails the same way.
    // mutation: check the passed `revisit_by` after `set_anchors`, or read the status class of a
    // decision that is not blocked or deferred, and the refusal comes after a write.
    #[tokio::test]
    async fn reaffirm_of_a_blocked_decision_past_its_revisit_date_is_refused_before_any_write() {
        let c = checkout();
        put(
            &c.root,
            "docs/boxes/p/p/readme.md",
            "---\nkind: collection\ntitle: P\nlifetime: ledger\nentry_kinds: [decision]\n\
             statuses: {open: open, parked: blocked, done: terminal}\n\
             initial_status: open\n---\nA box.\n",
        );
        let rel = "docs/boxes/p/p/2026-11-01-parked.md";
        let entry = |revisit_by: &str| {
            format!(
                "---\nentry_kind: decision\ntitle: Parked\nstatus: parked\nstatus_since: 2026-11-01\n\
                 created: 2026-11-01\nrevisit_by: {revisit_by}\nlog:\n  - \"2026-11-01 open created me\"\n\
                 anchors:\n{}---\nWe wait.\n",
                anchor_line(ALPHA_TARGET, LIB_RS)
            )
        };
        put(&c.root, rel, &entry("2026-11-10"));
        put(
            &c.root,
            "src/lib.rs",
            &LIB_RS.replace("    1\n", "    100\n"),
        );
        commit_all(&c.root);
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let before = snapshot(&c.root);

        for _ in 0..2 {
            let err = box_reaffirm(&door, "p", "2026-11-01-parked", None, None)
                .await
                .expect_err("a passed revisit_by of a blocked decision is refused");
            let text = refusal_text(&err);
            assert!(text.contains("revisit_by 2026-11-10 has passed"), "{text}");
            assert!(
                text.contains("box p edit 2026-11-01-parked") && !text.contains("repeat the call"),
                "the hint names the edit that moves the date, not a repeat: {text}"
            );
            assert_eq!(
                snapshot(&c.root),
                before,
                "a refused reaffirm writes nothing"
            );
        }

        // The date moves, and the same call succeeds and re-hashes the anchor.
        put(&c.root, rel, &entry("2099-01-01"));
        let done = box_reaffirm(&door, "p", "2026-11-01-parked", None, None)
            .await
            .unwrap_or_else(|e| panic!("reaffirm after the date moved: {e:#}"));
        assert_eq!(done["anchors"], json!(1), "{done}");
    }

    #[tokio::test]
    async fn reaffirm_refuses_a_superseded_decision() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (old, old_rel) = add_decision(&door, "a", "Soon replaced").await;
        box_supersede(
            &door,
            "a",
            &[old.as_str()],
            &new_entry("The replacement", "x\n"),
            &[],
        )
        .await
        .unwrap();
        let before = snapshot(&c.root);

        let err = box_reaffirm(&door, "a", &old, None, Some("still good"))
            .await
            .expect_err("a decision that left force is not reaffirmed");

        let text = refusal_text(&err);
        assert!(
            text.contains(&old) && text.contains("has left force") && text.contains("superseded"),
            "{text}"
        );
        assert_eq!(snapshot(&c.root), before, "nothing was written");
        assert!(read(&c.root, &old_rel).contains("\nstatus: superseded\n"));
    }

    #[tokio::test]
    async fn reaffirm_refuses_what_it_cannot_re_hash_and_names_the_repair() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (key, rel) = anchored(&door, "a", "Rely on alpha").await;
        let repair = format!("codescout box a reaffirm {key} --anchor <target>");

        // A stored target whose file differs from HEAD.
        put(
            &c.root,
            "src/lib.rs",
            &LIB_RS.replace("    1\n", "    100\n"),
        );
        let before = snapshot(&c.root);
        let err = box_reaffirm(&door, "a", &key, None, None)
            .await
            .unwrap_err();
        let text = refusal_text(&err);
        assert!(
            text.contains(ALPHA_TARGET) && text.contains("differs from HEAD"),
            "{text}"
        );
        assert!(text.contains(&repair), "{text}");
        // The first road for a file that was only edited is to commit it, not to replace the anchors.
        // mutation: the hint of a stored anchor leads with `--anchor` and never says to commit.
        assert!(
            text.contains("commit the target, then repeat the call"),
            "{text}"
        );
        assert_eq!(snapshot(&c.root), before);

        // A stored target whose file is gone.
        std::fs::remove_file(c.root.join("src/lib.rs")).unwrap();
        commit_all(&c.root);
        let before = snapshot(&c.root);
        let err = box_reaffirm(&door, "a", &key, None, None)
            .await
            .unwrap_err();
        let text = refusal_text(&err);
        assert!(
            text.contains(ALPHA_TARGET) && text.contains(&repair),
            "{text}"
        );
        assert!(
            !text.contains("commit the target"),
            "missing file should not suggest committing: {text}"
        );
        assert_eq!(snapshot(&c.root), before);

        // A stored list that does not read: refused without `--anchor`, repaired with it.
        let text = read(&c.root, &rel);
        let corrupt: String = text
            .split_inclusive('\n')
            .filter(|line| !line.starts_with("- src/lib.rs#alpha"))
            .map(|line| {
                if line == "anchors:\n" {
                    "anchors: [\"not an anchor\"]\n"
                } else {
                    line
                }
            })
            .collect();
        assert!(
            corrupt.contains("not an anchor") && !corrupt.contains("sha256"),
            "{corrupt}"
        );
        put(&c.root, &rel, &corrupt);
        put(&c.root, "src/lib.rs", LIB_RS);
        commit_all(&c.root);
        let before = snapshot(&c.root);
        let err = box_reaffirm(&door, "a", &key, None, None)
            .await
            .unwrap_err();
        let said = refusal_text(&err);
        assert!(
            said.contains("does not read") && said.contains(&repair),
            "{said}"
        );
        assert_eq!(snapshot(&c.root), before);
        box_reaffirm(&door, "a", &key, Some(&[ALPHA_TARGET.to_string()]), None)
            .await
            .unwrap_or_else(|e| panic!("`--anchor` repairs the corrupt list: {e:#}"));
        assert_eq!(state_of(&c, &key), State::Fresh);
    }

    // mutation: `locate_entry` skips an unparsed file whose path holds `/archive/` (there is no
    // archive folder; an entry is archived by its `archived:` line).
    #[tokio::test]
    async fn reaffirm_repairs_a_corrupt_decision_of_a_collection_named_archive() {
        let c = checkout();
        put(
            &c.root,
            "docs/boxes/archive/archive/readme.md",
            &readme(true),
        );
        commit_all(&c.root);
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (key, rel) = anchored(&door, "archive", "Rely on alpha").await;
        let corrupt: String = read(&c.root, &rel)
            .split_inclusive('\n')
            .filter(|line| !line.starts_with("- src/lib.rs#alpha"))
            .map(|line| {
                if line == "anchors:\n" {
                    "anchors: [\"not an anchor\"]\n"
                } else {
                    line
                }
            })
            .collect();
        assert!(corrupt.contains("not an anchor"), "{corrupt}");
        put(&c.root, &rel, &corrupt);
        commit_all(&c.root);

        box_reaffirm(
            &door,
            "archive",
            &key,
            Some(&[ALPHA_TARGET.to_string()]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("`--anchor` repairs the corrupt list: {e:#}"));
        assert!(!read(&c.root, &rel).contains("not an anchor"));
    }

    #[tokio::test]
    async fn reaffirm_with_anchors_replaces_the_list_and_a_reason_goes_under_reaffirmed() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (key, rel) = anchored(&door, "a", "Rely on alpha").await;

        // The section is missing: it is added at the end of the body.
        box_reaffirm(
            &door,
            "a",
            &key,
            Some(&["src/lib.rs#beta".to_string()]),
            Some("measured again\n"),
        )
        .await
        .unwrap_or_else(|e| panic!("{e:#}"));
        let text = read(&c.root, &rel);
        assert!(
            frontmatter_of(&text).contains("src/lib.rs#beta sha256:"),
            "{text}"
        );
        assert!(
            !frontmatter_of(&text).contains("src/lib.rs#alpha"),
            "the list is replaced: {text}"
        );
        assert!(
            body_of(&text).ends_with(&format!(
                "We rely on alpha.\n\n## Reaffirmed\n\n{}: measured again\n",
                today()
            )),
            "{text}"
        );

        // The section exists: the paragraph goes at the end of that section, not of the body.
        let (other, other_rel) = {
            let added = box_add(
                &door,
                "a",
                "decision",
                "Has a section",
                "Why.\n\n## Reaffirmed\n\n2026-01-01: older\n\n## Notes\n\nn\n",
                None,
            )
            .await
            .unwrap();
            let rel = rel_in(&c.root, added["entry"]["path"].as_str().unwrap());
            (added["entry"]["key"].as_str().unwrap().to_string(), rel)
        };
        box_reaffirm(&door, "a", &other, None, Some("again"))
            .await
            .unwrap_or_else(|e| panic!("{e:#}"));
        let text = read(&c.root, &other_rel);
        assert_eq!(text.matches("## Reaffirmed").count(), 1, "{text}");
        assert!(
            body_of(&text).contains(&format!(
                "## Reaffirmed\n\n2026-01-01: older\n\n{}: again\n\n## Notes\n\nn\n",
                today()
            )),
            "{text}"
        );
    }

    /// A box that anchors `law` (and holds `note`s, which take no anchors), a law anchored on `alpha`
    /// as it was, and a note.
    fn law_box(c: &Checkout) -> (String, String) {
        put(
            &c.root,
            "docs/boxes/l/l/readme.md",
            "---\nkind: collection\ntitle: L\nlifetime: ledger\nentry_kinds: [law, note]\nanchored_kinds: [law]\n\
             statuses: {open: open, done: terminal, dropped: terminal}\ninitial_status: open\n---\n\
             A box.\n",
        );
        let law = "docs/boxes/l/l/2026-11-01-never.md";
        put(
            &c.root,
            law,
            &format!(
                "---\nentry_kind: law\ntitle: Never\nstatus: open\nstatus_since: 2026-11-01\n\
                 created: 2026-11-01\nlog:\n  - \"2026-11-01 open created me\"\nanchors:\n{}---\n\
                 Never.\n",
                anchor_line(ALPHA_TARGET, LIB_RS)
            ),
        );
        let note = "docs/boxes/l/l/2026-11-01-aside.md";
        put(
            &c.root,
            note,
            "---\nentry_kind: note\ntitle: Aside\nstatus: open\nstatus_since: 2026-11-01\n\
             created: 2026-11-01\nlog:\n  - \"2026-11-01 open created me\"\n---\nAn aside.\n",
        );
        (law.to_string(), note.to_string())
    }

    // The defect `a-kind-that-a-box-lists-in-anchored-kinds-can-take-anchors`: the readme of the
    // `laws` box tells the agent to confirm a law with `reaffirm`, and `reaffirm` refused every kind
    // but `decision`.
    // mutation: gate on `entry_kind != DECISION` again, and this test fails with "only a decision".
    #[tokio::test]
    async fn reaffirm_accepts_a_kind_the_box_anchors() {
        let c = checkout();
        let (law, _) = law_box(&c);
        put(
            &c.root,
            "src/lib.rs",
            &LIB_RS.replace("    1\n", "    100\n"),
        );
        commit_all(&c.root);
        let door = LibrarianDoor::new(&c.ctx).unwrap();

        let done = box_reaffirm(&door, "l", "2026-11-01-never", None, Some("still true"))
            .await
            .unwrap_or_else(|e| panic!("reaffirm of a law: {e:#}"));

        assert_eq!(done["key"], json!("2026-11-01-never"), "{done}");
        assert_eq!(done["anchors"], json!(1), "{done}");
        let text = read(&c.root, &law);
        let new_hash = hash_text(
            &target_text(
                &read(&c.root, "src/lib.rs"),
                &parse_target(ALPHA_TARGET).unwrap(),
            )
            .unwrap(),
        );
        assert!(
            frontmatter_of(&text).contains(&new_hash),
            "the anchor of the law is hashed again: {text}"
        );
        assert!(
            frontmatter_of(&text).contains(&format!("{} open confirmed", today())),
            "a confirmed log item: {text}"
        );
        assert!(
            body_of(&text).contains(&format!("## Reaffirmed\n\n{}: still true", today())),
            "{text}"
        );
    }

    // mutation: test the kind against `entry_kinds` instead of the kinds the box anchors, and the
    // note is reaffirmed.
    #[tokio::test]
    async fn reaffirm_refuses_a_kind_the_box_does_not_anchor_and_names_the_kinds() {
        let c = checkout();
        let (_, _) = law_box(&c);
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let before = snapshot(&c.root);

        let err = box_reaffirm(&door, "l", "2026-11-01-aside", None, None)
            .await
            .expect_err("a note is not an anchored kind of the box");

        let text = refusal_text(&err);
        assert!(
            text.contains("kind `note`")
                && text.contains("box l reaffirms only entries of kind `law`")
                && text.contains("name an entry of one of those kinds"),
            "{text}"
        );
        assert!(
            !text.contains("only a decision"),
            "the text names the kinds of the box, not decision: {text}"
        );
        assert_eq!(snapshot(&c.root), before, "nothing was written");
    }

    // A box with no `anchored_kinds` anchors `decision` only, so a finding is refused and the text
    // names `decision`.
    #[tokio::test]
    async fn reaffirm_still_takes_only_a_decision_in_a_box_without_anchored_kinds() {
        let c = checkout();
        put(
            &c.root,
            "docs/boxes/a/a/2026-11-01-seen.md",
            "---\nentry_kind: finding\ntitle: Seen\nstatus: open\nstatus_since: 2026-11-01\n\
             created: 2026-11-01\nlog:\n  - \"2026-11-01 open created me\"\n---\nSeen.\n",
        );
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let before = snapshot(&c.root);

        let err = box_reaffirm(&door, "a", "2026-11-01-seen", None, None)
            .await
            .expect_err("a finding is not reaffirmed in a box that anchors decisions");

        let text = refusal_text(&err);
        assert!(
            text.contains("kind `finding`")
                && text.contains("box a reaffirms only entries of kind `decision`"),
            "{text}"
        );
        assert_eq!(snapshot(&c.root), before, "nothing was written");
    }

    #[tokio::test]
    async fn add_with_anchor_is_refused_for_a_kind_other_than_decision() {
        let c = checkout();
        // A box that declares one entry kind, `finding`, so no kind needs to be given.
        put(
            &c.root,
            "docs/boxes/f/f/readme.md",
            "---\nkind: collection\ntitle: F\nlifetime: ledger\nentry_kinds: [finding]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nA box.\n",
        );
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let before = snapshot(&c.root);

        for (box_key, kind) in [("a", Some("finding")), ("f", None)] {
            let entry = NewBoxEntry {
                kind,
                ..new_entry("A finding with an anchor", "Seen.\n")
            };
            let err = file_decision(
                &door,
                box_key,
                &entry,
                &[ALPHA_TARGET.to_string()],
                &[],
                &[],
            )
            .await
            .expect_err("an anchor is for a decision");
            let text = refusal_text(&err);
            assert!(
                text.contains("`finding`") && text.contains("`decision`"),
                "{box_key}: {text}"
            );
            assert_eq!(snapshot(&c.root), before, "{box_key}: nothing was written");
        }
        // No kind given in a box of two kinds: refused, naming the kinds.
        let err = file_decision(
            &door,
            "a",
            &new_entry("No kind", "x\n"),
            &[ALPHA_TARGET.to_string()],
            &[],
            &[],
        )
        .await
        .unwrap_err();
        assert!(refusal_text(&err).contains("decision, finding"), "{err:#}");
        assert_eq!(snapshot(&c.root), before);

        // A decision takes it, and the entry file holds the anchor.
        let (key, rel) = anchored(&door, "a", "A decision with an anchor").await;
        assert!(frontmatter_of(&read(&c.root, &rel)).contains(&format!("{ALPHA_TARGET} sha256:")));
        assert_eq!(state_of(&c, &key), State::Fresh);
    }

    #[tokio::test]
    async fn add_with_anchor_takes_a_kind_the_readme_lists_in_anchored_kinds_and_only_that() {
        let c = checkout();
        put(
            &c.root,
            "docs/boxes/l/l/readme.md",
            "---\nkind: collection\ntitle: L\nlifetime: ledger\nentry_kinds: [law, decision]\nanchored_kinds: [law]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nA box.\n",
        );
        let door = LibrarianDoor::new(&c.ctx).unwrap();

        // A law takes the anchor, and the entry file holds it.
        let law = NewBoxEntry {
            kind: Some("law"),
            ..new_entry("A law with an anchor", "Never.\n")
        };
        let filed = file_decision(&door, "l", &law, &[ALPHA_TARGET.to_string()], &[], &[])
            .await
            .unwrap();
        assert_eq!(filed["anchors"], json!(1), "{filed}");
        let rel = {
            let said = &filed;
            rel_in(
                door.root(),
                said["rel_path"]
                    .as_str()
                    .or(said["abs_path"].as_str())
                    .unwrap(),
            )
        };
        assert!(frontmatter_of(&read(&c.root, &rel)).contains(&format!("{ALPHA_TARGET} sha256:")));

        // The box lists `law` alone, so its `decision` is refused, naming what the box anchors.
        let before = snapshot(&c.root);
        let decision = NewBoxEntry {
            kind: Some("decision"),
            ..new_entry("A decision with an anchor", "We chose.\n")
        };
        let err = file_decision(&door, "l", &decision, &[ALPHA_TARGET.to_string()], &[], &[])
            .await
            .unwrap_err();
        let text = refusal_text(&err);
        assert!(
            text.contains("a kind this box anchors (`law`)") && text.contains("kind `decision`"),
            "{text}"
        );
        assert_eq!(snapshot(&c.root), before, "nothing was written");
    }

    #[tokio::test]
    async fn add_with_an_anchor_a_live_decision_holds_is_refused_and_distinct_from_lets_it_through()
    {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (first, _) = anchored(&door, "a", "Rely on alpha").await;
        let before = snapshot(&c.root);
        let second = NewBoxEntry {
            kind: Some("decision"),
            ..new_entry("Lean on alpha too", "Also alpha.\n")
        };

        let err = file_decision(&door, "a", &second, &[ALPHA_TARGET.to_string()], &[], &[])
            .await
            .unwrap_err();
        let near = err
            .downcast_ref::<crate::memory::intent::boxes::NearDuplicate>()
            .unwrap_or_else(|| panic!("a near-duplicate refusal: {err:#}"));
        assert_eq!(near.matches[0].key, first, "{near}");
        assert_eq!(snapshot(&c.root), before, "nothing was written");

        let filed = file_decision(
            &door,
            "a",
            &second,
            &[ALPHA_TARGET.to_string()],
            std::slice::from_ref(&first),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(filed["related"][0]["key"], json!(first), "{filed}");
        assert_eq!(filed["related"][0]["why"], json!("anchor"), "{filed}");
        assert_eq!(filed["anchors"], json!(1), "{filed}");
    }

    #[tokio::test]
    async fn reaffirm_and_add_anchor_js_iife_and_omit_commit_hint_when_file_equals_head() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        let (key, rel) = anchored(&door, "a", "Rely on alpha").await;

        let iife_js = "(() => {\n    function helper() {\n        return 1;\n    }\n})();\n";
        let two_helpers_js = "(function first() {\n    function helper() { return 1; }\n})();\n(function second() {\n    function helper() { return 2; }\n})();\n";
        let note_md = "# Title\n\n## Present\n\n<!-- @seg present -->\nbody\n<!-- @end -->\n";
        put(&c.root, "path/file.js", iife_js);
        put(&c.root, "path/two.js", two_helpers_js);
        put(&c.root, "docs/note.md", note_md);
        commit_all(&c.root);

        // 1. Committed JS file-level IIFE anchored via bare `#helper` canonicalizes to
        //    `path/file.js#<function>/helper` in frontmatter, emits an `understood` note, and
        //    checks fresh via exact lookup.
        let reaffirmed = box_reaffirm(
            &door,
            "a",
            &key,
            Some(&["path/file.js#helper".to_string()]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("reaffirm bare IIFE helper: {e:#}"));
        assert_eq!(
            reaffirmed["understood"],
            json!(["anchor: path/file.js#helper read as path/file.js#<function>/helper"]),
            "{reaffirmed}"
        );
        assert!(
            frontmatter_of(&read(&c.root, &rel)).contains("path/file.js#<function>/helper sha256:"),
            "{}",
            read(&c.root, &rel)
        );
        assert_eq!(state_of(&c, &key), State::Fresh);

        // 1b. Reaffirming with the exact full path emits NO `understood` note.
        let exact_reaffirmed = box_reaffirm(
            &door,
            "a",
            &key,
            Some(&["path/file.js#<function>/helper".to_string()]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("reaffirm exact IIFE helper: {e:#}"));
        assert!(
            exact_reaffirmed.get("understood").is_none(),
            "exact path should not emit understood note: {exact_reaffirmed}"
        );

        // 1c. `file_decision` (`add --anchor`) and `box_supersede` emit `understood` for bare
        //     IIFE targets and omit it for exact targets.
        let other_js = "(() => {\n    function initHelper() { return 1; }\n    function supHelper() { return 2; }\n})();\n";
        put(&c.root, "path/other.js", other_js);
        commit_all(&c.root);
        let added = file_decision(
            &door,
            "a",
            &NewBoxEntry {
                kind: Some("decision"),
                ..new_entry("Add bare IIFE anchor", "Body.\n")
            },
            &["path/other.js#initHelper".to_string()],
            &[],
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            added["understood"],
            json!(["anchor: path/other.js#initHelper read as path/other.js#<function>/initHelper"]),
            "{added}"
        );
        let added_key = added["key"].as_str().unwrap().to_string();
        let superseded = box_supersede(
            &door,
            "a",
            &[added_key.as_str()],
            &new_entry("Supersede with bare IIFE anchor", "Body.\n"),
            &["path/other.js#supHelper".to_string()],
        )
        .await
        .unwrap();
        assert_eq!(
            superseded["understood"],
            json!(["anchor: path/other.js#supHelper read as path/other.js#<function>/supHelper"]),
            "{superseded}"
        );
        let sup_key = superseded["key"].as_str().unwrap().to_string();
        let superseded_exact = box_supersede(
            &door,
            "a",
            &[sup_key.as_str()],
            &new_entry("Supersede with exact IIFE anchor", "Body.\n"),
            &["path/other.js#<function>/supHelper".to_string()],
        )
        .await
        .unwrap();
        assert!(
            superseded_exact.get("understood").is_none(),
            "exact path should not emit understood note: {superseded_exact}"
        );

        // 2. Filing a second decision with the explicit `#<function>/helper` spelling (or bare
        //    `#helper`) detects the anchor clash against the first decision.
        for spelling in ["path/file.js#<function>/helper", "path/file.js#helper"] {
            let second = NewBoxEntry {
                kind: Some("decision"),
                ..new_entry("Second decision on helper", "Body.\n")
            };
            let err = file_decision(&door, "a", &second, &[spelling.to_string()], &[], &[])
                .await
                .unwrap_err();
            let near = err
                .downcast_ref::<crate::memory::intent::boxes::NearDuplicate>()
                .unwrap_or_else(|| panic!("{spelling} should clash as NearDuplicate: {err:#}"));
            assert_eq!(near.matches[0].key, key, "{spelling}: {near}");
        }

        // 2b. Anchoring via explicit `#<function>/helper` in `reaffirm` also succeeds and checks
        //     fresh (and deduplicates when both spellings are passed together).
        box_reaffirm(
            &door,
            "a",
            &key,
            Some(&[
                "path/file.js#helper".to_string(),
                "path/file.js#<function>/helper".to_string(),
            ]),
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("reaffirm full IIFE name_path: {e:#}"));
        let entry_text = read(&c.root, &rel);
        let fm = frontmatter_of(&entry_text);
        assert_eq!(
            fm.matches("path/file.js#<function>/helper sha256:").count(),
            1,
            "duplicate spellings must collapse to one stored anchor: {fm}"
        );
        assert_eq!(state_of(&c, &key), State::Fresh);

        // 3. Ambiguous bare name refuses cleanly, lists candidates, and has NO commit hint.
        let err = box_reaffirm(
            &door,
            "a",
            &key,
            Some(&["path/two.js#helper".to_string()]),
            None,
        )
        .await
        .unwrap_err();
        let rec = err
            .downcast_ref::<RecoverableError>()
            .expect("recoverable error");
        assert!(
            rec.message.contains("first/helper") && rec.message.contains("second/helper"),
            "{}",
            rec.message
        );
        assert!(
            rec.guidance.is_none(),
            "clean file should not get commit hint: {:?}",
            rec.guidance
        );

        // 4. Non-existent symbol, missing heading, and missing segment on clean committed files
        //    all refuse WITHOUT the `"commit the file first"` hint, in both `reaffirm --anchor`
        //    and `add --anchor` (`file_decision`).
        for (target, expected_msg) in [
            ("path/file.js#does_not_exist", "not found"),
            ("docs/note.md#Missing Heading", "not found"),
            ("docs/note.md#@missing-seg", "not found"),
        ] {
            let err = box_reaffirm(&door, "a", &key, Some(&[target.to_string()]), None)
                .await
                .unwrap_err();
            let rec = err
                .downcast_ref::<RecoverableError>()
                .expect("recoverable error");
            assert!(
                rec.message.contains(expected_msg),
                "{target}: {}",
                rec.message
            );
            assert!(
                rec.guidance.is_none(),
                "{target}: clean file should not get commit hint: {:?}",
                rec.guidance
            );

            let entry = NewBoxEntry {
                kind: Some("decision"),
                ..new_entry("Clean missing target", "Body.\n")
            };
            let err = file_decision(&door, "a", &entry, &[target.to_string()], &[], &[])
                .await
                .unwrap_err();
            let rec = err
                .downcast_ref::<RecoverableError>()
                .expect("recoverable error");
            assert!(
                rec.message.contains(expected_msg),
                "add {target}: {}",
                rec.message
            );
            assert!(
                rec.guidance.is_none(),
                "add {target}: clean file should not get commit hint: {:?}",
                rec.guidance
            );
        }

        // 5. Dirty / uncommitted file STILL gets the `"commit the file first"` hint.
        put(
            &c.root,
            "path/file.js",
            &iife_js.replace("return 1;", "return 2;"),
        );
        let err = box_reaffirm(
            &door,
            "a",
            &key,
            Some(&["path/file.js#helper".to_string()]),
            None,
        )
        .await
        .unwrap_err();
        let rec = err
            .downcast_ref::<RecoverableError>()
            .expect("recoverable error");
        assert!(rec.message.contains("differs from HEAD"), "{}", rec.message);
        let hint = rec
            .guidance
            .as_ref()
            .expect("dirty file must keep commit hint")
            .text();
        assert!(hint.contains("commit the file first"), "{hint}");

        // 6. Untracked file STILL gets the `"commit the file first"` hint.
        put(&c.root, "path/untracked.js", iife_js);
        let err = box_reaffirm(
            &door,
            "a",
            &key,
            Some(&["path/untracked.js#helper".to_string()]),
            None,
        )
        .await
        .unwrap_err();
        let rec = err
            .downcast_ref::<RecoverableError>()
            .expect("recoverable error");
        assert!(
            rec.message.contains("git does not track"),
            "{}",
            rec.message
        );
        let hint = rec
            .guidance
            .as_ref()
            .expect("untracked file must keep commit hint")
            .text();
        assert!(hint.contains("commit the file first"), "{hint}");

        // 7. Stored-anchor reaffirm on `Unwatched` (git assume-unchanged) omits both `"commit the
        //    target"` and `"replace the stored anchors"` — the error itself gives the git command.
        git(&c.root, &["checkout", "--", "path/file.js"]);
        git(
            &c.root,
            &["update-index", "--assume-unchanged", "path/file.js"],
        );
        let err = box_reaffirm(&door, "a", &key, None, None)
            .await
            .unwrap_err();
        let rec = err
            .downcast_ref::<RecoverableError>()
            .expect("recoverable error");
        assert!(
            rec.message.contains("--no-assume-unchanged"),
            "{}",
            rec.message
        );
        assert!(
            rec.guidance.is_none(),
            "unwatched stored anchor must omit replace/commit hint: {:?}",
            rec.guidance
        );
        git(
            &c.root,
            &["update-index", "--no-assume-unchanged", "path/file.js"],
        );
    }

    #[test]
    fn stored_anchor_hint_omits_replace_advice_for_unwatched_git_and_unreadable() {
        let t = || "src/lib.rs#alpha".to_string();
        for err in [
            PrepareError::Unwatched { target: t() },
            PrepareError::Git {
                target: t(),
                why: "bad revision 'HEAD'".into(),
            },
            PrepareError::Unreadable {
                target: t(),
                why: "permission denied".into(),
            },
        ] {
            assert_eq!(
                stored_anchor_hint("a", "2026-11-01-k", &err),
                None,
                "{err:?}"
            );
        }
        for err in [
            PrepareError::Missing { target: t() },
            PrepareError::Outside { target: t() },
            PrepareError::Ignored { target: t() },
            PrepareError::Anchor {
                target: t(),
                error: crate::librarian::lifecycle::anchor::AnchorError::SymbolNotFound {
                    name_path: "alpha".into(),
                },
            },
        ] {
            let hint = stored_anchor_hint("a", "2026-11-01-k", &err)
                .unwrap_or_else(|| panic!("expected replace hint for {err:?}"));
            assert!(
                hint.contains("replace the stored anchors") && !hint.contains("commit the target"),
                "{err:?}: {hint}"
            );
        }
    }

    #[tokio::test]
    async fn reaffirm_without_anchor_does_not_rebind_deleted_top_level_symbol_to_nested_method() {
        let c = checkout();
        let door = LibrarianDoor::new(&c.ctx).unwrap();
        put(
            &c.root,
            "src/run.rs",
            "pub fn run() -> u32 { 1 }\n\npub struct S;\nimpl S {\n    pub fn run() -> u32 { 2 }\n}\n",
        );
        commit_all(&c.root);

        let entry = NewBoxEntry {
            kind: Some("decision"),
            ..new_entry("Rely on top-level run", "Body.\n")
        };
        let filed = file_decision(
            &door,
            "a",
            &entry,
            &["src/run.rs#run".to_string()],
            &[],
            &[],
        )
        .await
        .unwrap();
        let key = filed["key"].as_str().unwrap().to_string();

        // Delete top-level `fn run()`, leaving only `impl S { pub fn run() }`.
        put(
            &c.root,
            "src/run.rs",
            "pub struct S;\nimpl S {\n    pub fn run() -> u32 { 2 }\n}\n",
        );
        commit_all(&c.root);

        let before = snapshot(&c.root);
        let err = box_reaffirm(&door, "a", &key, None, None)
            .await
            .unwrap_err();
        let text = refusal_text(&err);
        assert!(
            text.contains("src/run.rs#run") && text.contains("not found"),
            "stored-anchor reaffirm must not silently rebind to S/run: {text}"
        );
        assert_eq!(snapshot(&c.root), before, "refused reaffirm writes nothing");
    }
}
