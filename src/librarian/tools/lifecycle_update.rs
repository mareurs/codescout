//! `doc(action="update")` on a lifecycle entry. A file that `layout::place` calls an entry
//! (`Role::Entry`) gets its frontmatter change from `write::update_entry`, against the schema of
//! the collection whose folder holds it (loaded by folder, so an archived collection works), and
//! the result is a valid entry or nothing is written. The route is the path, never the
//! frontmatter `kind`. Every other document, a collection readme included, keeps the generic
//! path of `update::call`, and so does an entry patch that changes no frontmatter (`body`,
//! `body_edits` alone).

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use chrono::NaiveDate;
use serde_json::Value;

use super::create::{reject_reserved_extra_keys, ExtraKeySurface};
use super::create_lifecycle::{problems_text, ref_refusal};
use super::update::UpdatePatch;
use super::LibrarianRecoverableError;
use crate::librarian::lifecycle::collection::load_collection_dir;
use crate::librarian::lifecycle::entry::{parse_date, KEY_ARCHIVED};
use crate::librarian::lifecycle::layout::{place, Role};
use crate::librarian::lifecycle::refs::{evaluate, Evaluated, Targets};
use crate::librarian::lifecycle::schema::StatusClass;
use crate::librarian::lifecycle::write::{read_entry, update_entry, UpdateSpec, WriteProblem};
use crate::markdown::frontmatter;

/// An entry after its frontmatter change: the new document, and one line per `ref` value that was
/// read as a bare key.
pub(crate) struct EntryUpdate {
    pub text: String,
    pub understood: Vec<String>,
}

fn refuse(text: impl Into<String>) -> anyhow::Error {
    LibrarianRecoverableError::new(text)
}

/// The `extra` of a patch, split as `update_entry` takes it.
struct ExtraParts<'a> {
    revisit_by: Option<NaiveDate>,
    revisit_when: Option<&'a str>,
    valid: Option<Option<&'a str>>,
    fields: BTreeMap<String, Option<Value>>,
}

/// Split `extra`: `revisit_by` (an ISO date), `revisit_when` (text) and `valid` (a string, or null
/// to remove it) by name, every other key a declared-field edit, where a null deletes.
fn split_extra(extra: Option<&BTreeMap<String, Value>>) -> Result<ExtraParts<'_>> {
    let mut parts = ExtraParts {
        revisit_by: None,
        revisit_when: None,
        valid: None,
        fields: BTreeMap::new(),
    };
    for (name, value) in extra.into_iter().flatten() {
        match name.as_str() {
            "revisit_by" => {
                let date = value.as_str().and_then(parse_date).ok_or_else(|| {
                    refuse(
                        "extra.revisit_by is not a YYYY-MM-DD date; pass a date such as \
                         2026-12-01",
                    )
                })?;
                parts.revisit_by = Some(date);
            }
            "revisit_when" => {
                let phrase = value.as_str().ok_or_else(|| {
                    refuse("extra.revisit_when is not text; pass the event the entry waits on")
                })?;
                parts.revisit_when = Some(phrase);
            }
            "valid" => {
                parts.valid =
                    Some(match value {
                        Value::Null => None,
                        Value::String(s) => Some(s.as_str()),
                        _ => return Err(refuse(
                            "extra.valid is not a string or null; pass the text of the entry's \
                             Valid line, such as \"dated 2026-11-14\", or null to remove it",
                        )),
                    });
            }
            _ => {
                parts
                    .fields
                    .insert(name.clone(), (!value.is_null()).then(|| value.clone()));
            }
        }
    }
    Ok(parts)
}

/// The refusal for a document that does not read as an entry: no update can repair that, since
/// every step of `update_entry` starts from the parsed entry.
fn not_repairable(rel_path: &str, problems: &[WriteProblem]) -> anyhow::Error {
    let what = problems
        .iter()
        .map(|p| match p {
            WriteProblem::Invalid(inner) => inner
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" | "),
            other => other.to_string().replace("; ", ", "),
        })
        .collect::<Vec<_>>()
        .join(" | ");
    refuse(format!(
        "{rel_path} does not read as an entry ({what}), and an update cannot repair that; fix \
         the file by hand, then update it"
    ))
}

/// The frontmatter change of `patch` on the entry `original` at `rel_path` (repo-relative, under
/// `root`). `Ok(None)` when the path does not place as an entry, or when the patch changes no
/// frontmatter: the generic path runs. `Ok(Some(..))` holds the document after the change, which
/// reads back as an entry. Refused, before anything is read: `owners`, `topic`,
/// `time_scope` and `params` (an entry has none). Refused after the collection is loaded: a status
/// that reopens an archived entry, a `ref` value the patch sets that names no fit entry
/// ([`evaluate`]), and every problem `update_entry` finds.
pub(super) fn entry_update(
    root: &Path,
    rel_path: &str,
    original: &str,
    patch: &UpdatePatch,
    today: NaiveDate,
    actor: &str,
) -> Result<Option<EntryUpdate>> {
    let placement = match place(rel_path) {
        Some(Ok(p)) if p.role == Role::Entry => p,
        _ => return Ok(None),
    };
    let refused: Vec<&str> = [
        ("owners", patch.owners.is_some()),
        ("topic", patch.topic.is_some()),
        ("time_scope", patch.time_scope.is_some()),
        ("params", patch.params.is_some()),
    ]
    .into_iter()
    .filter_map(|(name, given)| given.then_some(name))
    .collect();
    if !refused.is_empty() {
        return Err(refuse(format!(
            "an entry has no owners, topic, time_scope or params, and this update gives {}; \
             remove them from the patch",
            refused.join(", ")
        )));
    }
    // An empty `extra` changes no frontmatter: with a body change the generic path runs; alone it
    // goes on to `update_entry`, which refuses it as an update that changes nothing.
    let extra_changes = patch.extra.as_ref().is_some_and(|e| !e.is_empty());
    let body_changes = patch.body.is_some() || patch.body_edits.is_some();
    if patch.status.is_none()
        && patch.title.is_none()
        && patch.tags.is_none()
        && !extra_changes
        && (patch.extra.is_none() || body_changes)
    {
        return Ok(None);
    }
    if let Some(extra) = &patch.extra {
        reject_reserved_extra_keys(extra, ExtraKeySurface::Update)?;
    }
    let extra = split_extra(patch.extra.as_ref())?;
    if let Err(problems) = read_entry(original) {
        return Err(not_repairable(rel_path, &problems));
    }
    let loaded =
        load_collection_dir(root, &placement.collection_dir).map_err(|e| refuse(e.to_string()))?;
    let schema = loaded.schema();
    if let Some(status) = patch.status.as_deref() {
        let reopens = schema
            .statuses
            .get(status)
            .is_some_and(|class| *class != StatusClass::Terminal);
        if archived(original) && reopens {
            return Err(refuse(format!(
                "{rel_path} is archived, and status {status:?} reopens it; remove its \
                 `{KEY_ARCHIVED}:` line first, then set the status"
            )));
        }
    }
    // The `ref` fields the patch sets, each a key of an entry of its target, passed on bare. A
    // `null` deletes the field and is not judged; a field the patch does not name is not judged.
    let mut fields = extra.fields;
    let set: BTreeMap<String, Value> = fields
        .iter()
        .filter_map(|(name, value)| Some((name.clone(), value.clone()?)))
        .collect();
    let Evaluated {
        fields: set,
        understood,
    } = evaluate(root, schema, &set, &mut Targets::new())
        .map_err(|problems| ref_refusal(&problems))?;
    fields.extend(set.into_iter().map(|(name, value)| (name, Some(value))));
    let spec = UpdateSpec {
        status: patch.status.as_deref(),
        revisit_by: extra.revisit_by,
        revisit_when: extra.revisit_when,
        title: patch.title.as_deref(),
        tags: patch.tags.clone(),
        valid: extra.valid,
        fields,
    };
    let text = update_entry(original, schema, &spec, today, actor).map_err(|problems| {
        refuse(format!(
            "the entry cannot be updated: {}; fix each problem named",
            problems_text(&problems)
        ))
    })?;
    read_entry(&text).map_err(|problems| {
        anyhow::anyhow!(
            "update_entry returned a document that does not read as an entry: {}",
            problems_text(&problems)
        )
    })?;
    Ok(Some(EntryUpdate { text, understood }))
}

/// Apply a frontmatter-only update (`title`, `extra`, `status`, `tags`) to an entry document on
/// disk, using the same validation and rendering rules as `doc(action="update")`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_entry_frontmatter(
    root: &Path,
    rel_path: &str,
    original: &str,
    title: Option<&str>,
    extra: Option<&BTreeMap<String, Value>>,
    status: Option<&str>,
    tags: Option<&[String]>,
    today: NaiveDate,
    actor: &str,
) -> Result<Option<EntryUpdate>> {
    let patch = UpdatePatch {
        status: status.map(str::to_string),
        title: title.map(str::to_string),
        tags: tags.map(|t| t.to_vec()),
        extra: extra.cloned(),
        ..Default::default()
    };
    entry_update(root, rel_path, original, &patch, today, actor)
}

/// Whether the entry text carries an `archived:` key in its frontmatter.
fn archived(text: &str) -> bool {
    matches!(frontmatter::parse(text), Ok((Some(fm), _)) if fm.extra.contains_key(KEY_ARCHIVED))
}
