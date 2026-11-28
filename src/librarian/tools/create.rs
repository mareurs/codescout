use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::artifact;
use crate::librarian::frontmatter::Frontmatter;

pub(super) fn validate_rel_path(rel: &str) -> Result<()> {
    use std::path::{Component, Path};
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(LibrarianRecoverableError::new(format!(
            "rel_path must be relative: {}",
            rel
        )));
    }
    for c in p.components() {
        match c {
            Component::ParentDir => {
                return Err(LibrarianRecoverableError::new(format!(
                    "rel_path must not contain `..`: {}",
                    rel
                )))
            }
            Component::Prefix(_) | Component::RootDir => {
                return Err(LibrarianRecoverableError::new(format!(
                    "rel_path must be relative: {}",
                    rel
                )))
            }
            _ => {}
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
/// The augmentation an artifact is created with. Mirrors `doc(action="augment")`'s
/// caller-controlled fields so "created atomically with its augmentation" is true
/// rather than partly true.
///
/// `deny_unknown_fields` is load-bearing. Without it serde silently discards a
/// misspelled or unsupported key and the call still reports success — which is how
/// this struct's previous two-field shape turned a user typo into silent data loss
/// instead of an error. The sibling write surface (`update`'s `patch`) already
/// rejects unknown keys by naming the valid ones; this makes the two agree.
pub struct AugmentSpec {
    pub prompt: String,
    pub params: Option<Value>,
    /// Accepted as a JSON object and stored as text, matching `AugmentationRow`.
    pub params_schema: Option<Value>,
    pub entry_collection: Option<String>,
    #[serde(default)]
    pub append_mode: bool,
    pub history_cap: Option<i64>,
    /// `doc`'s shared `augment` schema object advertises `params_path`. Accepted here (so the
    /// error is ours to shape, not serde's "unknown field") and refused in `call` with the
    /// params refusal.
    pub params_path: Option<String>,
}

#[derive(Deserialize)]
pub struct Args {
    pub repo: Option<String>,
    /// `rel_path`, `kind`, `title` and `body` are required unless `collection` is given;
    /// [`parse_args`] enforces it.
    pub rel_path: Option<String>,
    pub kind: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
    #[serde(default)]
    pub owners: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub status: Option<String>,
    pub topic: Option<String>,
    pub time_scope: Option<String>,
    #[serde(default)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
    pub augment: Option<AugmentSpec>,
    /// The key of the collection an entry is created in (entry mode).
    pub collection: Option<String>,
}
/// The seven statuses a `kind: bug` file may carry, per
/// `docs/issues/_TEMPLATE.md`.
///
/// `taken` and `investigating` differ by **liveness-backing**: `taken` carries a
/// `claimed_by` sessionId that `doctor`'s `claim_liveness` check resolves against the
/// machine's session registries, and decays to `investigating` when that session is
/// gone. `investigating` therefore means "worked, no live owner" — the residue of an
/// unconcluded claim — rather than a second word for the same state.
const BUG_STATUSES: &[&str] = &[
    "open",
    "taken",
    "investigating",
    "fixed",
    "mitigated",
    "wontfix",
    "zombie",
];

/// Which tool surface is validating `extra` — the *defect* is shared, the *remedy* is not.
///
/// `create` takes every reserved key but `id` as its own top-level parameter. `update`
/// takes its six settable ones inside `patch`, and takes `id` and `kind` nowhere at all.
/// One fixed hint cannot be true on both surfaces, and the original was written looking
/// at `create`: it told every `update` caller to "pass `kind=` as its own parameter", a
/// parameter `update` does not have. That costs a round-trip to discover, and still does
/// not reveal the actual constraint — that `kind` is unreachable there by design.
///
/// See `docs/issues/archive/2026-08-16-artifact-update-kind-hint-misroutes.md`.
#[derive(Clone, Copy)]
pub(crate) enum ExtraKeySurface {
    Create,
    Update,
}

impl ExtraKeySurface {
    /// Why this surface cannot set `key` through any channel, or `None` when it can.
    ///
    /// Per-key rather than a flat list: a caller told only "not settable" cannot tell
    /// whether that is a wrong-channel mistake or a permanent property of the field.
    fn unsettable_reason(self, key: &str) -> Option<&'static str> {
        match (self, key) {
            (_, "id") => Some("`id` is derived from the artifact's path, never caller-supplied"),
            (Self::Update, "kind") => Some(
                "`kind` is fixed once the artifact exists — it drives catalog \
                 classification, and `patch` does not accept it",
            ),
            _ => None,
        }
    }

    /// The channel a settable reserved key travels on here, rendered for a hint.
    fn channel(self, key: &str) -> String {
        match self {
            Self::Create => format!("`{key}=` as its own parameter"),
            Self::Update => format!("`patch={{{key}: …}}`"),
        }
    }
}

/// Refuse an `extra` map that names a field the frontmatter already models.
///
/// `extra` exists for keys the schema does not know. Passing a known one — most
/// plausibly `kind`, because bug files carry `kind: bug` and it is natural to
/// restate it — used to emit that key twice into one YAML mapping. A duplicate key
/// makes the block unparseable, and an unparseable block does not fail loudly: the
/// artifact falls back to glob classification and loses its kind, status, title,
/// owners and tags together. One live casualty, invisible for a working day.
///
/// Refused rather than repaired, even when the values agree. Repair-and-continue is
/// for input whose intent is unambiguous; here the caller has said the same thing
/// twice through two channels, and the right correction — drop it, or drop the
/// typed parameter — is a question about what they meant, not a typo to fix.
/// [`crate::librarian::frontmatter::write`] additionally drops these on the way out
/// so an internal caller cannot write an unreadable file either.
///
/// The hint is `surface`-dependent; see [`ExtraKeySurface`] for why it has to be.
///
/// See `docs/issues/archive/2026-08-08-artifact-extra-key-collision-unclassifies-silently.md`.
pub(crate) fn reject_reserved_extra_keys(
    extra: &std::collections::BTreeMap<String, serde_json::Value>,
    surface: ExtraKeySurface,
) -> Result<()> {
    let clashes = crate::librarian::frontmatter::reserved_keys_in_extra(extra);
    if clashes.is_empty() {
        return Ok(());
    }

    let (unsettable, settable): (Vec<&str>, Vec<&str>) = clashes
        .iter()
        .copied()
        .partition(|k| surface.unsettable_reason(k).is_some());

    let mut hint = String::new();
    if !settable.is_empty() {
        hint.push_str(&format!(
            "pass {} instead. ",
            settable
                .iter()
                .map(|k| surface.channel(k))
                .collect::<Vec<_>>()
                .join(" / ")
        ));
    }
    for key in &unsettable {
        // `unsettable` was partitioned on this returning Some, so the fallback is
        // unreachable — kept total rather than unwrapping on an invariant held elsewhere.
        let reason = surface
            .unsettable_reason(key)
            .unwrap_or("this field is not caller-settable here");
        hint.push_str(&format!("{reason}. "));
    }
    hint.push_str(&format!(
        "Reserved: {}. `extra` is for keys outside the schema (opened, closed, \
         severity, owner, related, …).",
        crate::librarian::frontmatter::RESERVED_KEYS.join(", ")
    ));

    Err(LibrarianRecoverableError::with_hint(
        format!(
            "extra must not contain frontmatter field(s) the schema already models: {}",
            clashes.join(", ")
        ),
        hint,
    ))
}
/// Refuse a `body` that itself begins with a frontmatter block.
///
/// [`call`] composes the file as `frontmatter::write(&fm, "\n{body}\n")`, so a body
/// whose first line is `---` produces a **second** block below the catalog's. Unlike
/// the duplicate-key case in [`reject_reserved_extra_keys`], the result parses fine —
/// [`crate::librarian::frontmatter::parse`] reads the first block and hands the second
/// back as body text — which is precisely why nothing failed. Three harms, all silent,
/// measured on a real reproduction 2026-09-01:
///
/// 1. Keys the catalog block does not model (`opened`, `closed`, `severity`, `owner`,
///    `related` — the exact set `_TEMPLATE.md` carries) live **only** in the inert
///    block, so no query can read them.
/// 2. A key present in both blocks with **different** values resolves silently to the
///    catalog's. A probe passing `status: scratch` in the body block was reported as
///    `status: open` by `doc(action="get")`, the caller's value simply gone.
/// 3. The inert block is served as the artifact's `preview.summary`, so the first thing
///    an agent reads about the artifact is a mangled YAML fragment.
///
/// **Not a rare caller mistake.** The trigger is the project's own documented workflow:
/// `docs/issues/_TEMPLATE.md` opens with `---` and tells the author to copy it. Measured
/// across the committed corpus the same day: **9 files already
/// carry a doubled block**, 8 archived bug files and one spec.
///
/// **Refused, not repaired — the same reasoning as [`reject_reserved_extra_keys`]**, and
/// here the two channels disagree often enough to make that concrete: merging would have
/// to pick a winner for `status`, and picking is a question about what the caller meant.
///
/// **The predicate is [`crate::librarian::frontmatter::parse`]'s own**
/// (`starts_with("---\n")`), deliberately, rather than a new one: a guard recognising a
/// different set of bodies than the reader does would add a third grammar to a namespace
/// that already has two — the `IC-6` shape this repo has 27 instances of. **The escape,
/// since refusing a token owes one:** a body that genuinely opens with a `---` horizontal
/// rule keeps it by leading with a blank line, and the hint says so.
/// **Called from two sites** — `create`'s `call()` and `update`'s full-body
/// replacement — and shared rather than duplicated for the reason
/// [`crate::tools::core::types::action_selector_key`] gives about its own callers: two
/// copies of one predicate can drift into recognising different sets of bodies, and a
/// guard that fires on one write surface but not its sibling is harder to notice than
/// one that fires on neither. `update` was measured to have the identical defect on
/// 2026-09-01 by probe, after `create` was already fixed.
pub(crate) fn reject_body_leading_frontmatter(body: &str) -> Result<()> {
    if !(body.starts_with("---\n") || body.starts_with("---\r\n")) {
        return Ok(());
    }
    Err(LibrarianRecoverableError::with_hint(
        "body begins with its own `---` frontmatter block, which would be written BELOW \
         the catalog's and silently ignored"
            .to_string(),
        "doc(action=\"create\") writes the frontmatter itself from the typed \
         parameters. Drop the block from `body` and route its keys: kind / status / \
         title / owners / tags / topic / time_scope as their own parameters, everything \
         else (opened, closed, severity, owner, related, …) via `extra={...}`. If you \
         meant a literal `---` horizontal rule, start `body` with a blank line."
            .to_string(),
    ))
}

/// Resolve the `status` for a new artifact, defaulting **per kind**.
///
/// The two vocabularies are disjoint and the default used to ignore `kind`, so
/// every bug file created without an explicit status got `draft` — a value the bug
/// vocabulary does not contain. That is not cosmetic: the canonical triage query is
/// `find(kind="bug", status="open")`, so such a bug never appears in the answer to
/// "what's open?" and nothing anywhere notices. Seen live on a bug that was
/// written, committed, pushed and cited from three documents, and still absent from
/// the ledger.
///
/// An out-of-vocabulary status on a bug is refused rather than silently stored,
/// because the failure it causes is invisible by construction — the row simply does
/// not match a query someone else runs later.
///
/// Tracker statuses are deliberately NOT validated here: that vocabulary documents
/// `active | draft | archived | superseded` but the guide also states that
/// unrecognised values "appear as active", i.e. free-form is load-bearing there.
///
/// See `docs/issues/archive/2026-08-06-artifact-create-bug-defaults-to-invalid-draft-status.md`.
fn resolve_status(kind: &str, requested: Option<&str>) -> anyhow::Result<String> {
    match requested {
        Some(s) if kind == "bug" && !BUG_STATUSES.contains(&s) => {
            Err(LibrarianRecoverableError::new(format!(
                "status {s:?} is not a bug status; use one of: {}",
                BUG_STATUSES.join(", ")
            )))
        }
        Some(s) => Ok(s.to_string()),
        // A new bug is open; a new tracker or design artifact is a draft.
        None if kind == "bug" => Ok("open".to_string()),
        None => Ok("draft".to_string()),
    }
}

/// Argument parse for `create`: pure, no catalog or filesystem access. `call` runs it first, and
/// [`preflight`] runs it alone so a malformed call is refused before anything resolves.
///
/// Without `collection`, a plain create needs `rel_path`, `kind`, `title` and `body`; the first
/// one missing is named in serde's own words, as when the four were required by the struct. With
/// `collection`, the entry-mode checks of `create_lifecycle::check_args` apply instead; with
/// `kind` `"collection"`, the collection-mode checks of `check_collection_args`, and with `kind`
/// `"box"` the box-mode checks of `check_box_args` (no `body` needed in either).
pub(super) fn parse_args(args: Value) -> Result<Args> {
    let hint = create_hint(&args);
    let a: Args = serde_json::from_value(args)
        .map_err(|e| super::deser_error(e, "create", CREATE_REQUIRES, hint))?;
    if let Some(collection) = a.collection.as_deref() {
        super::create_lifecycle::check_args(collection, &a)?;
        return Ok(a);
    }
    if a.kind.as_deref() == Some("collection") {
        super::create_lifecycle::check_collection_args(&a)?;
        return Ok(a);
    }
    if a.kind.as_deref() == Some("box") {
        super::create_lifecycle::check_box_args(&a)?;
        return Ok(a);
    }
    // Before the missing-field check: an entry call by path needs no body, so naming the four
    // plain fields first would send the caller to a second refusal.
    if let Some(rel_path) = a.rel_path.as_deref() {
        refuse_entry_path(rel_path)?;
    }
    let missing = [
        ("rel_path", a.rel_path.is_none()),
        ("kind", a.kind.is_none()),
        ("title", a.title.is_none()),
        ("body", a.body.is_none()),
    ]
    .into_iter()
    .find_map(|(name, absent)| absent.then_some(name));
    if let Some(name) = missing {
        return Err(plain_args_error(format_args!("missing field `{name}`")));
    }
    Ok(a)
}

/// A plain create of a file that `layout::place` calls an entry is refused: only `entry_mode`
/// checks an entry against the schema of its collection, so a plain write would skip every check.
/// `doc(update)` routes by the same path.
fn refuse_entry_path(rel_path: &str) -> Result<()> {
    use crate::librarian::lifecycle::layout::{place, Role};
    let Some(Ok(placement)) = place(rel_path) else {
        return Ok(());
    };
    if placement.role != Role::Entry {
        return Ok(());
    }
    let address = placement.address;
    Err(LibrarianRecoverableError::with_hint(
        format!("{rel_path} is an entry of the collection {address}, and a plain create runs none of its checks"),
        format!("pass collection=\"{address}\" and no rel_path: doc(action=\"create\", collection=\"{address}\", kind=\"<entry kind>\", title=\"…\")"),
    ))
}

/// The lead and the corrected call of a plain `create` that lacks one of its four fields. The
/// serde path (`deser_error`) and the synthetic missing-field check below both use them.
const CREATE_REQUIRES: &str =
    "doc(action=\"create\") requires 'rel_path', 'kind', 'title' and 'body'";
const CREATE_HINT: &str = "e.g. doc(action=\"create\", rel_path=\"docs/plans/my-plan.md\", kind=\"plan\", title=\"My plan\", body=\"# My plan\"). rel_path is relative to the repo root and does NOT include the repo name.";

/// The corrected calls of the three lifecycle modes of `create`, for a serde refusal in any of them.
/// Their own checks (`create_lifecycle`) refuse with a text that says what to change and carry no
/// example, so the example of the plain create (`CREATE_HINT`) would be the wrong one to show.
const CREATE_ENTRY_HINT: &str = "e.g. doc(action=\"create\", collection=\"<box>/<collection>\", kind=\"<entry kind>\", title=\"My entry\"). An entry's path comes from its collection and title, so pass no rel_path.";
const CREATE_COLLECTION_HINT: &str = "e.g. doc(action=\"create\", kind=\"collection\", rel_path=\"docs/boxes/<box>/<collection>/readme.md\", title=\"My collection\", extra={\"lifetime\": \"ledger\", ...}). A collection needs no body.";
const CREATE_BOX_HINT: &str = "e.g. doc(action=\"create\", kind=\"box\", rel_path=\"docs/boxes/<box>/readme.md\", title=\"My box\", extra={\"summary\": \"one line\"}). A box needs no body.";

/// Which example a serde refusal of `create` shows: a call with `collection` is an entry create,
/// one with `kind` `"collection"` makes a collection, one with `kind` `"box"` a box readme, and any
/// other is a plain create. Read from the raw arguments, because the refusal means they did not
/// parse into `Args`.
fn create_hint(args: &serde_json::Value) -> &'static str {
    if args.get("collection").is_some_and(|c| !c.is_null()) {
        CREATE_ENTRY_HINT
    } else if args.get("kind").and_then(|k| k.as_str()) == Some("collection") {
        CREATE_COLLECTION_HINT
    } else if args.get("kind").and_then(|k| k.as_str()) == Some("box") {
        CREATE_BOX_HINT
    } else {
        CREATE_HINT
    }
}

fn plain_args_error(detail: impl std::fmt::Display) -> anyhow::Error {
    crate::tools::RecoverableError::with_hint(format!("{CREATE_REQUIRES}: {detail}"), CREATE_HINT)
        .into()
}

/// The part of `call` that cannot write: refuses a malformed call with the tool's own error.
/// See `artifact::preflight`.
pub(crate) fn preflight(args: &Value) -> Result<()> {
    parse_args(args.clone()).map(|_| ())
}

/// `true` for a JSON string of exactly `YYYY-MM-DD` that names a real calendar day. This is the
/// shape `tests/issue_frontmatter.rs` requires of a bug's `opened`, with the calendar check on top.
pub(super) fn is_iso_date(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| s.len() == 10 && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok())
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let mut a = parse_args(args)?;
    // E7c-1, R1 and R8: `repo`, then the write guard ([`write_project`]), are asked before a mode
    // reads or writes anything, so a refusal comes before any file or catalog work. For a plain
    // document the refusals of the call's own arguments (params, below) come before both: they
    // hold whatever the checkout.
    if a.collection.is_some() {
        let project = write_project(ctx, a.repo.as_deref())?;
        return super::create_lifecycle::entry_mode(ctx, project, &a).await;
    }
    if a.kind.as_deref() == Some("collection") {
        let project = write_project(ctx, a.repo.as_deref())?;
        return super::create_lifecycle::collection_mode(ctx, project, &a).await;
    }
    if a.kind.as_deref() == Some("box") {
        let project = write_project(ctx, a.repo.as_deref())?;
        return super::create_lifecycle::box_mode(ctx, project, &a).await;
    }

    // E7b-2: no write of params. The refusal sits above every arm, before any file or catalog work;
    // `augment.prompt` and `params_schema` are unchanged. The new document is
    // named by its `rel_path`, which the caller passed. `params_path` is on the shared `augment`
    // schema object and writes params, so it is refused with the same text as `params`.
    if let Some(aug) = &a.augment {
        if aug.params.is_some() || aug.params_path.is_some() || aug.entry_collection.is_some() {
            return Err(super::params_refusal::params_write_refusal(
                a.rel_path.as_deref().unwrap_or("the new document"),
            )
            .into());
        }
    }

    let project = write_project(ctx, a.repo.as_deref())?;

    // `parse_args` refused a plain call missing any of the four, so this `else` is not reached.
    let (Some(rel_path), Some(kind), Some(title), Some(body)) = (
        a.rel_path.take(),
        a.kind.take(),
        a.title.take(),
        a.body.take(),
    ) else {
        return Err(plain_args_error("missing field"));
    };
    let status = resolve_status(&kind, a.status.as_deref())?;
    let art = NewArtifact {
        rel_path,
        content: Content::Compose { body: body.clone() },
        kind: kind.clone(),
        status,
        title,
        tags: a.tags,
        owners: a.owners,
        topic: a.topic,
        time_scope: a.time_scope,
        extra: &a.extra,
        body_for_checks: &body,
        augment: a.augment.as_ref(),
        key_is_unique: false,
    };
    let mut result = write_new(ctx, project, art).await?;
    if kind == "tracker" && a.augment.is_none() {
        result["tracker_hint"] = json!(
            "Tracker created without augmentation. \
             Call librarian(tracker_design) to pick an archetype \
             and attach a refresh prompt via doc(action=\"augment\")."
        );
    }
    Ok(result)
}

/// The checkout a create writes into (E7c-1, R1, R8). `repo` is judged first, against the session's
/// own project: it names that project's workspace root and nothing else, so a `repo` that names
/// another root of the workspace, or no root, is refused with the remedy (the derived index
/// belongs to one checkout, and another repository is written with `workspace=<that repository>`)
/// whatever the state of this checkout; the opt-in line the guard asks for is for the repository
/// the session writes into, never for one that `repo` names. A `repo` that names the git root of a
/// session whose project folder lies below it is refused with its own text, since `rel_path` is
/// resolved below the folder. Then [`derived_checkout_for_write`]: a checkout that has not opted
/// in is refused with the line to commit. The create's `rel_path` is resolved below the returned
/// project's folder (`abs_path`).
///
/// [`derived_checkout_for_write`]: super::derived_checkout_for_write
pub(super) fn write_project<'a>(
    ctx: &'a ToolContext,
    repo: Option<&str>,
) -> Result<&'a crate::librarian::current_project::CurrentProject> {
    if let (Some(name), Some(project)) = (repo, ctx.current_project.as_deref()) {
        let named = ctx.workspace.roots.iter().find(|root| root.name == name);
        if !named.is_some_and(|root| same_folder(&root.path, &project.abs_path)) {
            let below_the_root = named
                .filter(|root| same_folder(&root.path, &project.git_root))
                .and_then(|_| project.abs_path.strip_prefix(&project.git_root).ok())
                .filter(|folder| !folder.as_os_str().is_empty());
            return Err(LibrarianRecoverableError::new(match below_the_root {
                Some(folder) => format!(
                    "`repo` names the root `{name}`, but this call writes into the folder `{}` of \
                     that checkout, and `rel_path` is resolved below it; leave `repo` out, or name \
                     the path below that folder",
                    crate::util::fs::RepoPath::from(folder).into_string()
                ),
                None => format!(
                    "this call writes into the session's checkout, and `repo` names `{name}`, \
                     which is not that checkout; the derived index belongs to one checkout; to \
                     write into another repository repeat the call with \
                     `workspace=<that repository>`, or leave `repo` out"
                ),
            }));
        }
    }
    super::derived_checkout_for_write(ctx)
}

/// Whether `a` and `b` are one folder: equal as written, or equal once links are resolved.
fn same_folder(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

/// The bytes [`write_new`] writes.
pub(super) enum Content {
    /// The file's bytes, given whole; they carry no `id:` (entry and collection create).
    Rendered(String),
    /// `write_new` builds the frontmatter from the [`NewArtifact`] fields (it carries no `id:`,
    /// O-1) and appends `body` (plain create).
    Compose { body: String },
}

/// One new document for [`write_new`]: its path, its bytes and the catalog row's fields.
pub(super) struct NewArtifact<'a> {
    pub rel_path: String,
    pub content: Content,
    pub kind: String,
    pub status: String,
    pub title: String,
    pub tags: Vec<String>,
    pub owners: Vec<String>,
    pub topic: Option<String>,
    pub time_scope: Option<String>,
    pub extra: &'a std::collections::BTreeMap<String, Value>,
    /// The body the content checks (`reject_body_leading_frontmatter`, the project requirements)
    /// read.
    pub body_for_checks: &'a str,
    /// Written in the same transaction as the row.
    pub augment: Option<&'a AugmentSpec>,
    /// The caller has already refused every other holder of the document's key (`check_key`: the
    /// lifecycle entry and collection creates), so the derived-path result counts no holders. A
    /// parallel create can pass the same check (the check comes before the write):
    /// docs/issues/2026-11-14-lifecycle-create-checks-key-uniqueness-then-writes-so-parallel-creates-can-share-a-key.md
    pub key_is_unique: bool,
}

/// The catalog write that rides in the row's transaction: the augmentation.
fn finalize_in_tx(
    cat: &crate::librarian::catalog::Catalog,
    id: &str,
    augment: Option<&AugmentSpec>,
) -> Result<()> {
    if let Some(aug_spec) = augment {
        let now_ts = chrono::Utc::now()
            .format("%Y-%m-%dT%H:%M:%S%.3fZ")
            .to_string();
        crate::librarian::catalog::augmentation::upsert(
            cat,
            &crate::librarian::catalog::augmentation::AugmentationRow {
                artifact_id: id.to_string(),
                prompt: aug_spec.prompt.clone(),
                params: "{}".to_string(),
                created_at: now_ts.clone(),
                updated_at: now_ts,
                params_schema: aug_spec
                    .params_schema
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()?,
                append_mode: aug_spec.append_mode,
                history_cap: aug_spec.history_cap,
                entry_collection: None,
                // Server-computed provenance: never caller-supplied.
            },
        )?;
    }
    Ok(())
}

/// Write one new document into `project`'s checkout: the one write path of `doc(action="create")`,
/// entry create, collection create and box create, so every guard below applies to all four.
/// `project` is [`write_project`]'s answer, an opted-in checkout (E7c-1, R1).
///
/// The file is written first, then its old-catalog row where the checkout keeps rows
/// ([`write_new_derived`], through `ensure_old_row`, E6b-R24). Returns `{"key", "rel_path"}`:
/// `rel_path` is relative to the first managed root that holds the file (the git root in an
/// ordinary session; see `written_location`) and `key` is the file's key, `null` when its name and
/// the key space give none; `id` is there only where the key cannot address the file
/// (`written_names`, E4c2-R6).
pub(super) async fn write_new(
    ctx: &ToolContext,
    project: &crate::librarian::current_project::CurrentProject,
    art: NewArtifact<'_>,
) -> Result<Value> {
    let base_dir = project.abs_path.as_path();
    // Normalise FIRST: the validator must see the path that will be joined. It used to run on the
    // raw string, and on Unix `a\..\..\escaped.md` (a backslash is an ordinary name character)
    // passed it and became `a/../../escaped.md` one line later.
    let rel_path = crate::librarian::util::normalize_rel_path(&art.rel_path);
    validate_rel_path(&rel_path)?;
    let key_is_unique = art.key_is_unique;
    let full = base_dir.join(&rel_path);
    if full.exists() {
        // No refusal names an absolute path (E4a-R10).
        return Err(LibrarianRecoverableError::new(format!(
            "path exists: {rel_path}"
        )));
    }
    // `exists()` follows a link and answers `false` for a DANGLING one, which used to send a
    // create on to `fs::write` — that follows the link too and CREATES its target, wherever the
    // link points. Measured 2026-10-17: the file appeared outside the project root holding the
    // document's content. A link to an existing file is refused by the check above.
    // docs/issues/2026-10-17-doc-create-on-a-dangling-symlink-creates-a-file-outside-the-root.md
    crate::librarian::util::refuse_write_through_symlink(&full)?;
    // The PARENT chain, which the leaf check cannot see: `validate_rel_path` checks only the
    // spelling of `rel_path`, so `esc/new.md` with `esc` an in-root link to a directory outside
    // the root passes it, and `create_dir_all` + `fs::write` would then build and fill the
    // directory outside. Before `create_dir_all`, which would create it before any refusal.
    // Judged by the SAME door as `doc(update)`, `doc(move)` and `doc(delete)` (`util::door_root`),
    // not against `base_dir` alone: against the project root a path below a nested repository's
    // link back into the superproject was "inside", the file was created, and the new row was then
    // refused by every other verb; in a monorepo subproject it was stricter than update.
    crate::librarian::util::refuse_catalogued_path_outside_repo(
        &super::managed_roots(ctx),
        &full,
        "create",
    )?;
    reject_reserved_extra_keys(art.extra, ExtraKeySurface::Create)?;
    // One owner per prefix per repository. Checked before anything is written, so a refusal
    // leaves no second owner on disk for the next reindex to catalog. The owners are read from the
    // checkout's index, so a file the catalog has no row for still owns its prefix.
    let prefixes = crate::librarian::catalog::augmentation::claimed_prefixes(art.extra);
    refuse_taken_prefixes_in_index(project, &full, &prefixes).await?;
    reject_body_leading_frontmatter(art.body_for_checks)?;
    // The project's own write-time requirements (`.codescout/requirements.toml`). Checked here, with the
    // other validators and BEFORE the file and the catalog row are written, so a refusal leaves neither.
    crate::librarian::requirements::enforce_on_create(
        base_dir,
        &art.kind,
        &art.tags,
        art.body_for_checks,
    )?;
    let content = match &art.content {
        Content::Rendered(bytes) => bytes.clone(),
        Content::Compose { body } => {
            // A bug's `opened` is the day it was filed. The server knows it, so it writes it rather
            // than leave `tests/issue_frontmatter.rs` to refuse the file in whichever session next
            // runs the gate. A supplied value is the caller's own fact (a late filing) and is kept
            // as given.
            let mut extra = art.extra.clone();
            if art.kind == "bug" {
                let opened = extra.entry("opened".to_string()).or_insert_with(|| {
                    Value::String(chrono::Utc::now().format("%Y-%m-%d").to_string())
                });
                // The gate refuses anything but a `YYYY-MM-DD` date, and a supplied value is kept
                // as given, so refuse a bad one here, before the file and the catalog row exist.
                if !is_iso_date(opened) {
                    return Err(LibrarianRecoverableError::with_hint(
                        format!("doc(action=\"create\") kind=bug: extra.opened {opened} is not a YYYY-MM-DD date"),
                        "Pass extra={\"opened\": \"YYYY-MM-DD\"}, or omit `opened` and the server writes today's UTC date.",
                    ));
                }
            }
            let fm = Frontmatter {
                // O-1: the file carries no `id:`, in the main checkout and in a worktree.
                id: None,
                kind: Some(art.kind.clone()),
                status: Some(art.status.clone()),
                title: Some(art.title.clone()),
                owners: art.owners.clone(),
                tags: art.tags.clone(),
                topic: art.topic.clone(),
                time_scope: art.time_scope.clone(),
                extra,
            };
            crate::librarian::frontmatter::write(
                &fm,
                &crate::librarian::frontmatter::render_body(body),
            )
        }
    };
    // `write_new_utf8` below asks this guard too, but the answer is wanted before the catalog
    // row exists. Measured: `rel_path = ".codescout/project.toml"` was written.
    crate::config::protected_files::check_write_shown(&full, &content, &rel_path)
        .map_err(|msg| anyhow::anyhow!(msg))?;
    write_new_derived(
        ctx,
        project,
        &full,
        &rel_path,
        &content,
        art.augment,
        key_is_unique,
    )
}

/// The deepest ancestor of `full` that exists now: what a create must leave standing when it takes
/// back the directories it makes below it.
fn deepest_existing_ancestor(full: &std::path::Path) -> Option<std::path::PathBuf> {
    full.ancestors()
        .skip(1)
        .find(|a| std::fs::symlink_metadata(a).is_ok())
        .map(std::path::Path::to_path_buf)
}

/// Removes the directories between `full` and `kept` (the ancestor that existed before the create),
/// deepest first. `remove_dir` fails on a directory that is not empty, so one a racing writer filled
/// stays, and so does everything above it.
fn remove_made_dirs(full: &std::path::Path, kept: &std::path::Path) {
    for dir in full.ancestors().skip(1) {
        if dir == kept || std::fs::remove_dir(dir).is_err() {
            break;
        }
    }
}

/// The error of a create whose catalog write failed with `cause` after `write_new_utf8` published
/// `full`. The file is this call's own, so it is removed here; `cause` stays the error. A file that
/// is already gone (`NotFound`) needs no word. Any other failure of the removal leaves the file on
/// disk with no catalog row, where nothing lists, records or commits it, so the message says so,
/// names the file as `shown` (its `rel_path`) and carries the io error.
fn commit_failed(cause: anyhow::Error, full: &std::path::Path, shown: &str) -> anyhow::Error {
    match std::fs::remove_file(full) {
        Ok(()) => cause,
        Err(removal) if removal.kind() == std::io::ErrorKind::NotFound => cause,
        Err(removal) => cause.context(format!(
            "the catalog commit failed, and the new file {shown} stays on disk with no catalog row: \
             it could not be removed ({removal}); remove it by hand before retrying"
        )),
    }
}

/// The write of [`write_new`] (E6b-R24), once every refusal that needs no row has run: the
/// file is published first with `write_new_utf8` (no clobber, so the first writer of a path wins
/// and a loser writes no row), then rowed by [`record_created_row`] under the
/// catalog lock when the checkout keeps old-catalog rows or `augment` needs one (E6b-R15, R18); a
/// create on a checkout whose rows are not kept writes the file alone. A failure after the publish
/// removes the call's own file with no catalog lock held ([`commit_failed`]) and refuses naming
/// `rel_path`; no text names an absolute path.
///
/// The row facts are read from the published file at its path below the git root (a monorepo
/// subproject's file lies below the project folder), so the row holds the indexer's formula
/// (`derive_metadata`), not the create's fields. The answer is `{"key", "rel_path"}`, with `id` (the
/// row's, or the hash of the file's path when no row is written) only where the key cannot address
/// the file ([`super::written_names`]).
fn write_new_derived(
    ctx: &ToolContext,
    project: &crate::librarian::current_project::CurrentProject,
    full: &std::path::Path,
    rel_path: &str,
    content: &str,
    augment: Option<&AugmentSpec>,
    key_is_unique: bool,
) -> Result<Value> {
    let below_git_root = full
        .strip_prefix(&project.git_root)
        .map(|rel| crate::util::fs::RepoPath::from(rel).into_string())
        .unwrap_or_else(|_| rel_path.to_string());
    // E6b-R11, R15, R18: on a checkout whose old-catalog rows are not kept, the create writes no
    // row unless `augment` needs one (the augmentation lives in the old catalog). Asked before the
    // publish, with no catalog lock held: the rule opens umbrella members with git.
    let writes_row =
        augment.is_some() || super::row_upkeep::old_rows_maintained(ctx, &project.git_root);
    let kept_ancestor = deepest_existing_ancestor(full);
    if let Err(e) = crate::util::fs::write_new_utf8(full, content) {
        // `AlreadyExists` with the leaf present is a path another writer took first; any other
        // `AlreadyExists` is a file where a directory is needed.
        if e.kind() == std::io::ErrorKind::AlreadyExists && full.symlink_metadata().is_ok() {
            return Err(LibrarianRecoverableError::new(format!(
                "path exists: {rel_path}"
            )));
        }
        // The io error can name an absolute path: it is logged, and only its kind is shown.
        tracing::warn!("doc(create) could not write {rel_path}: {e}");
        return Err(LibrarianRecoverableError::with_hint(
            format!("could not write {rel_path}; nothing was written"),
            format!("The file system answered: {}.", e.kind()),
        ));
    }

    // From here the file is this call's own: `write_new_utf8` published it only because the path
    // was free. With no row to write, the id is the one `ensure_old_row` would give it: the hash of
    // the session's path.
    let recorded = if writes_row {
        super::old_row::OldRowFacts::read(ctx, full, &below_git_root, "generated").and_then(
            |facts| {
                let mut cat = ctx.catalog.lock();
                record_created_row(&mut cat, ctx, &facts, augment)
            },
        )
    } else {
        Ok(crate::librarian::ids::artifact_id_from_abs(full))
    };
    let id = match recorded {
        Ok(id) => id,
        Err(e) => {
            // `ensure_old_row`'s refusals name the file by its path already; any other failure is
            // given the name here.
            let e = if e.downcast_ref::<LibrarianRecoverableError>().is_some() {
                e
            } else {
                e.context(format!(
                    "recording the new file {rel_path} in the catalog failed"
                ))
            };
            let e = commit_failed(e, full, rel_path);
            // The directories this call made go with its file (an empty folder shows in no `git status`).
            if let Some(kept) = &kept_ancestor {
                remove_made_dirs(full, kept);
            }
            return Err(e);
        }
    };

    // Asked after the write, with no catalog lock held (the names may run git): neither answer can
    // refuse it.
    let names = super::written_names(ctx, project, full, key_is_unique)
        .unwrap_or_else(|| super::derived_read::DocNames::new(below_git_root, None).unsure());
    let mut out = serde_json::Map::new();
    out.insert("id".into(), json!(id));
    names.put(&mut out);
    Ok(Value::Object(out))
}

/// The row work of a derived create, on the catalog the caller holds and with no transaction open
/// (E6b-R17, R19): [`super::old_row::ensure_old_row`] (its own transaction), then the augmentation
/// in one short transaction ([`finalize_in_tx`]). When the second fails, a row the first inserted is
/// taken back (`artifact::delete_inserted`); a row it found names a file that existed before and
/// stays. Returns the row's id.
fn record_created_row(
    cat: &mut crate::librarian::catalog::Catalog,
    ctx: &ToolContext,
    facts: &super::old_row::OldRowFacts,
    augment: Option<&AugmentSpec>,
) -> Result<String> {
    let ensured = super::old_row::ensure_old_row(cat, ctx, facts)?;
    let finalized = (|| -> Result<()> {
        let tx = cat.conn.unchecked_transaction()?;
        finalize_in_tx(cat, &ensured.id, augment)?;
        tx.commit()?;
        Ok(())
    })();
    let Err(e) = finalized else {
        return Ok(ensured.id);
    };
    if let super::old_row::RowMade::Inserted(row) = &ensured.made {
        if let Err(back) = artifact::delete_inserted(cat, row) {
            return Err(e.context(format!(
                "the new catalog row could not be taken back either ({back:#})"
            )));
        }
    }
    Err(e)
}

/// [`crate::librarian::catalog::augmentation::refuse_taken_prefixes`] over the checkout's index
/// (E6b-R24): the owners are the documents of `project`'s index that declare a prefix, read from
/// their files under the git root (`prefix_owners_among`), so a file the old catalog has no row
/// for still owns its prefix; each owner is named below the git root. A claim of the shared family
/// alone reads no index, so such a create writes on an index that cannot be read.
pub(super) async fn refuse_taken_prefixes_in_index(
    project: &crate::librarian::current_project::CurrentProject,
    declaring: &std::path::Path,
    prefixes: &[String],
) -> Result<()> {
    use crate::librarian::catalog::augmentation;
    if !augmentation::claims_an_owned_prefix(prefixes) {
        return Ok(());
    }
    let git_root = project.git_root.clone();
    let paths = super::get_derived::read_fresh(project, move |fresh| {
        Ok(crate::librarian::derived::query::documents(&fresh.conn)?
            .into_iter()
            .map(|doc| git_root.join(doc.rel_path))
            .collect::<Vec<_>>())
    })
    .await?;
    let owners = augmentation::prefix_owners_among(paths, &project.git_root)?;
    augmentation::refuse_taken_prefixes_among(&owners, declaring, prefixes, &|owner| {
        super::update::shown_below(&project.git_root, owner)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::ArtifactRow;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, in_mixed_umbrella, plain};
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::workspace::Root;
    use std::sync::Arc;
    use tempfile::TempDir;

    /// Make the temp directory `root` an opted-in checkout: its own git repository whose committed
    /// `.gitignore` holds the derived catalog's ignore line (E7c-1, R1). Whatever the test planted
    /// there before is committed with it.
    fn opt_in(root: &std::path::Path) {
        let ignore = format!("{}\n", crate::librarian::derived::guard::IGNORE_LINE);
        crate::librarian::derived::testkit::committed_checkout(root, &[(".gitignore", &ignore)]);
    }

    /// A context over the opted-in checkout `root`, as a session in a stopped checkout (every
    /// member of its umbrellas has opted in, so a create writes no old-catalog row unless
    /// `augment` needs one).
    fn mk_ctx(root: std::path::PathBuf) -> ToolContext {
        opt_in(&root);
        derived_ctx(plain(&root), &[])
    }

    /// [`mk_ctx`] in an umbrella whose other member has not opted in, so the checkout's
    /// old-catalog rows are kept and a create writes its row. The returned temp dir holds that
    /// member and lives as long as the test.
    fn mk_rowed_ctx(root: std::path::PathBuf) -> (TempDir, ToolContext) {
        opt_in(&root);
        in_mixed_umbrella(plain(&root), &[])
    }

    #[tokio::test]
    async fn creates_file_and_row() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());
        let v = call(
            &ctx,
            json!({
                "rel_path": "docs/specs/x.md",
                "kind": "spec", "title": "X", "body": "hello"
            }),
        )
        .await
        .unwrap();
        let path = tmp.path().join("docs/specs/x.md");
        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.starts_with("---\n"));
        assert!(content.contains("title: X"));
        assert_eq!(v["rel_path"], json!("docs/specs/x.md"), "{v}");
        let row = artifact::get(&ctx.catalog.lock(), &id_at(tmp.path(), "docs/specs/x.md"))
            .unwrap()
            .expect("the row is at the id the path gives");
        assert_eq!(row.title.as_deref(), Some("X"));
    }

    async fn assert_failed_catalog_finalization_is_atomic(
        trigger: &str,
        marker: &str,
        worktree: bool,
    ) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let (_member, mut ctx) = mk_rowed_ctx(root.clone());
        call(
            &ctx,
            json!({
                "rel_path": "existing/keeper.md", "kind": "spec",
                "title": "Keeper", "body": "preserve this existing document"
            }),
        )
        .await
        .unwrap();
        // An empty directory the user already had: git tracks none, so nothing but the create's
        // own bookkeeping tells it from one the call made.
        std::fs::create_dir(root.join("kept-empty")).unwrap();
        let keeper_path = root.join("existing/keeper.md");
        let keeper_bytes = std::fs::read(&keeper_path).unwrap();
        if worktree {
            ctx.current_project = Some(std::sync::Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: root.clone(),
                    git_root: root.clone(),
                    main_root: Some(tmp.path().join("main")),
                    umbrella: ctx
                        .current_project
                        .as_deref()
                        .and_then(|p| p.umbrella.clone()),
                },
            ));
        }
        ctx.catalog.lock().conn.execute_batch(trigger).unwrap();
        let args = json!({
            "rel_path": "kept-empty/pending/sub/new.md", "kind": "tracker",
            "title": "New tracker", "body": "new body",
            "augment": {"prompt": "maintain this tracker"}
        });
        let err = call(&ctx, args.clone()).await.unwrap_err();
        assert!(
            err.downcast_ref::<rusqlite::Error>().is_some(),
            "must reach the injected database failure, not a guard or fixture error: {err:#}"
        );
        assert!(format!("{err:#}").contains(marker), "{err:#}");
        let count = |table: &str| -> i64 {
            ctx.catalog
                .lock()
                .conn
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap()
        };
        assert_eq!(
            count("artifact"),
            1,
            "only the existing artifact may remain after {marker}"
        );
        assert_eq!(
            count("artifact_augmentation"),
            0,
            "no half-created augmentation after {marker}"
        );
        // The overlay's registration is not written: a worktree session's create leaves none,
        // failed or not.
        assert_eq!(
            count("worktree_registration"),
            0,
            "no registration after a failed admission"
        );
        assert!(
            !root.join("kept-empty/pending/sub/new.md").exists(),
            "the call's own file is removed when its catalog write fails"
        );
        assert!(
            !root.join("kept-empty/pending").exists(),
            "every directory the call made is removed with its file, deepest first"
        );
        assert!(
            root.join("kept-empty").is_dir(),
            "an empty directory that was there before the call stays"
        );
        assert!(
            root.join("existing").is_dir(),
            "a directory that was there before the call stays"
        );
        assert_eq!(std::fs::read(&keeper_path).unwrap(), keeper_bytes);
        assert!(
            artifact::get(&ctx.catalog.lock(), &id_at(&root, "existing/keeper.md"))
                .unwrap()
                .is_some()
        );

        ctx.catalog
            .lock()
            .conn
            .execute_batch("DROP TRIGGER fail_finalization")
            .unwrap();
        call(&ctx, args).await.unwrap();
        assert!(root.join("kept-empty/pending/sub/new.md").is_file());
        assert_eq!(count("artifact"), 2);
        assert_eq!(count("artifact_augmentation"), 1);
        assert_eq!(count("worktree_registration"), 0);
        let id = id_at(&root, "kept-empty/pending/sub/new.md");
        let slug: Option<String> = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT slug FROM artifact WHERE id = ?1", [&id], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(slug.as_deref(), Some("new-tracker"));
        let augmentation = crate::librarian::catalog::augmentation::get(&ctx.catalog.lock(), &id)
            .unwrap()
            .unwrap();
        assert_eq!(augmentation.prompt, "maintain this tracker");
        assert_eq!(std::fs::read(&keeper_path).unwrap(), keeper_bytes);
    }

    #[tokio::test]
    async fn failed_slug_finalization_leaves_no_partial_create() {
        for worktree in [false, true] {
            assert_failed_catalog_finalization_is_atomic(
                "CREATE TRIGGER fail_finalization BEFORE UPDATE OF slug ON artifact
             BEGIN SELECT RAISE(ABORT, 'simulated slug failure'); END;",
                "simulated slug failure",
                worktree,
            )
            .await;
        }
    }

    #[tokio::test]
    async fn failed_augmentation_finalization_leaves_no_partial_create() {
        for worktree in [false, true] {
            assert_failed_catalog_finalization_is_atomic(
                "CREATE TRIGGER fail_finalization BEFORE INSERT ON artifact_augmentation
             BEGIN SELECT RAISE(ABORT, 'simulated augmentation failure'); END;",
                "simulated augmentation failure",
                worktree,
            )
            .await;
        }
    }

    /// A failure of the row's own insert in a worktree session leaves no row, no augmentation and
    /// no file: the row is made in a worktree as anywhere, with nothing beside it to roll back.
    #[tokio::test]
    async fn failed_row_insert_in_a_worktree_leaves_no_partial_create() {
        assert_failed_catalog_finalization_is_atomic(
            "CREATE TRIGGER fail_finalization BEFORE INSERT ON artifact
         WHEN NEW.abs_path LIKE '%pending/sub/new.md'
         BEGIN SELECT RAISE(ABORT, 'simulated row failure'); END;",
            "simulated row failure",
            true,
        )
        .await;
    }

    /// The frontmatter value of `key` in a created file, or `None` when the key is absent.
    fn frontmatter_value(content: &str, key: &str) -> Option<String> {
        let prefix = format!("{key}: ");
        content
            .lines()
            .skip(1)
            .take_while(|l| *l != "---")
            .find_map(|l| l.strip_prefix(&prefix).map(|v| v.trim().to_string()))
    }

    /// `tests/issue_frontmatter.rs` requires `opened: YYYY-MM-DD` on a bug file dated 2026-09-24
    /// or later, and `doc(create)` neither wrote nor asked for it, so the failure surfaced at gate
    /// time in another session (twice on 2026-10-30). The server knows the creation date, so it
    /// writes it.
    ///
    /// See `docs/issues/2026-10-30-doc-create-for-a-bug-file-does-not-stamp-or-require-opened-so-the-frontmatter-gate-fails-in-another-session.md`.
    #[tokio::test]
    async fn a_bug_created_without_opened_is_stamped_with_todays_date() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        // Read the date on both sides of the call, so a run across midnight UTC is not a flake.
        let before = chrono::Utc::now().format("%Y-%m-%d").to_string();
        call(
            &ctx,
            json!({
                "rel_path": "docs/issues/2026-10-31-x.md",
                "kind": "bug", "title": "X", "body": "# BUG: x"
            }),
        )
        .await
        .unwrap();
        let after = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let content =
            std::fs::read_to_string(tmp.path().join("docs/issues/2026-10-31-x.md")).unwrap();
        let opened = frontmatter_value(&content, "opened")
            .unwrap_or_else(|| panic!("no `opened` in the created bug file:\n{content}"));
        assert!(
            opened == before || opened == after,
            "opened {opened:?} is neither {before} nor {after}"
        );
    }

    /// A caller-supplied `opened` is the caller's fact (a bug filed late for an earlier
    /// observation), so the stamp must not overwrite it.
    #[tokio::test]
    async fn a_supplied_opened_on_a_bug_is_kept() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        call(
            &ctx,
            json!({
                "rel_path": "docs/issues/2026-10-31-y.md",
                "kind": "bug", "title": "Y", "body": "# BUG: y",
                "extra": {"opened": "2026-01-02"}
            }),
        )
        .await
        .unwrap();
        let content =
            std::fs::read_to_string(tmp.path().join("docs/issues/2026-10-31-y.md")).unwrap();
        assert_eq!(
            frontmatter_value(&content, "opened").as_deref(),
            Some("2026-01-02"),
            "{content}"
        );
    }

    /// Only a bug carries `opened`. A spec or a tracker has no such field in its schema, and a
    /// stamp there would be an unasked-for key in every artifact of every kind.
    #[tokio::test]
    async fn a_non_bug_kind_is_not_stamped_with_opened() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        call(
            &ctx,
            json!({
                "rel_path": "docs/specs/z.md",
                "kind": "spec", "title": "Z", "body": "hello"
            }),
        )
        .await
        .unwrap();
        let content = std::fs::read_to_string(tmp.path().join("docs/specs/z.md")).unwrap();
        assert_eq!(frontmatter_value(&content, "opened"), None, "{content}");
    }

    /// `tests/issue_frontmatter.rs` refuses a bug whose `opened` is not `YYYY-MM-DD`. A supplied
    /// value is kept as given (see `a_supplied_opened_on_a_bug_is_kept`), so a malformed one would
    /// reach the file and fail the gate in another session. The create must refuse it, and a
    /// refusal must leave no file behind.
    ///
    /// See `docs/issues/archive/2026-10-31-doc-create-accepts-a-malformed-opened-on-a-bug-so-the-frontmatter-gate-fails-in-another-session.md`.
    #[tokio::test]
    async fn a_malformed_opened_on_a_bug_is_refused_and_writes_no_file() {
        for (i, bad) in [
            json!("yesterday"),
            json!("2026/10/17"),
            json!("2026-1-2"),
            json!("2026-13-45"),
            json!(20261017),
            json!(null),
        ]
        .into_iter()
        .enumerate()
        {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            let rel = format!("docs/issues/2026-10-31-bad{i}.md");
            let result = call(
                &ctx,
                json!({
                    "rel_path": rel,
                    "kind": "bug", "title": "B", "body": "# BUG: b",
                    "extra": {"opened": bad}
                }),
            )
            .await;
            assert!(result.is_err(), "opened {bad} was accepted");
            assert!(
                !tmp.path().join(&rel).exists(),
                "a refused create left {rel} on disk"
            );
        }
    }

    /// The check is about the bug schema's `opened`. Another kind may carry an `opened` key of its
    /// own meaning, and refusing it there would be an unasked-for rule on every kind.
    #[tokio::test]
    async fn a_non_date_opened_on_a_non_bug_kind_is_not_refused() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        call(
            &ctx,
            json!({
                "rel_path": "docs/specs/w.md",
                "kind": "spec", "title": "W", "body": "hello",
                "extra": {"opened": "soon"}
            }),
        )
        .await
        .unwrap();
    }
    /// `call` used to run `create_dir_all(parent)` before the validators that can still refuse, so a
    /// refused create left the new, empty directory behind: no file and no row, but a changed
    /// tree. The directory is now built just before the file is written, so every refusal must
    /// leave the tree as it found it. Each case names a different validator and a directory
    /// that does not exist yet.
    ///
    /// See `docs/issues/archive/2026-10-31-a-refused-doc-create-leaves-the-empty-parent-directory-it-already-made.md`.
    #[tokio::test]
    async fn a_refused_create_does_not_leave_the_parent_directory_it_would_have_made() {
        let cases = [
            (
                "bad_opened",
                json!({"kind": "bug", "body": "# BUG: b", "extra": {"opened": "yesterday"}}),
            ),
            (
                "leading_frontmatter",
                json!({"kind": "spec", "body": "---\nkey: v\n---\n\ntext"}),
            ),
            (
                "bad_status",
                json!({"kind": "bug", "body": "# BUG: b", "status": "not-a-status"}),
            ),
        ];
        for (name, mut args) in cases {
            let tmp = TempDir::new().unwrap();
            let ctx = mk_ctx(tmp.path().to_path_buf());
            args["title"] = json!("T");
            args["rel_path"] = json!(format!("fresh-{name}/deeper/x.md"));
            let result = call(&ctx, args).await;
            assert!(result.is_err(), "{name}: the create was accepted");
            assert!(
                !tmp.path().join(format!("fresh-{name}")).exists(),
                "{name}: a refused create left its new parent directory on disk"
            );
        }
    }

    // ---- a create never lands outside the repository root through a symbolic link ------------
    //
    // `docs/issues/2026-10-17-doc-create-on-a-dangling-symlink-creates-a-file-outside-the-root.md`
    // plus its wider form: `validate_rel_path` checks only the spelling of `rel_path`. Victims live
    // in a SEPARATE `TempDir` bound to a local (an inline temporary would drop and leave a link
    // dangling). Unix-only: links.

    #[cfg(unix)]
    #[tokio::test]
    async fn create_refuses_a_dangling_leaf_link_instead_of_creating_its_target_outside_the_root() {
        let outside = TempDir::new().unwrap();
        let target = outside.path().join("never-created.md");
        let root = TempDir::new().unwrap();
        std::os::unix::fs::symlink(&target, root.path().join("dangling.md")).unwrap();
        let ctx = mk_ctx(root.path().to_path_buf());
        // Precondition: the shape `Path::exists` misreports as absent.
        assert!(!root.path().join("dangling.md").exists());

        let err = call(
            &ctx,
            json!({"rel_path": "dangling.md", "kind": "spec",
                   "title": "T", "body": "CREATED-BY-DOC-CREATE"}),
        )
        .await
        .expect_err("a dangling link is an existing path");

        assert!(format!("{err:#}").contains("symbolic link"), "{err:#}");
        assert!(
            !target.exists(),
            "doc(create) must not create the link's target outside the root"
        );
        assert!(std::fs::symlink_metadata(root.path().join("dangling.md"))
            .unwrap()
            .file_type()
            .is_symlink());
    }

    /// A link to an EXISTING outside file was already refused (`exists()` is true); pinned so the
    /// dangling fix cannot regress it by switching predicates. The fresh path is the control.
    #[cfg(unix)]
    #[tokio::test]
    async fn create_still_refuses_a_link_to_an_existing_file_and_still_creates_a_fresh_path() {
        let outside = TempDir::new().unwrap();
        let victim = outside.path().join("elsewhere.md");
        std::fs::write(&victim, "VICTIM\n").unwrap();
        let root = TempDir::new().unwrap();
        std::os::unix::fs::symlink(&victim, root.path().join("outward.md")).unwrap();
        let ctx = mk_ctx(root.path().to_path_buf());

        let err = call(
            &ctx,
            json!({"rel_path": "outward.md", "kind": "spec",
                   "title": "T", "body": "b"}),
        )
        .await
        .expect_err("an existing path is refused");
        assert!(format!("{err:#}").contains("path exists"), "{err:#}");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "VICTIM\n");

        call(
            &ctx,
            json!({"rel_path": "fresh.md", "kind": "spec",
                   "title": "T", "body": "b"}),
        )
        .await
        .unwrap();
        assert!(root.path().join("fresh.md").is_file());
    }

    /// The parent-directory form: `esc/new.md` with `esc` an in-root link to a directory OUTSIDE
    /// the root has no `..` and no leading `/`, so it passed `validate_rel_path`, and no dangling
    /// link is involved, so the leaf check alone cannot close it.
    #[cfg(unix)]
    #[tokio::test]
    async fn create_refuses_a_path_through_a_symlinked_directory_that_leaves_the_root() {
        let outside = TempDir::new().unwrap();
        let root = TempDir::new().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("esc")).unwrap();
        let (_member, ctx) = mk_rowed_ctx(root.path().to_path_buf());

        let err = call(
            &ctx,
            json!({"rel_path": "esc/new.md", "kind": "spec",
                   "title": "T", "body": "CREATED-OUTSIDE"}),
        )
        .await
        .expect_err("a create through a link to an outside directory must be refused");

        assert!(
            format!("{err:#}").contains("outside the repository root"),
            "{err:#}"
        );
        assert!(
            !outside.path().join("new.md").exists(),
            "nothing may be created in the directory the link points at"
        );
        let rows: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "no catalog row for a file that was never created");
    }

    /// The same escape one directory deeper, through directories that do not exist yet:
    /// `create_dir_all` would BUILD `outside/sub/deeper` before anything was refused. The refusal
    /// has to precede it, so the outside directory is left exactly as it was.
    #[cfg(unix)]
    #[tokio::test]
    async fn create_refuses_a_missing_subdirectory_below_a_symlinked_ancestor_before_building_it() {
        let outside = TempDir::new().unwrap();
        let root = TempDir::new().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("esc")).unwrap();
        let ctx = mk_ctx(root.path().to_path_buf());

        let err = call(
            &ctx,
            json!({"rel_path": "esc/sub/deeper/new.md", "kind": "spec",
                   "title": "T", "body": "CREATED-OUTSIDE"}),
        )
        .await
        .expect_err("a create below a symlinked ancestor must be refused");

        assert!(
            format!("{err:#}").contains("outside the repository root"),
            "{err:#}"
        );
        assert!(
            !outside.path().join("sub").exists(),
            "the refusal must come BEFORE create_dir_all builds directories outside the root"
        );
    }

    /// The controls the containment check must not break: a nested path in an ordinary
    /// directory, a not-yet-existing nested path, and a directory link whose target is INSIDE the
    /// root all still create. Without them "refuse every create with a parent" passes the two
    /// tests above.
    #[cfg(unix)]
    #[tokio::test]
    async fn create_still_works_under_real_directories_and_under_a_link_that_stays_inside() {
        let root = TempDir::new().unwrap();
        std::fs::create_dir_all(root.path().join("docs/real")).unwrap();
        std::os::unix::fs::symlink(root.path().join("docs/real"), root.path().join("alias"))
            .unwrap();
        let ctx = mk_ctx(root.path().to_path_buf());

        for (rel, landed) in [
            ("docs/real/a.md", "docs/real/a.md"),
            ("docs/fresh/deeper/b.md", "docs/fresh/deeper/b.md"),
            ("alias/c.md", "docs/real/c.md"),
        ] {
            call(
                &ctx,
                json!({"rel_path": rel, "kind": "spec", "title": "T", "body": "b"}),
            )
            .await
            .unwrap_or_else(|e| panic!("{rel} must still be created: {e:#}"));
            assert!(root.path().join(landed).is_file(), "{rel} -> {landed}");
        }
    }

    /// The root itself reached through a link (`/tmp` -> `/private/tmp` on macOS is the everyday
    /// case): the target is canonicalized, so the ROOT must be resolved the same way or every
    /// legitimate create is refused as "outside". The mutation that skips the root's resolution
    /// survived the other tests, none of which has a symlinked root.
    #[cfg(unix)]
    #[tokio::test]
    async fn create_still_works_when_the_repo_root_is_itself_a_symlink() {
        let real = TempDir::new().unwrap();
        let holder = TempDir::new().unwrap();
        let root_link = holder.path().join("repo");
        std::os::unix::fs::symlink(real.path(), &root_link).unwrap();
        let ctx = mk_ctx(root_link);

        call(
            &ctx,
            json!({"rel_path": "docs/new/a.md", "kind": "spec",
                   "title": "T", "body": "b"}),
        )
        .await
        .expect("a create under a symlinked root stays inside it");

        assert!(real.path().join("docs/new/a.md").is_file());
    }

    /// `validate_rel_path` ran on the RAW string and `normalize_rel_path` after it, so on Unix
    /// `a\..\..\escaped.md` (a backslash is an ordinary name character there) passed validation
    /// and became `a/../../escaped.md`. The containment check refused it, but with a message that
    /// blamed a symlink that does not exist. Normalise first, so the validator sees the path
    /// that will be used and the refusal names the real cause.
    #[tokio::test]
    async fn create_validates_the_rel_path_it_will_actually_use() {
        let root = TempDir::new().unwrap();
        let ctx = mk_ctx(root.path().to_path_buf());

        let err = call(
            &ctx,
            json!({"rel_path": "a\\..\\..\\escaped.md", "kind": "spec",
                   "title": "T", "body": "b"}),
        )
        .await
        .expect_err("a backslash-spelled `..` is still a `..`");

        let text = format!("{err:#}");
        assert!(text.contains("must not contain `..`"), "{text}");
        assert!(
            !text.contains("symbolic link"),
            "no link is involved, so the refusal must not claim one: {text}"
        );
    }

    /// `validate_rel_path` rejects `..`, so this is defence in depth, but the property is the
    /// reason the check exists at all: below an existing ancestor, `missing/../../x` is KEPT
    /// as written, and `starts_with` is component-wise, so it still matches the root while the
    /// OS would resolve it one level above. Refused rather than trusted.
    #[test]
    fn an_unresolved_dotdot_below_an_existing_ancestor_is_refused_not_trusted() {
        let root = TempDir::new().unwrap();
        let escaping = root.path().join("missing/../../escaped.md");
        assert!(
            crate::librarian::util::refuse_path_outside_root(&escaping, root.path(), "create")
                .is_err(),
            "a path whose `..` could not be resolved must be refused"
        );
        // Control: a plain nested path that does not exist yet is inside the root.
        assert!(crate::librarian::util::refuse_path_outside_root(
            &root.path().join("a/b/c.md"),
            root.path(),
            "create"
        )
        .is_ok());
    }

    #[tokio::test]
    async fn create_mints_a_slug_for_the_new_artifact() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());
        call(
            &ctx,
            json!({
                "rel_path": "docs/specs/x.md",
                "kind": "spec", "title": "X Spec", "body": "hello"
            }),
        )
        .await
        .unwrap();
        let id = id_at(tmp.path(), "docs/specs/x.md");
        let slug: Option<String> = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT slug FROM artifact WHERE id = ?1", [&id], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            slug.as_deref(),
            Some("x-spec"),
            "create() must mint a slug immediately, not leave it for a manual doctor sweep"
        );
    }

    /// A new bug must land in the answer to "what's open?". The two vocabularies are
    /// disjoint, and defaulting `kind: bug` to the tracker default `draft` put the row
    /// outside `find(kind="bug", status="open")` — so a bug written, committed and cited
    /// was still absent from the ledger, with nothing to notice it.
    #[tokio::test]
    async fn new_bug_defaults_to_open_and_a_new_tracker_still_defaults_to_draft() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());

        call(
            &ctx,
            json!({
                "rel_path": "docs/issues/2026-01-01-x.md",
                "kind": "bug", "title": "B", "body": "b"
            }),
        )
        .await
        .unwrap();

        // Read back through the catalog, which is what the triage query reads.
        let row = artifact::get(
            &ctx.catalog.lock(),
            &id_at(tmp.path(), "docs/issues/2026-01-01-x.md"),
        )
        .unwrap()
        .expect("bug row present");
        assert_eq!(
            row.status, "open",
            "a new bug must be `open`, not the tracker default"
        );

        // Over-match guard: the tracker default is unchanged. Without this the fix could
        // have been \"default everything to open\", which breaks the tracker vocabulary.
        call(
            &ctx,
            json!({
                "rel_path": "docs/trackers/t.md",
                "kind": "tracker", "title": "T", "body": "t"
            }),
        )
        .await
        .unwrap();
        let trow = artifact::get(
            &ctx.catalog.lock(),
            &id_at(tmp.path(), "docs/trackers/t.md"),
        )
        .unwrap()
        .expect("tracker row present");
        assert_eq!(trow.status, "draft", "tracker default must not change");
    }

    /// An out-of-vocabulary bug status is refused rather than stored, because the harm it
    /// causes is invisible: the row simply fails to match a query someone runs later.
    #[tokio::test]
    async fn an_out_of_vocabulary_bug_status_is_refused() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        let err = call(
            &ctx,
            json!({
                "rel_path": "docs/issues/2026-01-01-y.md",
                "kind": "bug", "title": "Y", "body": "y", "status": "draft"
            }),
        )
        .await
        .expect_err("`draft` is a tracker status, not a bug status");
        let msg = err.to_string();
        assert!(msg.contains("not a bug status"), "got: {msg}");
        // The message must name the alternatives, or the caller has to go read a guide.
        assert!(msg.contains("investigating"), "got: {msg}");

        // Over-match guard: every documented bug status is still accepted.
        for (i, s) in BUG_STATUSES.iter().enumerate() {
            call(
                &ctx,
                json!({
                    "rel_path": format!("docs/issues/2026-01-01-ok-{i}.md"),
                    "kind": "bug", "title": "OK", "body": "ok", "status": s
                }),
            )
            .await
            .unwrap_or_else(|e| panic!("{s} should be accepted: {e}"));
        }
    }
    /// The write-path rule, end to end through `doc(create)`. The unit tests in `requirements.rs` prove
    /// the rule; this proves the tool CALLS it, and that a refusal comes before any write, so it leaves no
    /// file for the next reindex to catalog and no row behind.
    ///
    /// Kills: the call being dropped from `call()`; the call moving AFTER the file write or the catalog
    /// upsert; the call applying to a kind the policy does not name.
    #[tokio::test]
    async fn a_bug_that_breaks_the_project_requirements_is_refused_before_anything_is_written() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".codescout")).unwrap();
        std::fs::write(
            tmp.path().join(".codescout/requirements.toml"),
            "[[require]]\nkind = \"bug\"\ntag_prefix = \"cluster/\"\ntag_values_from = [\"ledger.md\"]\n\
             tag_declared_by = \"**Slug:**\"\nsections = [\"Class fit\"]\nmin_section_chars = 40\n",
        )
        .unwrap();
        std::fs::write(tmp.path().join("ledger.md"), "**Slug:** `cluster/alpha`\n").unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());
        let rel = "docs/issues/2026-10-16-x.md";

        let err = call(
            &ctx,
            json!({
                "rel_path": rel, "kind": "bug", "title": "X",
                "body": "# BUG: x\n\n## Summary\n\ns\n", "tags": ["cluster/alpha"]
            }),
        )
        .await
        .expect_err("a bug with no `## Class fit` section must be refused");
        assert!(err.to_string().contains("## Class fit"), "got: {err}");
        assert!(
            !tmp.path().join(rel).exists(),
            "a refused create must not leave a file behind"
        );
        let rows: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            rows, 0,
            "a refused create must not leave a catalog row behind"
        );

        // The same bug WITH the section is created: the rule refuses the gap, not the kind.
        let body = "# BUG: x\n\n## Class fit\n\nthe selector covers one of the two forms the population has\n";
        call(
            &ctx,
            json!({
                "rel_path": rel, "kind": "bug", "title": "X",
                "body": body, "tags": ["cluster/alpha"]
            }),
        )
        .await
        .expect("a complete bug is created");
        assert!(tmp.path().join(rel).exists());

        // Over-match guard: a kind the policy does not name is untouched.
        call(
            &ctx,
            json!({
                "rel_path": "docs/trackers/t.md",
                "kind": "tracker", "title": "T", "body": "t"
            }),
        )
        .await
        .expect("a tracker is not subject to the bug policy");
    }

    #[test]
    fn taken_is_an_accepted_bug_status() {
        assert!(
            BUG_STATUSES.contains(&"taken"),
            "`taken` must be creatable; BUG_STATUSES = {BUG_STATUSES:?}"
        );
    }

    #[tokio::test]
    async fn refuses_if_file_exists() {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/x.md"), "").unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let err = call(
            &ctx,
            json!({
                "rel_path": "docs/x.md",
                "kind": "doc", "title": "X", "body": "hi"
            }),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("path exists"));
    }

    #[tokio::test]
    async fn create_does_not_leave_orphan_file_when_upsert_fails() {
        // BUG-058: if the artifact upsert fails after the file has been written, future create
        // calls bail with "path exists" even though the artifact is not in the DB. The file is
        // published first and rowed after, so a failed row write must take the file back.
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());

        // Force every artifact INSERT to abort, simulating the constraint
        // violation that BUG-058 reported under partial v6 migration state.
        ctx.catalog
            .lock()
            .conn
            .execute_batch(
                "CREATE TRIGGER fail_artifact BEFORE INSERT ON artifact \
                 BEGIN SELECT RAISE(ABORT, 'simulated upsert failure'); END;",
            )
            .unwrap();

        let result = call(
            &ctx,
            json!({
                "rel_path": "docs/orphan.md",
                "kind": "doc", "title": "X", "body": "hi"
            }),
        )
        .await;

        assert!(result.is_err(), "upsert must fail with abort trigger");
        let target = tmp.path().join("docs/orphan.md");
        assert!(
            !target.exists(),
            "no orphan file must remain after failed upsert: {}",
            target.display()
        );
    }

    /// A parent directory the process cannot write into makes the disk write fail AFTER the catalog
    /// row exists (the row is written first, BUG-058). The failure must take the row back: a row
    /// whose file is missing, or empty after a full disk, is the state of bug d7a454028d809985 /
    /// 22ae2baefdfdd73a.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_failed_disk_write_leaves_neither_a_catalog_row_nor_an_augmentation() {
        use std::os::unix::fs::PermissionsExt;
        if crate::util::private_dir::effective_uid() == 0 {
            return; // root ignores the mode bits, so the write cannot be made to fail this way
        }
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let docs = tmp.path().join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o555)).unwrap();

        let result = call(
            &ctx,
            json!({
                "rel_path": "docs/ro.md",
                "kind": "tracker", "title": "X", "body": "hi",
                "augment": { "prompt": "p" }
            }),
        )
        .await;

        // Restore the mode before any assertion can panic, so TempDir can clean up.
        std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err(), "the disk write must fail: {result:?}");
        let count = |table: &str| -> i64 {
            ctx.catalog
                .lock()
                .conn
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(count("artifact"), 0, "the catalog row must be taken back");
        assert_eq!(
            count("artifact_augmentation"),
            0,
            "the augmentation row must go with it"
        );
        assert!(!docs.join("ro.md").exists());
    }

    /// A failed disk write leaves no catalog row: the file is published before any row is written,
    /// so the failure comes before the catalog is touched, and the refusal says nothing was
    /// written.
    #[tokio::test]
    async fn a_failed_disk_write_leaves_no_row_and_says_nothing_was_written() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        // A regular file cannot be a parent directory, even for root. The path validators admit
        // this in-root spelling; the directory step fails before any catalog write.
        let blocker = tmp.path().join("blocked");
        std::fs::write(&blocker, "keep me").unwrap();

        let err = call(
            &ctx,
            json!({
                "rel_path": "blocked/new.md",
                "kind": "tracker", "title": "X", "body": "hi",
                "augment": { "prompt": "p" }
            }),
        )
        .await
        .unwrap_err();

        let count = |table: &str| -> i64 {
            ctx.catalog
                .lock()
                .conn
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(count("artifact"), 0);
        assert_eq!(count("artifact_augmentation"), 0);
        assert_eq!(std::fs::read_to_string(&blocker).unwrap(), "keep me");
        // The refusal names the document by its `rel_path`, says nothing was written, and names no
        // absolute path (E4a-R10).
        let message = format!("{err:#}");
        assert!(
            err.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "{message}"
        );
        assert!(
            message.contains("could not write blocked/new.md; nothing was written"),
            "{message}"
        );
        assert!(
            !message.contains(&tmp.path().display().to_string()),
            "{message}"
        );
    }

    /// A file that appears at the path after the existence check, and before the publish, is the
    /// winner. The loser is refused, the winner's bytes stay, and the catalog holds no row for
    /// the loser. Without the no-clobber publish the loser's plain write replaced the file.
    #[tokio::test]
    async fn a_file_planted_after_the_check_is_refused_and_left_unchanged() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let full = tmp.path().join("docs/x.md");
        let _planted = crate::util::fs::set_before_publish(|p| {
            std::fs::write(p, "RACER").unwrap();
        });

        let err = call(
            &ctx,
            json!({
                "rel_path": "docs/x.md",
                "kind": "tracker", "title": "LOSER", "body": "hi",
                "augment": { "prompt": "p" }
            }),
        )
        .await
        .unwrap_err();

        assert!(
            err.downcast_ref::<LibrarianRecoverableError>()
                .is_some_and(|r| r.message.starts_with("path exists:")),
            "must be the recoverable `path exists:` refusal: {err:#}"
        );
        assert_eq!(std::fs::read_to_string(&full).unwrap(), "RACER");
        let count = |table: &str| -> i64 {
            ctx.catalog
                .lock()
                .conn
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(count("artifact"), 0, "the loser must leave no row");
        assert_eq!(count("artifact_augmentation"), 0);
    }

    /// The row id is `sha256(abs_path)`, so a loser that wrote its row would land on the winner's
    /// id. The loser's publish is refused first and it writes no row; the winner's row is compared
    /// field by field after the refused call.
    #[tokio::test]
    async fn the_loser_of_a_race_does_not_touch_the_winners_row() {
        use crate::librarian::catalog::artifact;
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());
        let full = tmp.path().join("docs/x.md");
        let mut winner = exclusive_row(&full, "WINNER BYTES", 1);
        winner.title = Some("WINNER".into());
        artifact::upsert(&ctx.catalog.lock(), &winner).unwrap();
        let _planted = crate::util::fs::set_before_publish(|p| {
            std::fs::write(p, "WINNER BYTES").unwrap();
        });

        call(
            &ctx,
            json!({
                "rel_path": "docs/x.md",
                "kind": "tracker", "title": "LOSER", "body": "hi"
            }),
        )
        .await
        .unwrap_err();

        let after = artifact::get(&ctx.catalog.lock(), &winner.id)
            .unwrap()
            .expect("the winner's row must still exist");
        assert_eq!(after.title.as_deref(), Some("WINNER"));
        assert_eq!(after.file_sha256, winner.file_sha256);
        assert_eq!(after.created_at, winner.created_at);
        assert_eq!(std::fs::read_to_string(&full).unwrap(), "WINNER BYTES");
    }

    /// When the COMMIT fails after the file was published, the file this call made is removed,
    /// so a failed create leaves neither row nor file. The failure is a deferred foreign-key
    /// violation: every statement and the file write succeed, and only the commit fails (a
    /// statement-time trigger would fire before the publish and prove nothing).
    #[tokio::test]
    async fn a_commit_failure_removes_the_file_this_call_published() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());
        ctx.catalog
            .lock()
            .conn
            .execute_batch(
                "CREATE TABLE commit_tripwire(
                     missing TEXT REFERENCES artifact(id) DEFERRABLE INITIALLY DEFERRED
                 );
                 CREATE TRIGGER commit_tripwire_trg AFTER INSERT ON artifact
                 BEGIN
                     INSERT INTO commit_tripwire(missing) VALUES ('no-such-artifact');
                 END;",
            )
            .unwrap();

        call(
            &ctx,
            json!({
                "rel_path": "docs/x.md",
                "kind": "tracker", "title": "X", "body": "hi"
            }),
        )
        .await
        .unwrap_err();

        assert!(
            !tmp.path().join("docs/x.md").exists(),
            "the published file must be removed when the commit fails"
        );
        let rows: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0);
    }

    /// A real failure of `COMMIT`: a deferred foreign-key violation, which every statement before it
    /// survives.
    fn a_failed_commit() -> rusqlite::Error {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE parent(id TEXT PRIMARY KEY);
             CREATE TABLE child(p TEXT REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED);",
        )
        .unwrap();
        let tx = conn.unchecked_transaction().unwrap();
        tx.execute("INSERT INTO child(p) VALUES ('none')", [])
            .unwrap();
        tx.commit().unwrap_err()
    }

    /// Gives a directory its mode back when dropped, so the temp dir can be cleaned up after a failed
    /// assertion.
    #[cfg(unix)]
    struct RestoreMode(std::path::PathBuf, u32);

    #[cfg(unix)]
    impl Drop for RestoreMode {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(self.1));
        }
    }

    /// A commit that failed after the file was published: a file that goes is not mentioned, and a
    /// file that is already gone is not an error of its own.
    #[test]
    fn a_failed_commit_removes_the_published_file_and_returns_the_commit_error_alone() {
        let tmp = TempDir::new().unwrap();
        let full = tmp.path().join("x.md");
        std::fs::write(&full, "new").unwrap();

        let err = commit_failed(a_failed_commit().into(), &full, &full.display().to_string());
        assert!(!full.exists(), "the file is removed");
        assert!(err.downcast_ref::<rusqlite::Error>().is_some(), "{err:#}");
        assert!(!format!("{err:#}").contains("stays on disk"), "{err:#}");

        // The file is gone already: the same, with no word of a removal.
        let err = commit_failed(a_failed_commit().into(), &full, &full.display().to_string());
        assert!(err.downcast_ref::<rusqlite::Error>().is_some(), "{err:#}");
        assert!(!format!("{err:#}").contains("stays on disk"), "{err:#}");
    }

    // mutation: the removal is `let _ = std::fs::remove_file(..)` again, so a file that stays on disk
    // with no catalog row is not in the error.
    #[cfg(unix)]
    #[test]
    fn a_failed_commit_whose_file_cannot_be_removed_names_the_file_and_keeps_the_commit_error() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join("docs");
        std::fs::create_dir_all(&dir).unwrap();
        let full = dir.join("x.md");
        std::fs::write(&full, "new").unwrap();
        // A directory that cannot be written to: its entries cannot be removed.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        let _restore = RestoreMode(dir.clone(), 0o700);
        if std::fs::File::create(dir.join("probe")).is_ok() {
            eprintln!("skipped: the mode of a directory does not bind this user (root)");
            return;
        }

        let err = commit_failed(a_failed_commit().into(), &full, &full.display().to_string());

        assert!(
            full.exists(),
            "the removal failed, so the file is still there"
        );
        let message = format!("{err:#}");
        assert!(
            message.contains(&format!(
                "the new file {} stays on disk with no catalog row",
                full.display()
            )),
            "{message}"
        );
        assert!(message.contains("could not be removed"), "{message}");
        assert!(
            message.contains("Permission denied"),
            "the io error: {message}"
        );
        assert!(
            err.downcast_ref::<rusqlite::Error>().is_some(),
            "the commit error stays the cause: {message}"
        );
        assert!(
            message.contains("FOREIGN KEY constraint failed"),
            "the commit error is in the chain: {message}"
        );
    }

    #[tokio::test]
    async fn rejects_parent_dir_traversal() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let err = call(
            &ctx,
            json!({
                "rel_path": "../escape.md",
                "kind": "doc", "title": "X", "body": "hi"
            }),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains(".."), "got: {err}");
    }

    #[tokio::test]
    async fn rejects_absolute_path() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let err = call(
            &ctx,
            json!({
                "rel_path": "/etc/passwd",
                "kind": "doc", "title": "X", "body": "hi"
            }),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("relative"), "got: {err}");
    }

    #[tokio::test]
    async fn create_with_augment_writes_augmentation_row() {
        use crate::librarian::catalog::augmentation;
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        call(
            &ctx,
            json!({
                "rel_path": "trackers/my-tracker.md",
                "kind": "tracker",
                "title": "My Tracker",
                "body": "initial body",
                "status": "active",
                "augment": {
                    "prompt": "Keep this tracker up to date."
                }
            }),
        )
        .await
        .unwrap();

        let id = id_at(tmp.path(), "trackers/my-tracker.md");
        let cat = ctx.catalog.lock();
        let aug = augmentation::get(&cat, &id).unwrap();
        assert!(aug.is_some(), "augmentation row must be created");
        let aug = aug.unwrap();
        assert_eq!(aug.prompt, "Keep this tracker up to date.");
    }

    /// BL-18. `augment` accepted only `prompt` + `params`; the other five
    /// augmentation fields were hardcoded to None/false at the insert, and serde
    /// silently dropped them on the way in. The call still returned success, so a
    /// tracker "created atomically with its augmentation" was half-configured with
    /// nothing saying so — a missing `entry_collection`
    /// makes `entry_filter` fail with a message about a different problem.
    ///
    /// Mutation caught: re-pinning any of these to a literal at the insert.
    #[tokio::test]
    async fn create_augment_accepts_the_full_augmentation_shape() {
        use crate::librarian::catalog::augmentation;
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        call(
            &ctx,
            json!({
                "rel_path": "trackers/full.md",
                "kind": "tracker",
                "title": "Full",
                "body": "b",
                "status": "active",
                "augment": {
                    "prompt": "p",
                    "params_schema": {"type": "object"},
                    "append_mode": true,
                    "history_cap": 12
                }
            }),
        )
        .await
        .unwrap();

        let id = id_at(tmp.path(), "trackers/full.md");
        let cat = ctx.catalog.lock();
        let aug = augmentation::get(&cat, &id)
            .unwrap()
            .expect("augmentation row");

        assert!(aug.params_schema.is_some(), "params_schema must persist");
        assert!(aug.append_mode, "append_mode must persist");
        assert_eq!(aug.history_cap, Some(12));
    }

    /// The other half: a typo inside `augment` must fail loudly. `update`'s `patch`
    /// already rejects unknown keys by naming the valid ones; `create` silently
    /// discarded them, so the same user error was self-correcting on one write
    /// surface and silent data loss on its sibling.
    #[tokio::test]
    async fn create_augment_rejects_an_unknown_field() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        let err = call(
            &ctx,
            json!({
                "rel_path": "trackers/typo.md",
                "kind": "tracker",
                "title": "Typo",
                "body": "b",
                "augment": { "prompt": "p", "render_tempalte": "oops" }
            }),
        )
        .await
        .expect_err("an unknown key inside augment must be rejected, not discarded");

        let msg = err.to_string();
        assert!(
            msg.contains("render_tempalte") || msg.contains("unknown field"),
            "the error must name the offending key, got: {msg}"
        );
    }

    /// The shared `augment` schema object advertises `params_path`, and `create`'s struct
    /// (`deny_unknown_fields`) would answer an undeclared field with serde's raw "unknown field"
    /// error. The field is declared, so it is accepted at deserialization and refused with the
    /// params refusal that `params` and `entry_collection` get: one text for every params write,
    /// not a bare parse failure.
    #[tokio::test]
    async fn create_augment_refuses_params_path_with_the_params_refusal() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let err = call(
            &ctx,
            json!({
                "rel_path": "trackers/params-path.md", "kind": "tracker",
                "title": "Params path", "body": "b",
                "augment": { "prompt": "p", "params_path": "/abs/p.json" }
            }),
        )
        .await
        .expect_err("augment.params_path must be refused, not silently accepted or dropped");

        let re = match err.downcast_ref::<LibrarianRecoverableError>() {
            Some(re) => re,
            None => panic!(
                "must be a RecoverableError naming the reason, not a raw parse failure: {err}"
            ),
        };
        let expected =
            super::super::params_refusal::params_write_refusal("trackers/params-path.md");
        assert_eq!(
            re.message, expected.message,
            "the same refusal text as a `params` write: {re}"
        );
    }

    #[tokio::test]
    async fn create_with_explicit_status_active() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());

        call(
            &ctx,
            json!({
                "rel_path": "trackers/active.md",
                "kind": "tracker",
                "title": "Active",
                "body": "",
                "status": "active"
            }),
        )
        .await
        .unwrap();

        let cat = ctx.catalog.lock();
        let row = crate::librarian::catalog::artifact::get(
            &cat,
            &crate::librarian::ids::artifact_id_from_abs(&tmp.path().join("trackers/active.md")),
        )
        .unwrap()
        .unwrap();
        assert_eq!(row.status, "active");
    }

    #[tokio::test]
    async fn create_with_time_scope_persists_to_row_and_frontmatter() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());

        call(
            &ctx,
            json!({
                "rel_path": "trackers/scoped.md",
                "kind": "tracker",
                "title": "Scoped",
                "body": "",
                "time_scope": "2026-W25"
            }),
        )
        .await
        .unwrap();

        let abs = tmp.path().join("trackers/scoped.md");
        let row = crate::librarian::catalog::artifact::get(
            &ctx.catalog.lock(),
            &crate::librarian::ids::artifact_id_from_abs(&abs),
        )
        .unwrap()
        .unwrap();
        assert_eq!(row.time_scope.as_deref(), Some("2026-W25"));

        // The value must also land in the YAML frontmatter, not just the catalog.
        let on_disk = std::fs::read_to_string(&abs).unwrap();
        let (fm, _) = crate::librarian::frontmatter::parse(&on_disk).unwrap();
        assert_eq!(fm.unwrap().time_scope.as_deref(), Some("2026-W25"));
    }
    #[tokio::test]
    async fn create_with_topic_persists_to_row_and_frontmatter() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());

        call(
            &ctx,
            json!({
                "rel_path": "trackers/topical.md",
                "kind": "tracker",
                "title": "Topical",
                "body": "",
                "topic": "auth middleware"
            }),
        )
        .await
        .unwrap();

        let abs = tmp.path().join("trackers/topical.md");
        let row = crate::librarian::catalog::artifact::get(
            &ctx.catalog.lock(),
            &crate::librarian::ids::artifact_id_from_abs(&abs),
        )
        .unwrap()
        .unwrap();
        assert_eq!(row.topic.as_deref(), Some("auth middleware"));

        // The value must also land in the YAML frontmatter, not just the catalog.
        let on_disk = std::fs::read_to_string(&abs).unwrap();
        let (fm, _) = crate::librarian::frontmatter::parse(&on_disk).unwrap();
        assert_eq!(fm.unwrap().topic.as_deref(), Some("auth middleware"));
    }

    #[tokio::test]
    async fn create_with_extra_writes_custom_frontmatter() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        call(
            &ctx,
            json!({
                "rel_path": "trackers/custom.md",
                "kind": "tracker",
                "title": "Custom",
                "body": "",
                "extra": {"origin_session_id": "abc123", "branch": "feature/x"}
            }),
        )
        .await
        .unwrap();

        let abs = tmp.path().join("trackers/custom.md");
        let on_disk = std::fs::read_to_string(&abs).unwrap();
        let (fm, _) = crate::librarian::frontmatter::parse(&on_disk).unwrap();
        let fm = fm.unwrap();
        assert_eq!(
            fm.extra.get("origin_session_id"),
            Some(&serde_json::json!("abc123"))
        );
        assert_eq!(
            fm.extra.get("branch"),
            Some(&serde_json::json!("feature/x"))
        );
    }

    /// `doc(create)` refuses a ledger whose `entry_prefix` another ledger in the repository
    /// already owns — the wiring half of `refuse_taken_prefixes_among`, whose own tests pin the
    /// policy. Asserts the EFFECT too: a refusal that still wrote the file would leave a
    /// second owner on disk for the next reindex to catalog.
    #[tokio::test]
    async fn create_refuses_a_ledger_whose_prefix_is_already_taken() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let ledger = |rel: &str| {
            json!({
                "rel_path": rel,
                "kind": "tracker",
                "title": "Ledger",
                "body": "",
                "extra": {"entry_prefix": "QX"}
            })
        };
        call(&ctx, ledger("trackers/first.md")).await.unwrap();

        let err = call(&ctx, ledger("trackers/second.md"))
            .await
            .expect_err("a second owner of `QX` must be refused");
        assert!(
            err.to_string().contains("first.md"),
            "must name the owner: {err}"
        );
        assert!(
            !tmp.path().join("trackers/second.md").exists(),
            "refused means nothing written"
        );
    }

    /// `doc(create)` refuses a ledger declaring a prefix the token grammar cannot express —
    /// the wiring half at this site; `refuse_taken_prefixes_among`'s own tests pin the policy. The
    /// prefix is free, so only the citability refusal can fire, and the effect is asserted:
    /// a refused create that still wrote the file would leave the uncitable ledger on disk.
    #[tokio::test]
    async fn create_refuses_a_ledger_whose_prefix_cannot_be_cited() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let ledger = |rel: &str, prefix: &str| {
            json!({
                "rel_path": rel, "kind": "tracker", "title": "Ledger", "body": "",
                "extra": {"entry_prefix": prefix}
            })
        };
        let err = call(&ctx, ledger("trackers/ctx.md", "DCTX"))
            .await
            .expect_err("an uncitable prefix must be refused at create");
        assert!(err.to_string().contains("cannot be cited"), "got: {err}");
        assert!(
            !tmp.path().join("trackers/ctx.md").exists(),
            "refused means nothing written"
        );
        call(&ctx, ledger("trackers/cx.md", "DCX"))
            .await
            .expect("a free three-letter prefix must be accepted");
    }

    #[tokio::test]
    async fn create_rejects_an_extra_key_that_names_a_frontmatter_field() {
        // `kind` is the one a caller reaches for by reflex — a bug file carries
        // `kind: bug`, so restating it in `extra` looks like belt-and-braces. It used to
        // write the key twice and cost the file its entire frontmatter.
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        let err = call(
            &ctx,
            json!({
                "rel_path": "issues/x.md",
                "kind": "bug",
                "title": "X",
                "body": "",
                "extra": {"kind": "bug", "opened": "2026-08-08"}
            }),
        )
        .await
        .expect_err("a reserved key in `extra` must be refused, not written");

        let msg = err.to_string();
        assert!(msg.contains("kind"), "the error must name the clash: {msg}");
        assert!(
            msg.contains("own parameter"),
            "the hint must point at the right channel: {msg}"
        );

        // Refused means refused: no half-written file left behind for a later reindex
        // to classify from a glob.
        assert!(
            !tmp.path().join("issues/x.md").exists(),
            "the artifact must not be created"
        );
    }
    /// The documented workflow IS the reproduction: `docs/issues/_TEMPLATE.md` opens
    /// with `---` and says to copy it, so the body
    /// below is what a caller following instructions actually passes.
    ///
    /// The fixture's load-bearing detail is `"status": "scratch"` INSIDE the body block
    /// while the call passes no `status=` parameter. That is what makes this the
    /// silent-conflict case rather than merely a cosmetic one: pre-fix, the catalog
    /// defaulted `status` to `open` for `kind: bug` and `doc(action="get")`
    /// reported `open`, with the caller's `scratch` present on disk and readable by
    /// nothing. Change it to agree with the default and the test still passes while
    /// no longer demonstrating the harm.
    ///
    /// Mutation caught: deleting the `reject_body_leading_frontmatter` call in `call()`,
    /// or narrowing its predicate to require a closing `---`.
    #[tokio::test]
    async fn create_refuses_a_body_that_opens_its_own_frontmatter_block() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        let err = call(
            &ctx,
            json!({
                "rel_path": "issues/x.md",
                "kind": "bug",
                "title": "X",
                "body": "---\nstatus: scratch\nseverity: low\n---\n\n# BUG: something\n"
            }),
        )
        .await
        .expect_err("a body opening its own frontmatter block must be refused");

        let msg = err.to_string();
        assert!(
            msg.contains("frontmatter block"),
            "the error must name what it found: {msg}"
        );
        assert!(
            msg.contains("extra="),
            "the hint must route the non-schema keys to the channel that accepts them: {msg}"
        );
        assert!(
            msg.contains("blank line"),
            "refusing a token owes an escape, and the hint is where a caller meets it: {msg}"
        );

        // Refused means refused — and this guard runs BEFORE the disk write, so there is
        // no orphan for a later reindex to classify from a glob.
        assert!(
            !tmp.path().join("issues/x.md").exists(),
            "the artifact must not be created"
        );
    }

    /// The twin, and the one that carries the weight. The refusal test above is an
    /// EXISTENCE assertion ("an error came back"), which is monotone under widening —
    /// a guard that refused every body whatsoever would satisfy it completely. This
    /// mutates in the direction that one cannot: bodies containing `---` that are not
    /// a leading block must still be created.
    ///
    /// Three shapes, because they fail for three different reasons: a leading blank
    /// line (the escape the refusal's own hint promises, so this is that promise under
    /// test), a horizontal rule further down, and a fenced YAML example — the last
    /// being how any document *about* frontmatter is written, including this repo's
    /// own guides.
    ///
    /// Mutation caught: widening the predicate to `body.contains("---")` or to a
    /// `trim_start()`-ed prefix check kills this and leaves the refusal test green.
    #[tokio::test]
    async fn create_accepts_a_body_whose_dashes_are_not_a_leading_block() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        for (n, body) in [
            "\n---\nstatus: scratch\n---\n\ntext\n",
            "# Title\n\nsome prose\n\n---\n\nmore prose\n",
            "# Guide\n\n```yaml\n---\nkind: bug\n---\n```\n",
        ]
        .iter()
        .enumerate()
        {
            let rel = format!("issues/ok-{n}.md");
            call(
                &ctx,
                json!({
                    "rel_path": rel,
                    "kind": "bug", "title": "X", "body": body
                }),
            )
            .await
            .unwrap_or_else(|e| panic!("body {n} must be accepted, got: {e}"));
            assert!(tmp.path().join(&rel).exists(), "body {n} must be written");
        }
    }

    /// The hint is the whole point of this check — a caller who cannot act on it pays a
    /// wasted round-trip. The message used to be written for `create` and emitted on both
    /// surfaces, so it told every `update` caller to pass a `kind=` parameter that
    /// `update` does not have. Neither existing test could catch that: both assert only
    /// that the message names the clashing key, which the wrong hint also did.
    ///
    /// See `docs/issues/archive/2026-08-16-artifact-update-kind-hint-misroutes.md`.
    #[test]
    fn reserved_key_hint_names_a_remedy_that_exists_on_the_calling_surface() {
        let hint_for = |key: &str, surface: ExtraKeySurface| {
            let mut extra = std::collections::BTreeMap::new();
            extra.insert(key.to_string(), serde_json::json!("x"));
            reject_reserved_extra_keys(&extra, surface)
                .expect_err("a reserved key in `extra` is always refused")
                .to_string()
        };

        // create: every reserved key but `id` really is a top-level parameter.
        let create_kind = hint_for("kind", ExtraKeySurface::Create);
        assert!(
            create_kind.contains("own parameter"),
            "create must still route to the top-level parameter: {create_kind}"
        );

        // update: `kind` is reachable through no channel at all, so the hint must say
        // that rather than name a parameter the caller will go looking for and not find.
        let update_kind = hint_for("kind", ExtraKeySurface::Update);
        assert!(
            !update_kind.contains("own parameter"),
            "update has no top-level `kind=` parameter to route to: {update_kind}"
        );
        assert!(
            update_kind.contains("fixed once the artifact exists"),
            "update must explain that `kind` is not settable: {update_kind}"
        );

        // update: the six settable reserved keys live inside `patch`, not as bare
        // parameters — the old hint was wrong for these too, not only for `kind`.
        let update_status = hint_for("status", ExtraKeySurface::Update);
        assert!(
            update_status.contains("patch={status"),
            "update must route settable keys through `patch`: {update_status}"
        );

        // `id` is caller-supplied on neither surface.
        for surface in [ExtraKeySurface::Create, ExtraKeySurface::Update] {
            let h = hint_for("id", surface);
            assert!(
                h.contains("derived from the artifact's path"),
                "`id` is never caller-settable: {h}"
            );
        }
    }

    #[tokio::test]
    async fn tracker_without_augment_returns_hint() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let result = call(
            &ctx,
            serde_json::json!({
                "rel_path": "docs/trackers/my-tracker.md",
                "kind": "tracker",
                "title": "My Tracker",
                "body": ""
            }),
        )
        .await
        .unwrap();
        assert!(
            result["tracker_hint"].is_string(),
            "tracker without augment must include tracker_hint"
        );
    }

    #[tokio::test]
    async fn tracker_with_augment_no_hint() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let result = call(
            &ctx,
            serde_json::json!({
                "rel_path": "docs/trackers/augmented-tracker.md",
                "kind": "tracker",
                "title": "Augmented Tracker",
                "body": "",
                "augment": {"prompt": "track the state of X"}
            }),
        )
        .await
        .unwrap();
        assert!(
            result.get("tracker_hint").is_none(),
            "tracker with augment must not include tracker_hint"
        );
    }

    #[tokio::test]
    async fn non_tracker_kind_no_hint() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let result = call(
            &ctx,
            serde_json::json!({
                "rel_path": "docs/plans/my-plan.md",
                "kind": "plan",
                "title": "My Plan",
                "body": ""
            }),
        )
        .await
        .unwrap();
        assert!(
            result.get("tracker_hint").is_none(),
            "non-tracker kind must not include tracker_hint"
        );
    }

    #[tokio::test]
    async fn creates_with_inferred_repo() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().to_path_buf();
        let ctx = mk_ctx(path.clone());
        let result = call(
            &ctx,
            json!({
                "rel_path": "docs/inferred.md",
                "kind": "spec",
                "title": "Inferred",
                "body": "body"
            }),
        )
        .await
        .unwrap();
        assert!(path.join("docs/inferred.md").is_file());
        assert_eq!(result["rel_path"], json!("docs/inferred.md"), "{result}");
        assert!(
            result.get("abs_path").is_none(),
            "the answer names no absolute path: {result}"
        );
    }

    #[tokio::test]
    async fn creates_with_subdir_prepend() {
        let tmp = TempDir::new().unwrap();
        let root_path = tmp.path().to_path_buf();
        let proj_path = root_path.join("myproj");
        std::fs::create_dir_all(&proj_path).unwrap();
        let mut ctx = mk_ctx(root_path.clone());
        ctx.current_project = Some(Arc::new(CurrentProject {
            abs_path: proj_path.clone(),
            git_root: root_path.clone(),
            main_root: None,
            umbrella: None,
        }));
        let result = call(
            &ctx,
            json!({
                "rel_path": "docs/foo.md",
                "kind": "spec",
                "title": "Subdir",
                "body": "body"
            }),
        )
        .await
        .unwrap();
        assert!(proj_path.join("docs/foo.md").is_file());
        assert_eq!(result["rel_path"], json!("myproj/docs/foo.md"), "{result}");
    }

    /// The temp-workspace guard keeps temp rows out of a shared catalog. The real pollution shape:
    /// catalog outside the guard's temp root, workspace under it, and a checkout whose rows are
    /// kept (an umbrella with a member that has not opted in), so the create writes its row
    /// through `ensure_old_row`, which asks the guard before it inserts. The refusal comes after
    /// the file is published, so the file is taken back and no row is left.
    #[tokio::test]
    async fn create_refuses_temp_workspace_into_real_catalog() {
        // Both are physically under the OS temp dir — `synthetic_temp` explains why that is
        // deliberate, and why deriving "outside" from `current_dir()` (what this test used to do)
        // inverts silently from a cwd under /tmp.
        let (_scratch, env, inside, outside) =
            crate::librarian::tools::temp_write_guard::synthetic_temp();
        let cat = Catalog::open(&outside.join("catalog.db")).unwrap();
        let ws = inside.join("ws");
        opt_in(&ws);
        let (_member, sibling) = crate::librarian::tools::testfixture::sibling_repo();
        let ctx = TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "r".into(),
                path: ws.clone(),
            })
            .with_umbrellas(vec![crate::librarian::workspace::Umbrella {
                name: "u".into(),
                members: vec![ws.clone(), sibling],
            }])
            .with_current_project(Arc::new(plain(&ws)))
            .with_derived_reads()
            .with_temp_guard(env)
            .build();
        assert!(
            crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &ws),
            "precondition: the checkout's rows are kept"
        );

        let err = call(
            &ctx,
            json!({
                "rel_path": "docs/specs/x.md",
                "kind": "spec", "title": "X", "body": "hi",
            }),
        )
        .await
        .expect_err("temp workspace + real (outside-temp) catalog must be refused");
        assert!(
            err.to_string().contains("temp dir"),
            "unexpected error: {err}"
        );
        assert!(
            !ws.join("docs/specs/x.md").exists(),
            "the refused create leaves no file"
        );
        assert_eq!(artifact_count(&ctx.catalog.lock()), 0);
    }

    /// A row for `full` as an old indexer would make it, stamped `created_at` so a test can tell
    /// one writer's row from another's.
    fn exclusive_row(full: &std::path::Path, content: &str, created_at: i64) -> ArtifactRow {
        ArtifactRow {
            id: crate::librarian::ids::artifact_id_from_abs(full),
            abs_path: full.to_path_buf(),
            kind: "decision".into(),
            status: "open".into(),
            title: Some("Pick X".into()),
            owners: vec![],
            tags: vec![],
            topic: None,
            time_scope: None,
            source: Some("generated".into()),
            created_at,
            updated_at: created_at,
            file_mtime: created_at,
            file_sha256: crate::librarian::util::sha_of_bytes(content.as_bytes()),
            confidence: 1.0,
        }
    }

    fn artifact_count(cat: &Catalog) -> i64 {
        cat.conn
            .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
            .unwrap()
    }

    fn slug_of(cat: &Catalog, id: &str) -> Option<String> {
        cat.conn
            .query_row("SELECT slug FROM artifact WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }

    fn rendered_artifact<'a>(
        rel_path: &str,
        content: &str,
        extra: &'a std::collections::BTreeMap<String, Value>,
    ) -> NewArtifact<'a> {
        NewArtifact {
            rel_path: rel_path.into(),
            content: Content::Rendered(content.into()),
            kind: "decision".into(),
            status: "open".into(),
            title: "Pick X".into(),
            tags: vec![],
            owners: vec![],
            topic: None,
            time_scope: None,
            extra,
            body_for_checks: "the body",
            augment: None,
            key_is_unique: false,
        }
    }

    const ENTRY_BYTES: &str = "---\nkind: decision\nstatus: open\ntitle: Pick X\n---\n\nthe body\n";

    #[tokio::test]
    async fn a_rendered_write_mints_a_slug() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());
        let project = crate::librarian::tools::derived_checkout_for_write(&ctx).unwrap();
        let extra = Default::default();
        let rel = "docs/boxes/d/d/pick-x.md";

        write_new(&ctx, project, rendered_artifact(rel, ENTRY_BYTES, &extra))
            .await
            .unwrap();

        assert_eq!(
            std::fs::read_to_string(tmp.path().join(rel)).unwrap(),
            ENTRY_BYTES,
            "Rendered bytes are written as given, with no `id:` added"
        );
        assert_eq!(
            slug_of(&ctx.catalog.lock(), &id_at(tmp.path(), rel)).as_deref(),
            Some("pick-x")
        );
    }

    /// `write_new` names the refused path by its `rel_path`, and leaves the file that is there
    /// and the catalog as they were.
    #[tokio::test]
    async fn a_rendered_write_refuses_an_existing_file_naming_the_rel_path() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());
        let project = crate::librarian::tools::derived_checkout_for_write(&ctx).unwrap();
        let extra = Default::default();
        let rel = "docs/boxes/d/d/pick-x.md";
        let full = tmp.path().join(rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, "planted bytes").unwrap();

        let err = write_new(&ctx, project, rendered_artifact(rel, ENTRY_BYTES, &extra))
            .await
            .unwrap_err();

        assert_eq!(err.to_string(), format!("path exists: {rel}"));
        assert_eq!(std::fs::read(&full).unwrap(), b"planted bytes");
        assert_eq!(artifact_count(&ctx.catalog.lock()), 0);
    }

    /// A slug failure while the row is written takes the call's own file back and leaves no row.
    #[tokio::test]
    async fn a_failed_row_write_of_a_rendered_create_leaves_no_row_and_no_file() {
        let tmp = TempDir::new().unwrap();
        let (_member, ctx) = mk_rowed_ctx(tmp.path().to_path_buf());
        ctx.catalog
            .lock()
            .conn
            .execute_batch(
                "CREATE TRIGGER fail_slug BEFORE UPDATE OF slug ON artifact
                 BEGIN SELECT RAISE(ABORT, 'simulated slug failure'); END;",
            )
            .unwrap();
        let project = crate::librarian::tools::derived_checkout_for_write(&ctx).unwrap();
        let extra = Default::default();
        let rel = "docs/boxes/d/d/pick-x.md";

        let err = write_new(&ctx, project, rendered_artifact(rel, ENTRY_BYTES, &extra))
            .await
            .unwrap_err();

        assert!(
            format!("{err:#}").contains("simulated slug failure"),
            "{err:#}"
        );
        assert_eq!(artifact_count(&ctx.catalog.lock()), 0);
        assert!(!tmp.path().join(rel).exists());
    }

    #[test]
    fn a_call_with_collection_and_no_rel_path_passes_preflight() {
        preflight(&json!({
            "action": "create", "collection": "decisions",
            "kind": "decision", "title": "Pick X", "body": "the body"
        }))
        .unwrap();
    }

    // mutation: a plain create whose `rel_path` places as an entry takes the plain path, so the
    // entry is written without `entry_mode` and none of its checks run.
    #[test]
    fn a_plain_create_into_a_collection_folder_is_refused_with_the_collection_call() {
        let err = preflight(&json!({
            "action": "create", "rel_path": "docs/boxes/d/c/2026-11-02-probe.md",
            "kind": "entry", "title": "Probe", "body": "x\n"
        }))
        .unwrap_err();
        let text = format!("{err:#}");
        assert!(text.contains("collection=\"d/c\""), "{text}");
        assert!(text.contains("no rel_path"), "{text}");
    }

    // mutation: the refusal runs after the missing-field check, so an entry call by path without a
    // body is told to add one and only then to use `collection`.
    #[test]
    fn an_entry_call_by_path_without_a_body_gets_the_collection_refusal_first() {
        let err = preflight(&json!({
            "action": "create", "rel_path": "docs/boxes/d/c/2026-11-02-probe.md",
            "kind": "entry", "title": "Probe"
        }))
        .unwrap_err();
        let text = format!("{err:#}");
        assert!(text.contains("collection=\"d/c\""), "{text}");
        assert!(!text.contains("missing field"), "{text}");
    }

    #[test]
    fn a_plain_create_elsewhere_passes_preflight() {
        for rel_path in [
            "docs/plans/my-plan.md",
            "docs/boxes/d/readme.md",
            "docs/boxes/d/c/readme.md",
        ] {
            preflight(&json!({
                "action": "create", "rel_path": rel_path,
                "kind": "spec", "title": "T", "body": "b\n"
            }))
            .unwrap_or_else(|e| panic!("{rel_path}: {e:#}"));
        }
    }

    #[test]
    fn a_call_with_neither_still_fails_preflight() {
        for (args, missing) in [
            (json!({"action": "create"}), "rel_path"),
            (
                json!({"action": "create", "kind": "spec", "title": "T", "body": "b"}),
                "rel_path",
            ),
            (
                json!({"action": "create", "rel_path": "x.md", "kind": "spec", "title": "T"}),
                "body",
            ),
        ] {
            let text = format!("{:#}", preflight(&args).unwrap_err());
            assert!(text.contains("requires 'rel_path'"), "{args} -> {text}");
            assert!(
                text.contains(&format!("missing field `{missing}`")),
                "{args} -> {text}"
            );
        }
    }
}
