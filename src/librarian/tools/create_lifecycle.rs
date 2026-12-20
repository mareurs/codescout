//! `doc(action="create")` in a lifecycle collection. Entry mode: `collection` names the
//! collection by its key, and the call makes an entry in it from the collection's schema and
//! `## Entry template`. Collection mode: `kind: "collection"` and a `rel_path` make a collection
//! readme from a title, the schema keys in `extra` and a body. Box mode: `kind: "box"` and a
//! `rel_path` make a box readme from a title, an optional `summary` in `extra` and a body. Each
//! way the new document's key
//! is checked against every key of the checkout before anything is written, and the file is made
//! through [`write_new`], so every guard `create` has applies and a second writer never harms the
//! first. The checkout is [`super::create::write_project`]'s: one that has opted in (E7c-1, R1).

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use chrono::NaiveDate;
use serde_json::{json, Value};

use super::create::{is_iso_date, validate_rel_path, write_new, Args, Content, NewArtifact};
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::identity::key::{key_of, Key, KeyError};
use crate::librarian::identity::key_space::{self, KEY_SPACE_FILE_REL};
use crate::librarian::lifecycle::address::{Address, CollectionPath};
use crate::librarian::lifecycle::box_folder::{
    box_readme_of, has_readme, parse_box_readme, BOX_KIND,
};
use crate::librarian::lifecycle::collection::{
    collection_readme, load_collection, refuse_old_layout,
};
use crate::librarian::lifecycle::layout::{
    place, reserved_text, Placement, PlacementError, Role, BOXES_DIR, SCRIPTS_FOLDER,
};
use crate::librarian::lifecycle::refs::{evaluate, Evaluated, RefProblem, Targets};
use crate::librarian::lifecycle::scan::list_checkout_paths;
use crate::librarian::lifecycle::schema::{SchemaError, KEY_LIFETIME};
use crate::librarian::lifecycle::write::{new_entry_with_stem, NewEntry, WriteProblem};
use crate::markdown::frontmatter::{self, Frontmatter};

/// The catalog kind, and the frontmatter `kind`, of an entry.
const ENTRY_KIND: &str = "entry";

/// The arguments of an entry create, checked and split: `extra` gives up `revisit_by`,
/// `revisit_when`, `valid` and `fixed_stem` by name, and the rest of it are the declared fields.
struct EntryArgs<'a> {
    collection: &'a str,
    entry_kind: &'a str,
    title: &'a str,
    revisit_by: Option<NaiveDate>,
    revisit_when: Option<&'a str>,
    valid: Option<&'a str>,
    fixed_stem: Option<String>,
    fields: BTreeMap<String, Value>,
}

fn refuse(text: impl Into<String>) -> anyhow::Error {
    LibrarianRecoverableError::new(text)
}

/// The checks of an entry create that read no file and no catalog. `create::parse_args` runs them,
/// so `preflight` refuses a malformed entry call with its own error before the call resolves.
pub(super) fn check_args(collection: &str, a: &Args) -> Result<()> {
    entry_args(collection, a).map(|_| ())
}

fn entry_args<'a>(collection: &'a str, a: &'a Args) -> Result<EntryArgs<'a>> {
    if a.kind.as_deref() == Some("collection") {
        return Err(refuse(
            "kind \"collection\" makes a collection and takes no `collection` key; drop \
             `collection` and pass rel_path=\"docs/boxes/<box>/<collection>/readme.md\"",
        ));
    }
    if a.rel_path.is_some() {
        return Err(refuse(
            "an entry's path comes from its collection and title, so `collection` takes no \
             `rel_path`; remove rel_path",
        ));
    }
    let refused: Vec<&str> = [
        ("owners", !a.owners.is_empty()),
        ("topic", a.topic.is_some()),
        ("time_scope", a.time_scope.is_some()),
        ("augment", a.augment.is_some()),
    ]
    .into_iter()
    .filter_map(|(name, given)| given.then_some(name))
    .collect();
    if !refused.is_empty() {
        return Err(refuse(format!(
            "an entry takes no owners, topic, time_scope or augment, and this call gives {}; \
             remove them",
            refused.join(", ")
        )));
    }
    let Some(entry_kind) = a.kind.as_deref() else {
        return Err(refuse(
            "an entry needs `kind`; pass one of the entry_kinds the collection readme declares",
        ));
    };
    let Some(title) = a.title.as_deref() else {
        return Err(refuse("an entry needs `title`; pass the entry's title"));
    };
    let mut fields = a.extra.clone();
    let revisit_by = match fields.remove("revisit_by") {
        None | Some(Value::Null) => None,
        Some(v) if is_iso_date(&v) => v
            .as_str()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()),
        Some(_) => {
            return Err(refuse(
                "extra.revisit_by is not a YYYY-MM-DD date; pass a date such as 2026-12-01",
            ))
        }
    };
    let revisit_when = match a.extra.get("revisit_when") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => {
            return Err(refuse(
                "extra.revisit_when is not text; pass the event the entry waits on",
            ))
        }
    };
    fields.remove("revisit_when");
    let valid =
        match a.extra.get("valid") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.as_str()),
            Some(_) => return Err(refuse(
                "extra.valid is not a string; pass the text of the entry's Valid line, such as \
                 \"dated 2026-11-14\"",
            )),
        };
    fields.remove("valid");
    let fixed_stem = match fields.remove("fixed_stem") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => match Key::parse(&s) {
            Ok(key) => Some(key.to_string()),
            Err(e) => {
                return Err(refuse(format!(
                    "extra.fixed_stem `{s}` is not a valid entry key: {e}"
                )));
            }
        },
        Some(_) => {
            return Err(refuse(
                "extra.fixed_stem is not a string; pass a canonical entry key",
            ));
        }
    };
    Ok(EntryArgs {
        collection,
        entry_kind,
        title,
        revisit_by,
        revisit_when,
        valid,
        fixed_stem,
        fields,
    })
}

/// The problems a write function found, as the problem half of one `<problem>; <remedy>` text:
/// each problem's own `; ` is written `, `, and several join with ` | `. `update` on an entry
/// words its refusal with it too. An `Invalid` is the problems it holds: its own text ends in the
/// remedy this text is given, so the refusal that holds both says it once.
pub(super) fn problems_text(problems: &[WriteProblem]) -> String {
    problems
        .iter()
        .map(|p| match p {
            WriteProblem::Invalid(held) => held
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" | "),
            other => other.to_string(),
        })
        .map(|text| text.replace("; ", ", "))
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The problems [`evaluate`] found in the `ref` fields a write sets, as one refusal: each problem's
/// own one-line text, as `check` reports it, several joined with ` | `. `update` on an entry refuses
/// with it too.
pub(super) fn ref_refusal(problems: &[RefProblem]) -> anyhow::Error {
    refuse(
        problems
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" | "),
    )
}

/// The problems `new_entry` found, as one `<problem>; <remedy>` text (see [`problems_text`]).
fn problems_refusal(problems: &[WriteProblem]) -> anyhow::Error {
    refuse(format!(
        "the entry cannot be created: {}; fix each problem named",
        problems_text(problems)
    ))
}

/// What a key check is for: it words the refusal.
#[derive(Clone, Copy)]
enum KeyOwner {
    Entry,
    Collection,
    Box,
}

impl KeyOwner {
    fn noun(self) -> &'static str {
        match self {
            KeyOwner::Entry => "entry",
            KeyOwner::Collection => "collection",
            KeyOwner::Box => "box",
        }
    }

    fn remedy_for_clash(self) -> &'static str {
        match self {
            KeyOwner::Entry => "give a title that makes another key",
            KeyOwner::Collection => {
                "give the collection another folder name, or move or remove the holder named \
                 above when it is an old document"
            }
            KeyOwner::Box => {
                "give the box another folder name, or move or remove the holder named above \
                 when it is an old document"
            }
        }
    }

    fn remedy_for_taken_path(self) -> &'static str {
        match self {
            KeyOwner::Entry => "give another title, or update the entry that is there",
            KeyOwner::Collection => "give another folder name, or use the collection that is there",
            KeyOwner::Box => "give another folder name, or use the box that is there",
        }
    }
}

/// Refuse a document whose key some other document of the checkout already has (keys are
/// repository-wide), or whose path is taken. Compares the keys of the paths git lists (tracked
/// and untracked, not ignored) that lie inside the key space (`.codescout/key-space.toml` names
/// the subtrees outside it, which have no key). A key-space file that cannot be read counts as an
/// empty one, so every path counts and the create is only stopped by a real holder. Reads no
/// document. `rel_path` and `key` are the candidate's.
fn check_key(root: &Path, rel_path: &str, key: &Key, owner: KeyOwner) -> Result<()> {
    let paths = list_checkout_paths(root).map_err(|e| {
        refuse(format!(
            "the key check cannot list the files of the checkout: {}; use a project root that \
             is the top level of its git checkout",
            format!("{e:#}").replace("; ", ", ")
        ))
    })?;
    if paths.iter().any(|p| p == rel_path) {
        return Err(refuse(format!(
            "path exists: {rel_path}; {}",
            owner.remedy_for_taken_path()
        )));
    }
    let boundary = crate::librarian::lifecycle::scan::unlisted_git_ancestor(root, rel_path, &paths)
        .map_err(|_| refuse(format!(
            "cannot check Git visibility for `{rel_path}`. Check that `git ls-files` runs in this checkout"
        )))?;
    if let Some(repository) = boundary {
        return Err(refuse(format!(
            "`{rel_path}` is inside nested Git repository `{repository}`, whose contents this checkout does not list. Retry with workspace=<absolute path to that repository> or use a destination in this checkout"
        )));
    }
    // A path outside the key space has no key: the one rule the key gate and the derived index
    // read (`.codescout/key-space.toml`), read the same way so the door and the gate agree. It is
    // read once per call. A taken path above stays a refusal wherever it is.
    // A file that does not read is an empty key space, so every path counts: the door is then only
    // stricter than the gate (it can count more holders, never fewer), and a peer's half-edited
    // file does not stop every create of a shared checkout. The reason is told only when a
    // holder stops the create (operator ruling 2026-11-22).
    let (space, unreadable) = match key_space::load(root) {
        Ok(space) => (space, None),
        Err(e) => (
            key_space::KeySpace::empty(),
            Some(format!("{e:#}").replace("; ", ", ")),
        ),
    };
    let holders: Vec<&str> = paths
        .iter()
        .filter(|p| !space.is_outside(p))
        .filter(|p| key_of(p).is_ok_and(|k| &k == key))
        .map(String::as_str)
        .collect();
    if !holders.is_empty() {
        let unread = unreadable
            .map(|why| {
                format!(
                    ", and {KEY_SPACE_FILE_REL} could not be read ({why}), so every path \
                     counted, which may include the holder: fix that file"
                )
            })
            .unwrap_or_default();
        return Err(refuse(format!(
            "the new {} {rel_path} has the key {:?}, which {} already has (keys are \
             repository-wide{unread}); {}",
            owner.noun(),
            key.as_str(),
            holders.join(", "),
            owner.remedy_for_clash()
        )));
    }
    Ok(())
}

/// Create an entry in the collection `a.collection` names: load the collection from the
/// session's checkout, refuse a `ref` value that names no fit entry ([`evaluate`]), render the
/// entry with `new_entry`, check its key, then write it with
/// [`write_new`]. Returns `{"key", "rel_path", "collection"}`, plus `id` where the key cannot
/// address the entry, and `understood` when a `ref` value was read as a bare key; no holders are
/// counted, `check_key` refused them all;
/// the `collection` field also keeps the flat-tracker guide sections from matching the entry.
pub(super) async fn entry_mode(
    ctx: &ToolContext,
    project: &crate::librarian::current_project::CurrentProject,
    a: &Args,
) -> Result<Value> {
    let Some(collection) = a.collection.as_deref() else {
        return Err(anyhow::anyhow!(
            "entry_mode is called only for a create that names a collection"
        ));
    };
    let input = entry_args(collection, a)?;
    let root = project.abs_path.as_path();
    let loaded = load_collection(root, input.collection).map_err(|e| refuse(e.to_string()))?;
    // The `ref` fields the create sets, each a key of an entry of its target, stored bare.
    let Evaluated { fields, understood } =
        evaluate(root, loaded.schema(), &input.fields, &mut Targets::new())
            .map_err(|problems| ref_refusal(&problems))?;
    let today = chrono::Utc::now().date_naive();
    let entry = new_entry_with_stem(
        loaded.schema(),
        &loaded.dir,
        loaded.template.as_deref(),
        &NewEntry {
            entry_kind: input.entry_kind,
            title: input.title,
            status: a.status.as_deref(),
            tags: a.tags.clone(),
            valid: input.valid,
            revisit_by: input.revisit_by,
            revisit_when: input.revisit_when,
            fields,
            body: a.body.as_deref(),
        },
        today,
        &crate::session_key::resolve_actor(),
        input.fixed_stem,
    )
    .map_err(|problems| problems_refusal(&problems))?;
    check_key(root, &entry.rel_path, &entry.key, KeyOwner::Entry)?;

    // The body the entry carries, chosen as `new_entry` chooses it: a blank body takes the
    // template.
    let body = a
        .body
        .as_deref()
        .filter(|body| !body.trim().is_empty())
        .or(loaded.template.as_deref())
        .unwrap_or("");
    let status = a
        .status
        .clone()
        .unwrap_or_else(|| loaded.schema().initial_for(input.entry_kind).to_string());
    let art = NewArtifact {
        rel_path: entry.rel_path.clone(),
        content: Content::Rendered(entry.text),
        kind: ENTRY_KIND.to_string(),
        status,
        title: input.title.to_string(),
        tags: a.tags.clone(),
        owners: Vec::new(),
        topic: None,
        time_scope: None,
        extra: &a.extra,
        body_for_checks: body,
    };
    let mut result = write_new(ctx, project, art).await?;
    result["key"] = json!(entry.key.as_str());
    result["collection"] = json!(collection);
    if !understood.is_empty() {
        result["understood"] = json!(understood);
    }
    Ok(result)
}

/// The catalog kind, and the frontmatter `kind`, of a collection readme.
const COLLECTION_KIND: &str = "collection";

/// The catalog status of a collection created here (a collection has no status words of its
/// own; the entries do).
const COLLECTION_STATUS: &str = "active";

/// Where a collection readme lives, as the refusals spell it.
const READMES_AT: &str = "docs/boxes/<box>/<collection>/readme.md";

/// Where a box readme lives, as the refusals spell it.
const BOX_READMES_AT: &str = "docs/boxes/<box>/readme.md";

/// The arguments of a collection create, checked: the path and the title.
struct CollectionArgs<'a> {
    rel_path: &'a str,
    title: &'a str,
}

/// The checks of a collection create that read no file and no catalog. `create::parse_args` runs
/// them, so `preflight` refuses a malformed collection call with its own error before the
/// call resolves and without asking for the `body` a plain create needs.
pub(super) fn check_collection_args(a: &Args) -> Result<()> {
    collection_args(a).map(|_| ())
}

fn collection_args(a: &Args) -> Result<CollectionArgs<'_>> {
    readme_args(a, "collection", READMES_AT)
}

/// The checks of a box create that read no file and no catalog, as [`check_collection_args`] for a
/// collection. A box readme takes one key of its own in `extra`, `summary`.
pub(super) fn check_box_args(a: &Args) -> Result<()> {
    box_args(a).map(|_| ())
}

fn box_args(a: &Args) -> Result<CollectionArgs<'_>> {
    let input = readme_args(a, "box", BOX_READMES_AT)?;
    let unknown: Vec<&str> = a
        .extra
        .keys()
        .map(String::as_str)
        .filter(|k| *k != "summary")
        .collect();
    if !unknown.is_empty() {
        return Err(refuse(format!(
            "a box readme takes only `summary` in extra, and this call gives {}; remove them",
            unknown.join(", ")
        )));
    }
    if a.extra.get("summary").is_some_and(|s| {
        !s.as_str()
            .is_some_and(|s| !s.contains(['\n', '\r']) && !s.trim().is_empty())
    }) {
        return Err(refuse(
            "extra.summary is not one line of text; pass the summary as one line",
        ));
    }
    Ok(input)
}

/// The checks a collection and a box readme share: `rel_path` and a one-line `title` are given,
/// and none of the arguments the readme has no place for. `noun` names the readme in the
/// refusals and `at` the path it takes.
fn readme_args<'a>(a: &'a Args, noun: &str, at: &str) -> Result<CollectionArgs<'a>> {
    let Some(rel_path) = a.rel_path.as_deref() else {
        return Err(refuse(format!("a {noun} needs `rel_path`; pass {at}")));
    };
    let Some(title) = a.title.as_deref() else {
        return Err(refuse(format!(
            "a {noun} needs `title`; pass the {noun}'s title"
        )));
    };
    let refused: Vec<&str> = [
        ("owners", !a.owners.is_empty()),
        ("topic", a.topic.is_some()),
        ("time_scope", a.time_scope.is_some()),
        ("augment", a.augment.is_some()),
        ("status", a.status.is_some()),
        ("tags", !a.tags.is_empty()),
    ]
    .into_iter()
    .filter_map(|(name, given)| given.then_some(name))
    .collect();
    if !refused.is_empty() {
        // The readme is rendered from the title, `extra` and the body alone, so a tag given here
        // would be dropped.
        let tags_remedy = if refused.contains(&"tags") {
            ", and set the tags afterwards with doc(update)"
        } else {
            ""
        };
        return Err(refuse(format!(
            "a {noun} takes no owners, topic, time_scope, augment, status or tags at create, \
             and this call gives {}; remove them{tags_remedy}",
            refused.join(", ")
        )));
    }
    if title.trim().is_empty() {
        return Err(refuse(format!("`title` is empty; pass the {noun}'s title")));
    }
    // A readme's title is read on one line (the table, the doctor, the listing).
    if title.contains(['\n', '\r']) {
        return Err(refuse(format!(
            "`title` has a line break, and a {noun}'s title is one line; pass the title without it"
        )));
    }
    for (key, why) in [
        (
            "title",
            format!("the {noun}'s title is the `title` argument"),
        ),
        ("id", format!("a {noun} readme carries no id")),
        ("kind", format!("a {noun}'s kind is fixed")),
    ] {
        if a.extra.contains_key(key) {
            return Err(refuse(format!(
                "extra.{key} is not a schema key ({why}); remove it from extra"
            )));
        }
    }
    Ok(CollectionArgs { rel_path, title })
}

/// The schema problems of a collection readme as one `<problem>; <remedy>` text: each problem's
/// own `; ` is written `, `, and several join with ` | `.
fn schema_refusal(problems: &[SchemaError]) -> anyhow::Error {
    let joined = problems
        .iter()
        .map(|p| match p {
            SchemaError::MissingKey(KEY_LIFETIME) => {
                "required key `lifetime` is missing: give `lifetime: ledger | stream` in `extra`"
                    .to_string()
            }
            p => p.to_string().replace("; ", ", "),
        })
        .collect::<Vec<_>>()
        .join(" | ");
    refuse(format!(
        "the collection cannot be created: {joined}; fix each problem named in `extra`"
    ))
}

/// Refuse a collection whose folder lies below a folder that holds a readme: a folder is a
/// collection or a group, never both. Every folder between the box and the new collection is
/// asked.
fn check_no_collection_above(root: &Path, placement: &Placement) -> Result<()> {
    match collection_above(root, &placement.address) {
        Some(parent) => Err(refuse(format!(
            "{} is the collection {parent}: a folder is a collection or a group, never both; \
             give {} a folder beside it",
            parent.dir(),
            placement.collection_dir
        ))),
        None => Ok(()),
    }
}

/// The collection whose folder lies above `address`: the first folder between the box and the
/// collection that holds a readme, shallowest first. `None` when every one is a group (or absent).
pub(crate) fn collection_above(root: &Path, address: &Address) -> Option<Address> {
    let path = address.collection.segments();
    (1..path.len()).find_map(|n| {
        let parent = Address {
            box_key: address.box_key.clone(),
            collection: CollectionPath::new(path[..n].to_vec())
                .expect("a prefix of a non-empty path holds a key"),
        };
        has_readme(&root.join(parent.dir())).then_some(parent)
    })
}

/// Place `rel_path` as the readme of a collection, or refuse it. Returns the placement and the
/// canonical path, `<collection_dir>/readme.md`.
fn place_readme(rel_path: &str) -> Result<(Placement, String)> {
    let rel = inside_the_checkout(rel_path, READMES_AT)?;
    let placement = match place(&rel) {
        None => {
            return Err(refuse(format!(
                "rel_path {rel} is not the readme of a collection folder; give {READMES_AT}"
            )))
        }
        Some(Err(PlacementError::BadKey { error, .. })) => {
            return Err(refuse(format!(
                "a folder of {rel} has no valid name: {}; give {READMES_AT}",
                bad_name(error)
            )));
        }
        Some(Err(PlacementError::ReservedSegment { segment, .. })) => {
            return Err(refuse(format!("{rel}: {}", reserved_text(&segment))));
        }
        Some(Err(_)) => {
            return Err(refuse(format!(
                "rel_path {rel} is not the readme of a collection folder (a folder below a \
                 box folder holds it); give {READMES_AT}"
            )))
        }
        Some(Ok(p)) => p,
    };
    if placement.role != Role::CollectionReadme || !rel.ends_with("/readme.md") {
        return Err(refuse(format!(
            "rel_path {rel} is not `readme.md` directly in a collection folder (any other file \
             is an entry's place); give {READMES_AT}"
        )));
    }
    // The canonical spelling (`collection_dir` drops `.` and empty components), so the file, its
    // id and its row are the ones a reindex of it gives.
    let rel = format!("{}/readme.md", placement.collection_dir);
    Ok((placement, rel))
}

/// `rel_path` normalized, or the refusal of a path that is not inside the checkout; `at` is the
/// path the refusal names.
fn inside_the_checkout(rel_path: &str, at: &str) -> Result<String> {
    let rel = crate::librarian::util::normalize_rel_path(rel_path);
    validate_rel_path(&rel).map_err(|e| {
        refuse(format!(
            "rel_path {rel:?} is not a path inside the checkout ({}); give {at}",
            format!("{e:#}").replace("; ", ", ")
        ))
    })?;
    Ok(rel)
}

/// Why a folder name is no key, in one clause.
fn bad_name(error: KeyError) -> String {
    match error {
        KeyError::NonCanonical { key, .. } => format!(
            "{key:?} is not a key (lowercase letters and digits, with single hyphens between runs)"
        ),
        KeyError::HexShaped { key, .. } => {
            format!("{key:?} is 16 hex characters, the shape of a repo id")
        }
        KeyError::NotMarkdown(name) => format!("{name:?} is not a markdown name"),
    }
}

/// Place `rel_path` as the readme of a box, or refuse it. Returns the box key and the canonical
/// path, `docs/boxes/<box>/readme.md`.
fn place_box_readme(rel_path: &str) -> Result<(Key, String)> {
    let rel = inside_the_checkout(rel_path, BOX_READMES_AT)?;
    match box_readme_of(&rel) {
        Some(Ok(key)) if rel.ends_with("/readme.md") => {
            let rel = format!("{BOXES_DIR}/{key}/readme.md");
            Ok((key, rel))
        }
        Some(Err(PlacementError::BadKey { error, .. })) => Err(refuse(format!(
            "the box folder of {rel} has no valid name: {}; give {BOX_READMES_AT}",
            bad_name(error)
        ))),
        _ => Err(refuse(format!(
            "rel_path {rel} is not `readme.md` directly in a box folder; give {BOX_READMES_AT}"
        ))),
    }
}

/// Refuse a collection folder that already holds anything but its `scripts/` folder: the readme
/// goes into an absent or an empty folder, and never beside files whose keys it has not checked.
/// The `scripts/` folder holds the verbs of the collection, never a document ([`place`]), so
/// `box new` copies them in before the readme is written.
fn check_folder_is_free(root: &Path, dir: &str) -> Result<()> {
    let path = root.join(dir);
    if !path.exists() {
        return Ok(());
    }
    if !path.is_dir() {
        return Err(refuse(format!(
            "{dir} is a file, not a folder; give a collection folder name that is free"
        )));
    }
    let entries = std::fs::read_dir(&path)
        .map_err(|e| anyhow::Error::from(e).context(format!("could not read {dir}")))?;
    let is_scripts = |e: &std::fs::DirEntry| {
        e.file_name() == SCRIPTS_FOLDER && e.file_type().is_ok_and(|t| t.is_dir())
    };
    if entries
        .into_iter()
        .any(|e| e.map_or(true, |e| !is_scripts(&e)))
    {
        return Err(refuse(format!(
            "the folder {dir} already holds files; give a collection folder name that is free, \
             or make entries in the collection that is there"
        )));
    }
    Ok(())
}

/// A collection create that passed every check that writes nothing: its place, the canonical path
/// of its readme and the readme's text.
struct CheckedCollection {
    placement: Placement,
    rel_path: String,
    text: String,
}

/// Every check of a collection create, none of which writes: the arguments, `rel_path` as
/// `docs/boxes/<box>/<collection>/readme.md` in a free folder, the readme rendered from `title`,
/// the schema keys in `extra` and the prose in `body`, and the readme's key `<box>-<collection>`
/// against every key of the checkout under `root`.
fn checked_collection(root: &Path, a: &Args) -> Result<CheckedCollection> {
    refuse_old_layout(root).map_err(|e| refuse(e.to_string()))?;
    let input = collection_args(a)?;
    let (placement, rel_path) = place_readme(input.rel_path)?;
    check_no_collection_above(root, &placement)?;
    check_folder_is_free(root, &placement.collection_dir)?;
    let text = collection_readme(input.title, &a.extra, a.body.as_deref().unwrap_or(""))
        .map_err(|problems| schema_refusal(&problems))?;
    // The readme's key is `<box>-<collection>` (`key_of` of its path), the key every other
    // document of the checkout is compared with.
    check_key(
        root,
        &rel_path,
        &placement.address.readme_key(),
        KeyOwner::Collection,
    )?;
    Ok(CheckedCollection {
        placement,
        rel_path,
        text,
    })
}

/// The checks of the collection create `args` (the argument object of `doc(action="create",
/// kind="collection")`) run against the checkout at `root`, without writing: the argument checks
/// of `create` and every check of [`checked_collection`]. A caller that writes something else first
/// (`box new` writes the box readme) runs them before it, so a refusal of the collection leaves
/// nothing written.
pub(crate) fn check_collection(root: &Path, args: &Value) -> Result<()> {
    let a = super::create::parse_args(args.clone())?;
    checked_collection(root, &a).map(|_| ())
}

/// Create a collection: run [`checked_collection`], then write the readme with [`write_new`]. The
/// file carries no `id:`; the derived index reads the document from the file. Returns
/// `{"key", "rel_path", "collection"}` plus `id` where the
/// key cannot address the readme. `key` is
/// the readme's key `<box>-<collection>` and `collection` the address `<box>/<collection>`. The
/// readme names its own collection, as an entry does, so the flat-tracker guide sections (which
/// describe augmentations and prefix ledgers) do not match it.
pub(super) async fn collection_mode(
    ctx: &ToolContext,
    project: &crate::librarian::current_project::CurrentProject,
    a: &Args,
) -> Result<Value> {
    let input = collection_args(a)?;
    let root = project.abs_path.as_path();
    let CheckedCollection {
        placement,
        rel_path,
        text,
    } = checked_collection(root, a)?;
    let art = NewArtifact {
        rel_path,
        content: Content::Rendered(text),
        kind: COLLECTION_KIND.to_string(),
        status: COLLECTION_STATUS.to_string(),
        title: input.title.trim().to_string(),
        tags: Vec::new(),
        owners: Vec::new(),
        topic: None,
        time_scope: None,
        extra: &a.extra,
        body_for_checks: a.body.as_deref().unwrap_or(""),
    };
    let mut result = write_new(ctx, project, art).await?;
    result["key"] = json!(placement.address.readme_key().as_str());
    result["collection"] = json!(placement.address.to_string());
    Ok(result)
}

/// Render the text of a box readme: `kind: box`, the `title`, the optional `summary`, then `body`.
/// The text is read back with [`parse_box_readme`], so an `Ok` is a readme the box tree reads.
fn box_readme(
    key: &Key,
    title: &str,
    extra: &BTreeMap<String, Value>,
    body: &str,
) -> Result<String> {
    let fm = Frontmatter {
        kind: Some(BOX_KIND.to_string()),
        title: Some(title.trim().to_string()),
        extra: extra.clone(),
        ..Frontmatter::default()
    };
    let body = if body.trim().is_empty() {
        String::new()
    } else {
        frontmatter::render_body(body)
    };
    let text = frontmatter::write(&fm, &body);
    parse_box_readme(key.clone(), &text).map_err(|problem| {
        refuse(format!(
            "the box readme cannot be created: {}; fix the title or the summary",
            problem.replace("; ", ", ")
        ))
    })?;
    Ok(text)
}

/// Create a box readme: validate `rel_path` as `docs/boxes/<box>/readme.md` of a box with no readme,
/// render it from `title`, an optional `summary` in `extra` and the prose in `body`, check the box
/// key against every key of the checkout, then write it with [`write_new`]. The file carries no
/// `id:`; the derived index reads the document from the file. Returns what
/// [`write_new`] returns (`key` is the box key), and `box`, the box key.
pub(super) async fn box_mode(
    ctx: &ToolContext,
    project: &crate::librarian::current_project::CurrentProject,
    a: &Args,
) -> Result<Value> {
    let input = box_args(a)?;
    let (key, rel_path) = place_box_readme(input.rel_path)?;
    let root = project.abs_path.as_path();
    refuse_old_layout(root).map_err(|e| refuse(e.to_string()))?;
    if has_readme(&root.join(BOXES_DIR).join(key.as_str())) {
        return Err(refuse(format!(
            "the box {key} has a readme already; change that readme, or give another box name"
        )));
    }
    let body = a.body.as_deref().unwrap_or("");
    let text = box_readme(&key, input.title, &a.extra, body)?;
    check_key(root, &rel_path, &key, KeyOwner::Box)?;
    let art = NewArtifact {
        rel_path,
        content: Content::Rendered(text),
        kind: BOX_KIND.to_string(),
        status: COLLECTION_STATUS.to_string(),
        title: input.title.trim().to_string(),
        tags: Vec::new(),
        owners: Vec::new(),
        topic: None,
        time_scope: None,
        extra: &a.extra,
        body_for_checks: body,
    };
    let mut result = write_new(ctx, project, art).await?;
    result["box"] = json!(key.as_str());
    Ok(result)
}
