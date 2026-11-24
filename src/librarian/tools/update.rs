use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::ToolContext;
use crate::librarian::catalog::artifact;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct UpdatePatch {
    #[serde(default)]
    pub(super) status: Option<String>,
    #[serde(default)]
    pub(super) title: Option<String>,
    #[serde(default)]
    pub(super) owners: Option<Vec<String>>,
    #[serde(default)]
    pub(super) tags: Option<Vec<String>>,
    #[serde(default)]
    pub(super) topic: Option<String>,
    /// Temporal scope tag (e.g. "2026-W25", a date, or "dated_snapshot").
    /// Recognized first-class frontmatter + catalog field.
    #[serde(default)]
    pub(super) time_scope: Option<String>,
    /// Custom frontmatter keys to merge. Each entry is upserted into the
    /// artifact's frontmatter; a `null` value deletes the key. Not
    /// catalog-indexed (YAML-only, not filterable via find). Keys not present
    /// here are preserved (round-trip-safe).
    #[serde(default)]
    pub(super) extra: Option<std::collections::BTreeMap<String, serde_json::Value>>,
    /// Full body replacement. Total-overwrite — destroys existing body content.
    /// Gated by a 50% shrink guard unless `force=true` is passed on the call.
    /// Mutually exclusive with `body_edits`.
    #[serde(default)]
    pub(super) body: Option<String>,
    /// Surgical body edits — array of edit-markdown-shaped entries
    /// `{heading, action, content?, old_string?, new_string?, replace_all?, at?, occurrence?, include_subsections?}`.
    /// Applied atomically (all-or-nothing). Mirrors edit_file's heading-addressed batch-mode `edits` array.
    /// Mutually exclusive with `body`.
    #[serde(default)]
    pub(super) body_edits: Option<Vec<serde_json::Value>>,
    /// RFC 7396 merge-patch applied to the augmentation params.
    /// Requires an existing augmentation; ignored silently if none.
    #[serde(default)]
    pub(super) params: Option<serde_json::Value>,
}

impl UpdatePatch {
    /// True when the patch names no change at all.
    ///
    /// `patch={}` and an absent `patch` both land here, and both must be refused for the
    /// same reason: an update that reports `updated: true` while touching neither the
    /// file nor the event log. Measured 2026-08-27 — `patch={}` did exactly that.
    ///
    /// Destructured rather than read field-by-field off `self`: a struct pattern without
    /// `..` is exhaustive, so adding a field to `UpdatePatch` without deciding whether it
    /// counts as a change becomes a COMPILE ERROR here. The alternative fails the other
    /// way — a silently-wrong `true` that refuses a valid call — which is the same shape
    /// of defect `lift_top_level_param!` above was written twice to close.
    fn is_empty(&self) -> bool {
        let UpdatePatch {
            status,
            title,
            owners,
            tags,
            topic,
            time_scope,
            extra,
            body,
            body_edits,
            params,
        } = self;
        status.is_none()
            && title.is_none()
            && owners.is_none()
            && tags.is_none()
            && topic.is_none()
            && time_scope.is_none()
            && extra.is_none()
            && body.is_none()
            && body_edits.is_none()
            && params.is_none()
    }
}

#[derive(Deserialize)]
struct Args {
    id: String,
    /// Defaulted so an absent `patch` reaches the lifts below instead of dying at
    /// deserialization. Serde's bare `missing field \`patch\`` names the field but not
    /// the action, and — worse — it fires BEFORE `lift_top_level_param!`, which exists
    /// specifically to repair `doc(update, id, status=...)`. The repair for a
    /// mistake was unreachable by the call shape that makes it. An empty patch is
    /// refused after the lifts run, not before.
    #[serde(default)]
    patch: UpdatePatch,
    // The tool schema advertises these as top-level params for `create` AND
    // `update`. `create` honors them; `update`'s canonical form is inside
    // `patch`, so `call()` lifts each one rather than letting serde drop it
    // silently. Every field here exists for that reason alone — see
    // `lift_top_level_param!` and the note at the top of `call()`.
    //
    // Do not remove one because it "looks unused": `Args` has no
    // `deny_unknown_fields`, so deleting a field turns a working param back
    // into a silent no-op that still reports `updated: true`.
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    owners: Option<Vec<String>>,
    #[serde(default)]
    tags: Option<Vec<String>>,
    #[serde(default)]
    topic: Option<String>,
    #[serde(default)]
    time_scope: Option<String>,
    #[serde(default)]
    extra: Option<std::collections::BTreeMap<String, serde_json::Value>>,
    /// When true, also call augmentation::commit_refresh after the update.
    #[serde(default)]
    commit_refresh: bool,
    /// Bypass the body-shrink guard. Required when a body write would cut the
    /// file by more than 50% in EITHER bytes or lines. Use only when the
    /// shrinkage is intentional (e.g. archiving stale sections, full rewrite).
    #[serde(default)]
    force: bool,
}

/// Merge a custom-frontmatter patch into `fm.extra`: each provided key is
/// upserted, a `null` value deletes the key, omitted keys are preserved
/// (round-trip-safe). No-op when the patch carries no `extra`.
fn merge_extra(
    fm: &mut crate::librarian::frontmatter::Frontmatter,
    extra: &Option<std::collections::BTreeMap<String, serde_json::Value>>,
) {
    if let Some(map) = extra {
        for (k, v) in map {
            if v.is_null() {
                fm.extra.remove(k);
            } else {
                fm.extra.insert(k.clone(), v.clone());
            }
        }
    }
}

/// Copy the patchable scalar frontmatter fields (`status`/`title`/`owners`/
/// `tags`/`topic`/`time_scope`) plus `extra` from `patch` onto `fm`, in place.
/// Shared by all three of `call`'s frontmatter-touching branches (full-body
/// overwrite, `body_edits` with frontmatter change, and plain in-place patch).
fn apply_frontmatter_patch(
    fm: &mut crate::librarian::frontmatter::Frontmatter,
    patch: &UpdatePatch,
) {
    if let Some(v) = &patch.status {
        fm.status = Some(v.clone());
    }
    if let Some(v) = &patch.title {
        fm.title = Some(v.clone());
    }
    if let Some(v) = &patch.owners {
        fm.owners = v.clone();
    }
    if let Some(v) = &patch.tags {
        fm.tags = v.clone();
    }
    if let Some(v) = &patch.topic {
        fm.topic = Some(v.clone());
    }
    if let Some(v) = &patch.time_scope {
        fm.time_scope = Some(v.clone());
    }
    merge_extra(fm, &patch.extra);
}

/// Whether this patch writes any frontmatter field at all. Shared by the two
/// branches in [`call`] that must choose between the preserving and normalizing
/// writers — a body-only patch must not touch the block, and a patch that does
/// write fields still tries the splice first.
fn patch_changes_frontmatter(patch: &UpdatePatch) -> bool {
    patch.status.is_some()
        || patch.title.is_some()
        || patch.owners.is_some()
        || patch.tags.is_some()
        || patch.topic.is_some()
        || patch.time_scope.is_some()
        || patch.extra.is_some()
}

/// Attempt the *preserving* write of a frontmatter patch: splice each targeted
/// scalar's own line and leave every other byte of the document alone.
///
/// Returns `None` — meaning "fall back to
/// [`crate::librarian::frontmatter::rewrite_frontmatter_normalizing`]" — whenever
/// a splice cannot express the patch:
///
/// - `owners`/`tags` are sequences and `extra` is a map, so none of them has a
///   single line to replace;
/// - a targeted key is absent from the block, so there is no line to splice and
///   writing the field at all requires re-emitting;
/// - the value carries a newline, which cannot be one line
///   (`replace_scalar_line` declines).
///
/// The fallback is not a defect, it is the honest boundary. This path exists so
/// the *common* single-scalar patch stops reformatting a hand-authored file — it
/// does not replace the serializer. BL-36.
fn try_preserving_frontmatter_patch(doc: &str, patch: &UpdatePatch) -> Option<String> {
    if patch.owners.is_some() || patch.tags.is_some() || patch.extra.is_some() {
        return None;
    }
    let mut out = doc.to_string();
    let mut spliced = false;
    for (key, value) in [
        ("status", patch.status.as_deref()),
        ("title", patch.title.as_deref()),
        ("topic", patch.topic.as_deref()),
        ("time_scope", patch.time_scope.as_deref()),
    ] {
        let Some(value) = value else { continue };
        // `?` on the first key that has no line: an all-or-nothing splice. A
        // partial one would leave the block half-spliced and half-stale, which is
        // worse than one honest re-serialization.
        out = crate::librarian::frontmatter::replace_scalar_line(&out, key, value)?;
        spliced = true;
    }
    spliced.then_some(out)
}
/// The file half of an update landed on disk; the catalog half then failed. Returns a
/// `RecoverableError` naming BOTH facts, because the bare rusqlite error this replaces
/// answers "did anything happen?" and invites exactly the wrong remedy: retrying
/// `body_edits` blind duplicates the already-applied change (the content is not
/// idempotent to re-splice), while the catalog row — including `file_sha256` — never
/// caught up to what is actually on disk.
///
/// `is_locked` narrows the WORDING, not the WRAPPING: a lock-contention failure is the
/// common transient case (safe to retry after checking file state), so its hint says so
/// explicitly; every other cause still gets the same "the file already changed, do not
/// blindly retry" framing, because the ordering hazard is identical regardless of why
/// the catalog write failed.
/// docs/issues/archive/2026-09-11-doc-update-writes-the-file-then-fails-the-catalog-and-reports-only-the-failure.md
fn file_written_but_catalog_failed(e: anyhow::Error, full: &std::path::Path) -> anyhow::Error {
    file_written_but_catalog_failed_naming(e, &full.display().to_string())
}

/// [`file_written_but_catalog_failed`] naming the file by `shown` (the derived arm names it by its
/// path below the git root, never an absolute path).
fn file_written_but_catalog_failed_naming(e: anyhow::Error, shown: &str) -> anyhow::Error {
    let is_locked = e.downcast_ref::<rusqlite::Error>().is_some_and(|re| {
        matches!(re, rusqlite::Error::SqliteFailure(inner, _)
            if inner.code == rusqlite::ErrorCode::DatabaseBusy)
    });
    let hint = if is_locked {
        format!(
            "The file at {} was already written; the catalog record failed because the \
             database was locked (a concurrent writer held it past the busy timeout) — this is \
             usually transient. Do NOT retry the same patch blind: read the file first to \
             confirm whether the edit already landed (it did), then either re-run with just the \
             catalog-affecting fields (e.g. commit_refresh=true) or wait and retry the whole \
             call only if the file shows no change. Underlying error: {e}",
            shown
        )
    } else {
        format!(
            "The file at {} was already written; the catalog record failed to save, so its \
             row (including file_sha256) does not yet reflect the new content. Do NOT retry the \
             same patch blind — re-applying body_edits against a file that already has them \
             duplicates the change. Read the file first to confirm what landed. Underlying \
             error: {e}",
            shown
        )
    };
    super::LibrarianRecoverableError::with_hint(
        "doc(action=\"update\") wrote the file but the catalog record failed",
        hint,
    )
}

/// Apply a batch of edit-markdown-shaped body edits to `working` in sequence.
/// Mirrors the batch semantics of `edit_file`'s heading-addressed `edits=[...]`. Used by
/// `doc(update, patch={body_edits: [...]})` to provide surgical body
/// mutation on librarian-managed files — `edit_file`'s markdown grammar itself refuses to
/// touch them (see `librarian_guard::guard_not_librarian_managed`).
///
/// `consumed` collects the headings that an opted-in
/// `replace` + `include_subsections: true` destroyed. `replace` always consumes
/// its section's children; the flag only decides whether that is an error or a
/// permitted operation, so without this list the caller gets no signal at all
/// when the whole-file shrink guard is satisfied by a net-larger write.
/// See `docs/issues/archive/2026-08-06-body-edits-section-replace-silent-data-loss.md`.
fn apply_body_edits(working: &str, edits: &[Value], consumed: &mut Vec<String>) -> Result<String> {
    let mut buf = working.to_string();
    for (i, edit) in edits.iter().enumerate() {
        let heading = edit["heading"].as_str().ok_or_else(|| {
            super::LibrarianRecoverableError::with_hint(
                format!("body_edits[{i}]: missing required 'heading' field"),
                "Each entry must have shape {heading, action, content?|old_string+new_string?, at?, occurrence?, replace_all?, include_subsections?}. Editing text BEFORE the first heading? That is the preamble, it belongs to no section, and `heading: \"^\"` targets it with action=\"edit\".",
            )
        })?;
        let action = edit["action"].as_str().ok_or_else(|| {
            super::LibrarianRecoverableError::with_hint(
                format!("body_edits[{i}]: missing required 'action' field"),
                format!(
                    "Allowed actions: {}.",
                    crate::tools::markdown::edit_markdown::SECTION_EDIT_ACTIONS.join(", ")
                ),
            )
        })?;
        // Refuse an unrecognised action HERE, naming this dispatcher's five. Without it the
        // string falls through the `else` arm below to `plan_section_edit`, whose own
        // four-member message (correct for its direct callers, which never dispatch `edit`)
        // is re-prefixed on the way out and reads as though this function composed it.
        crate::tools::markdown::edit_markdown::require_dispatchable_action(
            action,
            &format!("body_edits[{i}]: "),
        )?;
        // 1-indexed selector among identical headings — the only way to reach either of
        // two byte-identical ones. `body_edits` is a managed artifact's ONLY edit
        // surface, so without this such a section would be permanently uneditable.
        let query = crate::tools::file_summary::HeadingQuery::new(
            heading,
            edit["occurrence"].as_u64().map(|n| n as usize),
        );

        buf = if action == "edit" {
            let old_string = edit["old_string"].as_str().ok_or_else(|| {
                super::LibrarianRecoverableError::with_hint(
                    format!("body_edits[{i}]: old_string is required for action='edit'"),
                    "Pass {action: \"edit\", heading, old_string, new_string, replace_all?}.",
                )
            })?;
            let new_string = crate::tools::markdown::edit_markdown::require_new_string(
                edit,
                &format!("body_edits[{i}]: "),
                "content",
            )?;
            let replace_all = edit["replace_all"].as_bool().unwrap_or(false);
            crate::tools::markdown::edit_markdown::perform_scoped_edit(
                &buf,
                query,
                old_string,
                new_string,
                replace_all,
            )
            .map_err(|e| {
                crate::tools::markdown::edit_markdown::prefix_scoped_error(
                    e,
                    &format!("body_edits[{i}]: "),
                    "Check heading name and old_string content.",
                )
            })?
        } else {
            // Compute the victim list for EVERY replace, not only the ones we
            // are about to refuse. `include_subsections: true` used to skip this
            // block entirely, which meant the one guard purpose-built for
            // "replace is about to wipe a nested heading" never ran on the exact
            // calls that do the wiping.
            if action == "replace" {
                if let Ok(victims) =
                    crate::tools::markdown::edit_markdown::find_consumed_subsections(&buf, query)
                {
                    if !victims.is_empty() {
                        if edit["include_subsections"].as_bool().unwrap_or(false) {
                            consumed.extend(victims);
                        } else {
                            return Err(super::LibrarianRecoverableError::with_hint(
                                format!(
                                    "body_edits[{i}]: replace on '{heading}' would wipe {n} nested heading(s): {list}. \
                                     Pass include_subsections: true to opt into consuming children.",
                                    n = victims.len(),
                                    list = victims.join(", "),
                                ),
                                "Prefer action=\"edit\" with old_string/new_string to target text inside the section without touching its subsections.",
                            ));
                        }
                    }
                }
            }
            crate::tools::markdown::edit_markdown::perform_section_edit_ext(
                &buf,
                query,
                action,
                edit["content"].as_str(),
                edit["at"].as_str(),
                false,
            )
            .map_err(|e| {
                super::LibrarianRecoverableError::with_hint(
                    format!("body_edits[{i}]: {e}"),
                    "Check heading name and action.",
                )
            })?
        };
    }
    Ok(buf)
}
/// Ids of ledger entries whose body_edits reached the entry's own `## F-N — …` section while an
/// `| F-N | … |` Index row for the same id stayed byte-identical.
///
/// An entry is two text surfaces under two headings; a heading-addressed edit reaches one and
/// reports `updated: true`. This names the other. Detection is by content, not by guessing the
/// ledger's layout: an edit's `heading` must start with an entry id (`F-168`, optionally behind
/// `##`), and the row is a table line whose FIRST cell is exactly that id, compared before and
/// after the whole batch — so a batch that amends the row as well stays silent, and so does an
/// entry that has no row. See
/// `docs/issues/archive/2026-09-16-one-ledger-entry-is-two-headings-so-a-heading-addressed-edit-amends-half.md`.
fn untouched_index_rows(before: &str, after: &str, edits: &[Value]) -> Vec<String> {
    static ENTRY_HEADING: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^(?:#{2,}\s+)?([A-Z]{1,3}-\d+)\b").expect("static regex")
    });
    fn rows_for<'a>(text: &'a str, id: &str) -> Vec<&'a str> {
        text.lines()
            .filter(|l| {
                let t = l.trim_start();
                t.strip_prefix('|').is_some_and(|rest| {
                    rest.split('|')
                        .next()
                        .is_some_and(|cell| cell.trim().trim_matches(['*', '`']).trim() == id)
                })
            })
            .collect()
    }
    let mut ids: Vec<String> = Vec::new();
    for edit in edits {
        let Some(heading) = edit["heading"].as_str() else {
            continue;
        };
        if let Some(c) = ENTRY_HEADING.captures(heading.trim()) {
            let id = c[1].to_string();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids.into_iter()
        .filter(|id| {
            let now = rows_for(after, id);
            !now.is_empty() && now == rows_for(before, id)
        })
        .collect()
}

/// Lift a top-level param the schema advertises for `update` into its canonical
/// `patch.<field>` slot, per the Repair-and-Continue convention: one correct
/// reading is repaired and noted; two conflicting readings are refused, because a
/// wrong guess on a write is unrecoverable.
///
/// Why a macro rather than seven hand-written blocks: this defect has now shipped
/// twice from the same cause. `Args` cannot carry `deny_unknown_fields` — the
/// dispatcher passes `action` through and the shared artifact schema carries
/// create-only keys — so any advertised param *missing* from `Args` is discarded by
/// serde while the call still returns `updated: true`. A silent partial success on a
/// write. It was fixed for `status` alone (2026-07-20), which left the identical
/// hole in `extra`, `owners`, `tags`, `topic` and `time_scope` (found 2026-08-14).
/// One mechanism means the next param added to the schema either joins this list or
/// is visibly absent from it.
macro_rules! lift_top_level_param {
    ($corrections:expr, $top:expr, $patch:expr, $name:literal) => {
        if let Some(top) = $top.take() {
            match &$patch {
                Some(existing) if *existing != top => {
                    return Err(super::LibrarianRecoverableError::with_hint(
                        format!(
                            "doc(action=\"update\"): conflicting `{}` values — the top-level param and `patch.{}` disagree",
                            $name, $name
                        ),
                        format!(
                            "Pass `{}` once. The canonical form for update is patch={{\"{}\": ...}}.",
                            $name, $name
                        ),
                    ));
                }
                // Two readings that agree is not ambiguity — repair silently.
                Some(_) => {}
                None => {
                    $patch = Some(top);
                    $corrections.push(format!(
                        "lifted top-level `{}` into `patch.{}` — the canonical form is patch={{\"{}\": ...}}",
                        $name, $name, $name
                    ));
                }
            }
        }
    };
}

/// Argument parse for `update`: pure, no catalog or filesystem access — the refusals that name a
/// mistake before serde sees it, the `patch: null` normalisation, and the deserialisation.
/// `call` runs it first, and [`preflight`] runs it alone so the worktree write guard can sit
/// behind it.
fn parse_args(args: Value) -> Result<Args> {
    // `rel_path` is owned by `move`, at BOTH nesting levels. Checking only
    // `patch.rel_path` let a top-level one fall through to the generic empty-patch
    // guard below, which would answer a specific mistake with a generic route.
    if args.get("patch").and_then(|p| p.get("rel_path")).is_some() || args.get("rel_path").is_some()
    {
        return Err(super::LibrarianRecoverableError::with_hint(
            "doc(action=\"update\") cannot change `rel_path` — the file location is owned by the `move` action",
            "Use doc(action=\"move\", id=..., new_rel_path=...) to rename the backing file and update the catalog atomically. `update` only modifies frontmatter fields (status, title, owners, tags, topic, time_scope, extra, body, body_edits, params).",
        ));
    }

    if let Some(p) = args.get("patch") {
        if !p.is_null() && !p.is_object() {
            return Err(super::LibrarianRecoverableError::with_hint(
                "doc(action=\"update\") patch must be a JSON object mapping field names to new values",
                "e.g. patch={\"status\": \"fixed\"}. A patch that is an array or scalar is not a valid RFC 7396 merge document.",
            ));
        }
    }

    // An explicit `patch: null` is NOT saved by `Args.patch`'s `#[serde(default)]`
    // — that attribute only fires when the key is MISSING, not when it is present
    // and null, so without this normalisation `from_value` below dies on a bare
    // `invalid type: null, expected struct UpdatePatch`: it names the field but not
    // the action, and it fires before `lift_top_level_param!` runs, so
    // `doc(update, id, patch=null, status="fixed")` — exactly the shape a JSON-RPC
    // client emits when it materialises absent optionals as null — would be refused
    // with the repair machinery never reached. Deleting the key here makes it
    // MISSING again, so the same default the absent-key case already relies on
    // applies uniformly.
    let mut args = args;
    if args.get("patch").is_some_and(|p| p.is_null()) {
        if let Some(obj) = args.as_object_mut() {
            obj.remove("patch");
        }
    }

    serde_json::from_value(args).map_err(|e| {
        super::deser_error(
            e,
            "update",
            "doc(action=\"update\") requires 'id'",
            "e.g. doc(action=\"update\", id=\"<key>\", patch={\"status\": \"fixed\"}). Get the key from doc(action=\"find\", ...), which shows the id only where a key cannot name the document.",
        )
    })
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let mut a = parse_args(args)?;

    // Every top-level param the artifact schema advertises for `update` is lifted
    // into `patch`, which is where the write actually reads from. Skipping one does
    // not error — it silently no-ops while reporting `updated: true`, which is how
    // `status` shipped broken until 2026-07-20 and how the other five shipped broken
    // until 2026-08-14. See `lift_top_level_param!` above.
    //
    // `title` is lifted too. The schema documents it as create-only, so a top-level
    // `title` on update is off-schema rather than advertised — but `UpdatePatch` has
    // the field, it is the same class of mistake, and repairing it with a note beats
    // discarding a rename in silence.
    let mut corrections: Vec<String> = Vec::new();
    lift_top_level_param!(corrections, a.status, a.patch.status, "status");
    lift_top_level_param!(corrections, a.title, a.patch.title, "title");
    lift_top_level_param!(corrections, a.owners, a.patch.owners, "owners");
    lift_top_level_param!(corrections, a.tags, a.patch.tags, "tags");
    lift_top_level_param!(corrections, a.topic, a.patch.topic, "topic");
    lift_top_level_param!(corrections, a.time_scope, a.patch.time_scope, "time_scope");
    lift_top_level_param!(corrections, a.extra, a.patch.extra, "extra");

    // An update that changes nothing must say so rather than report success. Two call
    // shapes reach here: `patch={}`, which returned `updated: true` while touching
    // neither the file nor the event log (measured 2026-08-27), and — now that `patch`
    // defaults — an update with no `patch` at all. Same defect in different clothes.
    //
    // AFTER the lifts on purpose: `doc(update, id, status="fixed")` arrives with an
    // empty patch and has a populated one by this line, so the guard must not see it.
    // `commit_refresh` is the one legitimate empty patch — recording that a refresh cycle
    // ran is a real effect even when the body did not move.
    if a.patch.is_empty() && !a.commit_refresh {
        return Err(super::LibrarianRecoverableError::with_hint(
            "doc(action=\"update\") was given nothing to change",
            "Pass patch={...} naming at least one of status, title, owners, tags, topic, time_scope, extra, body, body_edits, params — e.g. patch={\"status\": \"fixed\"}. A top-level status/title/owners/tags/topic/time_scope/extra is lifted into `patch` for you and reported under `corrections`. To record a refresh cycle without changing the body, pass commit_refresh=true.",
        ));
    }

    // E6a: with the write gate open, `id` is the text the caller typed (the door left it, E6a-R2)
    // and the derived index names the document. A refusal here is the answer: the old arm is never
    // tried, so the two stores are never mixed (E6a-R1).
    if let Some(project) = super::derived_writes_open(ctx)? {
        if let super::write_target::WriteResolution::Derived(target) =
            super::write_target::resolve_for_write(ctx, project, "id", &a.id).await?
        {
            return call_derived(ctx, project, a, target, corrections).await;
        }
    }
    // The old arm resolves its own `id` (E6b-R26): a hex id is only trimmed, so the id the door
    // resolved is unchanged, and a key that reached here unresolved (a hex id only the old catalog
    // holds, the gate closed since the door, a direct caller) gets the old resolver's answer.
    a.id = super::doc_ref::resolve_one(
        ctx,
        "id",
        &a.id,
        crate::librarian::catalog::cite_text::KeyUse::Write,
    )?;

    let requested_id = a.id.clone();
    let mut a = {
        let mut cat = ctx.catalog.lock();
        let id = super::worktree::resolve_write_target(&mut cat, ctx, &a.id)?;
        Args { id, ..a }
    };
    let cat = ctx.catalog.lock();
    let row =
        artifact::get(&cat, &a.id)?.ok_or_else(|| anyhow::anyhow!("unknown id `{}`", a.id))?;

    let facts = DocFacts::from_row(&row);
    let full = row.abs_path.clone();
    let FileEdit {
        original,
        new_content,
        entry,
        fix_anchor_advisory,
        consumed_subsections,
        untouched_rows,
        body_changing,
    } = prepare_file_edit(
        ctx,
        &facts,
        &full.display().to_string(),
        Some(CatalogProbe {
            cat: &cat,
            id: &a.id,
            show_below: None,
        }),
        &mut a.patch,
        a.force,
    )?;
    let patch = &a.patch;

    // A catalogued row can be an in-root link to a file outside the root, and `fs::write`
    // follows a link. Measured 2026-10-17: the outside file was rewritten and the call said
    // `updated: true`. `write_catalogued_file` refuses a link; this is before the catalog
    // upsert below, so a refusal leaves the row describing the file as it was.
    // docs/issues/2026-10-17-doc-update-writes-through-a-catalogued-symlink-and-rewrites-a-file-outside-the-root.md
    crate::librarian::util::write_catalogued_file(&super::managed_roots(ctx), &full, &new_content)?;

    let now = chrono::Utc::now().timestamp_millis();
    let file_mtime = std::fs::metadata(&full)
        .ok()
        .and_then(|m| {
            m.modified().ok().and_then(|t| {
                t.duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|d| d.as_millis() as i64)
            })
        })
        .unwrap_or(now);

    let updated_row = crate::librarian::catalog::artifact::ArtifactRow {
        id: row.id.clone(),
        abs_path: facts.abs_path.clone(),
        kind: facts.kind.clone(),
        status: entry
            .as_ref()
            .map(|e| e.status.clone())
            .or_else(|| patch.status.clone())
            .unwrap_or(facts.status),
        title: entry
            .as_ref()
            .map(|e| e.title.clone())
            .or_else(|| patch.title.clone())
            .or(facts.title),
        owners: patch.owners.clone().unwrap_or(facts.owners),
        tags: entry
            .as_ref()
            .map(|e| e.tags.clone())
            .or_else(|| patch.tags.clone())
            .unwrap_or(facts.tags),
        topic: patch.topic.clone().or(row.topic),
        time_scope: patch.time_scope.clone().or(row.time_scope),
        source: row.source,
        created_at: row.created_at,
        updated_at: now,
        file_mtime,
        file_sha256: crate::librarian::util::sha_of_bytes(new_content.as_bytes()),
        confidence: row.confidence,
    };
    // Reached by `a_real_catalog_failure_after_the_file_write_leaves_disk_ahead_of_the
    // _catalog` (below), which constructs the real lock contention this comment used to
    // say no test did: an on-disk catalog and a second connection holding
    // `BEGIN IMMEDIATE` past the 5 s busy_timeout. `file_written_but_catalog_failed` is
    // ALSO tested directly against a hand-built error — that proves the WORDING; this
    // join proves the ordering actually produces the state the wording describes.
    //
    // What the experiment established, beyond that this line runs: the resulting
    // divergence is repairable by `reindex`, and was reported by NOTHING until
    // `doctor` gained `row_behind_file` in `6fab2977` — the trigger the repair had
    // always lacked. Recovery that needs someone to run `reindex` is only as good as
    // the reason they would run it.
    // docs/issues/archive/2026-09-16-a-catalog-row-behind-its-file-is-repairable-but-invisible.md.
    if let Err(e) = artifact::upsert_and_mint_slug(&cat, &updated_row) {
        return Err(file_written_but_catalog_failed(e, &full));
    }

    // Keep the entry-count report: a params patch replaces an array wholesale
    // (RFC 7396), so a caller re-sending a trimmed collection silently deletes the
    // rest — and the catalog is not in git, so nothing else can notice.
    // docs/issues/archive/2026-08-16-params-merge-patch-wipes-entry-arrays-with-no-guard.md
    let params_merge = match &patch.params {
        Some(params_patch) => Some(crate::librarian::catalog::augmentation::merge_params(
            &cat,
            &a.id,
            params_patch,
        )?),
        None => None,
    };

    if body_changing {
        let _ = crate::librarian::catalog::events::insert(
            &cat,
            &crate::librarian::catalog::events::EventRow {
                id: ulid::Ulid::new().to_string(),
                artifact_id: a.id.clone(),
                kind: "field_patch".into(),
                payload: serde_json::json!({
                    "field": "body",
                    "prev_bytes": original.len(),
                    "new_bytes": new_content.len(),
                    "edits_count": patch.body_edits.as_ref().map(|v| v.len()).unwrap_or(0),
                    "mode": if patch.body.is_some() { "overwrite" } else { "edits" },
                    "forced": a.force,
                    // Forensic trail for section-level loss. `prev_bytes` /
                    // `new_bytes` are whole-file aggregates and read as a benign
                    // append when a replace drops a child but the file grows.
                    "replaced_subsections": consumed_subsections,
                })
                .to_string(),
                anchor_commit: None,
                head_commit: None,
                author: None,
                created_at: now,
            },
        );
    }

    let committed = if a.commit_refresh {
        // Server-computed provenance: record the repo HEAD at refresh time so
        // doc(get) can report commits_behind_head from an unforgeable source.
        let head = ctx
            .current_project
            .as_ref()
            .map(|p| crate::util::fs::RepoPath::from(&p.git_root).into_string())
            .and_then(|gr| {
                crate::librarian::catalog::commits::head_commit(&cat, &gr)
                    .ok()
                    .flatten()
            });
        Some(crate::librarian::catalog::augmentation::commit_refresh(
            &cat,
            &a.id,
            head.as_deref(),
        )?)
    } else {
        None
    };

    // Before naming the document: the names below may run git, and the catalog lock is not held
    // across it.
    drop(cat);
    let mut out = json!({"id": a.id, "updated": true});
    // On the derived path the document is named by its key, with `id` only where the key cannot
    // address it, and no path, so the guide router keeps `update` on `librarian` (E4c2-R6). A
    // worktree session's write to a main-checkout id lands in the worktree's own copy under the
    // shadow row's id: the hex `requested_id` says which id was passed.
    if let Some(names) = super::derived_checkout_for_result(ctx)
        .and_then(|project| super::written_names(ctx, project, &full, false))
    {
        out["key"] = json!(names.key);
        if !names.needs_id {
            if let Some(obj) = out.as_object_mut() {
                obj.remove("id");
            }
        }
        if requested_id != a.id {
            out["requested_id"] = json!(requested_id);
        }
    } else if requested_id != a.id {
        // The old path: say which id was passed and which file changed.
        out["requested_id"] = json!(requested_id);
        out["abs_path"] = json!(full.to_string_lossy());
    }
    add_report(
        &mut out,
        Report {
            fix_anchor_advisory,
            committed,
            params_merge,
            corrections,
            consumed_subsections,
            untouched_rows,
        },
    );
    Ok(out)
}
/// The patch fields of `a` that live in the old catalog and have no home in the file: `params`,
/// the refresh record `commit_refresh` makes, and an entry-prefix claim of `extra` (checked
/// against the other owners the catalog knows). The derived arm applies them to the old row at the
/// document's path, and refuses them when there is none or in a linked worktree (E6a-R13).
fn catalog_only_fields(a: &Args) -> Vec<&'static str> {
    let mut fields = Vec::new();
    if a.patch.params.is_some() {
        fields.push("params");
    }
    if a.commit_refresh {
        fields.push("commit_refresh");
    }
    let claims = |extra: &std::collections::BTreeMap<String, Value>| {
        crate::librarian::catalog::augmentation::claimed_prefixes(extra)
            .iter()
            .any(|p| {
                !crate::librarian::catalog::augmentation::SHARED_ENTRY_PREFIXES
                    .contains(&p.as_str())
            })
    };
    if a.patch.extra.as_ref().is_some_and(claims) {
        fields.push("extra (an entry-prefix claim)");
    }
    fields
}

/// The derived arm of `update` (E6a): the document is a [`WriteTarget`] of the checkout's derived
/// index, and the call edits its file in the session's own checkout.
///
/// - The file edit is [`prepare_file_edit`] over the index's facts of the document; the frontmatter
///   `id:` the file already holds stays, and none is minted or seeded from a row id.
/// - The old catalog is touched in one place: the row whose `abs_path` is the file, if there is one
///   ([`old_row::refresh_old_row_if_present`](super::old_row::refresh_old_row_if_present)). No row is
///   inserted, forked or deleted; in a linked-worktree session nothing is forked (no shadow row,
///   `worktree_fork` event or `worktree_of` link), and a shadow row from before is refreshed.
/// - `params`, `commit_refresh` and an entry-prefix claim have no home in the file: the main
///   checkout applies them to the existing row and refuses when there is none, and a linked
///   worktree refuses naming the main checkout, before anything is written (E6a-R13).
/// - A body change writes no `field_patch` event: the file and git are the record, and the only
///   catalog write is the refresh of an existing row at the same path (E6a-R5).
///
/// The answer names the document by its key, and by `id` only where a key cannot address it
/// ([`written_names`](super::written_names)); a document with no key is named by `rel_path` and
/// `id`. A refusal names no absolute path and no `reindex`.
async fn call_derived(
    ctx: &ToolContext,
    project: &crate::librarian::current_project::CurrentProject,
    mut a: Args,
    target: super::write_target::WriteTarget,
    corrections: Vec<String>,
) -> Result<Value> {
    use super::old_row;
    let rel = target.rel_path.as_str();
    let row_id = {
        let cat = ctx.catalog.lock();
        old_row::row_id_at(&cat, &target.abs_path)?
    };

    let catalog_fields = catalog_only_fields(&a);
    if !catalog_fields.is_empty() {
        let named = catalog_fields.join(", ");
        if project.main_root.is_some() {
            return Err(super::old_row::refuse_catalog_only_in_worktree(
                "update", rel, &named,
            ));
        }
        let Some(id) = row_id.as_deref() else {
            return Err(super::LibrarianRecoverableError::with_hint(
                format!(
                    "doc(action=\"update\") on `{rel}` cannot apply {named}: it is kept in the old \
                     catalog, which holds no record of this document"
                ),
                "The patch's other fields apply without it: send them alone. Nothing has been written.",
            ));
        };
        if a.patch.params.is_some()
            && crate::librarian::catalog::augmentation::get(&ctx.catalog.lock(), id)?.is_none()
        {
            return Err(super::LibrarianRecoverableError::with_hint(
                format!(
                    "doc(action=\"update\") on `{rel}` cannot apply params: the document has no \
                     augmentation to merge them into"
                ),
                "Nothing has been written.",
            ));
        }
    }

    let facts = DocFacts {
        abs_path: target.abs_path.clone(),
        kind: target.row.kind.clone(),
        status: target.row.status.clone(),
        title: target.row.title.clone(),
        owners: target.row.owners.clone(),
        tags: target.row.tags.clone(),
        frontmatter_id: None,
    };
    let FileEdit {
        new_content,
        fix_anchor_advisory,
        consumed_subsections,
        untouched_rows,
        ..
    } = {
        let guard = row_id.is_some().then(|| ctx.catalog.lock());
        let probe = match (guard.as_deref(), row_id.as_deref()) {
            (Some(cat), Some(id)) => Some(CatalogProbe {
                cat,
                id,
                show_below: Some(&project.git_root),
            }),
            _ => None,
        };
        prepare_file_edit(ctx, &facts, rel, probe, &mut a.patch, a.force)?
    };

    crate::librarian::util::write_catalogued_file(
        &super::managed_roots(ctx),
        &target.abs_path,
        &new_content,
    )?;

    // From here the file has changed: a failure of the catalog half says so (`rel` names the file).
    old_row::refresh_old_row_if_present(ctx, &target)
        .map_err(|e| file_written_but_catalog_failed_naming(e, rel))?;
    let (params_merge, committed) = match row_id.as_deref() {
        Some(id) if a.patch.params.is_some() || a.commit_refresh => {
            let cat = ctx.catalog.lock();
            let params_merge = match &a.patch.params {
                Some(params_patch) => Some(
                    crate::librarian::catalog::augmentation::merge_params(&cat, id, params_patch)
                        .map_err(|e| file_written_but_catalog_failed_naming(e, rel))?,
                ),
                None => None,
            };
            let committed = if a.commit_refresh {
                let head = {
                    let git_root = crate::util::fs::RepoPath::from(&project.git_root).into_string();
                    crate::librarian::catalog::commits::head_commit(&cat, &git_root)
                        .ok()
                        .flatten()
                };
                Some(
                    crate::librarian::catalog::augmentation::commit_refresh(
                        &cat,
                        id,
                        head.as_deref(),
                    )
                    .map_err(|e| file_written_but_catalog_failed_naming(e, rel))?,
                )
            } else {
                None
            };
            (params_merge, committed)
        }
        _ => (None, None),
    };

    // No catalog lock is held past this point: the names may run git.
    let mut out = json!({"updated": true});
    match super::written_names(ctx, project, &target.abs_path, false) {
        Some(names) => {
            out["key"] = json!(names.key);
            if names.needs_id {
                out["id"] = json!(target.old_id);
            }
        }
        None => {
            out["key"] = json!(target.key);
        }
    }
    // A document with no key is named by its path, and keeps `id`: the handle the next call can
    // address it by. In a worktree session `id` is the one `find` lists there, which resolves
    // back to the worktree's own file (`write_target`).
    if target.key.is_none() {
        out["rel_path"] = json!(target.rel_path);
        out["id"] = json!(target.old_id);
    }
    add_report(
        &mut out,
        Report {
            fix_anchor_advisory,
            committed,
            params_merge,
            corrections,
            consumed_subsections,
            untouched_rows,
        },
    );
    Ok(out)
}

/// What a call reports beside the names of the document, once the write is done.
struct Report {
    fix_anchor_advisory: Option<String>,
    /// `Some` when `commit_refresh` was asked: whether the refresh was recorded.
    committed: Option<bool>,
    params_merge: Option<crate::librarian::catalog::augmentation::ParamsMergeOutcome>,
    corrections: Vec<String>,
    consumed_subsections: Vec<String>,
    untouched_rows: Vec<String>,
}

/// Add `r` to the answer `out` of a landed update.
fn add_report(out: &mut Value, r: Report) {
    if let Some(t) = r.fix_anchor_advisory {
        out["fix_anchor_advisory"] = json!(t);
    }
    if let Some(c) = r.committed {
        out["committed"] = json!(c);
    }
    // Report what the params write did to the entry collection, always — not only
    // when it shrank. A count that appears solely on loss is a count nobody learns
    // to read.
    if let Some(m) = &r.params_merge {
        if let (Some(before), Some(after)) = (m.entries_before, m.entries_after) {
            out["entries_before"] = json!(before);
            out["entries_after"] = json!(after);
            if after < before {
                out["entries_removed"] = json!(before - after);
                out["warning"] = json!(format!(
                    "params patch replaced the entry collection wholesale: {before} entries -> \
                     {after} ({} removed). RFC 7396 replaces arrays, it does not merge them. To \
                     change one row use doc(action=\"update_entry\", entry_id=…, fields=…); \
                     to add one use append_entry.",
                    before - after
                ));
            }
        }
    }
    if !r.corrections.is_empty() {
        out["corrections"] = json!(r.corrections);
    }
    if !r.consumed_subsections.is_empty() {
        out["replaced_subsections"] = json!(r.consumed_subsections);
    }
    if !r.untouched_rows.is_empty() {
        let note = format!(
            "{}. An entry is two surfaces — its section and its `| ID | … |` Index row — and \
             body_edits addressed the section only. If the row quotes what you changed, amend it \
             with a second body_edit addressed to the Index heading.",
            r.untouched_rows
                .iter()
                .map(|id| format!("Index row for {id} exists and was not touched"))
                .collect::<Vec<_>>()
                .join("; ")
        );
        // `warning` may already carry the params-replace note; append, never clobber it.
        out["warning"] = match out["warning"].as_str() {
            Some(existing) => json!(format!("{existing} {note}")),
            None => json!(note),
        };
        out["untouched_index_rows"] = json!(r.untouched_rows);
    }
}

/// What the file-edit body of `update` ([`prepare_file_edit`]) reads about the document it edits,
/// and no more: the body never reads a catalog row's fields. Built from the document's catalog row
/// ([`DocFacts::from_row`]).
#[derive(Debug, Clone)]
pub(crate) struct DocFacts {
    /// The file the edit reads and writes.
    pub abs_path: std::path::PathBuf,
    pub kind: String,
    /// The status before the edit.
    pub status: String,
    pub title: Option<String>,
    pub owners: Vec<String>,
    pub tags: Vec<String>,
    /// The id a file with no frontmatter block is seeded with; `None` seeds none.
    pub frontmatter_id: Option<String>,
}

impl DocFacts {
    /// The facts of the old arm: the row's, and the row's id as the seed of a missing block.
    fn from_row(row: &artifact::ArtifactRow) -> Self {
        Self {
            abs_path: row.abs_path.clone(),
            kind: row.kind.clone(),
            status: row.status.clone(),
            title: row.title.clone(),
            owners: row.owners.clone(),
            tags: row.tags.clone(),
            frontmatter_id: Some(row.id.clone()),
        }
    }
}

/// The catalog and the id of the row whose augmentation the file-edit body reads (append mode,
/// history cap, the params schema) and whose repository the entry-prefix claims are checked in.
#[derive(Clone, Copy)]
struct CatalogProbe<'a> {
    cat: &'a crate::librarian::catalog::Catalog,
    id: &'a str,
    /// The git root a refusal names paths below instead of by their stored absolute spelling:
    /// `Some` on the derived arm, `None` on the old arm (which names the stored path).
    show_below: Option<&'a std::path::Path>,
}

/// `stored` (an `abs_path` as the catalog spells it) shown below `root`; a path outside `root`
/// is shown by its file name, so no refusal of the derived arm names an absolute path.
pub(super) fn shown_below(root: &std::path::Path, stored: &str) -> String {
    let root = crate::util::fs::RepoPath::from(root).into_string();
    match stored.strip_prefix(root.trim_end_matches('/')) {
        Some(rest) if rest.starts_with('/') => rest.trim_start_matches('/').to_string(),
        _ => stored.rsplit('/').next().unwrap_or(stored).to_string(),
    }
}

/// What [`prepare_file_edit`] decided: the file's text before and after, and the facts of the
/// edit the rest of the call reports.
struct FileEdit {
    original: String,
    new_content: String,
    /// `Some` for a lifecycle entry, whose frontmatter change `update_entry` made.
    entry: Option<super::lifecycle_update::EntryUpdate>,
    fix_anchor_advisory: Option<String>,
    consumed_subsections: Vec<String>,
    untouched_rows: Vec<String>,
    body_changing: bool,
}

/// The augmentation of the row `probe` names; `None` without a row or an augmentation.
fn augmentation_of(
    probe: Option<CatalogProbe<'_>>,
) -> Result<Option<crate::librarian::catalog::augmentation::AugmentationRow>> {
    match probe {
        Some(probe) => crate::librarian::catalog::augmentation::get(probe.cat, probe.id),
        None => Ok(None),
    }
}

/// One owner per prefix per repository: the claims `extra` makes, checked against the catalog
/// `probe` names. The artifact's own path is excluded inside, so re-sending its own declaration is
/// not a conflict. Without a row there is no catalog to check against; the derived arm refuses a
/// claim before it reaches here.
fn refuse_taken_prefixes_of(
    probe: Option<CatalogProbe<'_>>,
    full: &std::path::Path,
    extra: &std::collections::BTreeMap<String, Value>,
) -> Result<()> {
    let Some(probe) = probe else {
        return Ok(());
    };
    let prefixes = crate::librarian::catalog::augmentation::claimed_prefixes(extra);
    match probe.show_below {
        None => crate::librarian::catalog::augmentation::refuse_taken_prefixes(
            &probe.cat.conn,
            full,
            &prefixes,
        ),
        Some(root) => crate::librarian::catalog::augmentation::refuse_taken_prefixes_shown(
            &probe.cat.conn,
            full,
            &prefixes,
            &|stored| shown_below(root, stored),
        ),
    }
}

/// The file-edit body of `update`: everything up to the write. Reads the file of `facts`, applies
/// `patch` to its text and runs every refusal that must come before a write, so a refusal leaves
/// the file byte-identical. `patch` is changed as the body clears the fields an entry update took
/// and adds the `closed` stamp of a closed bug. `shown_path` names the file in a refusal.
/// `probe` is the catalog row the body consults, `None` when the document has none.
fn prepare_file_edit(
    ctx: &ToolContext,
    facts: &DocFacts,
    shown_path: &str,
    probe: Option<CatalogProbe<'_>>,
    patch: &mut UpdatePatch,
    force: bool,
) -> Result<FileEdit> {
    let full = facts.abs_path.clone();
    // The write door's refusal comes BEFORE the read (`ReadDoor::text_for_write`): an error built
    // from the content (a parse error, the nested-heading list below) would otherwise reach the
    // caller for a file the write would refuse anyway, such as a link out of the repository.
    let original = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx))
        .text_for_write(&full)
        .map_err(crate::librarian::read_door::ReadError::into_anyhow)?;
    // A lifecycle entry's status change is taken by `update_entry` below and cleared from the
    // patch, so the closing advisory reads the status the caller asked for, saved here.
    let requested_status = patch.status.clone();
    // A lifecycle entry (`layout::place` gives `Role::Entry`; the frontmatter `kind` is not read)
    // takes its frontmatter change from `update_entry`, which validates the result. From here on
    // the generic code reads the changed text as `original` and a patch without `status`, `title`,
    // `tags` and `extra`, so its file-writing branches add only the body change and the bug
    // `closed` stamp below never reaches an entry; the row takes the status, title and tags the
    // file now holds. `None`: every other document, and an entry patch that changes no
    // frontmatter, take the generic path unchanged.
    let entry = match super::root_and_rel_path(&super::managed_roots(ctx), &full)? {
        Some((root, rel_path)) => super::lifecycle_update::entry_update(
            &root,
            &rel_path,
            &original,
            patch,
            chrono::Utc::now().date_naive(),
            &crate::librarian::catalog::audit::resolve_actor(),
        )?,
        None => None,
    };
    let original = match &entry {
        Some(entry) => {
            // The one guard on `extra` below that `entry_update` does not run, run before `extra`
            // is cleared.
            if let Some(extra) = &patch.extra {
                refuse_taken_prefixes_of(probe, &full, extra)?;
            }
            patch.status = None;
            patch.title = None;
            patch.tags = None;
            patch.extra = None;
            entry.text.clone()
        }
        None => original,
    };
    // A bug that becomes `fixed`, `mitigated` or `wontfix` must carry the day it closed:
    // `tests/issue_frontmatter.rs` refuses `status: fixed` without `closed: YYYY-MM-DD`, and the
    // bug template asks for it on all three. The server knows the date, so it writes it rather
    // than leave the gate to refuse the file in whichever session next runs it (the stamp
    // `create` writes for `opened`). A `closed` the call carries, or the file already has, is the
    // caller's own fact and is kept; an empty one counts as absent, as it does for the gate.
    if facts.kind == "bug"
        && matches!(
            patch.status.as_deref(),
            Some("fixed" | "mitigated" | "wontfix")
        )
    {
        let has_date = |v: &Value| !v.is_null() && v.as_str().is_none_or(|s| !s.trim().is_empty());
        let in_patch = patch
            .extra
            .as_ref()
            .and_then(|e| e.get("closed"))
            .is_some_and(has_date);
        let in_file = crate::librarian::frontmatter::parse(&original)
            .ok()
            .and_then(|(fm, _)| fm)
            .is_some_and(|fm| fm.extra.get("closed").is_some_and(has_date));
        if !in_patch && !in_file {
            patch.extra.get_or_insert_with(Default::default).insert(
                "closed".to_string(),
                Value::String(chrono::Utc::now().format("%Y-%m-%d").to_string()),
            );
        }
    }
    // A file with no frontmatter block would be re-serialized from a default frontmatter when the
    // patch writes a field: an empty block while the row keeps the id and kind, so doctor's id
    // check flags it and `doc(get)` disagrees with the file. Seed the block with the identity the
    // catalog row already holds; the patch applies on top of it. Seeded for a file with no text (a
    // zero-byte leftover of a failed create) and for a patch that writes a field. NOT for a body
    // patch on a file that holds text: such a file is its body, and a block of `id` and
    // `kind` would be written around a file nobody asked to change that way.
    // Placed after the `closed` stamp above, which writes a field into the patch.
    let original = if crate::librarian::frontmatter::parse(&original)?.0.is_none()
        && (original.trim().is_empty() || patch_changes_frontmatter(patch))
    {
        let seed = crate::librarian::frontmatter::Frontmatter {
            id: facts.frontmatter_id.clone(),
            kind: Some(facts.kind.clone()),
            ..Default::default()
        };
        crate::librarian::frontmatter::write(&seed, &original)
    } else {
        original
    };
    let patch = &*patch;

    if patch.body.is_some() && patch.body_edits.is_some() {
        return Err(super::LibrarianRecoverableError::with_hint(
            "patch fields `body` and `body_edits` are mutually exclusive",
            "Use `body_edits` for surgical per-section edits, or `body` for full-document overwrite (pair with `force=true` if it would shrink the file by >50%).",
        ));
    }

    // The same defect `create` carries, at the other write surface: a full-body
    // replacement whose first line is `---` lands a SECOND frontmatter block below the
    // catalog's, which parses fine and is therefore silent. Measured by probe
    // 2026-09-01 — `update` reproduced it identically after `create` was fixed, which is
    // why the guard is shared rather than reimplemented here.
    //
    // `body_edits` deliberately NOT guarded: those splice content at a heading inside an
    // existing document, so a fragment opening with `---` is a horizontal rule mid-body,
    // not a second block at position 0. Guarding it would refuse legitimate content.
    if let Some(new_body) = patch.body.as_deref() {
        super::create::reject_body_leading_frontmatter(new_body)?;
    }

    // Checked once here rather than inside `apply_frontmatter_patch`, which all three
    // frontmatter-touching branches below call and which is infallible by design.
    //
    // Rejected whatever the value, including `null`. A null would be an RFC-7396 delete,
    // which is a no-op for these keys — parsing routes them to typed fields, so `extra`
    // never holds one to delete — and answering a mistaken repair attempt with an error
    // that names the right parameter beats answering it with silence.
    if let Some(extra) = &patch.extra {
        super::create::reject_reserved_extra_keys(extra, super::create::ExtraKeySurface::Update)?;
        // One owner per prefix per repository. `cat` is already held here — the catalog
        // mutex is parking_lot's, not reentrant, so re-locking would deadlock. The artifact's
        // own path is excluded inside, so re-sending its own declaration is not a conflict.
        refuse_taken_prefixes_of(probe, &full, extra)?;
        // The rule `create` applies to a bug's `opened` (see `create::is_iso_date`): the gate
        // refuses anything but a `YYYY-MM-DD` date, and `merge_extra` upserts whatever it is
        // given. A `null` is refused too, since it would delete the key the gate requires.
        // Checked here, before any write, so a refusal leaves the file byte-identical.
        if facts.kind == "bug" {
            if let Some(opened) = extra.get("opened") {
                if !super::create::is_iso_date(opened) {
                    return Err(super::LibrarianRecoverableError::with_hint(
                        format!(
                            "doc(action=\"update\") kind=bug: extra.opened {opened} is not a YYYY-MM-DD date"
                        ),
                        "Pass patch={\"extra\": {\"opened\": \"YYYY-MM-DD\"}}. A bug must keep a valid `opened`, so it cannot be removed with null.",
                    ));
                }
            }
        }
    }

    let body_changing = patch.body.is_some() || patch.body_edits.is_some();
    // Headings destroyed by an opted-in `replace` + `include_subsections: true`.
    // Surfaced in the response and the `field_patch` payload so a section-level
    // loss is visible even when the whole-file write grew.
    let mut consumed_subsections: Vec<String> = Vec::new();
    // Entry ids whose section a body_edit reached while their Index row stayed byte-identical.
    let mut untouched_rows: Vec<String> = Vec::new();

    let new_content = if let Some(new_body) = &patch.body {
        let (fm_opt, old_body) = crate::librarian::frontmatter::parse(&original)?;
        let has_block = fm_opt.is_some();
        let mut fm = fm_opt.unwrap_or_default();
        apply_frontmatter_patch(&mut fm, patch);
        let actual_body = match augmentation_of(probe)? {
            Some(aug) if aug.append_mode => {
                let date = chrono::Utc::now().format("%Y-%m-%d").to_string();
                let mut appended = format!("## {date}\n\n{new_body}\n\n{}", old_body.trim_start());
                if let Some(cap) = aug.history_cap {
                    appended = trim_history(&appended, cap as usize);
                }
                appended
            }
            _ => new_body.clone(),
        };
        let rendered_body = crate::librarian::frontmatter::render_body(&actual_body);
        // A body overwrite has no business re-emitting the frontmatter, and a
        // field patch alongside it usually splices. Fall back to `write` only
        // when a splice cannot express the change — an absent key, a sequence
        // field, or a document with no frontmatter block to preserve. BL-36.
        let preserved_head = if patch_changes_frontmatter(patch) {
            try_preserving_frontmatter_patch(&original, patch)
        } else {
            Some(original.clone())
        };
        // A document with no frontmatter block is its body (as `rekey` treats it). A patch that
        // sets no field has nothing to put in a block, so writing one would invent `id` and
        // `kind: unknown` around a file nobody asked to change that way.
        if !has_block && !patch_changes_frontmatter(patch) {
            rendered_body.trim_start_matches('\n').to_string()
        } else {
            preserved_head
                .and_then(|head| crate::librarian::frontmatter::replace_body(&head, &rendered_body))
                .unwrap_or_else(|| crate::librarian::frontmatter::write(&fm, &rendered_body))
        }
    } else if let Some(edits) = &patch.body_edits {
        let mut working = original.clone();
        if patch_changes_frontmatter(patch) {
            working = match try_preserving_frontmatter_patch(&working, patch) {
                Some(preserved) => preserved,
                None => crate::librarian::frontmatter::rewrite_frontmatter_normalizing(
                    &working,
                    |fm| {
                        apply_frontmatter_patch(fm, patch);
                    },
                )?,
            };
        }
        let edited = apply_body_edits(&working, edits, &mut consumed_subsections).map_err(|e| {
            // Extract nudge inputs in a scoped block so the borrow of `e` ends
            // before we either rebuild or return it.
            let rebuilt = {
                let is_augmented = augmentation_of(probe).ok().flatten().is_some();
                if is_augmented {
                    e.downcast_ref::<crate::tools::RecoverableError>().and_then(|rec| {
                        if rec.extra.get("scoped_miss_tier").and_then(|v| v.as_str())
                            == Some("visible_drift")
                        {
                            Some((
                                rec.message.clone(),
                                rec.hint().unwrap_or("").to_string(),
                                (*rec.extra).clone(),
                            ))
                        } else {
                            None
                        }
                    })
                } else {
                    None
                }
            };
            match rebuilt {
                Some((msg, base_hint, extra)) => {
                    let mut r = crate::tools::RecoverableError::with_hint(
                        msg,
                        format!(
                            "{base_hint} This artifact is augmented — a drifted value usually means the body is a render of `params`; update patch={{params:{{…}}}} and re-render rather than hand-editing the rendered text."
                        ),
                    );
                    for (k, v) in extra {
                        r = r.with_extra(k, v);
                    }
                    r.into()
                }
                None => e,
            }
        })?;
        untouched_rows = untouched_index_rows(&working, &edited, edits);
        edited
    } else if entry.is_some() {
        // The entry's frontmatter change is already in `original`.
        original.clone()
    } else {
        match try_preserving_frontmatter_patch(&original, patch) {
            Some(preserved) => preserved,
            None => {
                crate::librarian::frontmatter::rewrite_frontmatter_normalizing(&original, |fm| {
                    apply_frontmatter_patch(fm, patch);
                })?
            }
        }
    };

    // The report is computed first so the augmentation lookup below only runs
    // on a write that already looks destructive — the common, safe case pays
    // nothing for the guard beyond two length counts.
    if body_changing && !force {
        if let Some(report) = crate::util::shrink_guard::check(&original, &new_content) {
            let allow_history_trim = matches!(
                augmentation_of(probe)?,
                Some(aug) if aug.append_mode && aug.history_cap.is_some()
            );
            if !allow_history_trim {
                return Err(super::LibrarianRecoverableError::with_hint(
                    format!(
                        "body-shrink guard: write to {} {}",
                        shown_path,
                        report.describe()
                    ),
                    "Use patch={body_edits:[{heading, action, content?|old_string+new_string?, ...}]} for surgical per-section edits (mirrors edit_file's heading-addressed batch shape). \
                     A write that loses LINES while keeping bytes is usually a truncated read fed back in — rebuild the body from the file or from git, never from a `get` response, whose body is capped at 500 lines. \
                     If the shrinkage is intentional (e.g. archiving stale sections, full rewrite), re-call with force=true.",
                ));
            }
        }
    }

    // A `fixed`/`mitigated` bug's flip to `archived` is where doctor's
    // `terminal_status_without_fix_anchor` stops looking, so it is the last moment the guide's
    // "record the pair AT archive time" can be enforced. Checked against `new_content`, the file
    // as it will be written, so adding the section and archiving in one call passes.
    // docs/issues/archive/2026-09-28-archived-without-fix-provenance-is-unchecked.md
    if patch.status.as_deref() == Some("archived") {
        super::doctor::refuse_unanchored_archive(
            &facts.kind,
            &facts.status,
            &new_content,
            "update",
        )?;
    }

    // A call that CLOSES a bug without leaving the recoverable fix pair is told so in the
    // response. It informs and never refuses: the write below always happens. Same predicate as
    // the archive guard above (`doctor::fix_anchor_gap`), checked against the file as written. It
    // reads `requested_status`, not `patch.status`: for a box entry the patch no longer holds it.
    // docs/trackers/ledgers/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md
    let fix_anchor_advisory = requested_status.as_deref().and_then(|s| {
        super::doctor::closing_advisory(&facts.kind, &facts.abs_path, s, &new_content)
    });

    // Validate the params patch against the stored schema BEFORE writing the
    // file or upserting the row. merge_params (below) re-validates and persists;
    // pre-checking here keeps the update atomic — a schema violation must abort
    // before any mutation, never after the body has already been written.
    // docs/issues/archive/2026-06-13-artifact-update-body-applies-before-params-validation.md
    if let Some(params_patch) = &patch.params {
        if let Some(probe) = probe {
            crate::librarian::catalog::augmentation::validate_params_patch(
                probe.cat,
                probe.id,
                params_patch,
            )?;
        }
    }

    Ok(FileEdit {
        original,
        new_content,
        entry,
        fix_anchor_advisory,
        consumed_subsections,
        untouched_rows,
        body_changing,
    })
}

/// The frontmatter fields [`write_field_to_frontmatter`] and [`write_field_to_file`] write.
const WRITABLE_FIELDS: &[&str] = &["status", "title", "topic", "time_scope"];

/// Set the [`WRITABLE_FIELDS`] member `field` of `fm` to `value` when it is a string; any other
/// value leaves the field as it was.
fn set_field(fm: &mut crate::librarian::frontmatter::Frontmatter, field: &str, value: &Value) {
    let Some(s) = value.as_str() else {
        return;
    };
    match field {
        "status" => fm.status = Some(s.into()),
        "title" => fm.title = Some(s.into()),
        "topic" => fm.topic = Some(s.into()),
        "time_scope" => fm.time_scope = Some(s.into()),
        _ => unreachable!("guarded by the WRITABLE_FIELDS check"),
    }
}

/// Write a single named frontmatter field to the artifact's file on disk.
///
/// Supported field names: `"status"`, `"title"`, `"topic"`, `"time_scope"`.
/// Any other field name is rejected with a [`RecoverableError`] so callers
/// (e.g. `event_create::call` for `field_patch` events) can surface a
/// useful error rather than silently writing an event row that has no
/// matching change on disk.
pub(crate) fn write_field_to_frontmatter(
    ctx: &ToolContext,
    artifact_id: &str,
    field: &str,
    value: &Value,
) -> Result<()> {
    if !WRITABLE_FIELDS.contains(&field) {
        return Err(
            crate::librarian::tools::LibrarianRecoverableError::with_hint(
                format!("frontmatter field `{field}` is not writable"),
                format!("writable scalar fields: {}", WRITABLE_FIELDS.join(", ")),
            ),
        );
    }
    let cat = ctx.catalog.lock();
    let row = artifact::get(&cat, artifact_id)?
        .ok_or_else(|| anyhow::anyhow!("unknown artifact `{artifact_id}`"))?;
    let full = row.abs_path.clone();
    // The write door's refusal BEFORE the read, as in `call` (`ReadDoor::text_for_write`).
    let original = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx))
        .text_for_write(&full)
        .map_err(|err| match err {
            crate::librarian::read_door::ReadError::Refused(r) => r,
            crate::librarian::read_door::ReadError::Io(e)
                if e.kind() == std::io::ErrorKind::NotFound =>
            {
                crate::librarian::tools::LibrarianRecoverableError::with_hint(
                    format!("artifact file not found on disk: {}", full.display()),
                    "the file may have been deleted or moved outside of librarian",
                )
            }
            crate::librarian::read_door::ReadError::Io(e) => {
                crate::librarian::tools::LibrarianRecoverableError::with_hint(
                    format!("failed to read {}: {e}", full.display()),
                    "check file permissions",
                )
            }
        })?;
    let new_content =
        crate::librarian::frontmatter::rewrite_frontmatter_normalizing(&original, |fm| {
            set_field(fm, field, value)
        })?;
    // Same refusal as `call`'s, through the same door: this is the writer behind `status_change`
    // and `field_patch` events (`event_create`) and `doc(link)`, which record their event only
    // after this returns.
    crate::librarian::util::write_catalogued_file(&super::managed_roots(ctx), &full, &new_content)?;
    Ok(())
}

/// The refusals of a write of the frontmatter `field` to the document at `abs_path` (`rel_path`
/// below its git root) that need neither a row nor the file's text: a lifecycle entry's `status`,
/// `title`, `tags` or a reserved name, which `doc(action="update")` alone writes (judged by the
/// path, so an entry with no row is refused too), then a field the writer cannot write. Takes no
/// lock. [`write_field_to_file`] runs it first; the derived `event_create` runs it before any row
/// or file is written.
pub(crate) fn refuse_field_write(
    ctx: &ToolContext,
    abs_path: &std::path::Path,
    rel_path: &str,
    field: &str,
) -> Result<()> {
    let names_entry_field = matches!(field, "status" | "title" | "tags")
        || crate::librarian::lifecycle::write::is_reserved_name(field);
    if names_entry_field && super::places_as_entry(ctx, abs_path)? {
        return Err(super::entry_status_refusal(
            "use doc(action=\"update\", patch={\"status\": \"<word>\"}) to change an entry's status",
        ));
    }
    if !WRITABLE_FIELDS.contains(&field) {
        return Err(
            crate::librarian::tools::LibrarianRecoverableError::with_hint(
                format!("frontmatter field `{field}` of `{rel_path}` is not writable"),
                format!("writable scalar fields: {}", WRITABLE_FIELDS.join(", ")),
            ),
        );
    }
    Ok(())
}

/// Write the frontmatter `field` of the document at `abs_path` (`rel_path` below its git root)
/// with no catalog lock held: the writer of the derived arm, beside
/// [`write_field_to_frontmatter`], which finds the file through the old catalog's row.
///
/// [`refuse_field_write`] first. `None` when the field holds `value` already (nothing is
/// written); otherwise the bytes written and the bytes they replaced, so a failed catalog write
/// can put the file back ([`TwinWrite::undo`]). Every refusal names the document by `rel_path`,
/// never by its absolute path.
///
/// [`TwinWrite::undo`]: crate::librarian::catalog::dual_write::TwinWrite::undo
pub(crate) fn write_field_to_file(
    ctx: &ToolContext,
    abs_path: &std::path::Path,
    rel_path: &str,
    field: &str,
    value: &Value,
) -> Result<Option<crate::librarian::catalog::dual_write::TwinWrite>> {
    use crate::librarian::catalog::dual_write::{without_path, TwinWrite};
    use crate::librarian::read_door::{ReadDoor, ReadError};
    use crate::librarian::tools::LibrarianRecoverableError;

    refuse_field_write(ctx, abs_path, rel_path, field)?;
    let shown = format!("`{rel_path}`");
    let original = ReadDoor::new(super::managed_roots(ctx))
        .text_for_write(abs_path)
        .map_err(|err| match err {
            ReadError::Refused(r) => match r.downcast::<LibrarianRecoverableError>() {
                Ok(r) => anyhow::Error::new(LibrarianRecoverableError {
                    message: without_path(&r.message, abs_path, &shown),
                    hint: r.hint.map(|h| without_path(&h, abs_path, &shown)),
                }),
                Err(r) => anyhow::anyhow!(without_path(&format!("{r:#}"), abs_path, &shown)),
            },
            ReadError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => {
                LibrarianRecoverableError::with_hint(
                    format!("the file of {shown} is not on disk"),
                    "the file may have been deleted or moved outside of librarian",
                )
            }
            ReadError::Io(e) => LibrarianRecoverableError::with_hint(
                format!(
                    "failed to read {shown}: {}",
                    without_path(&e.to_string(), abs_path, &shown)
                ),
                "check file permissions",
            ),
        })?;
    let current = crate::librarian::frontmatter::parse(&original)
        .ok()
        .and_then(|(fm, _)| fm)
        .and_then(|fm| match field {
            "status" => fm.status,
            "title" => fm.title,
            "topic" => fm.topic,
            "time_scope" => fm.time_scope,
            _ => None,
        });
    if value.as_str().is_some() && current.as_deref() == value.as_str() {
        return Ok(None);
    }
    let written = crate::librarian::frontmatter::rewrite_frontmatter_normalizing(&original, |fm| {
        set_field(fm, field, value)
    })
    .map_err(|e| {
        LibrarianRecoverableError::new(format!(
            "cannot rewrite the frontmatter of {shown}: {}",
            without_path(&format!("{e:#}"), abs_path, &shown)
        ))
    })?;
    if written == original {
        return Ok(None);
    }
    crate::librarian::util::write_catalogued_file(&super::managed_roots(ctx), abs_path, &written)
        .map_err(|e| {
        LibrarianRecoverableError::new(format!(
            "cannot write {shown}: {}",
            without_path(&format!("{e:#}"), abs_path, &shown)
        ))
    })?;
    Ok(Some(TwinWrite {
        path: abs_path.to_path_buf(),
        original,
        written,
    }))
}

fn trim_history(body: &str, cap: usize) -> String {
    use std::sync::LazyLock;
    static RE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?m)^## \d{4}-\d{2}-\d{2}").unwrap());
    let positions: Vec<usize> = RE.find_iter(body).map(|m| m.start()).collect();
    if positions.len() <= cap {
        return body.to_string();
    }
    let cutoff = positions[cap];
    body[..cutoff].trim_end().to_string() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact;
    use crate::librarian::catalog::augmentation;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::workspace::Root;
    use tempfile::TempDir;

    fn mk_ctx(tmp_root: std::path::PathBuf) -> ToolContext {
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp_root,
            })
            .build()
    }

    #[tokio::test]
    async fn update_title_roundtrips() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc.md",
                "kind": "spec", "title": "Old", "body": "content"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"title": "New"}}),
        )
        .await
        .unwrap();

        let content = std::fs::read_to_string(tmp.path().join("doc.md")).unwrap();
        assert!(content.contains("title: New"), "file should have new title");
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.title.as_deref(), Some("New"));
    }

    /// E6b Task 10: `write_field_to_file` refuses naming the document by `rel_path` and never by
    /// its absolute path (a field it cannot write, a missing file, a write that fails), refuses an
    /// entry's status with today's words though no row exists, writes nothing when the field holds
    /// the value already, and otherwise writes the file and hands back what it replaced.
    #[test]
    fn write_field_to_file_refusals_name_rel_path() {
        const REL: &str = "docs/plan.md";
        const ENTRY: &str = "docs/trackers/ledgers/bugs/2026-01-01-broken.md";
        let text = "---\nkind: spec\ntitle: Plan\nstatus: draft\n---\n\n# Plan\n";
        let tmp = TempDir::new().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        for rel in [REL, ENTRY] {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::write(root.join(rel), text).unwrap();
        }
        let ctx = mk_ctx(root.clone());
        let path = root.join(REL);
        let status = |to: &str| Value::String(to.to_string());
        let msg = |r: Result<Option<crate::librarian::catalog::dual_write::TwinWrite>>| {
            format!("{:#}", r.err().expect("refused"))
        };

        let mut texts = vec![
            msg(write_field_to_file(
                &ctx,
                &path,
                REL,
                "owners",
                &status("me"),
            )),
            msg(write_field_to_file(
                &ctx,
                &root.join("docs/gone.md"),
                "docs/gone.md",
                "status",
                &status("active"),
            )),
        ];
        assert!(
            texts[0].contains("`owners`") && texts[0].contains(REL),
            "{}",
            texts[0]
        );
        assert!(texts[1].contains("`docs/gone.md`"), "{}", texts[1]);
        for field in ["status", "title", "tags"] {
            let entry = msg(write_field_to_file(
                &ctx,
                &root.join(ENTRY),
                ENTRY,
                field,
                &status("x"),
            ));
            assert!(
                entry.contains("an entry's status is written by doc(action=\"update\")"),
                "{field}: {entry}"
            );
            texts.push(entry);
        }
        assert_eq!(std::fs::read_to_string(root.join(ENTRY)).unwrap(), text);

        assert!(
            write_field_to_file(&ctx, &path, REL, "status", &status("draft"))
                .unwrap()
                .is_none(),
            "the field holds the value: nothing written"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms.clone()).unwrap();
        if std::fs::OpenOptions::new().write(true).open(&path).is_err() {
            let failed = msg(write_field_to_file(
                &ctx,
                &path,
                REL,
                "status",
                &status("active"),
            ));
            assert!(failed.contains(&format!("`{REL}`")), "{failed}");
            texts.push(failed);
        } else {
            eprintln!("the failed-write case skipped: a read-only file does not bind this user");
        }
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(&path, perms).unwrap();

        let written = write_field_to_file(&ctx, &path, REL, "status", &status("active"))
            .unwrap()
            .expect("written");
        assert_eq!(written.original, text);
        assert!(written.written.contains("status: active"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), written.written);

        for t in &texts {
            for spelled in [
                root.display().to_string(),
                crate::util::fs::to_forward_slash(&root),
            ] {
                assert!(!t.contains(&spelled), "names a path: {t}");
            }
        }
    }

    /// `tests/issue_frontmatter.rs` refuses a bug whose `opened` is not `YYYY-MM-DD`. `create` now
    /// refuses a bad value (`30721b865`), but `merge_extra` upserts any `extra` value, so the
    /// same bad value could still arrive through `update`. The refusal must come before the
    /// write: the file stays byte-identical.
    ///
    /// See `docs/issues/archive/2026-10-31-doc-update-accepts-a-malformed-opened-on-a-bug-so-the-frontmatter-gate-can-fail-in-another-session.md`.
    #[tokio::test]
    async fn a_malformed_opened_on_a_bug_is_refused_by_update_and_leaves_the_file_unchanged() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "docs/issues/2026-10-31-u.md",
                "kind": "bug", "title": "U", "body": "# BUG: u",
                "extra": {"opened": "2026-10-31"}
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        let path = tmp.path().join("docs/issues/2026-10-31-u.md");
        let before = std::fs::read_to_string(&path).unwrap();

        for bad in [
            serde_json::json!("yesterday"),
            serde_json::json!("2026/10/17"),
            serde_json::json!("2026-1-2"),
            serde_json::json!("2026-13-45"),
            serde_json::json!(20261017),
            serde_json::json!(null),
        ] {
            let result = call(
                &ctx,
                serde_json::json!({"id": id, "patch": {"extra": {"opened": bad}}}),
            )
            .await;
            assert!(result.is_err(), "update accepted opened {bad}");
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                before,
                "a refused update changed the file (opened {bad})"
            );
        }
    }

    /// The refusal is about `opened` only. A calendar-valid `opened`, and a patch to another
    /// `extra` key, must still go through on a bug.
    #[tokio::test]
    async fn a_valid_opened_and_other_extra_keys_are_accepted_by_update_on_a_bug() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "docs/issues/2026-10-31-v.md",
                "kind": "bug", "title": "V", "body": "# BUG: v"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"extra": {"severity": "low"}}}),
        )
        .await
        .unwrap();
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"extra": {"opened": "2026-01-02"}}}),
        )
        .await
        .unwrap();

        let content =
            std::fs::read_to_string(tmp.path().join("docs/issues/2026-10-31-v.md")).unwrap();
        assert!(content.contains("opened: 2026-01-02"), "{content}");
        assert!(content.contains("severity: low"), "{content}");
    }

    /// Value of the frontmatter key `key` in `content`, unquoted.
    fn fm_value(content: &str, key: &str) -> Option<String> {
        let prefix = format!("{key}:");
        content.lines().find_map(|l| {
            l.strip_prefix(&prefix)
                .map(|v| v.trim().trim_matches('\'').trim_matches('"').to_string())
        })
    }

    async fn create_bug(ctx: &ToolContext, rel_path: &str, extra: serde_json::Value) -> String {
        let v = crate::librarian::tools::create::call(
            ctx,
            serde_json::json!({
                "repo": "r", "rel_path": rel_path,
                "kind": "bug", "title": "B", "body": "# BUG: b",
                "extra": extra
            }),
        )
        .await
        .unwrap();
        v["id"].as_str().unwrap().to_string()
    }

    /// `tests/issue_frontmatter.rs` refuses a live bug with `status: fixed` and no `closed`, and the
    /// bug template asks for `closed` when the status becomes `fixed`, `mitigated` or `wontfix`.
    /// `update` wrote the status and nothing else, so the failure surfaced at gate time in another
    /// session. The server knows the date, so it writes it, as `create` does for `opened`.
    ///
    /// See `docs/issues/2026-10-31-doc-update-to-fixed-does-not-set-or-ask-for-closed-so-the-gate-fails-later.md`.
    #[tokio::test]
    async fn a_bug_set_to_a_closing_status_without_closed_is_stamped_with_todays_date() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        for status in ["fixed", "mitigated", "wontfix"] {
            let rel = format!("docs/issues/2026-10-31-{status}.md");
            let id = create_bug(&ctx, &rel, serde_json::json!({})).await;
            // Read the date on both sides of the call, so a run across midnight UTC is not a flake.
            let before = chrono::Utc::now().format("%Y-%m-%d").to_string();
            call(
                &ctx,
                serde_json::json!({"id": id, "patch": {"status": status}}),
            )
            .await
            .unwrap();
            let after = chrono::Utc::now().format("%Y-%m-%d").to_string();
            let content = std::fs::read_to_string(tmp.path().join(&rel)).unwrap();
            let closed = fm_value(&content, "closed")
                .unwrap_or_else(|| panic!("status {status}: no `closed` written:\n{content}"));
            assert!(
                closed == before || closed == after,
                "status {status}: closed {closed:?} is neither {before} nor {after}"
            );
        }
    }

    /// A `closed` the caller sends in the same call is their own fact (a fix that landed on an
    /// earlier day), so the stamp must not overwrite it.
    #[tokio::test]
    async fn a_closed_sent_with_the_status_is_kept() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = create_bug(&ctx, "docs/issues/2026-10-31-k.md", serde_json::json!({})).await;
        call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {"status": "fixed", "extra": {"closed": "2026-01-02"}}
            }),
        )
        .await
        .unwrap();
        let content =
            std::fs::read_to_string(tmp.path().join("docs/issues/2026-10-31-k.md")).unwrap();
        assert_eq!(
            fm_value(&content, "closed").as_deref(),
            Some("2026-01-02"),
            "{content}"
        );
    }

    /// Setting a closing status again must not move a `closed` the file already carries.
    #[tokio::test]
    async fn an_existing_closed_is_not_moved_by_a_second_status_write() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = create_bug(
            &ctx,
            "docs/issues/2026-10-31-e.md",
            serde_json::json!({"closed": "2026-01-02"}),
        )
        .await;
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "fixed"}}),
        )
        .await
        .unwrap();
        let content =
            std::fs::read_to_string(tmp.path().join("docs/issues/2026-10-31-e.md")).unwrap();
        assert_eq!(
            fm_value(&content, "closed").as_deref(),
            Some("2026-01-02"),
            "{content}"
        );
    }

    /// The template leaves `closed:` empty at creation, and the gate reads an empty value as
    /// missing, so an empty `closed` must be stamped like an absent one.
    #[tokio::test]
    async fn an_empty_closed_is_replaced_by_the_stamp() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = create_bug(
            &ctx,
            "docs/issues/2026-10-31-m.md",
            serde_json::json!({"closed": ""}),
        )
        .await;
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "fixed"}}),
        )
        .await
        .unwrap();
        let content =
            std::fs::read_to_string(tmp.path().join("docs/issues/2026-10-31-m.md")).unwrap();
        let closed = fm_value(&content, "closed").unwrap_or_default();
        assert!(
            chrono::NaiveDate::parse_from_str(&closed, "%Y-%m-%d").is_ok(),
            "closed {closed:?} is not a date:\n{content}"
        );
    }

    /// A status that is not closing, and an update that does not touch the status, leave `closed`
    /// absent: stamping them would claim a bug is closed that is not.
    #[tokio::test]
    async fn a_non_closing_status_or_no_status_does_not_stamp_closed() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = create_bug(&ctx, "docs/issues/2026-10-31-n.md", serde_json::json!({})).await;
        for patch in [
            serde_json::json!({"status": "investigating"}),
            serde_json::json!({"status": "taken"}),
            serde_json::json!({"title": "renamed"}),
        ] {
            call(&ctx, serde_json::json!({"id": id, "patch": patch}))
                .await
                .unwrap();
        }
        let content =
            std::fs::read_to_string(tmp.path().join("docs/issues/2026-10-31-n.md")).unwrap();
        assert_eq!(fm_value(&content, "closed"), None, "{content}");
    }

    /// Only a bug has the `closed` obligation. A spec may use the word `fixed` for a status of its
    /// own and must not gain an unasked-for key.
    #[tokio::test]
    async fn a_non_bug_set_to_fixed_is_not_stamped_with_closed() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "docs/specs/s.md",
                "kind": "spec", "title": "S", "body": "x"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "fixed"}}),
        )
        .await
        .unwrap();
        let content = std::fs::read_to_string(tmp.path().join("docs/specs/s.md")).unwrap();
        assert_eq!(fm_value(&content, "closed"), None, "{content}");
    }

    /// Another kind may carry an `opened` key of its own meaning; the rule belongs to the bug
    /// schema.
    #[tokio::test]
    async fn a_non_date_opened_on_a_non_bug_kind_is_accepted_by_update() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "docs/specs/w.md",
                "kind": "spec", "title": "W", "body": "hello"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"extra": {"opened": "soon"}}}),
        )
        .await
        .unwrap();
    }

    /// **Slice 4's prerequisite, run.** `docs/trackers/architecture-boundary-measurement.md`
    /// listed "a crash-injection or shared-edit parity experiment" as never performed, so
    /// the file/catalog ordering and recovery semantics were claims rather than
    /// observations. This is the observation, and it is placed here because the production
    /// code above says in a comment that nothing reaches it: *"NOT REACHED BY ANY UNIT
    /// TEST … needs real lock contention (a second connection holding `BEGIN IMMEDIATE`
    /// past the 5s busy_timeout) to exercise, which no test in this suite constructs."*
    ///
    /// Real contention, not a hand-built error: an on-disk catalog and a second
    /// `rusqlite` connection that takes the write lock and keeps it. The existing
    /// `file_written_but_catalog_failed` unit test builds the error directly and therefore
    /// proves the WORDING; only this proves the JOIN — that the ordering actually produces
    /// the state the wording describes.
    ///
    /// **What it establishes, and the sibling asymmetry that is the real finding.**
    /// `create` orders catalog-first / disk-last on purpose (`create.rs`, BUG-058) so a
    /// catalog failure leaves no file. `update` orders disk-first / catalog-last, so the
    /// same failure leaves the file ahead of its row. Both orderings are defensible alone;
    /// they are opposite, and only one had a crash-injection test until this one.
    ///
    /// Costs ~5 s of wall clock: the failure only arrives when `busy_timeout` expires, and
    /// shortening it would test a different system than the one that ships.
    #[tokio::test]
    async fn a_real_catalog_failure_after_the_file_write_leaves_disk_ahead_of_the_catalog() {
        let tmp = TempDir::new().unwrap();
        // On-disk, not in-memory: a second connection is the whole instrument, and
        // `:memory:` gives each connection a private database.
        let db = tmp.path().join("catalog.db");
        let ctx = TestToolContextBuilder::new(Catalog::open(&db).unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp.path().to_path_buf(),
            })
            .build();
        let id = mk_doc(&ctx).await;

        let sha_before = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .file_sha256;

        // Take the write lock and hold it past the 5 s budget.
        let blocker = rusqlite::Connection::open(&db).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();

        let err = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "REPLACED-BY-THE-EXPERIMENT"}}),
        )
        .await
        .expect_err("the catalog write must fail while another connection holds the lock");

        // 1. The caller is told BOTH halves, not just the failure.
        let msg = format!("{err:#}");
        assert!(
            msg.contains("wrote the file but the catalog record failed"),
            "the error must name the file half as well as the catalog half; got: {msg}"
        );

        // 2. The file half LANDED. This is the fact a bare rusqlite error hides.
        let disk = std::fs::read_to_string(tmp.path().join("doc.md")).unwrap();
        assert!(
            disk.contains("REPLACED-BY-THE-EXPERIMENT"),
            "the file write precedes the catalog write, so the edit is on disk; got: {disk}"
        );

        // 3. The catalog half did NOT. Divergence is reachable in the shipped ordering.
        let after = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(
            after.file_sha256, sha_before,
            "the catalog row must still carry the PRE-edit hash — that divergence is the \
         state slice 4 asks whether anything can recover"
        );

        drop(blocker);
    }

    /// The second half of slice 4's question: the divergence above is REACHABLE — is it
    /// RECOVERABLE, and by what?
    ///
    /// Runs the same real-contention injection, then releases the lock and asks `reindex`
    /// to reconcile. The answer decides whether `update`'s disk-first ordering is a
    /// recoverable hazard (the catalog catches up on the next scan, so the window is
    /// transient) or a durable one (the row stays wrong until someone notices), and slice
    /// 4's cost estimate turns on which.
    ///
    /// Deliberately asserts the OBSERVED outcome rather than the desired one. If reindex
    /// does not reconcile, this test records that as the finding — a red here on a future
    /// change means the recovery property moved, which is exactly what wants a guard.
    #[tokio::test]
    async fn whether_reindex_reconciles_a_catalog_left_behind_by_a_failed_update() {
        let tmp = TempDir::new().unwrap();
        let db = tmp.path().join("catalog.db");
        let ctx = TestToolContextBuilder::new(Catalog::open(&db).unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp.path().to_path_buf(),
            })
            .build();
        let id = mk_doc(&ctx).await;
        let sha_before = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .file_sha256;

        let blocker = rusqlite::Connection::open(&db).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
        let _ = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "REPLACED-THEN-RECONCILED"}}),
        )
        .await
        .expect_err("catalog write must fail under the held lock");
        // Release: reconciliation cannot be tested while the lock that broke it is held.
        drop(blocker);

        // Control — the divergence this test is about must actually exist before we ask
        // whether anything repairs it. Without this, a reindex that does nothing and a
        // divergence that never happened are the same green tick.
        let diverged = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(
            diverged.file_sha256, sha_before,
            "precondition: the catalog must be behind disk before reconciliation is tested"
        );

        let reindexed = crate::librarian::tools::reindex::call(&ctx, serde_json::json!({})).await;

        let after = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        let on_disk = crate::librarian::util::sha_of_bytes(
            std::fs::read_to_string(tmp.path().join("doc.md"))
                .unwrap()
                .as_bytes(),
        );

        // The observed answer, recorded either way. `reindex` re-walks and upserts rows
        // whose content hash no longer matches the stored one, so the expectation is that
        // it catches up; if it does not, the message below is the finding rather than a
        // failure of the test.
        assert_eq!(
            after.file_sha256,
            on_disk.clone(),
            "reindex did NOT reconcile the row with disk (reindex result: {:?}). That makes \
         update's disk-first ordering a DURABLE divergence, not a transient one, and \
         slice 4's recovery mechanics have to own it.",
            reindexed.as_ref().map(|v| v.to_string())
        );
        assert_ne!(
            after.file_sha256, sha_before,
            "the reconciled hash must differ from the pre-edit one, or the comparison above \
         passed because nothing ever changed"
        );
    }

    /// The third arm, and the one that decided slice 4's shape: the divergence is
    /// reachable and reindex repairs it — but is it **observable** in the meantime?
    ///
    /// Recovery that requires someone to run `reindex` is only as good as the reason they
    /// would run it. If nothing reports a row that has fallen behind its file, the window
    /// is not "until the next reindex" but "until someone reindexes for an unrelated
    /// reason", which is not a bound.
    ///
    /// When this test was written the answer was NO, and it was written to red on the day
    /// that changed. `doctor`'s `row_behind_file` closed it
    /// (`docs/issues/archive/2026-09-16-a-catalog-row-behind-its-file-is-repairable-but-invisible.md`),
    /// so the assertion is now positive and this is the reachability half of that check's
    /// coverage — the only test in the tree that reaches it through a REAL failed catalog
    /// write rather than a hand-seeded row. `doctor.rs`'s own unit tests cover the
    /// predicate; this covers the path that produces its input.
    ///
    /// **The control is still the point, and it is load-bearing in the other direction
    /// now.** It used to stop a dead doctor being read as a clean one. It now also fixes
    /// the ORDER: the deletion must happen after the divergence is observed, because
    /// `missing_file` and `row_behind_file` are mutually exclusive on one row — a file
    /// that is gone cannot be hashed, and `check_row_behind_file` abstains on it by
    /// design. That exclusivity is asserted below rather than assumed.
    #[tokio::test]
    async fn doctor_names_a_catalog_row_that_has_fallen_behind_its_file() {
        let tmp = TempDir::new().unwrap();
        let db = tmp.path().join("catalog.db");
        let ctx = TestToolContextBuilder::new(Catalog::open(&db).unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp.path().to_path_buf(),
            })
            .build();
        let id = mk_doc(&ctx).await;
        let sha_before = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .file_sha256;

        let blocker = rusqlite::Connection::open(&db).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
        let _ = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "DIVERGED-FROM-ITS-ROW"}}),
        )
        .await
        .expect_err("catalog write must fail under the held lock");
        drop(blocker);

        let doc_path = tmp.path().join("doc.md");
        assert!(
            std::fs::read_to_string(&doc_path)
                .unwrap()
                .contains("DIVERGED-FROM-ITS-ROW"),
            "precondition: the file must carry the edit"
        );
        assert_eq!(
            artifact::get(&ctx.catalog.lock(), &id)
                .unwrap()
                .unwrap()
                .file_sha256,
            sha_before,
            "precondition: the row must still carry the pre-edit hash"
        );

        let diverged_report = crate::librarian::tools::doctor::call(&ctx, serde_json::json!({}))
            .await
            .expect("doctor runs");

        // Assert on the check's NAME against THIS id, never on a substring of the whole
        // report: the id appears in that JSON for several unrelated reasons, so a
        // `contains` would be green on a report that never ran this check at all.
        let named: Vec<&serde_json::Value> = diverged_report["violations"]
            .as_array()
            .expect("violations is an array")
            .iter()
            .filter(|v| {
                v["check"] == "row_behind_file" && v["artifact_id"] == serde_json::json!(id)
            })
            .collect();
        assert_eq!(
            named.len(),
            1,
            "doctor must name the artifact whose file has moved ahead of its row, under \
             `row_behind_file`. This is the reachable-by-a-real-failure half of that \
             check's coverage. Report: {diverged_report}"
        );
        assert!(
            named[0]["detail"]
                .as_str()
                .unwrap_or_default()
                .contains("reindex"),
            "the finding must name the repair the caller is meant to run: {:#?}",
            named[0]
        );

        // CONTROL, run AFTER the observation above for the reason in the doc comment:
        // break the same fixture a way doctor demonstrably owns, and confirm it speaks.
        // Without this, a doctor naming every row for every reason would satisfy the
        // assertions above just as well.
        std::fs::remove_file(&doc_path).unwrap();
        let missing_report = crate::librarian::tools::doctor::call(&ctx, serde_json::json!({}))
            .await
            .expect("doctor runs");
        let by_check = |report: &serde_json::Value, check: &str| -> usize {
            report["violations"]
                .as_array()
                .expect("violations is an array")
                .iter()
                .filter(|v| v["check"] == check && v["artifact_id"] == serde_json::json!(id))
                .count()
        };
        assert_eq!(
            by_check(&missing_report, "missing_file"),
            1,
            "CONTROL FAILED — doctor did not report the deleted file under `missing_file`, \
             so the scan is not behaving as this test assumes. Report: {missing_report}"
        );
        assert_eq!(
            by_check(&missing_report, "row_behind_file"),
            0,
            "a row whose file is GONE belongs to `missing_file` alone — reporting it under \
             both would inflate the count on precisely the rows a reindex cannot help. \
             Report: {missing_report}"
        );
    }

    /// One artifact, created and ready to update. Returns its id.
    async fn mk_doc(ctx: &ToolContext) -> String {
        let v = crate::librarian::tools::create::call(
            ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc.md",
                "kind": "spec", "title": "Old", "body": "content"
            }),
        )
        .await
        .unwrap();
        v["id"].as_str().unwrap().to_string()
    }

    /// docs/issues/archive/2026-09-04-doc-update-stamps-the-content-hash-without-rebuilding-chunks.md
    ///
    /// The `doc(update)` STAMP entrance into the trap state `file_sha256 == disk &&
    /// embedded_sha256 != disk` — the entrance that parent bug's caveat said had NO guard.
    /// The sibling `index_repo_sync_embeds_content_stamped_by_a_run_that_did_not_embed_it`
    /// enters via a non-embedding RUN; this enters via the production `update` path, which
    /// writes `file_sha256` itself. Both produce the same state and the same escape releases
    /// both, but that was an argument and only one entrance was observed: an `update.rs`
    /// that ALSO stamped `embedded_sha256` would have restored the bug with the suite green,
    /// because content stamped as embedded is never queued again by any automatic caller.
    ///
    /// The precondition is asserted, not assumed: without it a refactor that stopped
    /// stamping `file_sha256` at all would pass this by never reaching the trap state. The
    /// assertion is about the SEQUENCE (update, then an ordinary run), not either step's
    /// outcome, so both force levers are false, exactly as `index_repo` calls it.
    #[tokio::test]
    async fn a_doc_update_leaves_its_new_content_embeddable_by_an_ordinary_run() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_doc(&ctx).await;

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "REWRITTEN-BY-THE-UPDATE"}}),
        )
        .await
        .unwrap();

        // Precondition: the row is stamped with what is on disk (the update did its job) and
        // that content has never been embedded — the trap state, reached by the STAMP.
        let on_disk = crate::librarian::util::sha_of_bytes(
            &std::fs::read(tmp.path().join("doc.md")).unwrap(),
        );
        {
            let cat = ctx.catalog.lock();
            let row = artifact::get(&cat, &id).unwrap().unwrap();
            assert_eq!(
                row.file_sha256, on_disk,
                "precondition: `update` stamps `file_sha256` with the new disk content"
            );
            assert_ne!(
                artifact::embedded_sha256(&cat, &id).unwrap().as_deref(),
                Some(on_disk.as_str()),
                "precondition: `update` must not claim content it never embedded"
            );
        }

        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();
        let (_report, queue) = {
            let cat = ctx.catalog.lock();
            crate::librarian::indexer::index_repo_sync(
                &cat,
                &rules,
                tmp.path(),
                &ignore,
                true,
                false,
                false,
            )
            .unwrap()
        };
        assert_eq!(
            queue.len(),
            1,
            "content stamped by `doc(update)` must be queued by an ordinary embedding run: \
             `file_sha256` means 'written to the catalog', never 'embedded'"
        );
    }

    /// `doc(update, id, status=...)` is the exact call `lift_top_level_param!` was
    /// written to repair — twice, after the same defect shipped twice. Until `patch`
    /// gained `#[serde(default)]` the repair was unreachable by the call shape that needs
    /// it: serde rejected the request for a missing `patch` before any lift could run.
    /// docs/issues/archive/2026-08-27-required-param-failures-neither-correct-nor-suggest.md
    #[tokio::test]
    async fn top_level_status_is_lifted_when_no_patch_is_supplied() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_doc(&ctx).await;

        let v = call(&ctx, serde_json::json!({"id": id, "status": "fixed"}))
            .await
            .expect("a liftable top-level param must not require an explicit patch");

        // Mutation control: removing `#[serde(default)]` from `Args::patch` fails here
        // with a bare `missing field \`patch\`` before any lift runs.
        assert_eq!(v["updated"], true);
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.status, "fixed", "the lift must actually write");

        // Repaired is not enough — an unreported repair teaches the caller nothing and
        // makes the next call identical.
        let corrections = v["corrections"]
            .as_array()
            .expect("the lift must be reported under `corrections`");
        assert!(
            corrections
                .iter()
                .any(|c| c.as_str().unwrap_or_default().contains("status")),
            "{corrections:?}"
        );
    }
    /// A JSON-RPC client that materialises absent optionals as explicit `null` sends
    /// `patch: null` for exactly the same intent as an absent `patch` key. Before this
    /// fix `!p.is_null()` let `null` straight through to `serde_json::from_value`, where
    /// `Args.patch`'s `#[serde(default)]` does NOT apply — that attribute only fires on a
    /// MISSING key, not a present-and-null one — so the call died on a bare `invalid
    /// type: null, expected struct UpdatePatch` before `lift_top_level_param!` ever ran,
    /// making `doc(update, id, patch=null, status="fixed")` unreachable by the repair
    /// machinery built specifically for a missing/empty patch.
    #[tokio::test]
    async fn patch_null_is_treated_as_absent_and_lifts_still_run() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_doc(&ctx).await;

        let v = call(
            &ctx,
            serde_json::json!({"id": id, "patch": null, "status": "fixed"}),
        )
        .await
        .expect("an explicit null patch must be normalised to absent, not rejected");

        // Mutation control: reverting the `patch.is_null()` normalisation makes this
        // fail with `invalid type: null, expected struct UpdatePatch`.
        assert_eq!(v["updated"], true);
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.status, "fixed", "the lift must actually write");
    }

    /// The guard's rejection path for a non-object, non-null patch — `sweep`'s
    /// `ill_typed("object")` probe exercises this indirectly, but it had no direct
    /// caller or observer of its own. `patch: []` is the array shape the guard's own
    /// message calls out explicitly ("a patch that is an array or scalar").
    #[tokio::test]
    async fn patch_array_is_rejected_with_a_clear_error() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_doc(&ctx).await;

        let err = call(&ctx, serde_json::json!({"id": id, "patch": []}))
            .await
            .expect_err("an array patch is not a valid RFC 7396 merge document")
            .to_string();

        assert!(err.contains("must be a JSON object"), "{err}");
        assert!(
            !err.contains("missing field"),
            "bare serde message leaked: {err}"
        );
    }

    /// `patch={}` returned `updated: true` while touching neither the file nor the event
    /// log (measured 2026-08-27) — a write whose report did not describe what happened.
    /// An absent `patch` now reaches the same place and must be refused the same way.
    #[tokio::test]
    async fn an_update_that_changes_nothing_is_refused() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_doc(&ctx).await;

        for args in [
            serde_json::json!({"id": id}),
            serde_json::json!({"id": id, "patch": {}}),
        ] {
            // Mutation control: dropping the guard makes both of these Ok(updated: true).
            let err = call(&ctx, args.clone())
                .await
                .expect_err("an update that changes nothing must not report success")
                .to_string();
            assert!(err.contains("nothing to change"), "{args}: {err}");
            // And it must name the action — the bare serde message named only the field.
            assert!(err.contains("update"), "{args}: {err}");
            assert!(
                !err.contains("missing field"),
                "bare serde message leaked: {err}"
            );
        }
    }

    /// The one legitimate empty patch: recording that a refresh cycle ran is a real
    /// effect even when the body did not move. Before this fix the call shape was
    /// rejected outright at deserialization.
    #[tokio::test]
    async fn commit_refresh_alone_is_a_legitimate_empty_patch() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_doc(&ctx).await;

        // Mutation control: dropping `&& !a.commit_refresh` from the guard refuses this.
        let v = call(&ctx, serde_json::json!({"id": id, "commit_refresh": true}))
            .await
            .expect("commit_refresh with no body change must be allowed");
        assert_eq!(v["updated"], true);
    }

    /// `rel_path` is owned by `move`, and the route to it already existed — it just could
    /// not be reached from the top-level spelling, which died on `missing field patch`.
    #[tokio::test]
    async fn top_level_rel_path_routes_to_move() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_doc(&ctx).await;

        let err = call(
            &ctx,
            serde_json::json!({"id": id, "rel_path": "docs/moved.md"}),
        )
        .await
        .expect_err("rel_path is not updatable")
        .to_string();

        // Mutation control: checking only `patch.rel_path` sends this to the generic
        // "nothing to change" guard, which names no remedy for the mistake actually made.
        assert!(err.contains("rel_path"), "{err}");
        assert!(err.contains("move"), "{err}");
        assert!(!err.contains("nothing to change"), "{err}");
    }

    #[tokio::test]
    async fn update_mints_a_slug_for_a_row_that_was_never_given_one() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let full = tmp.path().join("doc.md");
        std::fs::write(
            &full,
            "---\nid: aabbccdd11223344\nkind: spec\ntitle: Old\n---\ncontent\n",
        )
        .unwrap();
        let row = artifact::ArtifactRow {
            id: "aabbccdd11223344".into(),
            abs_path: full.clone(),
            kind: "spec".into(),
            status: "active".into(),
            title: Some("Old".into()),
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: 1.0,
        };
        artifact::upsert(&ctx.catalog.lock(), &row).unwrap();

        call(
            &ctx,
            serde_json::json!({"id": "aabbccdd11223344", "patch": {"title": "New"}}),
        )
        .await
        .unwrap();

        let slug: Option<String> = ctx
            .catalog
            .lock()
            .conn
            .query_row(
                "SELECT slug FROM artifact WHERE id='aabbccdd11223344'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            slug.as_deref(),
            Some("new"),
            "update() reaches the same upsert chokepoint as create() and must mint too"
        );
    }

    #[tokio::test]
    async fn update_rejects_rel_path_with_move_hint() {
        // F-010: passing rel_path in the update patch used to silently no-op
        // (returns updated:true while the file location was never changed).
        // Now: explicit rejection pointing at the `move` action.
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let err = call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {"rel_path": "new/path.md"}
            }),
        )
        .await
        .expect_err("update with patch.rel_path should error");

        let msg = err.to_string();
        assert!(
            msg.contains("rel_path"),
            "error must mention rel_path; got: {msg}"
        );
        assert!(
            msg.contains("move"),
            "error must point at the move action; got: {msg}"
        );
    }

    #[tokio::test]
    async fn update_status_archived_persisted() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc2.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "archived"}}),
        )
        .await
        .unwrap();

        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.status, "archived");
    }

    /// Regression: docs/issues/archive/2026-08-16-artifact-update-reserializes-frontmatter-on-a-field-patch.md
    /// (BL-36). A single-field patch used to re-emit the entire block from the
    /// parsed struct, so a hand-authored file came back requoted, reordered, with
    /// flow sequences exploded to block style, null keys dropped, and — worst —
    /// `created: {YYYY-MM-DD}` expanded into `created:\n  YYYY-MM-DD: null`,
    /// because a `{Placeholder}` is valid YAML for a flow mapping. Measured on a
    /// probe: one field patched, seven lines changed, six unrequested.
    ///
    /// Two things this test does deliberately. The fixture is **hostile to
    /// normalization** — asserting only that `status` changed is exactly what let
    /// BL-34's mechanism survive at this call site. And it drives the **real
    /// tool**, not `rewrite_frontmatter_normalizing` directly, because a unit test
    /// on a shared primitive cannot catch a caller that routes around it.
    #[tokio::test]
    async fn patching_one_scalar_field_leaves_every_other_frontmatter_byte_alone() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "hand.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        // Overwrite with YAML the librarian would never emit: a double-quoted
        // title, a flow sequence, a `{Placeholder}` flow mapping, an explicit
        // null, a nested map at four-space indent, and a key order the struct
        // does not produce.
        let hostile = format!(
            r#"---
id: {id}
kind: spec
status: draft
title: "Hand Authored"
tags: [alpha, beta]
created: {{YYYY-MM-DD}}
owner: marius
topic: null
nested:
    deep: value
---

# Body

text
"#
        );
        let path = tmp.path().join("hand.md");
        std::fs::write(&path, &hostile).unwrap();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "archived"}}),
        )
        .await
        .unwrap();

        let expected = hostile.replace("status: draft", "status: archived");
        let actual = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            actual, expected,
            "only the `status:` line may change — every other byte is the author's"
        );
    }

    /// The sibling of the test above, written because BL-36's own lesson is that
    /// a fix's prose excusing an unmeasured call site is a claim, not a decision.
    /// `patch.body` is the third frontmatter-touching branch in `call`; it rebuilds
    /// the document as `write(&fm, new_body)`, so the block is re-emitted even
    /// though the caller asked only for a new body.
    #[tokio::test]
    async fn overwriting_the_body_leaves_the_hand_authored_frontmatter_alone() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "hand2.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let hostile = format!(
            r#"---
id: {id}
kind: spec
status: draft
title: "Hand Authored"
tags: [alpha, beta]
created: {{YYYY-MM-DD}}
owner: marius
topic: null
nested:
    deep: value
---

# Body

text
"#
        );
        let path = tmp.path().join("hand2.md");
        std::fs::write(&path, &hostile).unwrap();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "# New\n\nreplaced prose\n"}}),
        )
        .await
        .unwrap();

        // Everything up to and including the closing delimiter is the author's.
        let fm_end = hostile[4..].find("\n---\n").map(|i| i + 4 + 5).unwrap();
        let fm_block = &hostile[..fm_end];
        let actual = std::fs::read_to_string(&path).unwrap();
        assert!(
            actual.starts_with(fm_block),
            "a body overwrite must not touch the frontmatter block\n  want prefix: {fm_block:?}\n  got:         {actual:?}"
        );
        assert!(
            actual.contains("replaced prose"),
            "the body should still have been replaced; got: {actual:?}"
        );
    }

    /// Regression: docs/issues/archive/2026-07-20-artifact-update-toplevel-status-param-silently-dropped.md
    /// The tool schema documents `create/update: set status` as a top-level
    /// param. `create` honored it; `update` dropped it via serde while still
    /// returning `updated: true` — a silent partial success.
    #[tokio::test]
    async fn update_lifts_top_level_status_into_the_patch() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc_tls.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let out = call(
            &ctx,
            serde_json::json!({"id": id, "status": "fixed", "patch": {"title": "T2"}}),
        )
        .await
        .unwrap();

        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.status, "fixed", "top-level status must reach the row");
        assert_eq!(row.title.as_deref(), Some("T2"), "patch must still apply");
        assert!(
            out["corrections"].is_array(),
            "the lift should be advertised via a corrections note: {out}"
        );
    }

    /// The frontmatter on disk must agree with the catalog row — the original
    /// bug was caught only because both read `draft`, and a fix that updated
    /// just the row would be a subtler version of the same defect.
    #[tokio::test]
    async fn update_top_level_status_reaches_the_frontmatter() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc_tlf.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "status": "fixed", "patch": {}}),
        )
        .await
        .unwrap();

        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        let on_disk = std::fs::read_to_string(&row.abs_path).unwrap();
        assert!(
            on_disk.contains("status: fixed"),
            "frontmatter must agree with the row: {on_disk}"
        );
    }

    /// **The round-trip must be a fixed point.** Read a body, write it back unchanged,
    /// and the file must be byte-identical — that is the property actually wanted, and
    /// the one no test named before this.
    ///
    /// It matters because round-tripping is the *sanctioned* way to make a targeted edit
    /// to a managed ledger whose section is too large for `body_edits`, so these writes
    /// are not rare. A body that grows one line per write is unexplained whitespace churn
    /// attributed to an author who did not write it.
    ///
    /// Asserting on the FILE, not on the returned body: the defect is in what reaches
    /// disk, and a response-level assertion would pass while the file drifted.
    #[tokio::test]
    async fn writing_back_an_unchanged_body_is_a_fixed_point() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "rt.md",
                "kind": "spec", "title": "T", "body": "# Heading\n\nsome text\n"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        let abs = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .abs_path;

        // One full round-trip: read the body back the way a caller does, write it back
        // unchanged, record the bytes. Then do it again.
        let mut snapshots = Vec::new();
        for _ in 0..2 {
            let got = crate::librarian::tools::get::call(
                &ctx,
                serde_json::json!({"id": id, "full": true}),
            )
            .await
            .unwrap();
            let body = got["body"].as_str().unwrap().to_string();
            call(&ctx, serde_json::json!({"id": id, "patch": {"body": body}}))
                .await
                .unwrap();
            snapshots.push(std::fs::read_to_string(&abs).unwrap());
        }

        assert_eq!(
            snapshots[0], snapshots[1],
            "round-tripping an unchanged body must not alter the file.\n\
             --- after write 1 ---\n{:?}\n--- after write 2 ---\n{:?}",
            snapshots[0], snapshots[1]
        );
        assert!(
            !snapshots[0].ends_with("\n\n"),
            "body must end with exactly one newline, got: {:?}",
            &snapshots[0][snapshots[0].len().saturating_sub(20)..]
        );
    }

    /// The head has the *same* unconditional wrap as the tail, and the bug filed against
    /// the tail described the head as "normalised" — it is not. A body arriving with the
    /// frontmatter-separating blank already present must not gain a second one.
    ///
    /// Pinned separately from the fixed-point test above because that one only exercises
    /// the shape `get` happens to return; this one states the head's contract directly, so
    /// a future change to `get`'s trimming cannot silently retire the coverage.
    #[tokio::test]
    async fn a_body_that_already_leads_with_a_blank_line_does_not_gain_a_second() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "head.md",
                "kind": "spec", "title": "T", "body": "x"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "\n# Heading\n\ntext\n"}}),
        )
        .await
        .unwrap();

        let abs = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .abs_path;
        let on_disk = std::fs::read_to_string(&abs).unwrap();
        assert!(
            !on_disk.contains("---\n\n\n"),
            "exactly one blank line separates frontmatter from the body; got:\n{on_disk}"
        );
    }

    /// Two readings that agree is not ambiguity — repair silently, no note.
    #[tokio::test]
    async fn update_top_level_status_agreeing_with_patch_is_not_flagged() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc_agree.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let out = call(
            &ctx,
            serde_json::json!({
                "id": id, "status": "fixed", "patch": {"status": "fixed"}
            }),
        )
        .await
        .unwrap();

        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.status, "fixed");
        assert!(out.get("corrections").is_none());
    }

    /// Two readings that conflict IS ambiguity — refuse rather than guess,
    /// per the Repair-and-Continue convention. A wrong guess on a write is
    /// unrecoverable.
    #[tokio::test]
    async fn update_conflicting_status_sources_are_refused() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc_conflict.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let err = call(
            &ctx,
            serde_json::json!({
                "id": id, "status": "fixed", "patch": {"status": "archived"}
            }),
        )
        .await
        .unwrap_err();

        assert!(err
            .downcast_ref::<super::super::LibrarianRecoverableError>()
            .is_some());
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_ne!(row.status, "fixed", "a refused call must not write");
        assert_ne!(row.status, "archived", "a refused call must not write");
    }

    /// Every top-level param the artifact schema advertises for `update` must reach
    /// the file. `status` alone was fixed on 2026-07-20; the other five kept
    /// returning `updated: true` while writing nothing until 2026-08-14.
    ///
    /// Table-driven on purpose. The defect is per-param, and a fix that lifts one
    /// while forgetting the rest is precisely what happened the first time — a test
    /// covering a single param would have passed through the entire second bug.
    #[tokio::test]
    async fn update_lifts_every_advertised_top_level_param() {
        // (param, top-level value, distinctive substring that must appear in the
        // written frontmatter). Values are unique, so their presence cannot be
        // explained by anything already in the file.
        let cases: Vec<(&str, serde_json::Value, &str)> = vec![
            ("status", serde_json::json!("probestatus"), "probestatus"),
            ("title", serde_json::json!("probetitle"), "probetitle"),
            ("owners", serde_json::json!(["probeowner"]), "probeowner"),
            ("tags", serde_json::json!(["probetag"]), "probetag"),
            ("topic", serde_json::json!("probetopic"), "probetopic"),
            ("time_scope", serde_json::json!("probescope"), "probescope"),
            (
                "extra",
                serde_json::json!({"probe_key": "probeextra"}),
                "probeextra",
            ),
        ];

        for (param, value, needle) in cases {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            let rel = format!("doc_{param}.md");
            let v = crate::librarian::tools::create::call(
                &ctx,
                serde_json::json!({
                    "repo": "r", "rel_path": rel,
                    "kind": "spec", "title": "T", "body": "body text"
                }),
            )
            .await
            .unwrap();
            let id = v["id"].as_str().unwrap().to_string();

            // `patch` is deliberately non-empty and unrelated, so the call has real
            // work either way. That reproduces the shape of the bug, where a
            // succeeding patch masked the dropped top-level param.
            let out = call(
                &ctx,
                serde_json::json!({ "id": id, param: value, "patch": {"body": "body text v2"} }),
            )
            .await
            .unwrap_or_else(|e| panic!("update with top-level `{param}` failed: {e}"));

            let content = std::fs::read_to_string(tmp.path().join(&rel)).unwrap();
            assert!(
                content.contains(needle),
                "top-level `{param}` was accepted (`updated: true`) but never reached \
                 the frontmatter — the silent-drop bug. File:\n{content}"
            );
            assert!(
                out["corrections"].is_array(),
                "the lift of `{param}` must be advertised via a corrections note: {out}"
            );
        }
    }

    /// The conflict arm must hold for non-`status` params too — a wrong guess on a
    /// write is unrecoverable regardless of which field carries it.
    #[tokio::test]
    async fn update_conflicting_non_status_sources_are_refused() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc_tag_conflict.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let err = call(
            &ctx,
            serde_json::json!({
                "id": id, "tags": ["fromtop"], "patch": {"tags": ["frompatch"]}
            }),
        )
        .await
        .unwrap_err();

        assert!(err
            .downcast_ref::<super::super::LibrarianRecoverableError>()
            .is_some());
        let content = std::fs::read_to_string(tmp.path().join("doc_tag_conflict.md")).unwrap();
        assert!(
            !content.contains("fromtop") && !content.contains("frompatch"),
            "a refused call must not write either reading. File:\n{content}"
        );
    }

    /// Agreement is not ambiguity — repair silently with no note, matching the
    /// `status` arm.
    #[tokio::test]
    async fn update_agreeing_non_status_sources_are_not_flagged() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc_tag_agree.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let out = call(
            &ctx,
            serde_json::json!({
                "id": id, "tags": ["sametag"], "patch": {"tags": ["sametag"]}
            }),
        )
        .await
        .unwrap();

        assert!(out.get("corrections").is_none(), "got: {out}");
        let content = std::fs::read_to_string(tmp.path().join("doc_tag_agree.md")).unwrap();
        assert!(
            content.contains("sametag"),
            "the agreed value must still be written"
        );
    }

    #[tokio::test]
    async fn update_time_scope_persists_to_row_and_frontmatter() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "scoped.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"time_scope": "2026-Q3"}}),
        )
        .await
        .unwrap();

        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.time_scope.as_deref(), Some("2026-Q3"));

        let on_disk = std::fs::read_to_string(&row.abs_path).unwrap();
        let (fm, _) = crate::librarian::frontmatter::parse(&on_disk).unwrap();
        assert_eq!(fm.unwrap().time_scope.as_deref(), Some("2026-Q3"));
    }

    #[tokio::test]
    async fn update_extra_merges_preserves_and_deletes() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "custom.md",
                "kind": "spec", "title": "T", "body": "b",
                "extra": {"origin_session_id": "abc", "branch": "x"}
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        let abs = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .abs_path;

        let read_extra = |path: &std::path::Path| {
            let s = std::fs::read_to_string(path).unwrap();
            crate::librarian::frontmatter::parse(&s)
                .unwrap()
                .0
                .unwrap()
                .extra
        };

        // 1. Round-trip safety: changing an UNRELATED field must NOT wipe extra.
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "active"}}),
        )
        .await
        .unwrap();
        let after_status = read_extra(&abs);
        assert_eq!(
            after_status.get("origin_session_id"),
            Some(&serde_json::json!("abc"))
        );
        assert_eq!(after_status.get("branch"), Some(&serde_json::json!("x")));

        // 2. Merge: upsert a new key + overwrite one + delete one via null.
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"extra": {
                "branch": "y",
                "pr": 42,
                "origin_session_id": null
            }}}),
        )
        .await
        .unwrap();
        let after_merge = read_extra(&abs);
        assert_eq!(
            after_merge.get("branch"),
            Some(&serde_json::json!("y")),
            "overwritten"
        );
        assert_eq!(after_merge.get("pr"), Some(&serde_json::json!(42)), "added");
        assert!(
            !after_merge.contains_key("origin_session_id"),
            "null deletes the key"
        );
    }

    #[tokio::test]
    async fn update_rejects_an_extra_key_that_names_a_frontmatter_field() {
        // The create path is not the only way in: an update carrying the same
        // colliding key would corrupt an artifact that was created correctly.
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "custom.md",
                "kind": "spec", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        let abs = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .abs_path;
        let before = std::fs::read_to_string(&abs).unwrap();

        let err = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"extra": {"status": "done"}}}),
        )
        .await
        .expect_err("a reserved key in `extra` must be refused");
        let msg = err.to_string();
        assert!(msg.contains("status"), "must name the clash: {msg}");

        // Refused before any write: a partially-applied patch that leaves the file
        // unparseable is the exact failure this guards against.
        assert_eq!(
            std::fs::read_to_string(&abs).unwrap(),
            before,
            "the file must be untouched"
        );

        // And a null value is refused too — it would be a no-op delete (parse routes
        // reserved keys to typed fields, so `extra` never holds one), and answering
        // a mistaken repair with an error that names the right parameter beats
        // answering it with silence.
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"extra": {"kind": null}}}),
        )
        .await
        .expect_err("a reserved key is refused whatever its value");
    }

    /// `doc(update)` refuses a patch that makes an existing artifact claim a prefix another
    /// ledger owns — the second guarded SITE of `refuse_taken_prefixes`, with its own test
    /// because a mutation at `create` says nothing about this call. The owner re-sending its
    /// own declaration alongside an unrelated key must still pass: `extra` is re-sent whole
    /// by callers, and a guard that refused its own owner would block every ledger edit.
    #[tokio::test]
    async fn update_refuses_claiming_a_prefix_another_ledger_owns() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let make = |rel: &str, extra: serde_json::Value| {
            serde_json::json!({
                "repo": "r", "rel_path": rel, "kind": "tracker", "title": "T", "body": "b",
                "extra": extra
            })
        };
        let owner = crate::librarian::tools::create::call(
            &ctx,
            make("owner.md", serde_json::json!({"entry_prefix": "QX"})),
        )
        .await
        .unwrap();
        let other =
            crate::librarian::tools::create::call(&ctx, make("other.md", serde_json::json!({})))
                .await
                .unwrap();
        let other_id = other["id"].as_str().unwrap().to_string();
        let other_abs = artifact::get(&ctx.catalog.lock(), &other_id)
            .unwrap()
            .unwrap()
            .abs_path;
        let before = std::fs::read_to_string(&other_abs).unwrap();

        let err = call(
            &ctx,
            serde_json::json!({"id": other_id, "patch": {"extra": {"entry_prefix": "QX"}}}),
        )
        .await
        .expect_err("claiming a taken prefix through update must be refused");
        assert!(
            err.to_string().contains("owner.md"),
            "must name the owner: {err}"
        );
        assert_eq!(
            std::fs::read_to_string(&other_abs).unwrap(),
            before,
            "refused before any write"
        );

        call(
            &ctx,
            serde_json::json!({"id": owner["id"], "patch": {"extra": {
                "entry_prefix": "QX", "note": "unrelated"
            }}}),
        )
        .await
        .expect("the owner re-declaring its own prefix must pass");
    }

    /// `doc(update)` refuses a patch declaring a prefix the token grammar cannot express —
    /// its own SITE, since a mutation at `create` says nothing about this call. Free prefix,
    /// so the ownership refusal cannot be what fires.
    #[tokio::test]
    async fn update_refuses_declaring_a_prefix_that_cannot_be_cited() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".git")).unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let made = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "l.md", "kind": "tracker", "title": "T", "body": "b"
            }),
        )
        .await
        .unwrap();
        let id = made["id"].as_str().unwrap().to_string();
        let abs = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .abs_path;
        let before = std::fs::read_to_string(&abs).unwrap();

        let err = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"extra": {"entry_prefix": "DCTX"}}}),
        )
        .await
        .expect_err("an uncitable prefix must be refused at update");
        assert!(err.to_string().contains("cannot be cited"), "got: {err}");
        assert_eq!(
            std::fs::read_to_string(&abs).unwrap(),
            before,
            "refused before any write"
        );
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"extra": {"entry_prefix": "DCX"}}}),
        )
        .await
        .expect("a free three-letter prefix must be accepted");
    }

    /// The second guarded SITE, and it gets its own test for the reason CLAUDE.md
    /// § *Testing Discipline* gives: a mutation answers a question about one line, so
    /// `create`'s kill says nothing about this call. Measured before the guard existed
    /// — `update` reproduced the doubled block identically, four `---` lines, with
    /// `status: scratch` inert below a catalog block reading `draft`.
    ///
    /// Load-bearing fixture detail: the replacement body is deliberately LONGER than the
    /// original. A shorter one would trip the 50% shrink guard first and the call would
    /// fail for an unrelated reason, leaving this test green while proving nothing about
    /// frontmatter — the assertion below would still see an `expect_err`.
    #[tokio::test]
    async fn update_refuses_a_full_body_replacement_that_opens_a_frontmatter_block() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "custom.md",
                "kind": "spec", "title": "T", "body": "original body text, short"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        let abs = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .abs_path;
        let before = std::fs::read_to_string(&abs).unwrap();

        let err = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body":
                "---\nstatus: scratch\n---\n\n# Heading\n\nA replacement body that is \
                 comfortably longer than the original, so the shrink guard cannot be \
                 what refuses this call.\n"}}),
        )
        .await
        .expect_err("a full-body replacement opening its own frontmatter must be refused");

        let msg = err.to_string();
        assert!(
            msg.contains("frontmatter block"),
            "the error must name what it found, not merely refuse: {msg}"
        );
        assert!(
            !msg.contains("shrink"),
            "must be refused BY THIS GUARD, not incidentally by the shrink guard: {msg}"
        );
        assert_eq!(
            std::fs::read_to_string(&abs).unwrap(),
            before,
            "the file must be untouched"
        );
    }

    /// `body_edits` splices into an EXISTING document at a heading, so a fragment
    /// opening with `---` is a horizontal rule mid-body, never a second block at
    /// position 0. Guarding it would refuse legitimate content, so the guard
    /// deliberately does not — and this pins that exemption, which is otherwise
    /// indistinguishable from having forgotten the site.
    ///
    /// Mutation caught: extending the guard to `body_edits` content.
    #[tokio::test]
    async fn body_edits_may_splice_content_that_begins_with_dashes() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "custom.md",
                "kind": "spec", "title": "T", "body": "# Section\n\nbody text here\n"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body_edits": [{
                "heading": "# Section", "action": "insert_after",
                "content": "---\n\nA horizontal rule, spliced mid-document.\n"
            }]}}),
        )
        .await
        .expect("a body_edits splice beginning with `---` is legitimate content");
    }

    #[tokio::test]
    async fn missing_id_errors() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let err = call(
            &ctx,
            serde_json::json!({"id": "ffffffffffffffff", "patch": {"title": "X"}}),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("unknown id"));
    }

    #[tokio::test]
    async fn updating_a_file_that_lost_its_frontmatter_restores_the_catalog_identity() {
        // The shape a failed `create` used to leave: a catalog row and a zero-byte
        // file. A write that re-serialized a default frontmatter put an empty block
        // there while the row kept the id and kind (BUG 2026-10-29).
        for patch in [
            serde_json::json!({"body": "restored body"}),
            serde_json::json!({"status": "active"}),
        ] {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            let v = crate::librarian::tools::create::call(
                &ctx,
                serde_json::json!({
                    "repo": "r", "rel_path": "lost.md",
                    "kind": "spec", "title": "Lost", "body": "old body"
                }),
            )
            .await
            .unwrap();
            let id = v["id"].as_str().unwrap().to_string();
            let path = tmp.path().join("lost.md");
            std::fs::write(&path, "").unwrap();

            call(&ctx, serde_json::json!({"id": id, "patch": patch}))
                .await
                .unwrap();

            let content = std::fs::read_to_string(&path).unwrap();
            let (fm, _) = crate::librarian::frontmatter::parse(&content).unwrap();
            let fm = fm.unwrap_or_else(|| panic!("no frontmatter for {patch}:\n{content}"));
            assert_eq!(fm.id.as_deref(), Some(id.as_str()), "{patch}:\n{content}");
            assert_eq!(fm.kind.as_deref(), Some("spec"), "{patch}:\n{content}");
        }
    }

    #[tokio::test]
    async fn body_patch_preserves_frontmatter() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc3.md",
                "kind": "spec", "title": "Keep", "body": "old body"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "brand new"}}),
        )
        .await
        .unwrap();

        let content = std::fs::read_to_string(tmp.path().join("doc3.md")).unwrap();
        assert!(content.starts_with("---\n"), "frontmatter must be present");
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(
            row.title.as_deref(),
            Some("Keep"),
            "title should be unchanged"
        );
    }

    /// A document with no frontmatter block is its body: a body patch that sets no field must not
    /// invent a block (`id`, `kind: unknown`) around it. `replace_body` returns `None` for such a
    /// file, and the fallback `write(&fm, …)` used to emit one.
    // mutation: fall back to `write` for every document without a block; drop the field check so
    // a patch that sets a field also leaves the file bare.
    #[tokio::test]
    async fn a_body_patch_on_a_file_without_frontmatter_adds_no_frontmatter() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "bare.md",
                "kind": "spec", "title": "Bare", "body": "old body"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        // The file as a person left it: a heading and text, no frontmatter.
        std::fs::write(&row.abs_path, "# Plain\n\nsee old path\n").unwrap();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "# Plain\n\nsee new path"}}),
        )
        .await
        .unwrap();

        let on_disk = std::fs::read_to_string(&row.abs_path).unwrap();
        assert_eq!(on_disk, "# Plain\n\nsee new path\n");
    }

    #[tokio::test]
    async fn a_body_patch_that_sets_a_field_on_a_file_without_frontmatter_writes_the_block() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "bare2.md",
                "kind": "spec", "title": "Bare", "body": "old body"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        std::fs::write(&row.abs_path, "# Plain\n\ntext\n").unwrap();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "# Plain\n\nnew", "title": "Named"}}),
        )
        .await
        .unwrap();

        let on_disk = std::fs::read_to_string(&row.abs_path).unwrap();
        assert!(
            on_disk.starts_with("---\n"),
            "the field needs a block: {on_disk}"
        );
        assert!(on_disk.contains("title: Named"), "{on_disk}");
    }

    #[tokio::test]
    async fn update_with_commit_refresh_increments_refresh_count() {
        use crate::librarian::catalog::augmentation;
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        // Create artifact via ArtifactCreate so the file exists on disk
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "tracker.md",
                "kind": "tracker", "title": "T", "body": "body"
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        // Seed augmentation row
        {
            let ts = "2026-01-01T00:00:00.000Z".to_string();
            let cat = ctx.catalog.lock();
            augmentation::upsert(
                &cat,
                &augmentation::AugmentationRow {
                    artifact_id: id.clone(),
                    prompt: "p".into(),
                    params: "{}".into(),
                    last_refreshed_at: None,
                    refresh_count: 0,
                    created_at: ts.clone(),
                    updated_at: ts,
                    render_template: None,
                    params_schema: None,
                    append_mode: false,
                    history_cap: None,
                    entry_collection: None,
                    refreshed_at_commit: None,
                },
            )
            .unwrap();
        }

        // Update body + commit refresh in one call
        let result = call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {"body": "new body"},
                "commit_refresh": true
            }),
        )
        .await
        .unwrap();

        assert_eq!(result["id"].as_str().unwrap(), id);
        assert_eq!(result["updated"], true);
        assert_eq!(result["committed"], true);

        let cat = ctx.catalog.lock();
        let aug = augmentation::get(&cat, &id).unwrap().unwrap();
        assert_eq!(aug.refresh_count, 1);
        assert!(aug.last_refreshed_at.is_some());
    }

    #[test]
    fn trim_history_keeps_all_when_under_cap() {
        let body = "## 2026-01-03\n\nnewest\n\n## 2026-01-02\n\nmiddle\n";
        assert_eq!(trim_history(body, 5), body);
    }

    #[test]
    fn trim_history_drops_oldest_entries() {
        let body =
            "## 2026-01-03\n\nnewest\n\n## 2026-01-02\n\nmiddle\n\n## 2026-01-01\n\noldest\n";
        let result = trim_history(body, 2);
        assert!(result.contains("newest"), "newest missing");
        assert!(result.contains("middle"), "middle missing");
        assert!(!result.contains("oldest"), "oldest should be dropped");
    }

    #[test]
    fn trim_history_preserves_intro_prose() {
        let body = "Intro paragraph.\n\n## 2026-01-02\n\nnew\n\n## 2026-01-01\n\nold\n";
        let result = trim_history(body, 1);
        assert!(result.contains("Intro paragraph"), "intro prose missing");
        assert!(result.contains("new"), "new section missing");
        assert!(!result.contains("old"), "old section should be dropped");
    }

    #[test]
    fn trim_history_no_dated_sections_unchanged() {
        let body = "Just prose, no dated headers.\n";
        assert_eq!(trim_history(body, 2), body);
    }
    #[test]
    fn catalog_lock_contention_names_the_file_and_forbids_a_blind_retry() {
        let path = std::path::PathBuf::from("/tmp/whatever/artifact.md");
        let sqlite_busy = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("database is locked".to_string()),
        );
        let err = file_written_but_catalog_failed(anyhow::Error::new(sqlite_busy), &path);
        let rec = err
            .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("must be the librarian RecoverableError, so this routes isError:false");
        assert!(
            rec.message
                .contains("wrote the file but the catalog record failed"),
            "message must say BOTH halves happened, not just that something failed: {}",
            rec.message
        );
        let hint = rec.hint.as_deref().unwrap_or("");
        assert!(
            hint.contains(&path.display().to_string()),
            "hint must name the file that was already written: {hint}"
        );
        assert!(
            hint.contains("do NOT retry") || hint.contains("Do NOT retry"),
            "hint must forbid the blind retry that duplicates content: {hint}"
        );
        assert!(
            hint.contains("usually transient"),
            "a lock-contention cause must be named as such via wording that cannot leak \
                 from the underlying error's own message, not folded into the generic case: {hint}"
        );
    }

    #[test]
    fn catalog_write_failure_for_a_non_lock_cause_still_forbids_a_blind_retry() {
        // The wrapping and the "do not retry blind" guidance apply regardless of WHY
        // the catalog write failed -- only the WORDING should differ by cause. A
        // constraint violation or a corrupt row must not be silently folded into the
        // "transient, safe to retry" framing the lock case gets.
        let path = std::path::PathBuf::from("/tmp/whatever/artifact.md");
        let other = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT),
            Some("UNIQUE constraint failed".to_string()),
        );
        let err = file_written_but_catalog_failed(anyhow::Error::new(other), &path);
        let rec = err
            .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .unwrap();
        let hint = rec.hint.as_deref().unwrap_or("");
        assert!(
            hint.contains(&path.display().to_string()),
            "hint must name the file even for a non-lock cause: {hint}"
        );
        assert!(
            hint.contains("do NOT retry") || hint.contains("Do NOT retry"),
            "the retry warning must not be conditional on the cause being a lock: {hint}"
        );
        assert!(
            !hint.contains("busy timeout") && !hint.contains("usually transient"),
            "a non-lock cause must not borrow the lock-specific transient framing: {hint}"
        );
    }

    #[test]
    fn body_edits_replace_without_content_points_at_edit_action() {
        // Regression (2026-06-09): old_string/new_string with action="replace"
        // is the intuitive-but-wrong guess for a scoped text swap. It used to
        // fail with a bare "content is required" and no recovery path; the
        // error must now name action='edit' so the caller recovers in one step.
        let edits = vec![serde_json::json!({
            "heading": "## Foo",
            "action": "replace",
            "old_string": "x",
            "new_string": "y",
        })];
        let msg = apply_body_edits("## Foo", &edits, &mut Vec::new())
            .unwrap_err()
            .to_string();
        assert!(
            msg.contains("action='edit'"),
            "replace-without-content error must name action='edit'; got: {msg}"
        );
    }

    /// Site 1 of 3. The same `if action == "edit" { ... } else { plan_section_edit(..) }` dispatch
    /// exists in `edit_file`'s single-edit mode and in `plan_batch`, and each needs its own kill
    /// — § *Testing Discipline*, "mutate once per guarded SITE". Deleting the
    /// `require_dispatchable_action` call from any one of the three leaves the other two green,
    /// which is exactly how the filed bug came to name only the site its reporter stood on
    /// (`bug-fix-session-log:F-117`).
    #[test]
    fn body_edits_invalid_action_names_the_edit_action_it_dispatches() {
        let body = "# Doc\n\n## A\nalpha body\n";
        let edits = vec![serde_json::json!({
            "heading": "## A",
            "action": "probe_invalid",
            "content": "x",
        })];
        let msg = apply_body_edits(body, &edits, &mut Vec::new())
            .expect_err("an action no branch dispatches must be refused")
            .to_string();

        // Written out, NOT re-derived from SECTION_EDIT_ACTIONS. A test that reads the same
        // const the message is built from asserts the const against itself: delete `edit` from
        // the const and both sides move together, leaving this green while the defect returns.
        assert!(
            msg.contains("expected one of: replace, insert_before, insert_after, remove, edit"),
            "the invalid-action error must name every action this dispatcher handles — `edit` \
         above all, since it is the only one that can change text inside a librarian-guarded \
         ledger without re-emitting whole sections; got: {msg}"
        );
        assert!(
            msg.contains("body_edits[0]"),
            "must locate the entry with THIS path's prefix, not edit_file's `edits[0]`; got: {msg}"
        );
    }

    /// Positive control for the test above, per member rather than in aggregate: every action the
    /// invalid-action message advertises must actually reach a branch. Without this the const
    /// could gain a member no dispatcher implements — or the new validator could refuse a valid
    /// one — and the invalid-action assertion would still pass, since it only reads the message.
    #[test]
    fn every_advertised_body_edit_action_actually_dispatches() {
        let body = "# Doc\n\n## A\nalpha body\n";
        for (action, extra) in [
            ("replace", serde_json::json!({"content": "new"})),
            (
                "insert_before",
                serde_json::json!({"content": "## New\n\nnew"}),
            ),
            ("insert_after", serde_json::json!({"content": "new"})),
            ("remove", serde_json::json!({})),
            (
                "edit",
                serde_json::json!({"old_string": "alpha", "new_string": "beta"}),
            ),
        ] {
            let mut entry = serde_json::json!({"heading": "## A", "action": action});
            for (k, v) in extra.as_object().unwrap() {
                entry[k] = v.clone();
            }
            let out = apply_body_edits(body, std::slice::from_ref(&entry), &mut Vec::new());
            assert!(
                out.is_ok(),
                "action {action:?} is advertised by the invalid-action error but did not \
             dispatch: {:?}",
                out.unwrap_err()
            );
        }
    }

    /// `apply_body_edits` is a THIRD independent read site for `new_string` —
    /// separate from `edit_markdown`'s (now `edit_file`'s heading-addressed grammar)
    /// single-edit and `plan_batch` paths, not a
    /// wrapper around either. It carried the same `unwrap_or("")` default, so
    /// `doc(update, patch={body_edits: [...]})` could delete a tracker or bug
    /// section and report success. Trackers are the artifacts least likely to have
    /// their content asserted by any test, which makes this the worst of the three
    /// places to lose text silently.
    ///
    /// See `docs/issues/archive/2026-08-17-edit-markdown-edit-action-deletes-when-new-string-is-omitted.md`.
    #[test]
    fn body_edits_edit_action_with_content_is_refused_and_changes_nothing() {
        let body = "## Foo\n\nkeep this sentence\n";
        let edits = vec![serde_json::json!({
            "heading": "## Foo",
            "action": "edit",
            "old_string": "keep this sentence",
            "content": "replaced sentence",
        })];
        let msg = apply_body_edits(body, &edits, &mut Vec::new())
            .expect_err("body_edits edit without new_string must be refused")
            .to_string();
        assert!(
            msg.contains("new_string is required"),
            "must refuse rather than silently delete; got: {msg}"
        );
        assert!(
            msg.contains("body_edits[0]"),
            "the error must locate the entry using THIS path's prefix, not \
             edit_file's heading-addressed `edits[0]`; got: {msg}"
        );
    }

    /// Deliberate deletion through `body_edits` stays reachable.
    #[test]
    fn body_edits_edit_action_with_explicit_empty_new_string_still_deletes() {
        let body = "## Foo\n\ndrop this. keep this.\n";
        let edits = vec![serde_json::json!({
            "heading": "## Foo",
            "action": "edit",
            "old_string": "drop this. ",
            "new_string": "",
        })];
        let out = apply_body_edits(body, &edits, &mut Vec::new())
            .expect("explicit empty replacement must apply");
        assert!(
            !out.contains("drop this"),
            "deletion should have applied: {out}"
        );
        assert!(
            out.contains("keep this."),
            "only the match should go: {out}"
        );
    }

    /// An opted-in `include_subsections` replace proceeds, but the headings
    /// it destroyed come back in `consumed`. Before this, the ONE guard built
    /// to notice "replace is about to wipe a nested heading" was skipped by
    /// the very flag that permits the wiping, and the whole-file shrink guard
    /// cannot compensate: a net-larger write passes it by construction.
    /// See `docs/issues/archive/2026-08-06-body-edits-section-replace-silent-data-loss.md`.
    #[test]
    fn body_edits_include_subsections_reports_what_it_destroyed() {
        let body = "## Wins\n\n### W-1 — first win\n\nBody of W-1.\n\n### W-2 — second win\n\nBody of W-2.\n";
        let edits = vec![serde_json::json!({
            "heading": "## Wins",
            "action": "replace",
            "content": "## Wins\n\n### W-3 — a brand new win with plenty of text to grow the file\n\nLots of replacement prose here so the whole-file byte count rises.\n",
            "include_subsections": true,
        })];
        let mut consumed = Vec::new();
        let out = apply_body_edits(body, &edits, &mut consumed).unwrap();

        assert!(
            out.contains("W-3"),
            "the opted-in replace must still apply: {out}"
        );
        assert!(
            !out.contains("W-1"),
            "replace consumes children — this test exists because it does: {out}"
        );
        assert_eq!(
            consumed.len(),
            2,
            "both destroyed subsections must be reported, got {consumed:?}"
        );
        assert!(
            consumed.iter().any(|h| h.contains("W-1"))
                && consumed.iter().any(|h| h.contains("W-2")),
            "consumed must name the lost headings, got {consumed:?}"
        );
        assert!(
            out.len() > body.len(),
            "precondition: the write must be net-LARGER, so the whole-file \
                 shrink guard would never have fired ({} -> {})",
            body.len(),
            out.len()
        );
    }

    /// A librarian-managed artifact's ONLY edit surface is `body_edits`, and it shares the
    /// one heading resolver with `edit_file`'s markdown grammar -- so before `occurrence`
    /// existed, two byte-identical headings made both sections permanently uneditable through
    /// every available path. `edit_file` refuses managed files on every path — both its
    /// markdown and raw routes — and the error's own hint named parameters that do not exist.
    /// See `docs/issues/archive/2026-08-27-identical-headings-make-a-section-permanently-unaddressable.md`.
    #[test]
    fn body_edits_occurrence_reaches_the_second_of_two_identical_headings() {
        let body = "## Fix\n\nthe plan\n\n## Middle\n\nm\n\n## Fix\n\nthe plan\n";
        let edits = vec![serde_json::json!({
            "heading": "## Fix",
            "action": "edit",
            "occurrence": 2,
            "old_string": "the plan",
            "new_string": "the shipped record",
        })];
        let out = apply_body_edits(body, &edits, &mut Vec::new())
            .expect("occurrence must disambiguate identical headings");

        // Mutation control: ignoring `occurrence` on this path -- or selecting indices[0]
        // in the resolver -- rewrites the FIRST section instead, which is precisely the
        // silent wrong-section edit the loud ambiguity error exists to prevent.
        let first_section = out.split("## Middle").next().unwrap();
        assert!(
            first_section.contains("the plan"),
            "first '## Fix' must be untouched: {out}"
        );
        assert!(
            out.ends_with("the shipped record\n"),
            "second '## Fix' must carry the edit: {out}"
        );
    }

    /// Without a selector the ambiguity error still fires on the managed path. Silently
    /// picking one is strictly worse than refusing: it edits the plan while the caller
    /// believes they edited the shipped record.
    #[test]
    fn body_edits_without_occurrence_still_refuses_identical_headings() {
        let body = "## Fix\n\nthe plan\n\n## Fix\n\nthe plan\n";
        let edits = vec![serde_json::json!({
            "heading": "## Fix",
            "action": "edit",
            "old_string": "the plan",
            "new_string": "x",
        })];
        let msg = apply_body_edits(body, &edits, &mut Vec::new())
            .expect_err("ambiguous heading must be refused, not guessed")
            .to_string();
        assert!(msg.contains("found 2 times"), "{msg}");
    }

    /// The refusal is unchanged when the caller has NOT opted in — moving the
    /// victim computation out of the `!include_subsections` branch must not
    /// turn the BUG-043 guard into a no-op.
    #[test]
    fn body_edits_replace_still_refuses_without_include_subsections() {
        let body = "## Wins\n\n### W-1 — first win\n\nBody of W-1.\n";
        let edits = vec![serde_json::json!({
            "heading": "## Wins",
            "action": "replace",
            "content": "## Wins\n\nreplacement\n",
        })];
        let mut consumed = Vec::new();
        let err = apply_body_edits(body, &edits, &mut consumed)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("W-1") && err.contains("include_subsections"),
            "refusal must name the victim and the opt-in flag; got: {err}"
        );
        assert!(
            consumed.is_empty(),
            "a refused edit destroyed nothing, so it must report nothing: {consumed:?}"
        );
    }

    /// A replace on a leaf section (no children) reports nothing — the list
    /// must mean "content was destroyed", not "a replace happened".
    #[test]
    fn body_edits_leaf_replace_reports_nothing_consumed() {
        let body = "## Alpha\n\nalpha text\n\n## Beta\n\nbeta text\n";
        let edits = vec![serde_json::json!({
            "heading": "## Alpha",
            "action": "replace",
            "content": "## Alpha\n\nnew alpha text\n",
            "include_subsections": true,
        })];
        let mut consumed = Vec::new();
        let out = apply_body_edits(body, &edits, &mut consumed).unwrap();
        assert!(out.contains("new alpha text"));
        assert!(out.contains("beta text"), "sibling must survive: {out}");
        assert!(consumed.is_empty(), "no children to consume: {consumed:?}");
    }

    async fn seed_with_augment(
        ctx: &ToolContext,
        rel_path: &str,
        append_mode: bool,
        history_cap: Option<i64>,
    ) -> String {
        let v = crate::librarian::tools::create::call(
            ctx,
            serde_json::json!({
                "repo": "r",
                "rel_path": rel_path,
                "kind": "spec",
                "title": "test",
                "body": "original body",
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        let cat = ctx.catalog.lock();
        augmentation::upsert(
            &cat,
            &augmentation::AugmentationRow {
                artifact_id: id.clone(),
                prompt: "test".to_string(),
                params: "{}".to_string(),
                last_refreshed_at: None,
                refresh_count: 0,
                created_at: "2026-01-01T00:00:00.000Z".to_string(),
                updated_at: "2026-01-01T00:00:00.000Z".to_string(),
                render_template: None,
                params_schema: None,
                append_mode,
                history_cap,
                entry_collection: None,
                refreshed_at_commit: None,
            },
        )
        .unwrap();
        id
    }

    #[tokio::test]
    async fn append_mode_prepends_dated_section() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "b1.md", true, None).await;

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "delta content"}}),
        )
        .await
        .unwrap();

        let content = std::fs::read_to_string(tmp.path().join("b1.md")).unwrap();
        assert!(
            content.contains("\n## 20"),
            "dated header missing: {content}"
        );
        assert!(content.contains("delta content"), "delta missing");
        assert!(content.contains("original body"), "original body missing");
    }

    #[tokio::test]
    async fn second_append_newest_first() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "b2.md", true, None).await;

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "first delta"}}),
        )
        .await
        .unwrap();
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "second delta"}}),
        )
        .await
        .unwrap();

        let content = std::fs::read_to_string(tmp.path().join("b2.md")).unwrap();
        let pos_second = content.find("second delta").unwrap();
        let pos_first = content.find("first delta").unwrap();
        assert!(
            pos_second < pos_first,
            "second delta should appear before first delta"
        );
    }

    #[tokio::test]
    async fn history_cap_drops_oldest_section() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "b3.md", true, Some(2)).await;

        for entry in &["entry 1", "entry 2", "entry 3"] {
            crate::librarian::tools::update::call(
                &ctx,
                serde_json::json!({"id": id, "patch": {"body": entry}}),
            )
            .await
            .unwrap();
        }

        let content = std::fs::read_to_string(tmp.path().join("b3.md")).unwrap();
        assert!(content.contains("entry 3"), "newest missing");
        assert!(content.contains("entry 2"), "second missing");
        assert!(!content.contains("entry 1"), "oldest should be dropped");
    }

    #[tokio::test]
    async fn patch_params_updates_augmentation() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "p1.md", false, None).await;

        call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {"params": {"entries": [{"id": "x", "title": "X"}]}}
            }),
        )
        .await
        .unwrap();

        let cat = ctx.catalog.lock();
        let aug = augmentation::get(&cat, &id).unwrap().unwrap();
        let params: serde_json::Value = serde_json::from_str(&aug.params).unwrap();
        assert_eq!(params["entries"][0]["id"], "x");
    }

    #[tokio::test]
    async fn patch_params_with_commit_refresh() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "p2.md", false, None).await;

        let result = call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {"params": {"count": 3}},
                "commit_refresh": true
            }),
        )
        .await
        .unwrap();

        assert_eq!(result["committed"], serde_json::json!(true));
        let cat = ctx.catalog.lock();
        let aug = augmentation::get(&cat, &id).unwrap().unwrap();
        let params: serde_json::Value = serde_json::from_str(&aug.params).unwrap();
        assert_eq!(params["count"], 3);
        assert_eq!(aug.refresh_count, 1);
    }
    #[tokio::test]
    async fn params_schema_violation_leaves_body_unchanged() {
        // Regression: docs/issues/archive/2026-06-13-artifact-update-body-applies-before-params-validation.md
        // A schema-violating params patch must abort BEFORE the body write, so a
        // combined {body, params} update is atomic — never body-written-but-params-stale.
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "p1.md", false, None).await;

        // Attach a params_schema requiring `count: integer`, no extra keys.
        {
            let cat = ctx.catalog.lock();
            let schema = serde_json::json!({
                "type": "object",
                "properties": {"count": {"type": "integer"}},
                "additionalProperties": false
            });
            augmentation::upsert(
                &cat,
                &augmentation::AugmentationRow {
                    artifact_id: id.clone(),
                    prompt: "test".to_string(),
                    params: "{}".to_string(),
                    last_refreshed_at: None,
                    refresh_count: 0,
                    created_at: "2026-01-01T00:00:00.000Z".to_string(),
                    updated_at: "2026-01-01T00:00:00.000Z".to_string(),
                    render_template: None,
                    params_schema: Some(serde_json::to_string(&schema).unwrap()),
                    append_mode: false,
                    history_cap: None,
                    entry_collection: None,
                    refreshed_at_commit: None,
                },
            )
            .unwrap();
        }

        let path = {
            let cat = ctx.catalog.lock();
            artifact::get(&cat, &id).unwrap().unwrap().abs_path
        };
        let before = std::fs::read_to_string(&path).unwrap();

        // Valid body overwrite + schema-violating params in the SAME update.
        let result = call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {
                    "body": "REPLACEMENT BODY that must never reach disk on a failed params validation",
                    "params": {"count": "not-a-number"}
                }
            }),
        )
        .await;

        assert!(result.is_err(), "schema violation must error");
        assert!(
            result.unwrap_err().to_string().contains("params_schema"),
            "error should name the schema violation"
        );

        // Atomicity: the body write must NOT have happened.
        let after = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            before, after,
            "body changed despite a failed params validation"
        );
        assert!(
            !after.contains("REPLACEMENT BODY"),
            "body overwrite leaked to disk"
        );
    }

    #[tokio::test]
    async fn no_append_mode_replace_unchanged() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "b4.md", false, None).await;

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "replacement body"}}),
        )
        .await
        .unwrap();

        let content = std::fs::read_to_string(tmp.path().join("b4.md")).unwrap();
        assert!(content.contains("replacement body"), "body missing");
        assert!(
            !content.contains("## 20"),
            "dated header should not appear in replace mode"
        );
    }

    // ── Layer 1: body-shrink guard ──────────────────────────────────────

    #[tokio::test]
    async fn body_shrink_guard_blocks_destructive_overwrite() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let big_body = "X".repeat(600);
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "big.md",
                "kind": "spec", "title": "T", "body": big_body,
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let err = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "tiny"}}),
        )
        .await
        .expect_err("destructive overwrite should be blocked");
        let msg = err.to_string();
        assert!(
            msg.contains("body-shrink guard"),
            "error must name the guard; got: {msg}"
        );
        assert!(
            msg.contains("body_edits"),
            "hint must point at body_edits; got: {msg}"
        );
        assert!(
            msg.contains("force"),
            "hint must name the force escape; got: {msg}"
        );
    }

    /// The byte ratio and the line ratio diverge whenever a document is
    /// front-loaded with long lines, and a truncating write keeps the front.
    /// That is not hypothetical: it deleted 1047 of 1553 lines of
    /// `docs/trackers/prompt-hamsa-audit-log.md` on 2026-08-28 while losing only
    /// 29% of the bytes, because the capped prefix was an index table whose rows
    /// run 3-7 KB each. See
    /// `docs/issues/archive/2026-08-28-capped-get-body-round-trips-into-truncating-write.md`.
    ///
    /// The fixture has to be built from lines of UNEQUAL length. With uniform
    /// lines the two ratios move together, so a truncation that trips one trips
    /// the other and this test would pass with the line arm deleted.
    #[tokio::test]
    async fn body_shrink_guard_catches_a_line_truncation_that_keeps_the_bytes() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        // 10 fat lines carry ~92% of the bytes; 90 thin ones carry ~92% of the
        // lines. Truncating to the fat prefix is the shape that slipped through.
        let fat: Vec<String> = (0..10).map(|_| "X".repeat(1000)).collect();
        let thin: Vec<String> = (0..90).map(|_| "y".repeat(10)).collect();
        let big_body = format!("{}\n{}", fat.join("\n"), thin.join("\n"));
        let truncated = fat.join("\n");

        // Pin the divergence itself, so a later change to the fixture that
        // quietly makes it uniform fails here rather than silently defanging
        // the assertion below.
        assert!(
            truncated.len() * 2 >= big_body.len(),
            "fixture must keep >=50% of BYTES, or the byte arm catches it and \
             this test proves nothing about the line arm"
        );
        assert!(
            truncated.lines().count() * 2 < big_body.lines().count(),
            "fixture must lose >50% of LINES, or there is nothing to catch"
        );

        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "wide.md",
                "kind": "spec", "title": "T", "body": big_body,
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let err = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": truncated}}),
        )
        .await
        .expect_err("a 90% line truncation must be blocked even when bytes survive");
        let msg = err.to_string();
        assert!(
            msg.contains("body-shrink guard"),
            "error must name the guard; got: {msg}"
        );
        assert!(
            msg.contains("lines"),
            "the message must name the dimension that actually tripped, or the \
             reader is told bytes shrank when they did not; got: {msg}"
        );
    }

    #[tokio::test]
    async fn body_shrink_guard_allows_with_force() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let big_body = "X".repeat(600);
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "big2.md",
                "kind": "spec", "title": "T", "body": big_body,
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {"body": "intentionally small"},
                "force": true,
            }),
        )
        .await
        .expect("force=true must bypass the guard");

        let content = std::fs::read_to_string(tmp.path().join("big2.md")).unwrap();
        assert!(content.contains("intentionally small"));
    }

    #[tokio::test]
    async fn body_shrink_guard_skips_tiny_files() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "small.md",
                "kind": "spec", "title": "T", "body": "starting body",
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(&ctx, serde_json::json!({"id": id, "patch": {"body": "x"}}))
            .await
            .expect("small file shrink should not trigger the guard");
    }

    // ── Layer 2: deny unknown patch keys ────────────────────────────────

    #[tokio::test]
    async fn unknown_patch_key_rejected() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "doc-uk.md",
                "kind": "spec", "title": "T", "body": "b",
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let err = call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {"body_prepend_section": null},
            }),
        )
        .await
        .expect_err("unknown patch key should be rejected");
        let msg = err.to_string();
        assert!(
            msg.contains("body_prepend_section") || msg.contains("unknown field"),
            "error must name the bad key; got: {msg}"
        );
    }

    // ── Layer 3: patch={body_edits: [...]} surgical surface ─────────────

    #[tokio::test]
    async fn body_edits_inserts_after_section() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let seed = "# Doc\n\n## Currently Shipped\n\nold content\n\n## Recent\n\nstuff\n";
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "be.md",
                "kind": "spec", "title": "T", "body": seed,
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {
                    "body_edits": [{
                        "heading": "## Currently Shipped",
                        "action": "insert_after",
                        "at": "after-heading-line",
                        "content": "\n> scope note inserted\n",
                    }]
                }
            }),
        )
        .await
        .expect("body_edits insert_after must succeed");

        let content = std::fs::read_to_string(tmp.path().join("be.md")).unwrap();
        assert!(
            content.contains("scope note inserted"),
            "inserted content missing"
        );
        assert!(
            content.contains("old content"),
            "original body must survive"
        );
        assert!(content.contains("## Recent"), "siblings must survive");
    }

    #[tokio::test]
    async fn body_edits_visible_drift_on_augmented_nudges_params() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "docs/trackers/vt.md", false, None).await;

        // seed_with_augment writes a bare-literal body with no heading; give it
        // one to scope the body_edit against.
        call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": { "body": "## State\n\n_Last refresh: `ddf8215`_\n" }
            }),
        )
        .await
        .unwrap();

        let args = serde_json::json!({
            "id": id,
            "patch": { "body_edits": [{
                "heading": "## State",
                "action": "edit",
                "old_string": "_Last refresh: `8481bea`_",
                "new_string": "whatever",
            }]}
        });
        let err = call(&ctx, args).await.unwrap_err();
        let rec = err
            .downcast_ref::<crate::tools::RecoverableError>()
            .expect("recoverable");
        let hint = rec.hint().unwrap_or("").to_lowercase();
        assert!(
            hint.contains("params"),
            "augmented + visible-drift miss must nudge toward params: {hint:?}"
        );
    }
    #[tokio::test]
    async fn body_edits_preamble_sentinel_edits_a_guarded_artifacts_preamble() {
        // The bug this pins: text before an artifact's first heading has no section
        // to name, and `edit_file`'s markdown grammar is refused outright on a guarded (here:
        // augmented) file — so a preamble correction had no write surface at all.
        // `heading: "^"` is the reserved sentinel for that region.
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "docs/trackers/vt.md", false, None).await;

        call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": { "body": "Stale header note.\n\n## State\n\nbody\n" }
            }),
        )
        .await
        .unwrap();

        let args = serde_json::json!({
            "id": id,
            "patch": { "body_edits": [{
                "heading": "^",
                "action": "edit",
                "old_string": "Stale header note.",
                "new_string": "Corrected header note.",
            }]}
        });
        call(&ctx, args).await.unwrap();

        let cat = ctx.catalog.lock();
        let row = artifact::get(&cat, &id).unwrap().unwrap();
        let content = std::fs::read_to_string(&row.abs_path).unwrap();
        assert!(
            content.contains("Corrected header note.\n\n## State"),
            "{content}"
        );
        assert!(!content.contains("Stale header note."), "{content}");
    }

    #[tokio::test]
    async fn body_edits_visible_drift_on_non_augmented_does_not_nudge_params() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "plain.md",
                "kind": "spec", "title": "T",
                "body": "## State\n\n_Last refresh: `ddf8215`_\n",
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let args = serde_json::json!({
            "id": id,
            "patch": { "body_edits": [{
                "heading": "## State",
                "action": "edit",
                "old_string": "_Last refresh: `8481bea`_",
                "new_string": "whatever",
            }]}
        });
        let err = call(&ctx, args).await.unwrap_err();
        let rec = err
            .downcast_ref::<crate::tools::RecoverableError>()
            .expect("recoverable");
        let hint = rec.hint().unwrap_or("").to_lowercase();
        assert!(
            !hint.contains("params"),
            "non-augmented miss must not carry the params nudge: {hint:?}"
        );
    }

    #[tokio::test]
    async fn body_edits_whitespace_miss_on_augmented_does_not_nudge_params() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = seed_with_augment(&ctx, "docs/trackers/vt.md", false, None).await;
        call(
            &ctx,
            serde_json::json!({ "id": id, "patch": { "body": "## State\n\nalpha beta gamma\n" }}),
        )
        .await
        .unwrap();

        // old_string matches the body line EXCEPT a doubled interior space -> whitespace_invisible tier.
        let args = serde_json::json!({
            "id": id,
            "patch": { "body_edits": [{
                "heading": "## State",
                "action": "edit",
                "old_string": "alpha  beta gamma",   // two spaces after alpha
                "new_string": "whatever",
            }]}
        });
        let err = call(&ctx, args).await.unwrap_err();
        let rec = err
            .downcast_ref::<crate::tools::RecoverableError>()
            .expect("recoverable");
        let hint = rec.hint().unwrap_or("").to_lowercase();
        assert!(
            !hint.contains("params"),
            "a whitespace-tier miss (even on an augmented artifact) must NOT nudge params: {hint:?}"
        );
    }

    #[tokio::test]
    async fn body_and_body_edits_mutually_exclusive() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "mx.md",
                "kind": "spec", "title": "T", "body": "x",
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        let err = call(
            &ctx,
            serde_json::json!({
                "id": id,
                "patch": {
                    "body": "new",
                    "body_edits": [],
                }
            }),
        )
        .await
        .expect_err("body + body_edits together must error");
        let msg = err.to_string();
        assert!(
            msg.contains("mutually exclusive"),
            "error must say mutually exclusive; got: {msg}"
        );
    }

    // ── Layer 4: auto-emit body_patch event ─────────────────────────────

    /// The old arm's pin: `mk_ctx` has no current project, so the write gate is closed and the call
    /// takes the old arm, which records a `field_patch` on a body change. The derived arm records
    /// none (`update_derived_tests::a_body_update_writes_no_field_patch_event_on_a_derived_checkout`).
    #[tokio::test]
    async fn body_patch_event_emitted_on_body_change() {
        use crate::librarian::catalog::events;
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let v = crate::librarian::tools::create::call(
            &ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "ev.md",
                "kind": "spec", "title": "T", "body": "before",
            }),
        )
        .await
        .unwrap();
        let id = v["id"].as_str().unwrap().to_string();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "fixed"}}),
        )
        .await
        .unwrap();

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body": "after"}}),
        )
        .await
        .unwrap();

        let cat = ctx.catalog.lock();
        let evs = events::timeline_for_artifact(&cat, &id, None, None, 100).unwrap();
        let body_patches: Vec<_> = evs
            .iter()
            .filter(|e| {
                e.kind == "field_patch"
                    && serde_json::from_str::<serde_json::Value>(&e.payload)
                        .ok()
                        .and_then(|p| p["field"].as_str().map(|s| s.to_string()))
                        .as_deref()
                        == Some("body")
            })
            .collect();
        assert_eq!(
            body_patches.len(),
            1,
            "exactly one body field_patch event expected; got: {body_patches:?}"
        );
        let payload: serde_json::Value = serde_json::from_str(&body_patches[0].payload).unwrap();
        assert_eq!(payload["field"], "body");
        assert_eq!(payload["mode"], "overwrite");
        assert_eq!(payload["forced"], false);
        assert!(payload["prev_bytes"].is_number());
        assert!(payload["new_bytes"].is_number());
    }

    // --- The archive guard: a `fixed`/`mitigated` bug may not leave doctor's
    // `terminal_status_without_fix_anchor` population unanchored.
    // docs/issues/archive/2026-09-28-archived-without-fix-provenance-is-unchecked.md

    /// A structured pointer in the exact shape `doctor` parses. LOAD-BEARING: both bullets,
    /// backticked, outside any fence — a prose mention of the same hashes discharges nothing.
    const FIX_PROVENANCE: &str =
        "## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n- **patch-id:** `e9f8df63b911`\n";

    /// One bug created through the tool, at `status`, with `body`. The body is hash-free on
    /// purpose, so the only pointer a test sees is one it adds.
    async fn mk_bug(ctx: &ToolContext, kind: &str, status: &str, body: &str) -> String {
        let v = crate::librarian::tools::create::call(
            ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "docs/issues/2026-09-28-example.md",
                "kind": kind, "status": status, "title": "Example",
                "tags": ["cluster/unclassified"], "body": body
            }),
        )
        .await
        .unwrap();
        v["id"].as_str().unwrap().to_string()
    }

    #[tokio::test]
    async fn archiving_a_fixed_or_mitigated_bug_with_no_fix_anchor_is_refused_and_writes_nothing() {
        for status in ["fixed", "mitigated"] {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            let id = mk_bug(&ctx, "bug", status, "## Summary\n\nNo pointer here.\n").await;
            let path = artifact::get(&ctx.catalog.lock(), &id)
                .unwrap()
                .unwrap()
                .abs_path;
            let before = std::fs::read(&path).unwrap();

            let err = call(
                &ctx,
                serde_json::json!({"id": id, "patch": {"status": "archived"}}),
            )
            .await
            .expect_err("an unanchored terminal bug must not be archived");
            let msg = format!("{err:#}");
            // Both remedies, because either can be the right one: a commit that exists, or the
            // declaration that none does. The shape is pinned, not the prose.
            assert!(
                msg.contains("## Fix provenance"),
                "{status}: must name the section: {msg}"
            );
            assert!(
                msg.contains("no_fix_commit"),
                "{status}: must name the escape: {msg}"
            );

            assert_eq!(
                std::fs::read(&path).unwrap(),
                before,
                "{status}: a refusal writes nothing"
            );
            let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
            assert_eq!(
                row.status, status,
                "{status}: the catalog must not move either"
            );
        }
    }

    #[tokio::test]
    async fn archiving_passes_when_the_same_update_adds_the_provenance_section() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_bug(&ctx, "bug", "fixed", "## Summary\n\nFixed.\n").await;

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {
                "status": "archived",
                "body_edits": [{"heading": "## Summary", "action": "insert_after", "content": FIX_PROVENANCE}]
            }}),
        )
        .await
        .expect("the guard reads the file AS IT WILL BE WRITTEN, not as it was");
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.status, "archived");
    }

    #[tokio::test]
    async fn closing_an_unanchored_bug_returns_the_advisory_and_still_writes() {
        for status in ["fixed", "mitigated"] {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            let id = mk_bug(&ctx, "bug", "open", "## Summary\n\nNo pointer.\n").await;
            let v = call(
                &ctx,
                serde_json::json!({"id": id, "patch": {"status": status}}),
            )
            .await
            .unwrap();
            assert_eq!(v["updated"], serde_json::json!(true));
            let adv = v["fix_anchor_advisory"].as_str().expect("advisory present");
            assert!(
                adv.contains("no fix anchor") && adv.contains("docs/issues/_TEMPLATE.md"),
                "{adv}"
            );
            let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
            assert_eq!(row.status, status, "the write must still happen");
        }
    }

    #[tokio::test]
    async fn the_top_level_status_spelling_also_gets_the_advisory() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_bug(&ctx, "bug", "open", "## Summary\n\nNo pointer.\n").await;
        let v = call(&ctx, serde_json::json!({"id": id, "status": "fixed"}))
            .await
            .unwrap();
        assert!(v["fix_anchor_advisory"].is_string(), "{v}");
    }

    #[tokio::test]
    async fn closing_and_adding_provenance_in_one_call_is_silent() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_bug(&ctx, "bug", "open", "## Summary\n\nFixed.\n").await;
        let v = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {
                "status": "fixed",
                "body_edits": [{"heading": "## Summary", "action": "insert_after", "content": FIX_PROVENANCE}]
            }}),
        )
        .await
        .unwrap();
        assert_eq!(v["updated"], serde_json::json!(true));
        assert!(v.get("fix_anchor_advisory").is_none(), "{v}");
    }

    #[tokio::test]
    async fn an_empty_no_fix_commit_still_gets_the_advisory_and_a_real_one_does_not() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_bug(&ctx, "bug", "open", "## Summary\n\nDoc note.\n").await;
        let empty = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "fixed", "extra": {"no_fix_commit": ""}}}),
        )
        .await
        .unwrap();
        assert!(empty["fix_anchor_advisory"].is_string(), "{empty}");

        let real = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {
                "status": "fixed",
                "extra": {"no_fix_commit": "mitigation was a doc note; nothing was committed"}
            }}),
        )
        .await
        .unwrap();
        assert!(real.get("fix_anchor_advisory").is_none(), "{real}");
    }

    #[tokio::test]
    async fn re_setting_fixed_on_an_unanchored_fixed_bug_fires_again() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_bug(&ctx, "bug", "fixed", "## Summary\n\nNo pointer.\n").await;
        let v = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "fixed"}}),
        )
        .await
        .unwrap();
        assert!(v["fix_anchor_advisory"].is_string(), "{v}");
    }

    #[tokio::test]
    async fn updates_that_do_not_close_a_bug_are_silent() {
        // `mk_bug` writes every record to one fixed path, so each case gets its own root.
        let cases: [(&str, &str, serde_json::Value); 4] = [
            ("bug", "fixed", serde_json::json!({"title": "renamed"})),
            ("bug", "open", serde_json::json!({"status": "wontfix"})),
            (
                "bug",
                "open",
                serde_json::json!({"status": "investigating"}),
            ),
            ("tracker", "active", serde_json::json!({"status": "fixed"})),
        ];
        for (kind, start, patch) in cases {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            let id = mk_bug(&ctx, kind, start, "## Summary\n\nNo pointer.\n").await;
            let v = call(&ctx, serde_json::json!({"id": id, "patch": patch}))
                .await
                .unwrap();
            assert!(
                v.get("fix_anchor_advisory").is_none(),
                "{kind} {start} {patch}: {v}"
            );
        }
    }

    /// Regression for
    /// `docs/issues/archive/2026-09-20-the-fix-anchor-check-accepts-a-sha-with-no-patch-id.md`: the
    /// archive guard accepted a SHA with no patch-id, the half that orphans at the next rebase.
    ///
    /// The guard now demands the pair, with a hint of its own — an author who wrote a SHA and
    /// is told "declares no fix anchor" is told something false. The same record, given its
    /// patch-id in a second update, is the positive twin: an always-refuse guard fails it. The
    /// refusal is also pinned to write nothing.
    #[tokio::test]
    async fn archiving_a_bug_with_a_sha_and_no_patch_id_is_refused_with_its_own_hint() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_bug(
            &ctx,
            "bug",
            "fixed",
            "## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n",
        )
        .await;
        let path = artifact::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap()
            .abs_path;
        let before = std::fs::read(&path).unwrap();

        let err = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "archived"}}),
        )
        .await
        .expect_err("a SHA with no patch-id must not discharge the archive guard");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("no patch-id") && msg.contains("orphans"),
            "the refusal must say what is missing and why it matters: {msg}"
        );
        assert!(
            !msg.contains("declares no fix anchor"),
            "a record that DID declare a SHA must not be told it declared nothing: {msg}"
        );
        assert!(
            msg.contains("git patch-id --stable"),
            "the refusal must carry the command that produces the missing half: {msg}"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            before,
            "a refusal writes nothing"
        );

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {
                "status": "archived",
                "body_edits": [{
                    "heading": "## Fix provenance",
                    "action": "edit",
                    "old_string": "- **SHA:** `5a72304c` (`experiments`)",
                    "new_string": "- **SHA:** `5a72304c` (`experiments`)\n- **patch-id:** `e9f8df63b911`"
                }]
            }}),
        )
        .await
        .expect("the same record with its patch-id added in the same call must archive");
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.status, "archived");
    }

    #[tokio::test]
    async fn a_non_empty_no_fix_commit_discharges_the_archive_guard_and_an_empty_one_does_not() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_bug(&ctx, "bug", "mitigated", "## Summary\n\nA doc note.\n").await;

        // Empty counts as absent, matching doctor: presence is what a reader queries.
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"status": "archived", "extra": {"no_fix_commit": ""}}}),
        )
        .await
        .expect_err("an empty no_fix_commit declares nothing");

        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {
                "status": "archived",
                "extra": {"no_fix_commit": "mitigation was a doc note; nothing was committed"}
            }}),
        )
        .await
        .expect("a stated reason discharges it");
        let row = artifact::get(&ctx.catalog.lock(), &id).unwrap().unwrap();
        assert_eq!(row.status, "archived");
    }

    /// The controls. Each input is admitted by every condition EXCEPT the one it names, so a
    /// mutation of that one condition is the only thing that can turn it red.
    #[tokio::test]
    async fn the_archive_guard_leaves_wontfix_open_bugs_and_non_bugs_alone() {
        for (kind, status, why) in [
            (
                "bug",
                "wontfix",
                "nothing was fixed, so no commit exists to point at",
            ),
            (
                "bug",
                "open",
                "an open bug archived as a duplicate owes no fix pointer",
            ),
            (
                "spec",
                "fixed",
                "only bug records are in doctor's population",
            ),
        ] {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            let id = mk_bug(&ctx, kind, status, "## Summary\n\nNo pointer here.\n").await;
            call(
                &ctx,
                serde_json::json!({"id": id, "patch": {"status": "archived"}}),
            )
            .await
            .unwrap_or_else(|e| panic!("{kind}/{status} must archive ({why}): {e:#}"));
        }
    }

    #[tokio::test]
    async fn an_update_that_does_not_archive_is_not_guarded() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_bug(&ctx, "bug", "fixed", "## Summary\n\nNo pointer here.\n").await;
        // An unanchored fixed bug stays reportable by doctor; editing it must stay possible.
        call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"title": "Renamed"}}),
        )
        .await
        .expect("only the flip to `archived` leaves doctor's population");
    }
    // ── An entry is two surfaces: a `## F-N — …` section and a `| F-N | … |` Index row ──
    // docs/issues/archive/2026-09-16-one-ledger-entry-is-two-headings-so-a-heading-addressed-edit-amends-half.md

    const LEDGER: &str = "# Ledger\n\n## Index\n\n| id | title |\n|---|---|\n\
        | F-1 | has a row |\n\n## F-1 — has a row\n\nfigure: 10\n\n\
        ## F-2 — no row anywhere\n\nfigure: 20\n";

    async fn mk_ledger(ctx: &ToolContext) -> String {
        let v = crate::librarian::tools::create::call(
            ctx,
            serde_json::json!({
                "repo": "r", "rel_path": "ledger.md",
                "kind": "spec", "title": "T", "body": LEDGER,
            }),
        )
        .await
        .unwrap();
        v["id"].as_str().unwrap().to_string()
    }

    fn amend(id: &str, heading: &str, old: &str, new: &str) -> Value {
        serde_json::json!({"id": id, "patch": {"body_edits": [
            {"heading": heading, "action": "edit", "old_string": old, "new_string": new}
        ]}})
    }

    #[tokio::test]
    async fn amending_an_entry_section_names_the_index_row_it_left_untouched() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_ledger(&ctx).await;
        let out = call(
            &ctx,
            amend(&id, "## F-1 — has a row", "figure: 10", "figure: 11"),
        )
        .await
        .unwrap();
        assert_eq!(out["updated"], true);
        assert_eq!(out["untouched_index_rows"], serde_json::json!(["F-1"]));
        let warning = out["warning"].as_str().expect("a warning must be present");
        assert!(
            warning.contains("Index row for F-1 exists and was not touched"),
            "{warning}"
        );
        // The section really was amended and the row really is byte-identical — the warning
        // describes the file, not a guess.
        let content = std::fs::read_to_string(tmp.path().join("ledger.md")).unwrap();
        assert!(content.contains("figure: 11"));
        assert!(content.contains("| F-1 | has a row |"));
    }

    #[tokio::test]
    async fn amending_an_entry_that_has_no_index_row_is_silent() {
        // Negative control: without it a response that ALWAYS warns passes the test above.
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_ledger(&ctx).await;
        let out = call(
            &ctx,
            amend(&id, "## F-2 — no row anywhere", "figure: 20", "figure: 21"),
        )
        .await
        .unwrap();
        assert!(out.get("warning").is_none(), "{out}");
        assert!(out.get("untouched_index_rows").is_none(), "{out}");
    }

    #[tokio::test]
    async fn an_edit_that_also_changes_the_index_row_is_silent() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_ledger(&ctx).await;
        let out = call(
            &ctx,
            serde_json::json!({"id": id, "patch": {"body_edits": [
                {"heading": "## F-1 — has a row", "action": "edit",
                 "old_string": "figure: 10", "new_string": "figure: 11"},
                {"heading": "## Index", "action": "edit",
                 "old_string": "| F-1 | has a row |", "new_string": "| F-1 | has a row, amended |"},
            ]}}),
        )
        .await
        .unwrap();
        assert!(out.get("warning").is_none(), "{out}");
        assert!(out.get("untouched_index_rows").is_none(), "{out}");
    }

    #[tokio::test]
    async fn editing_a_non_entry_heading_never_looks_for_an_index_row() {
        // `## Index` is not entry-shaped; a bare `F-1` mention in prose is not a row either.
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let id = mk_ledger(&ctx).await;
        let out = call(
            &ctx,
            amend(&id, "## Index", "| id | title |", "| id | name |"),
        )
        .await
        .unwrap();
        assert!(out.get("warning").is_none(), "{out}");
    }

    #[test]
    fn untouched_index_rows_compares_the_row_lines_before_and_after() {
        let before = "| F-1 | a |\n## F-1 — a\n\nx\n";
        let edits = [serde_json::json!({"heading": "## F-1 — a", "action": "edit"})];
        // Row byte-identical across the edit: named.
        let after = "| F-1 | a |\n## F-1 — a\n\ny\n";
        assert_eq!(untouched_index_rows(before, after, &edits), vec!["F-1"]);
        // Row changed by the same batch: silent.
        let after_row = "| F-1 | b |\n## F-1 — a\n\ny\n";
        assert!(untouched_index_rows(before, after_row, &edits).is_empty());
        // Row removed: nothing left to be stale.
        let after_gone = "## F-1 — a\n\ny\n";
        assert!(untouched_index_rows(before, after_gone, &edits).is_empty());
        // Heading without an entry id: never looks.
        let plain = [serde_json::json!({"heading": "## Index", "action": "edit"})];
        assert!(untouched_index_rows(before, after, &plain).is_empty());
        // A different id's row is not F-1's.
        let other = "| F-10 | a |\n## F-1 — a\n\nx\n";
        assert!(untouched_index_rows(other, other, &edits).is_empty());
    }
}
