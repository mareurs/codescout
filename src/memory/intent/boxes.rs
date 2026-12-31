//! The box route: the box verbs (`add`, `edit`, `now`, `close`, `list`, query) applied to the
//! entries of a box through the `doc` tool.
//!
//! A box is a lifecycle collection: a folder whose `readme.md` declares `entry_kinds`, `fields`,
//! `statuses` and `initial_status`. Every write here goes through `doc`, the one write door of the
//! collection, so each guard `doc` has applies unchanged; a `kind`, field or status the readme does
//! not declare is refused by `doc`, and the refusal passes through with the declared values added
//! to its message ([`naming_the_declared`]). Two checks are this module's own: `close` takes only a
//! status the readme declares terminal, which `doc(update)` does not check, and only an entry that
//! is not closed (an entry in a terminal status is refused, on both routes: [`box_close_with`]).
//!
//! Two routes run these functions, and each reaches `doc` through its own [`DocDoor`]: the
//! `memory(box=…)` route through the registered `doc` tool and the call's context
//! (`tools::memory::intent::AdapterDoor`), the command line through the librarian `doc` tool and
//! the context of `cli::open_ctx` (`cli::boxes::door::LibrarianDoor`). The files this module reads
//! itself are the box folder's, which [`open_box`] loads under [`DocDoor::root`]: the readme, and
//! the entries that `list`, the duplicate check of `add` and the entry lookup of `edit`, `now` and
//! `close` see. So a readme or an entry file the catalog has no row for is seen. A box query by
//! meaning still asks `doc(find)`.
//!
//! The write lock is the caller's: the server takes the cross-process lock for the `memory` call,
//! the command line takes it once for the verb, and no door takes a second one.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Value};

use crate::error::RecoverableError;
use crate::librarian::lifecycle::anchor::Anchor;
use crate::librarian::lifecycle::collection::{
    load_collection, load_collection_lenient, CollectionLoadError, Unread,
};
use crate::librarian::lifecycle::file_contract::{gate_status, PlannedFile, StatusWrite};
use crate::librarian::lifecycle::naming::{entry_stem, slug, StemError};
use crate::librarian::lifecycle::schema::{CollectionSchema, KeyStyle};
use crate::librarian::tools::derived_read::reference_of;
use crate::markdown::headings::{parse_all_headings, strip_inline_formatting, HeadingInfo};
use crate::memory::intent::in_scope;
use crate::memory::intent::text::replace_section;

/// The bytes of text the line a split appends to each child adds, besides the key of the index entry:
/// the `\n\n**Part of:** [[` before the key (17) and the `]]` after it (2). The line break that then
/// ends the body is not counted, as the cap does not count it.
// cap-class: NOT_A_CAP — a fixed length of text this module writes, not a limit on a result
const PART_OF_FIXED: usize = 19;

/// How the box functions reach `doc` and the checkout, whichever route called them.
#[async_trait::async_trait]
pub trait DocDoor: Send + Sync {
    /// Runs `doc` on `input` and returns its answer. A refusal of `doc` comes back as a
    /// [`RecoverableError`], so [`naming_the_declared`] can add to its message.
    async fn call(&self, input: Value) -> Result<Value>;

    /// The checkout whose `docs/trackers/` holds the boxes: absolute and canonical, the root
    /// `doc` resolves a box key against, so a folder under it is spelled as the catalog spells
    /// paths. The root is the session's own checkout, which may be a linked git worktree
    /// ([`linked_worktree`]): there `doc` resolves the key and the entry in the worktree's own
    /// index and writes the worktree's own file, and a batched box records in the worktree's own
    /// state folder. A checkout that has not opted in to the derived index is refused by the `doc`
    /// write itself.
    fn root(&self) -> &Path;

    /// Writes the `anchors` of the decision `id` names, replacing the list the file holds, and
    /// answers `{"key", "rel_path", "anchors": <count>}`. `id` is the entry's key. The one seam that writes
    /// the reserved frontmatter key `anchors`: the JSON of [`DocDoor::call`] refuses it as a
    /// field, and no public parameter is added for it. The default refuses, so a route that does
    /// not implement it (the memory route) cannot write anchors; only the command-line door does,
    /// from anchors whose hashes the binary computed
    /// ([`prepare`](crate::librarian::lifecycle::anchor::prepare)). Like every write of a door it
    /// takes no lock: the verb holds the project write lock.
    async fn set_anchors(&self, _id: &str, _anchors: &[Anchor]) -> Result<Value> {
        Err(RecoverableError::with_hint(
            "anchors are written by `codescout box` only",
            "use `codescout box <key> supersede`, `reaffirm`, or `add --anchor` from a shell",
        )
        .into())
    }

    /// Optional explicit `overlay.db` runtime context (session ID, resident root, liveness probe,
    /// timestamp). When `None`, callers resolve from the CLI/MCP edge (`OverlayContext::from_env`).
    fn overlay_context(&self) -> Option<crate::librarian::kg::overlay::OverlayContext> {
        None
    }
}

pub(super) fn door_overlay_ctx(
    door: &dyn DocDoor,
) -> crate::librarian::kg::overlay::OverlayContext {
    door.overlay_context()
        .unwrap_or_else(crate::librarian::kg::overlay::OverlayContext::from_env)
}

fn extract_canonical_relation_keys(
    body: &str,
    custom_relations: &std::collections::BTreeSet<String>,
    canonical: &str,
) -> Vec<String> {
    let full_doc = format!("---\ntitle: t\n---\n\n{body}");
    let mut out = Vec::new();
    for r in crate::librarian::lifecycle::relations::relations_outside_events(&full_doc) {
        let Some(res) =
            crate::librarian::kg::ontology::classify_relation_label(&r.label, custom_relations)
        else {
            continue;
        };
        if res.canonical_rel != canonical {
            continue;
        }
        if let crate::librarian::identity::grammar::Reference::File { repo: None, key }
        | crate::librarian::identity::grammar::Reference::Entry {
            repo: None, key, ..
        } = r.reference
        {
            let k = key.as_str().to_owned();
            if !out.contains(&k) {
                out.push(k);
            }
        }
    }
    out
}

pub(super) fn extract_conflicts_with_keys(
    body: &str,
    custom_relations: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    extract_canonical_relation_keys(body, custom_relations, "conflicts_with")
}

pub(super) fn extract_relates_to_keys(
    body: &str,
    custom_relations: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    extract_canonical_relation_keys(body, custom_relations, "relates_to")
}

pub(super) fn merge_distinct_keys(
    body: &str,
    custom_relations: &std::collections::BTreeSet<String>,
    explicit_distinct: &[String],
) -> Vec<String> {
    let mut out = extract_relates_to_keys(body, custom_relations);
    for raw in explicit_distinct {
        let bare = raw
            .trim()
            .strip_prefix("[[")
            .and_then(|r| r.strip_suffix("]]"))
            .unwrap_or(raw.trim());
        if !bare.is_empty() && !out.iter().any(|k| k == bare) {
            out.push(bare.to_owned());
        }
    }
    out
}

pub(super) fn append_understood(val: &mut Value, notes: &[String]) {
    if notes.is_empty() {
        return;
    }
    let mut combined: Vec<String> = val["understood"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    for note in notes {
        if !combined.contains(note) {
            combined.push(note.clone());
        }
    }
    if !combined.is_empty() {
        val["understood"] = json!(combined);
    }
}

fn local_taken_holder_session(root: &Path, entry_path: &Path) -> Option<String> {
    let raw = crate::librarian::read_door::for_project(root)
        .text(entry_path)
        .ok()?;
    let (fm_opt, _) = crate::markdown::frontmatter::parse(&raw).ok()?;
    let fm = fm_opt?;
    let meta = crate::librarian::lifecycle::entry::parse_entry(&fm).ok()?;
    for item in meta.log.iter().rev() {
        let moved_to_taken = match &item.event {
            crate::librarian::lifecycle::log::LogEvent::Changed { to, .. }
            | crate::librarian::lifecycle::log::LogEvent::Confirmed { status: to } => to == "taken",
            _ => false,
        };
        if moved_to_taken {
            if let Some(id) = item.actor.strip_prefix("codescout:") {
                if !id.is_empty() && id != "anonymous" {
                    return Some(id.to_owned());
                }
            }
        }
    }
    if let Some(s) = meta.fields.get("session").and_then(Value::as_str) {
        let t = s.trim();
        if !t.is_empty() && t != "anonymous" {
            return Some(t.to_owned());
        }
    }
    if let Some(arr) = meta.fields.get("sessions").and_then(Value::as_array) {
        for v in arr {
            if let Some(s) = v.as_str() {
                let t = s.trim();
                if !t.is_empty() && t != "anonymous" {
                    return Some(t.to_owned());
                }
            }
        }
    }
    for item in &meta.log {
        if matches!(
            item.event,
            crate::librarian::lifecycle::log::LogEvent::Created { .. }
        ) {
            if let Some(id) = item.actor.strip_prefix("codescout:") {
                if !id.is_empty() && id != "anonymous" {
                    return Some(id.to_owned());
                }
            }
        }
    }
    None
}

fn check_double_take_gate(
    door: &dyn DocDoor,
    bx: &BoxInfo,
    box_addr: &str,
    entry: &Entry,
    entry_key: &str,
    overlay_ctx: &crate::librarian::kg::overlay::OverlayContext,
    force: bool,
) -> Result<()> {
    if force {
        return Ok(());
    }
    let caller_sid = overlay_ctx.caller_session().trim();
    let caller_wt = crate::librarian::kg::overlay::resolve_location(
        door.root(),
        overlay_ctx.resident_root.as_deref(),
    )
    .map(|l| l.worktree_root)
    .unwrap_or_else(|| door.root().display().to_string());

    let mut conflict_holder: Option<(String, String)> = None;
    if let Some(claim) = crate::librarian::kg::overlay::find_active_claim_readonly(
        door.root(),
        entry_key,
        overlay_ctx,
    ) {
        let claim_sid = claim.session_id.trim();
        let is_other = if !claim_sid.is_empty() && !caller_sid.is_empty() {
            claim_sid != caller_sid
        } else {
            claim_sid != caller_sid || (!caller_wt.is_empty() && claim.worktree_root != caller_wt)
        };
        if is_other {
            conflict_holder = Some((claim.session_id, claim.worktree_root));
        }
    }
    if conflict_holder.is_none() && entry.status == "taken" {
        if let Some(local_sid) = local_taken_holder_session(door.root(), Path::new(&entry.path)) {
            if local_sid != caller_sid
                && matches!(
                    (overlay_ctx.liveness)(&local_sid),
                    crate::librarian::kg::overlay::OverlayLiveness::Live
                )
            {
                conflict_holder = Some((local_sid, caller_wt));
            }
        }
    }

    let Some((holder_session, holder_worktree)) = conflict_holder else {
        return Ok(());
    };
    let holder_short = if holder_session.trim().is_empty() {
        "anonymous".to_owned()
    } else {
        crate::librarian::lifecycle::resident::short_session_label(holder_session.trim())
    };
    let core_defs = crate::librarian::lifecycle::types::core_types();
    let has_natural_take = bx.schema.types.iter().any(|t_name| {
        core_defs.iter().any(|def| {
            &def.name == t_name && def.verbs.get("take").map(String::as_str) == Some("taken")
        })
    });
    let reclaim_cmd = if has_natural_take {
        format!("codescout box {box_addr} take {entry_key} --force")
    } else {
        format!("codescout box {box_addr} edit {entry_key} --status taken --force")
    };
    Err(refuse(
        format!(
            "`{entry_key}` is already taken by live session `{holder_short}` in worktree `{holder_worktree}`"
        ),
        format!(
            "pick another ready item (`codescout box {box_addr} list --ready`), or reclaim this claim with `{reclaim_cmd}`"
        ),
    ))
}

/// A linked git worktree and the main checkout it belongs to, as [`linked_worktree`] finds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkedWorktree {
    /// The top folder of the linked worktree, canonical.
    pub(crate) checkout: std::path::PathBuf,
    /// The top folder of its main checkout, canonical when it exists.
    pub(crate) main: std::path::PathBuf,
}

/// The linked git worktree `root` lies in, with its main checkout, or `None` for a main checkout,
/// a submodule, a folder outside git, or a worktree whose main checkout the `.git` pointer does
/// not name. The one worktree test of a box write, which both routes ask. A write in such a root
/// writes the worktree's own file: `doc` resolves a box key and an entry in the worktree's index.
pub(crate) fn linked_worktree(root: &Path) -> Option<LinkedWorktree> {
    let (checkout, main) = crate::librarian::current_project::linked_checkout(root)?;
    Some(LinkedWorktree { checkout, main })
}

/// Files a new entry of `kind` titled `subject` in the box `box_key`, with `content` as its body and
/// `fields` as its declared fields, through [`file_entry`]. Refuses when a live entry of the box has
/// the same normalised title, naming that entry's path; otherwise calls `doc(create)`, which checks
/// the kind, the fields and the key against the readme and refuses what it does not declare.
///
/// The answer says the entry is not committed: an entry made through MCP is written to the working
/// tree only, and is committed with git like any other file. The box's own `add` verb
/// (`codescout box <key> add`) commits only the files its run creates, so it cannot commit this
/// one; it files a new entry.
pub(crate) async fn box_add(
    door: &dyn DocDoor,
    box_key: &str,
    kind: &str,
    subject: &str,
    content: &str,
    fields: Option<&Value>,
) -> Result<Value> {
    let entry = NewBoxEntry {
        kind: Some(kind),
        title: subject,
        body: content,
        status: None,
        fields,
        tags: &[],
    };
    let created = file_entry(door, box_key, &entry).await.map_err(|e| {
        match e.downcast::<LiveDuplicate>() {
            Ok(dup) => refuse(
                format!(
                    "box `{box_key}` already has a live entry with this title: {} (`{}`)",
                    dup.path, dup.title
                ),
                format!(
                    "do not file it again; change it with memory(action=\"edit\"), \
                     memory(action=\"now\") or memory(action=\"close\", box=\"{box_key}\", \
                     subject=\"{}\")",
                    dup.title
                ),
            ),
            Err(e) => e,
        }
    })?;
    // `created` names the file by `abs_path` when it has one, else by `rel_path`, and the document
    // by `id` when it has one, else by `key`: the derived path drops the first of each where a key
    // can address the document (E4c-2).
    let path = created["abs_path"]
        .as_str()
        .or(created["rel_path"].as_str())
        .unwrap_or_default();
    let mut answer = json!({
        "box": box_key,
        "entry": {
            "title": subject,
            "path": path,
            "id": reference_of(&created),
            "key": created["key"],
        },
        "committed": false,
        "hint": format!(
            "the entry file {path} is in the working tree and is not committed; commit it with \
             git like any other file, by this repository's commit rule"
        ),
    });
    for field in [
        "bytes",
        "entry_cap",
        "children",
        "split",
        "related",
        "understood",
        "possible_conflicts",
        "candidate_links",
    ] {
        if !created[field].is_null() {
            answer[field] = created[field].clone();
        }
    }
    if let Some(children) = created["children"].as_array() {
        answer["hint"] = json!(format!(
            "the index entry {path} and its {} child entries are in the working tree and are not \
             committed; commit them with git like any other file, by this repository's commit rule",
            children.len()
        ));
    }
    Ok(answer)
}

/// One new entry of a box, as [`file_entry`] files it. `kind` may be `None` when the box has a
/// default kind (`CollectionSchema::default_kind`); `status` `None` lets `doc` give the initial
/// status of the kind; `fields` goes to `doc(create)` as `extra`.
pub(crate) struct NewBoxEntry<'a> {
    pub(crate) kind: Option<&'a str>,
    pub(crate) title: &'a str,
    pub(crate) body: &'a str,
    pub(crate) status: Option<&'a str>,
    pub(crate) fields: Option<&'a Value>,
    pub(crate) tags: &'a [String],
}

/// The refusal of [`file_entry`] for a title a live entry of the box has (normalised as
/// [`normalise`] does): the entry's absolute path and its title. Each route words it with its own
/// remedy, so it is a type of its own and not a [`RecoverableError`].
#[derive(Debug)]
pub(crate) struct LiveDuplicate {
    pub(crate) path: String,
    pub(crate) title: String,
}

impl std::fmt::Display for LiveDuplicate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "a live entry already has this title: {} (`{}`)",
            self.path, self.title
        )
    }
}

impl std::error::Error for LiveDuplicate {}

/// Files `entry` in the box `box_key`, the one implementation of `add` for both routes. Opens the
/// box to write (every entry file must be readable, so the duplicate check sees every title),
/// takes the box's default kind when `entry.kind` is `None` (and refuses, naming the kinds,
/// when it has none), refuses a title a live entry has with a [`LiveDuplicate`], asks the
/// file contract of the readme (an add into a status its kind binds needs the required files; the
/// memory route plans none), then
/// calls `doc(create)`. A refusal of `doc` passes through with what the box declares
/// ([`naming_the_declared`]), or names the closed entry that holds the key
/// ([`naming_the_key_holder`]). Returns the answer of `doc(create)`: the derived path names the file
/// by `rel_path` and leaves out `id` and `abs_path` where the key addresses the document (E4c-2), so
/// a caller reads the document with [`reference_of`] and the file by `abs_path`, else `rel_path`.
pub(crate) async fn file_entry(
    door: &dyn DocDoor,
    box_key: &str,
    entry: &NewBoxEntry<'_>,
) -> Result<Value> {
    file_entry_in(door, box_key, entry, &AddContext::default()).await
}

/// [`file_entry`] for an add that says more than the entry: the files its anchors point at and the
/// keys of the live entries it declares different from itself ([`AddContext`]). After the exact-title
/// check it refuses an anchor that a live entry already holds, with a [`NearDuplicate`] that names the
/// entry and the file (unless the kind of the new entry is in the box's `shared_anchor_kinds`: then
/// the holder is listed as `related`); then it asks the file contract of the readme for the status the
/// entry is filed in, counting the files of [`AddContext::planned`] (a refusal comes before
/// `doc(create)`, so nothing is written); then it files the entry. The answer lists the live entries a
/// person might want to merge with as `related` (`{key, title, why}`, at most [`RELATED_SHOWN`]): an
/// anchor match declared distinct or shared, or a title that shares words with the new one.
pub(crate) async fn file_entry_in(
    door: &dyn DocDoor,
    box_key: &str,
    entry: &NewBoxEntry<'_>,
    ctx: &AddContext<'_>,
) -> Result<Value> {
    let bx = open_box(door, box_key, Opening::Write).await?;
    let kind = match entry.kind.or_else(|| bx.schema.default_kind()) {
        Some(kind) => kind.to_string(),
        None => {
            return Err(refuse(
                format!(
                    "no entry kind was given, and box `{box_key}` declares {} entry kinds: {}",
                    bx.entry_kinds.len(),
                    bx.entry_kinds.join(", ")
                ),
                "name one of them as the kind of the entry",
            ))
        }
    };
    let wanted = normalise(entry.title);
    let live = live_entries(&bx);
    if let Some(existing) = live.iter().find(|e| normalise(&e.title) == wanted) {
        return Err(LiveDuplicate {
            path: existing.path.clone(),
            title: existing.title.clone(),
        }
        .into());
    }
    let effective_status = entry
        .status
        .map(|raw| {
            bx.schema
                .status_named(raw)
                .map_or(raw, |(target, _)| target)
        })
        .unwrap_or_else(|| bx.schema.initial_for(&kind));
    let box_addr = bx
        .collection_dir
        .strip_prefix("docs/boxes/")
        .unwrap_or(&bx.key);
    let overlay_ctx = door_overlay_ctx(door);
    let (resolved_distinct, distinct_understood) =
        crate::librarian::kg::hydrate::resolve_distinct_from_targets(
            door.root(),
            ctx.distinct_from,
            Some(&overlay_ctx),
        )?;
    let eff_ctx = AddContext {
        distinct_from: &resolved_distinct,
        ..*ctx
    };
    let (mut clashes, related) = near_entries(&bx, &kind, effective_status, entry, &eff_ctx);
    for c in crate::librarian::kg::hydrate::check_judged_anchor_clashes_with_overlay(
        door.root(),
        box_addr,
        &bx.schema,
        None,
        &kind,
        effective_status,
        eff_ctx.anchors,
        entry.body,
        eff_ctx.distinct_from,
        eff_ctx.replaces,
        Some(&overlay_ctx),
    ) {
        if !clashes.iter().any(|m| m.key == c.key) {
            clashes.push(NearMatch {
                key: c.key,
                collection: (c.collection != box_addr).then_some(c.collection),
                kind: c.entry_kind,
                title: c.title,
                anchors: c.anchors,
            });
        }
    }
    if !clashes.is_empty() {
        // `supersede` files the kind of the old entry, so it stands in for this add only when that is
        // the kind of the new one, or a decision.
        let can_supersede_in_box = clashes[0].kind.as_deref().is_some_and(|held| {
            (held == kind || held == "decision") && bx.schema.superseded_kinds().contains(&held)
        }) && bx.statuses.get("superseded").map(String::as_str)
            == Some("terminal");
        let has_proposed = bx.statuses.contains_key("proposed");
        return Err(NearDuplicate {
            box_key: box_key.to_owned(),
            verb: if ctx.replaces.is_empty() {
                NearVerb::Add
            } else {
                NearVerb::Supersede
            },
            subject: (!ctx.replaces.is_empty()).then(|| ctx.replaces.join(" ")),
            target_status: None,
            can_supersede_in_box,
            has_proposed,
            matches: clashes,
        }
        .into());
    }
    let title = format!("{:?}", entry.title);
    let write = StatusWrite {
        box_key: &bx.key,
        verb: "add",
        dir: &bx.collection_dir,
        entry: &title,
        entry_key: None,
        kind: &kind,
        status: effective_status,
        attach_via: None,
    };
    gate_status(door.root(), &bx.schema, &write, ctx.planned)
        .map_err(|r| refuse(r.reason, r.hint.unwrap_or_default()))?;
    if let Err(witness) = crate::librarian::kg::hydrate::validate_entry_body_on_add(
        door.root(),
        box_addr,
        &bx.schema,
        entry.title,
        &kind,
        effective_status,
        entry.body,
        entry.fields,
        Some(&overlay_ctx),
    ) {
        let (reason, hint) = witness.to_reason_and_hint();
        return Err(refuse(reason, hint));
    }
    let spliced_distinct = if !eff_ctx.distinct_from.is_empty() {
        let s = crate::librarian::kg::hydrate::splice_distinct_from_relations(
            door.root(),
            entry.body,
            eff_ctx.distinct_from,
            Some(&overlay_ctx),
        );
        if bx.entry_cap.is_none_or(|cap| {
            s.trim().len() <= cap as usize || entry.body.trim().len() > cap as usize
        }) {
            Some(s)
        } else {
            None
        }
    } else {
        None
    };
    let effective_entry = NewBoxEntry {
        kind: entry.kind,
        title: entry.title,
        body: spliced_distinct.as_deref().unwrap_or(entry.body),
        status: entry.status,
        fields: entry.fields,
        tags: entry.tags,
    };
    let mut created = match bx.entry_cap {
        Some(cap) if effective_entry.body.trim().len() > cap as usize => {
            file_split(
                door,
                &bx,
                &kind,
                &effective_entry,
                cap,
                &live,
                ctx.fixed_stem,
            )
            .await?
        }
        _ => {
            let mut created = create_entry(
                door,
                &bx,
                &kind,
                effective_entry.title,
                effective_entry.body,
                &effective_entry,
                ctx.fixed_stem,
            )
            .await?;
            created["bytes"] = json!(effective_entry.body.trim().len());
            if let Some(cap) = bx.entry_cap {
                created["entry_cap"] = json!(cap);
            }
            created
        }
    };
    if !related.is_empty() {
        created["related"] = json!(related);
    }
    append_understood(&mut created, &distinct_understood);
    let abs = created_path(door.root(), &created);
    let created_rel = Path::new(&abs)
        .strip_prefix(door.root())
        .ok()
        .map(crate::util::fs::to_forward_slash);
    let self_key = created["key"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| entry_key_of(&abs));
    let mut exclude_keys: std::collections::BTreeSet<String> = eff_ctx
        .distinct_from
        .iter()
        .map(|s| {
            s.trim()
                .strip_prefix("[[")
                .and_then(|r| r.strip_suffix("]]"))
                .unwrap_or(s.trim())
                .to_owned()
        })
        .collect();
    for r in &related {
        if let Some(k) = r["key"].as_str() {
            exclude_keys.insert(k.to_owned());
        }
    }
    if let Some(children) = created["children"].as_array() {
        for c in children {
            if let Some(k) = c["key"].as_str() {
                exclude_keys.insert(k.to_owned());
            }
        }
    }
    let shortlist = crate::librarian::kg::shortlist::compute_write_shortlist_with_overlay(
        door.root(),
        &crate::librarian::kg::shortlist::ShortlistQuery {
            self_collection: box_addr,
            self_key: &self_key,
            self_rel_path: created_rel.as_deref(),
            self_is_judged: bx.schema.judged().contains(&kind.as_str()),
            title: effective_entry.title,
            body: effective_entry.body,
            anchors: ctx.anchors,
            exclude_keys: &exclude_keys,
        },
        Some(&overlay_ctx),
    );
    shortlist.attach_json(&mut created);

    if effective_status == "taken" {
        let _ = crate::librarian::kg::overlay::upsert_claim(
            door.root(),
            &self_key,
            box_addr,
            effective_entry.title,
            &overlay_ctx,
        );
    }
    let is_judged_kind = bx.schema.judged().contains(&kind.as_str());
    let status_is_live_judged = !matches!(effective_status, "dropped" | "superseded" | "promoted")
        && (bx.statuses.get(effective_status).map(String::as_str) != Some("terminal")
            || crate::librarian::lifecycle::timeline::is_in_force_status(effective_status));
    if is_judged_kind && status_is_live_judged {
        let custom_rels: std::collections::BTreeSet<String> =
            bx.schema.relations.keys().cloned().collect();
        let conflicts = extract_conflicts_with_keys(effective_entry.body, &custom_rels);
        let merged_distinct =
            merge_distinct_keys(effective_entry.body, &custom_rels, eff_ctx.distinct_from);
        let _ = crate::librarian::kg::overlay::upsert_decision(
            door.root(),
            &crate::librarian::kg::overlay::UpsertDecision {
                entry_key: &self_key,
                box_key: box_addr,
                entry_kind: &kind,
                status: effective_status,
                title: effective_entry.title,
                anchors: ctx.anchors,
                conflicts_with: &conflicts,
                distinct_from: &merged_distinct,
            },
            &overlay_ctx,
        );
    }

    Ok(created)
}

/// What an add says besides the entry itself.
#[derive(Default)]
pub(crate) struct AddContext<'a> {
    /// The anchors of the new entry, as `--anchor` gives them (`path`, `path#symbol` or
    /// `doc.md#heading`). A live entry that holds an anchor on the same file and the same fragment,
    /// or one of them on the whole file, is a near-duplicate ([`anchors_overlap`]).
    pub(crate) anchors: &'a [String],
    /// The keys of live entries the caller declares different from the new one: an anchor that one of
    /// them holds is not a duplicate.
    pub(crate) distinct_from: &'a [String],
    /// The keys of the entries that the new one replaces (`supersede`): the anchor that one of them
    /// holds passes to the new entry.
    pub(crate) replaces: &'a [&'a str],
    /// The files the add puts in the entry's folder that the entry does not hold yet (the command
    /// line's `--attach`; `promote`, the files it moves to the target). The file contract counts them.
    pub(crate) planned: &'a [PlannedFile],
    /// Optional explicit filename stem (key) passed as `extra.fixed_stem` to `doc(create)`, so
    /// `promote` can resolve a same-day key collision without changing the entry's title.
    pub(crate) fixed_stem: Option<&'a str>,
}

/// Which box write verb hit an overlapping judged anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NearVerb {
    Add,
    Edit,
    Close,
    Reaffirm,
    Supersede,
}

/// A live entry that holds an anchor of the new entry: its key, its collection (when cross-box),
/// its kind, its title and the anchors it holds that overlap the new ones.
#[derive(Debug)]
pub(crate) struct NearMatch {
    pub(crate) key: String,
    pub(crate) collection: Option<String>,
    pub(crate) kind: Option<String>,
    pub(crate) title: String,
    pub(crate) anchors: Vec<String>,
}

/// The refusal of a box write whose anchors a live in-force entry already holds. Carries the
/// concrete `box_key`, verb, and subject so each route formats an executable remedy.
#[derive(Debug)]
pub(crate) struct NearDuplicate {
    pub(crate) box_key: String,
    pub(crate) verb: NearVerb,
    pub(crate) subject: Option<String>,
    pub(crate) target_status: Option<String>,
    pub(crate) can_supersede_in_box: bool,
    pub(crate) has_proposed: bool,
    pub(crate) matches: Vec<NearMatch>,
}

impl std::fmt::Display for NearDuplicate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let parts: Vec<String> = self
            .matches
            .iter()
            .map(|m| match &m.collection {
                Some(coll) => format!(
                    "`{}` (`{}`, in `{coll}`) already anchors {}",
                    m.key,
                    m.title,
                    m.anchors.join(", ")
                ),
                None => format!(
                    "`{}` (`{}`) already anchors {}",
                    m.key,
                    m.title,
                    m.anchors.join(", ")
                ),
            })
            .collect();
        write!(
            f,
            "a live entry holds the same anchor: {}",
            parts.join("; ")
        )
    }
}

impl std::error::Error for NearDuplicate {}

/// The most `related` entries an add answers with.
const RELATED_SHOWN: usize = 3;

/// Words that tell nothing about what a title is about.
const TITLE_STOP_WORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "from", "are", "not", "but", "its", "has", "have",
    "was", "were", "into", "when", "than", "then", "them", "your", "can", "may", "all", "any",
];

/// The words of a title that carry meaning: lowercase, at least three letters, no stop word.
fn title_words(title: &str) -> std::collections::BTreeSet<String> {
    title
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 3 && !TITLE_STOP_WORDS.contains(&w.as_str()))
        .collect()
}

/// How many words two titles share, and whether that is enough to name one as related to the other:
/// at least two words, and at least half of the words of the shorter title. Not calibrated against
/// labelled pairs (task A3 of the plan waits for them), so it only ever feeds a hint, never a refusal.
fn related_by_words(new_title: &str, other_title: &str) -> Option<usize> {
    let (a, b) = (title_words(new_title), title_words(other_title));
    let shared = a.intersection(&b).count();
    (shared >= 2 && shared * 2 >= a.len().min(b.len())).then_some(shared)
}

/// The key of the entry file at `path`: its stem.
fn entry_key_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

/// The live entries of the box that the new entry is near: those that hold an anchor of it and are
/// not declared distinct (the refusals), and the `related` list for the answer (an anchor match that
/// is declared distinct or whose new entry's `kind` the box lists in `shared_anchor_kinds`, then
/// entries that share words with the title; each group ranked by the words it shares with the title,
/// best first, the box's own order within a tie).
fn near_entries(
    bx: &BoxInfo,
    kind: &str,
    effective_status: &str,
    entry: &NewBoxEntry<'_>,
    ctx: &AddContext<'_>,
) -> (Vec<NearMatch>, Vec<Value>) {
    let shares_anchors = bx.shared_anchor_kinds.iter().any(|k| k == kind);
    let distinct_set: std::collections::BTreeSet<&str> = ctx
        .distinct_from
        .iter()
        .map(|s| {
            let t = s.trim();
            t.strip_prefix("[[")
                .and_then(|r| r.strip_suffix("]]"))
                .unwrap_or(t)
        })
        .collect();
    let custom_rels: std::collections::BTreeSet<String> =
        bx.schema.relations.keys().cloned().collect();
    let mut body_relates = std::collections::BTreeSet::new();
    let mut body_conflicts = std::collections::BTreeSet::new();
    let full_doc = format!("---\ntitle: t\n---\n\n{}", entry.body);
    for r in crate::librarian::lifecycle::relations::relations_outside_events(&full_doc) {
        if let Some(res) =
            crate::librarian::kg::ontology::classify_relation_label(&r.label, &custom_rels)
        {
            if let crate::librarian::identity::grammar::Reference::File { repo: None, key }
            | crate::librarian::identity::grammar::Reference::Entry {
                repo: None, key, ..
            } = r.reference
            {
                if res.canonical_rel == "relates_to" {
                    body_relates.insert(key.as_str().to_owned());
                } else if res.canonical_rel == "conflicts_with" {
                    body_conflicts.insert(key.as_str().to_owned());
                }
            }
        }
    }
    let mut clashes = Vec::new();
    let mut declared: Vec<(usize, Value)> = Vec::new();
    let mut by_words: Vec<(usize, Value)> = Vec::new();
    for e in bx.entries.iter().filter(|e| e.live) {
        let key = entry_key_of(&e.path);
        if ctx.replaces.contains(&key.as_str()) {
            continue;
        }
        let mut shared: Vec<String> = e
            .anchor_targets
            .iter()
            .filter(|held| ctx.anchors.iter().any(|new| anchors_overlap(new, held)))
            .cloned()
            .collect();
        shared.dedup();
        if !shared.is_empty() {
            let exempt = shares_anchors
                || e.status == "proposed"
                || distinct_set.contains(key.as_str())
                || body_relates.contains(&key)
                || (effective_status == "proposed" && body_conflicts.contains(&key));
            if exempt {
                let words = related_by_words(entry.title, &e.title).unwrap_or(0);
                declared.push((
                    words,
                    json!({"key": key, "title": e.title, "why": "anchor"}),
                ));
            } else {
                clashes.push(NearMatch {
                    key,
                    collection: None,
                    kind: Some(e.kind.clone()),
                    title: e.title.clone(),
                    anchors: shared,
                });
            }
        } else if let Some(words) = related_by_words(entry.title, &e.title) {
            by_words.push((words, json!({"key": key, "title": e.title, "why": "words"})));
        }
    }
    // A stable sort: entries of one score keep the order the box lists them in.
    declared.sort_by_key(|a| std::cmp::Reverse(a.0));
    by_words.sort_by_key(|a| std::cmp::Reverse(a.0));
    let related = declared
        .into_iter()
        .chain(by_words)
        .map(|(_, v)| v)
        .take(RELATED_SHOWN)
        .collect();
    (clashes, related)
}

/// Whether two anchor targets (`path`, `path#symbol`, `path#symbol@signature`, `doc.md#heading`,
/// `doc.md#@segment`) name overlapping text: the same file, and the same normalized fragment or
/// one of them on the whole file. Granularity scopes (`@signature`, `@contract`, `@proof`, `@full`)
/// on the same symbol overlap.
pub(crate) fn anchors_overlap(a: &str, b: &str) -> bool {
    let split = |t: &str| {
        if let Ok(parsed) = crate::librarian::lifecycle::anchor::parse_target(t) {
            (parsed.path().to_string(), parsed.fragment())
        } else {
            match t.split_once('#') {
                Some((path, fragment)) => (path.to_string(), Some(fragment.to_string())),
                None => (t.to_string(), None),
            }
        }
    };
    let ((pa, fa), (pb, fb)) = (split(a), split(b));
    pa == pb && (fa.is_none() || fb.is_none() || fa == fb)
}

/// One `doc(create)` in the box: `title` and `body` are the entry's own, `like` gives the status and
/// the declared fields and tags. A refusal of `doc` passes through with what the box declares
/// ([`naming_the_declared`]), or names the closed entry that holds the key
/// ([`naming_the_key_holder`]).
async fn create_entry(
    door: &dyn DocDoor,
    bx: &BoxInfo,
    kind: &str,
    title: &str,
    body: &str,
    like: &NewBoxEntry<'_>,
    fixed_stem: Option<&str>,
) -> Result<Value> {
    let mut input = json!({
        "action": "create",
        "collection": bx.key,
        "kind": kind,
        "title": title,
        "body": body,
    });
    if let Some(status) = like.status {
        input["status"] = json!(status);
    }
    if let Some(fields) = like.fields {
        input["extra"] = fields.clone();
    }
    if let Some(stem) = fixed_stem {
        match input.get_mut("extra").and_then(Value::as_object_mut) {
            Some(extra) => {
                extra.insert("fixed_stem".to_string(), json!(stem));
            }
            None => {
                input["extra"] = json!({"fixed_stem": stem});
            }
        }
    }
    if !like.tags.is_empty() {
        input["tags"] = json!(like.tags);
    }
    door.call(input)
        .await
        .map_err(|e| naming_the_declared(bx, e))
        .map_err(|e| naming_the_key_holder(bx, e))
}

pub(crate) struct SplitSections {
    pub(crate) intro: String,
    pub(crate) sections: Vec<(String, String)>,
    pub(crate) relations_tail: Option<String>,
    pub(crate) provenance_tail: Option<String>,
}

/// Strip trailing `**Promoted from:** ...` line(s) from the end of a section (outside fenced code
/// blocks, as judged by [`crate::util::markdown_fence::code_lines`] over the whole body, and
/// excluding indented code lines) so a split keeps provenance on the parent index entry instead of
/// burying it inside the last child section.
fn strip_trailing_promoted_from(lines: &[&str], is_code: &[bool]) -> (String, Option<String>) {
    let mut cut = lines.len();
    let mut collected: Vec<&str> = Vec::new();
    let mut i = lines.len();
    while i > 0 {
        i -= 1;
        let line = lines[i];
        if line.trim().is_empty() {
            continue;
        }
        let indented_code = line.starts_with("    ") || line.starts_with('\t');
        if !is_code[i] && !indented_code && line.trim_start().starts_with("**Promoted from:**") {
            collected.push(line.trim_end());
            cut = i;
            continue;
        }
        break;
    }
    if collected.is_empty() {
        let text = lines.join("\n");
        return (format!("{}\n", text.trim()), None);
    }
    collected.reverse();
    let kept = lines[..cut].join("\n");
    let kept = format!("{}\n", kept.trim());
    let provenance = format!("{}\n", collected.join("\n\n"));
    (kept, Some(provenance))
}

/// The parts of `body` that a split cuts: the text before its first `## ` heading, one
/// `(heading text, section text)` per non-`Relations` `## ` section, any `## Relations`
/// section(s) preserved whole for the parent/index entry (never split into a `"Relations"` child),
/// and any trailing `**Promoted from:**` provenance line(s) extracted from the last non-`Relations`
/// section so provenance stays on the parent/index entry rather than landing inside the last child.
/// `None` when the body has fewer than two non-`Relations` `## ` headings.
pub(crate) fn split_by_sections(body: &str) -> Option<SplitSections> {
    let lines: Vec<&str> = body.lines().collect();
    let code = crate::util::markdown_fence::code_lines(lines.iter().copied());
    let cuts: Vec<HeadingInfo> = parse_all_headings(body)
        .into_iter()
        .filter(|h| h.level == 2)
        .collect();
    if cuts.len() < 2 {
        return None;
    }
    let text_of = |from: usize, to: usize| -> String {
        let text = lines[from..to].join("\n");
        format!("{}\n", text.trim())
    };
    let intro = text_of(0, cuts[0].line - 1);
    let mut section_ranges = Vec::new();
    let mut relations_blocks = Vec::new();
    for (i, cut) in cuts.iter().enumerate() {
        let end = cuts.get(i + 1).map_or(lines.len(), |next| next.line - 1);
        let title = strip_inline_formatting(cut.text.trim_start_matches('#'))
            .trim()
            .to_string();
        if cut.text.trim_end() == crate::librarian::text::link_text::RELATIONS_HEADING
            || title.eq_ignore_ascii_case("relations")
        {
            relations_blocks.push(text_of(cut.line - 1, end));
        } else {
            section_ranges.push((title, cut.line, end));
        }
    }
    if section_ranges.len() < 2 {
        return None;
    }
    let last_idx = section_ranges.len() - 1;
    let mut sections = Vec::with_capacity(section_ranges.len());
    let mut provenance_tail = None;
    for (idx, (title, start, end)) in section_ranges.into_iter().enumerate() {
        if idx == last_idx {
            let (kept, prov) = strip_trailing_promoted_from(&lines[start..end], &code[start..end]);
            provenance_tail = prov;
            sections.push((title, kept));
        } else {
            sections.push((title, text_of(start, end)));
        }
    }
    let relations_tail = (!relations_blocks.is_empty()).then(|| relations_blocks.join("\n"));
    Some(SplitSections {
        intro,
        sections,
        relations_tail,
        provenance_tail,
    })
}

/// The refusal of a split that failed after it wrote: it names every key written so far. Before the
/// first write nothing is in the working tree, so the refusal of `doc` is the answer, as it is for an
/// add that does not split.
fn after_writes(keys: &[String], cause: anyhow::Error) -> anyhow::Error {
    if keys.is_empty() {
        return cause;
    }
    refuse(
        format!(
            "the split stopped after it wrote {}: {cause:#}",
            keys.join(", ")
        ),
        "the written entries are in the working tree; remove them or finish the split by hand",
    )
}

/// The `add` of a body over the cap: one child entry per `## ` section, then the index entry under the
/// title asked for, whose body is the text before the first section and a `## Parts` list of the
/// children in order. Each child then gets a `**Part of:** [[<index key>]]` line. Everything that can
/// refuse refuses before the first write: no section; an index title that is not one line with a slug;
/// a section that with its `**Part of:**` line is over the cap; a section title with no slug; a key no
/// entry can have (`readme`, 16 hex characters); a section title that the index, another section or a
/// live entry has, or a key that any entry of the box holds; an index over the cap itself. Answers
/// what `doc(create)` answers for the index entry, with `children` (`{title, path, key}` in order)
/// and `split`, so every caller of [`file_entry`] names the index entry as it names any entry it filed.
async fn file_split(
    door: &dyn DocDoor,
    bx: &BoxInfo,
    kind: &str,
    entry: &NewBoxEntry<'_>,
    cap: u32,
    live: &[Entry],
    fixed_stem: Option<&str>,
) -> Result<Value> {
    let key = bx.key.as_str();
    let over = |what: String, n: usize| {
        format!("{what} is {n} B and box `{key}` caps an entry at {cap} B")
    };
    let Some(SplitSections {
        intro,
        sections,
        relations_tail,
        provenance_tail,
    }) = split_by_sections(entry.body)
    else {
        return Err(refuse(
            over("the body".to_string(), entry.body.trim().len()),
            "split it: file each part with add and link them from one index entry, or add `## ` \
             headings so add splits it",
        ));
    };
    // The index entry is written last, so what `doc(create)` refuses of its title is refused here.
    let one_line = !entry.title.contains(['\n', '\r']);
    let Some(index_slug) = slug(entry.title).filter(|_| one_line) else {
        return Err(refuse(
            format!(
                "the index entry `{}` is not one line with a letter or digit (a-z, 0-9), so it \
                 cannot become an entry key",
                entry.title
            ),
            "give the entry a one-line title with a letter or digit",
        ));
    };
    // The key a child or the index gets today, as `doc(create)` builds it, or why no entry can have
    // it. A slug is canonical, so a bad key is the hex shape.
    let today = chrono::Utc::now().date_naive();
    let key_of = |slug: &str| {
        entry_stem(bx.key_style, today, slug)
            .map(|k| k.as_str().to_string())
            .map_err(|e| match e {
                StemError::ReservedName(n) => format!("`{n}`, the name of the box's readme"),
                StemError::BadKey(_) => {
                    format!("`{slug}`, 16 hex characters: the shape of a repo id")
                }
            })
    };
    // The entry of the box, live or closed, whose file has the stem `key`.
    let holder_of = |key: &str| {
        bx.entries
            .iter()
            .find(|e| Path::new(&e.path).file_stem().and_then(|s| s.to_str()) == Some(key))
            .map(|e| format!("the entry `{}` (status `{}`)", e.title, e.status))
    };
    let index_key = key_of(&index_slug).map_err(|why| {
        refuse(
            format!("the index entry `{}` would get the key {why}", entry.title),
            "give the entry another title",
        )
    })?;
    // `file_entry_in` has refused a live entry with the same normalised title already.
    if let Some(holder) = holder_of(&index_key) {
        return Err(refuse(
            format!(
                "the index entry `{}` would get the key `{index_key}` of {holder}",
                entry.title
            ),
            "give the entry another title",
        ));
    }
    // The text that `rewrite_entry` appends to a child below, without the line break that ends it:
    // the cap counts the text of a body.
    let part_of_line = PART_OF_FIXED + index_key.len();
    // The title and key of the index and of each section before this one, which a child must not repeat.
    let mut seen = vec![(
        normalise(entry.title),
        index_key,
        format!("the index entry `{}`", entry.title),
    )];
    for (title, text) in &sections {
        let n = text.trim().len();
        let with_line = n + part_of_line;
        if with_line > cap as usize {
            return Err(refuse(
                format!(
                    "the section `{title}` is {n} B, {with_line} B with its Part of line; box `{key}` \
                     caps an entry at {cap} B"
                ),
                "shorten that section, or split it into sections of its own and add again",
            ));
        }
        let Some(child_slug) = slug(title) else {
            return Err(refuse(
                format!(
                    "the section `{title}` has no letter or digit (a-z, 0-9), so it cannot become the \
                     key of a child entry"
                ),
                "rename the heading, then add again",
            ));
        };
        let child_key = key_of(&child_slug).map_err(|why| {
            refuse(
                format!("the section `{title}` would become a child entry with the key {why}"),
                "rename the heading, then add again",
            )
        })?;
        let wanted = normalise(title);
        let clash = seen
            .iter()
            .find(|(n, k, _)| *n == wanted || *k == child_key)
            .map(|(n, _, holder)| {
                let what = if *n == wanted { "title" } else { "key" };
                format!("the {what} of {holder}")
            })
            .or_else(|| {
                live.iter()
                    .find(|e| normalise(&e.title) == wanted)
                    .map(|e| format!("the title of the live entry `{}`", e.title))
            })
            .or_else(|| holder_of(&child_key).map(|h| format!("the key `{child_key}` of {h}")));
        if let Some(clash) = clash {
            return Err(refuse(
                format!("the section `{title}` would become a child entry with {clash}"),
                "rename the heading, then add again",
            ));
        }
        seen.push((wanted, child_key, format!("the section `{title}`")));
    }
    let relations_extra = relations_tail
        .as_ref()
        .map_or(0, |s| "\n\n".len() + s.trim().len());
    let provenance_extra = provenance_tail
        .as_ref()
        .map_or(0, |s| "\n\n".len() + s.trim().len());
    let estimate = intro.len()
        + "\n\n## Parts\n\n".len()
        + sections
            .iter()
            .map(|(t, _)| 2 * t.len() + 24)
            .sum::<usize>()
        + relations_extra
        + provenance_extra;
    if estimate > cap as usize {
        return Err(refuse(
            format!(
                "the index entry of {} parts would be about {estimate} B and box `{key}` caps an \
                 entry at {cap} B",
                sections.len()
            ),
            "split the body into fewer, larger parts",
        ));
    }

    let mut made: Vec<Value> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for (title, text) in &sections {
        let child = create_entry(door, bx, kind, title, text, entry, None)
            .await
            .map_err(|e| after_writes(&keys, e))?;
        keys.push(child["key"].as_str().unwrap_or_default().to_string());
        made.push(child);
    }
    let parts: String = made
        .iter()
        .zip(&sections)
        .map(|(child, (title, _))| {
            format!(
                "- [[{}]] {title}\n",
                child["key"].as_str().unwrap_or_default()
            )
        })
        .collect();
    let mut index_body = format!("{}\n\n## Parts\n\n{parts}", intro.trim_end());
    if let Some(rel_sec) = relations_tail {
        index_body.push('\n');
        index_body.push_str(rel_sec.trim());
        index_body.push('\n');
    }
    if let Some(prov) = provenance_tail {
        index_body.push('\n');
        index_body.push_str(prov.trim());
        index_body.push('\n');
    }
    let mut index = create_entry(door, bx, kind, entry.title, &index_body, entry, fixed_stem)
        .await
        .map_err(|e| after_writes(&keys, e))?;
    let index_key = index["key"].as_str().unwrap_or_default().to_string();
    keys.push(index_key.clone());
    let mut children = Vec::new();
    for (child, (title, _)) in made.iter().zip(&sections) {
        let path = child["abs_path"]
            .as_str()
            .or(child["rel_path"].as_str())
            .unwrap_or_default()
            .to_string();
        let id = reference_of(child).unwrap_or_default();
        rewrite_entry(door, key, &id, &path, None, None, |body| {
            let trimmed = body.trim_end();
            Ok(if trimmed.is_empty() {
                format!("**Part of:** [[{index_key}]]\n")
            } else {
                format!("{trimmed}\n\n**Part of:** [[{index_key}]]\n")
            })
        })
        .await
        .map_err(|e| after_writes(&keys, e))?;
        children.push(json!({
            "title": title,
            "path": path,
            "key": child["key"],
        }));
    }
    index["children"] = json!(children);
    index["split"] = json!(format!(
        "{} sections over the cap of {cap} B became child entries",
        sections.len()
    ));
    // The text of the body, as the cap counts it and as `edit` measures the entry later.
    index["bytes"] = json!(index_body.trim().len());
    index["entry_cap"] = json!(cap);
    Ok(index)
}

/// The file a `doc(create)` answer names, absolute and `/`-separated: its `abs_path` when it has
/// one, else its `rel_path` under the git root of `root` (the derived path's answer
/// on an opted-in checkout leaves out `abs_path` and names the file by its git-root-relative
/// `rel_path`, E4c-2); empty when it names neither.
pub(crate) fn created_path(root: &Path, created: &Value) -> String {
    if let Some(abs) = created["abs_path"].as_str() {
        return abs.to_string();
    }
    let Some(rel) = created["rel_path"].as_str() else {
        return String::new();
    };
    let git_root = crate::librarian::current_project::lookup_git_root(root)
        .unwrap_or_else(|| root.to_path_buf());
    crate::util::fs::to_forward_slash(&git_root.join(rel))
}

/// The handle by which `door` writes the anchors of the document a `doc(create)` answer names:
/// the answer's `id` when it has one (a document no key addresses), else its `key`. A `create`
/// answer carries one of the two. Empty when the answer names no document the door can address.
pub(crate) fn created_anchor_handle(created: &Value) -> String {
    reference_of(created).unwrap_or_default()
}

/// What a box is: its key, its folder (absolute, no trailing separator), what its readme
/// declares (the entry kinds, the field names, and the status words with their class: `open`,
/// `blocked`, `deferred`, `terminal`), and its entries as the folder held them when it was opened.
struct BoxInfo {
    key: String,
    dir: String,
    /// The folder of the box relative to the git root of the door's root, `/`-separated, with no
    /// trailing separator: the coordinates a derived `doc(find)` item names its file in
    /// (`rel_path`, E4c-2), and a `rel_path` filter value (the derived index compares it with
    /// `rel_path`, I7).
    rel_dir: String,
    /// The git root `rel_dir` is relative to, canonical as the door's root is.
    git_root: std::path::PathBuf,
    entry_kinds: Vec<String>,
    /// The kinds whose entries take anchors: `anchored_kinds` of the readme, else `decision`.
    anchored_kinds: Vec<String>,
    /// The kinds that may be filed beside a live entry that holds an overlapping anchor:
    /// `shared_anchor_kinds` of the readme, else none.
    shared_anchor_kinds: Vec<String>,
    /// The most bytes an entry body may hold: `entry_cap` of the readme, `None` when it sets none.
    entry_cap: Option<u32>,
    /// How the keys of the box's entries are made: `<YYYY-MM-DD>-<slug>` or `<slug>`.
    key_style: KeyStyle,
    /// The line that tells a writer what the readme limits ([`CollectionSchema::write_contract`]).
    contract: Option<String>,
    fields: Vec<String>,
    statuses: BTreeMap<String, String>,
    /// The schema of the readme, which the file contract gate reads.
    schema: CollectionSchema,
    /// The collection folder relative to the door's root, as the loader names it: the `dir` the
    /// gate takes.
    collection_dir: String,
    /// The entries of the folder that are not archived, live and terminal, in the order
    /// `lifecycle::listing::rows` gives them (newest `created` first).
    entries: Vec<Entry>,
    /// How many archived entries the folder holds.
    archived: usize,
    /// The entry files that do not parse (and were read), repo-relative, in path order.
    unparsed: Vec<String>,
    /// The entry files that could not be read. Always empty for a box opened to write, which
    /// refuses such a file instead.
    unread: Vec<Unread>,
}

/// What a box is opened for, which picks the loader: a read verb shows what it can read and names
/// the rest, a write verb must see every title (the duplicate and ambiguity checks), so one file
/// it cannot read refuses it.
#[derive(Clone, Copy)]
enum Opening {
    /// `list` and a query: [`load_collection_lenient`].
    Read,
    /// `add`, `edit`, `now`, `close`: [`load_collection`].
    Write,
}

/// One entry of a box: from the box folder (`open_box`), or as `doc(find)` lists it (a box query).
#[derive(Clone, Debug)]
struct Entry {
    /// What names the entry in the next `doc` call: its key. From the box folder, the file's stem
    /// ([`entry_handle`]); from a `doc(find)` item, [`reference_of`] the item.
    id: String,
    title: String,
    status: String,
    /// The entry kind of the file; empty for an entry `doc(find)` lists.
    kind: String,
    /// Absolute, `/`-separated.
    path: String,
    /// Live as `lifecycle::listing::rows` has it: not archived, and its status class is not
    /// `terminal`.
    live: bool,
    /// The anchors of the entry, as its file lists them (`path`, `path#symbol` or `doc.md#heading`);
    /// empty for an entry that `doc(find)` lists, which does not carry them.
    anchor_targets: Vec<String>,
}

/// The files of a box folder that are not entries.
const NOT_ENTRIES: [&str; 3] = ["readme.md", "index.md", "statistics.md"];

/// How many chunk hits of one artifact a `doc(find, semantic=…)` page can hold: `doc(find)` keeps
/// the best two chunks per artifact (the `2` passed to `semantic_page` in
/// `src/librarian/tools/find.rs`). A box query sizes its page by it, so that entries counted once
/// can still fill `limit`.
const HITS_PER_ARTIFACT: usize = 2;

/// A refusal of the caller's input: `RecoverableError`, so the agent gets the hint and retries.
pub(super) fn refuse(message: impl Into<String>, hint: impl Into<String>) -> anyhow::Error {
    RecoverableError::with_hint(message, hint).into()
}

/// The file contract of the readme, asked where an entry is put in a status: a move into a status the
/// contract of its kind binds is made only on an entry that holds the files it requires, the files
/// `planned` counted (the command line's `--attach`; `promote`, the files it moved to the target; the
/// memory route plans none). The caller asks only when the status moves.
fn gate_move(
    door: &dyn DocDoor,
    bx: &BoxInfo,
    entry: &Entry,
    verb: &str,
    status: &str,
    planned: &[PlannedFile],
) -> Result<()> {
    let key = Path::new(&entry.path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&entry.path);
    let write = StatusWrite {
        box_key: &bx.key,
        verb,
        dir: &bx.collection_dir,
        entry: key,
        entry_key: Some(key),
        kind: &entry.kind,
        status,
        attach_via: None,
    };
    gate_status(door.root(), &bx.schema, &write, planned)
        .map_err(|r| refuse(r.reason, r.hint.unwrap_or_default()))
}

/// A title as the duplicate check compares it: lowercase, punctuation removed, whitespace
/// collapsed (the duplicate rule of `codescout box <key> add`). The read verbs of a
/// box (`cli::boxes::read`) name an entry by a title with the same rule.
pub(crate) fn normalise(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The name by which `doc` is handed the entry file `abs`: its key, the file's stem (`create` names
/// an entry by it), in every checkout (K1). A file name that is no key, or a key another file
/// holds, is refused by `doc` with the remedy, to rename the file.
pub(super) fn entry_handle(abs: &Path) -> String {
    match abs.file_stem() {
        Some(stem) => stem.to_string_lossy().into_owned(),
        None => crate::util::fs::to_forward_slash(abs),
    }
}

/// Reads the box `key` from its folder under the door's root: the box folder, the entry kinds,
/// fields and status words (with their classes) the readme declares, and the entries the folder
/// holds. The catalog is not asked, so a readme or an entry file it has no row for is seen.
/// `opening` picks the loader: [`load_collection_lenient`] to read, which names an entry file it
/// cannot read in `unread`, and [`load_collection`] to write, which refuses the box for it.
async fn open_box(door: &dyn DocDoor, key: &str, opening: Opening) -> Result<BoxInfo> {
    let loaded = match opening {
        Opening::Read => load_collection_lenient(door.root(), key),
        Opening::Write => load_collection(door.root(), key),
    };
    let loaded = match loaded {
        Ok(loaded) => loaded,
        Err(CollectionLoadError::NotFound(_)) => return Err(no_box(door, key).await),
        Err(e) => return Err(load_refusal(&e, None)),
    };
    let schema = loaded.schema();
    let dir = crate::util::fs::to_forward_slash(&door.root().join(&loaded.dir));
    let git_root = crate::librarian::current_project::lookup_git_root(door.root())
        .unwrap_or_else(|| door.root().to_path_buf());
    let rel_dir = door
        .root()
        .join(&loaded.dir)
        .strip_prefix(&git_root)
        .map(crate::util::fs::to_forward_slash)
        .unwrap_or_else(|_| crate::util::fs::to_forward_slash(Path::new(&loaded.dir)));
    let rows = crate::librarian::lifecycle::listing::rows(&loaded);
    let archived = rows.iter().filter(|row| row.node.archived).count();
    let entries = rows
        .into_iter()
        .filter(|row| !row.node.archived)
        .map(|row| {
            let abs = door.root().join(&row.node.rel_path);
            Entry {
                id: entry_handle(&abs),
                title: row.node.meta.title.clone(),
                status: row.node.meta.status.clone(),
                kind: row.node.meta.entry_kind.clone(),
                path: crate::util::fs::to_forward_slash(&abs),
                live: row.live,
                anchor_targets: row
                    .node
                    .meta
                    .anchors
                    .iter()
                    .map(|a| a.target.to_string())
                    .collect(),
            }
        })
        .collect();
    let statuses = schema
        .statuses
        .iter()
        .filter_map(|(word, class)| {
            let class = serde_json::to_value(class).ok()?;
            Some((word.clone(), class.as_str()?.to_string()))
        })
        .collect();
    Ok(BoxInfo {
        key: key.to_string(),
        dir,
        rel_dir,
        git_root,
        entry_kinds: schema.entry_kinds.clone(),
        anchored_kinds: schema.anchored().into_iter().map(String::from).collect(),
        shared_anchor_kinds: schema.shared_anchor_kinds.clone(),
        entry_cap: schema.entry_cap,
        key_style: schema.key_style,
        contract: schema.write_contract(),
        fields: schema.fields.keys().cloned().collect(),
        statuses,
        schema: schema.clone(),
        collection_dir: loaded.dir.clone(),
        entries,
        archived,
        unparsed: crate::librarian::lifecycle::listing::unparsed_only(&loaded)
            .into_iter()
            .cloned()
            .collect(),
        unread: loaded.unread.clone(),
    })
}

/// The hint of a refusal whose key opens no box.
const BOX_KEY_HINT: &str = "pass the key of a box (a collection readme), such as `residuals`";

/// The refusal of a key no live box folder holds a readme for. When `doc` knows a document by the
/// key and it is not a collection, the refusal names its kind; otherwise it names the folders that
/// were searched.
async fn no_box(door: &dyn DocDoor, key: &str) -> anyhow::Error {
    if let Ok(got) = door.call(json!({ "action": "get", "id": key })).await {
        let kind = got["kind"].as_str().unwrap_or_default();
        if kind != "collection" {
            return refuse(
                format!("`{key}` names a document of kind `{kind}`, not a box"),
                BOX_KEY_HINT,
            );
        }
    }
    load_refusal(
        &CollectionLoadError::NotFound(key.to_string()),
        Some(BOX_KEY_HINT),
    )
}

/// A [`CollectionLoadError`] as a refusal: its problem as the message, and `hint`, or else the
/// error's own remedy, as the hint. Each text of the error is `<problem>; <remedy>`, and no remedy
/// holds a `; `.
fn load_refusal(e: &CollectionLoadError, hint: Option<&str>) -> anyhow::Error {
    let text = e.to_string();
    let (problem, remedy) = text.rsplit_once("; ").unwrap_or((text.as_str(), ""));
    refuse(problem, hint.unwrap_or(remedy))
}

/// Adds what the box declares to a refusal of `doc(create)` or `doc(update)` that names a kind, a status or a field
/// the readme does not declare without saying which ones it does. The refusal passes through; only
/// its message gets the list appended, so the agent can correct the call at once. A status is
/// listed only for a status the readme does not declare: a refusal that names a status for
/// another reason (a `ref` value whose entry has another status) keeps its own remedy.
fn naming_the_declared(bx: &BoxInfo, mut e: anyhow::Error) -> anyhow::Error {
    let Some(refusal) = e.downcast_mut::<RecoverableError>() else {
        return e;
    };
    let mut declared = Vec::new();
    if refusal.message.contains("entry_kind \"") {
        declared.push(format!("entry_kinds: {}", bx.entry_kinds.join(", ")));
    }
    if refusal.message.contains("status \"") && refusal.message.contains("\" is not declared") {
        let words: Vec<&str> = bx.statuses.keys().map(String::as_str).collect();
        declared.push(format!("statuses: {}", words.join(", ")));
    }
    if refusal.message.contains("is not a writable field") {
        declared.push(format!("fields: {}", bx.fields.join(", ")));
    }
    if !declared.is_empty() {
        refusal.message = format!(
            "{} (box `{}` declares {})",
            refusal.message,
            bx.key,
            declared.join("; ")
        );
    }
    e
}

/// Says why `doc(create)` refused with `path exists: <rel_path>` when the file at that path is a
/// terminal (closed) entry of the box: a closed entry does not block its title (the duplicate check
/// counts live entries), but its key is the one a new entry of the same title and day would take.
/// Any other refusal passes through unchanged.
fn naming_the_key_holder(bx: &BoxInfo, e: anyhow::Error) -> anyhow::Error {
    let Some(refusal) = e.downcast_ref::<RecoverableError>() else {
        return e;
    };
    let Some(rest) = refusal.message.strip_prefix("path exists: ") else {
        return e;
    };
    let rel = rest.split_once("; ").map_or(rest, |(rel, _)| rel);
    let Some(holder) = bx
        .entries
        .iter()
        .find(|entry| !entry.live && entry.path.ends_with(&format!("/{rel}")))
    else {
        return e;
    };
    let reopen: Vec<&str> = bx
        .statuses
        .iter()
        .filter(|(_, class)| class.as_str() != "terminal")
        .map(|(word, _)| word.as_str())
        .collect();
    refuse(
        format!(
            "box `{}` has a closed entry at {} (`{}`, status `{}`) that holds the key the new \
             entry would take",
            bx.key, holder.path, holder.title, holder.status
        ),
        format!(
            "give the new entry another title, or reopen that entry with \
             codescout call doc '{{\"action\":\"update\",\"id\":\"{}\",\"patch\":{{\"status\":\"…\"}}}}' \
             and a status that is not terminal ({})",
            holder.id,
            reopen.join(", ")
        ),
    )
}

/// Ranks a page of semantic box entries and returns the source page for its diagnostics. The page
/// is one `doc(find)` over the folders of `boxes`: the filter is `rel_path contains <folder>/` for
/// one box and an `or` of those for several. Each entry comes with the index in `boxes` of the box
/// whose folder holds it. Terminal entries are included. Archived documents, nested files and box
/// metadata are excluded. The page also has room to detect that more entries may match.
async fn ranked_entries(
    door: &dyn DocDoor,
    boxes: &[BoxInfo],
    query: &str,
    limit: usize,
) -> Result<(Vec<(usize, Entry)>, bool, Value)> {
    // A semantic page holds chunk hits, up to `HITS_PER_ARTIFACT` of one artifact, and not every
    // artifact is an entry (the readme can be one). So ask for room for `limit` entries plus one
    // (to see whether more match) plus the files that are not entries, each at its most hits: then
    // a page that is not full has shown every entry it ranks. The room is what is asked, within
    // `doc(find)`'s own cap.
    let asked = rows_asked(limit);
    let room = asked.min(crate::librarian::tools::find::MAX_LIMIT);
    let in_folder =
        |bx: &BoxInfo| json!({ "rel_path": { "contains": format!("{}/", bx.rel_dir) } });
    let filter = match boxes {
        [one] => in_folder(one),
        many => json!({ "or": many.iter().map(in_folder).collect::<Vec<_>>() }),
    };
    let page = door
        .call(json!({
            "action": "find",
            "filter": filter,
            "offset": 0,
            "semantic": query,
            "limit": asked,
        }))
        .await?;
    let named = || {
        boxes
            .iter()
            .map(|bx| format!("`{}`", bx.key))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let items = page["items"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("doc(find) answered for box {} without items", named()))?;
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in items {
        // An item of the derived index names its file by `rel_path` (git-root relative), or by
        // `abs_path` where it has one, and its document by `key` where the key addresses it
        // (E4c-2, E5a-R6). The entry's `path` is absolute either way.
        let Some(id) = reference_of(item) else {
            continue;
        };
        // The boxes of one door share a git root, so the first resolves the path of any item.
        let Some(path) = boxes.first().and_then(|bx| item_path(bx, item)) else {
            continue;
        };
        // A semantic page can hold two chunk hits of one file; the first is the better ranked, and
        // the entry is listed once, at that rank. The file is what counts, not its key: two boxes
        // can hold files of one stem (a copied or imported file), and a derived item's key is the stem.
        if !seen.insert(path.clone()) {
            continue;
        }
        let p = Path::new(&path);
        // The box of an entry is the one whose folder is its parent: the page may hold the files
        // of a box that was not asked for, and a folder nested in a box's folder.
        let Some(bx_index) = boxes
            .iter()
            .position(|bx| p.parent() == Some(Path::new(&bx.dir)))
        else {
            continue;
        };
        let bx = &boxes[bx_index];
        let is_entry = p
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| !NOT_ENTRIES.contains(&n));
        if is_entry {
            entries.push((
                bx_index,
                Entry {
                    id,
                    title: item["title"].as_str().unwrap_or_default().to_string(),
                    status: item["status"].as_str().unwrap_or_default().to_string(),
                    kind: item["entry_kind"].as_str().unwrap_or_default().to_string(),
                    path,
                    live: bx
                        .statuses
                        .get(item["status"].as_str().unwrap_or_default())
                        .is_none_or(|class| class != "terminal"),
                    anchor_targets: Vec::new(),
                },
            ));
        }
    }
    let full = page_full(&page, room);
    // A store that lacks vectors for some chunks leaves their entries out of the page, however
    // well the title matches: the titles of the boxes' entries stand in for the missing ranks.
    let lacks_vectors = page["semantic_coverage"]["embedded"]
        .as_u64()
        .zip(page["semantic_coverage"]["chunks"].as_u64())
        .is_some_and(|(embedded, chunks)| embedded < chunks);
    if lacks_vectors {
        let pool = boxes
            .iter()
            .enumerate()
            .flat_map(|(at, bx)| bx.entries.iter().cloned().map(move |e| (at, e)))
            .collect();
        entries = fuse_title_rank(entries, pool, query);
    }
    Ok((entries, full, page))
}

/// The ranked entries of a page whose store lacks vectors, with the entries of `pool` whose title
/// shares the words of `query` fused in by reciprocal rank ([`ranked_entries`]).
fn fuse_title_rank(
    ranked: Vec<(usize, Entry)>,
    pool: Vec<(usize, Entry)>,
    query: &str,
) -> Vec<(usize, Entry)> {
    // The words of a text, lowercased, once each.
    let words = |text: &str| -> std::collections::BTreeSet<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let wanted = words(query);
    if wanted.is_empty() {
        return ranked;
    }
    // The titles that hold at least this share of the query's words are the lexical list, best
    // overlap first; a pool order breaks a tie.
    const MIN_OVERLAP: f64 = 0.6;
    let mut lexical: Vec<(f64, usize)> = pool
        .iter()
        .enumerate()
        .filter_map(|(at, (_, entry))| {
            let held = words(&entry.title);
            let share =
                wanted.iter().filter(|w| held.contains(*w)).count() as f64 / wanted.len() as f64;
            (share >= MIN_OVERLAP).then_some((share, at))
        })
        .collect();
    if lexical.is_empty() {
        return ranked;
    }
    lexical.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    // Reciprocal rank fusion of the two lists, keyed by the file; the vector list comes first, so
    // it wins a tie.
    const K: f64 = 60.0;
    let mut scored: Vec<(f64, (usize, Entry))> = Vec::new();
    for (rank, item) in ranked.into_iter().enumerate() {
        scored.push((1.0 / (K + rank as f64 + 1.0), item));
    }
    for (rank, (share, at)) in lexical.into_iter().enumerate() {
        let item = pool[at].clone();
        // The lexical list stands in for the vectors the store lacks, so a title that holds every
        // word of the query counts double and a weaker overlap counts in proportion.
        let gain = 2.0 * share / (K + rank as f64 + 1.0);
        match scored.iter_mut().find(|(_, (_, e))| e.path == item.1.path) {
            Some((score, _)) => *score += gain,
            None => scored.push((gain, item)),
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().map(|(_, item)| item).collect()
}

/// Reads the live entries already loaded from the box folder.
fn live_entries(bx: &BoxInfo) -> Vec<Entry> {
    bx.entries
        .iter()
        .filter(|entry| entry.live)
        .cloned()
        .collect()
}

/// Whether `doc(find)` filled the page of `room` rows, so rows past it were not seen. Rows it
/// dropped after filling the page (`hints.dropped_after_page`) were on the page, so they count.
fn page_full(page: &Value, room: usize) -> bool {
    let kept = page["items"].as_array().map_or(0, Vec::len);
    let dropped = page["hints"]["dropped_after_page"].as_u64().unwrap_or(0) as usize;
    kept + dropped >= room
}

/// The absolute, `/`-separated path of the file a `doc(find)` item names: its `abs_path` when it
/// has one, else its `rel_path` under the box's git root (the derived index, E4c-2); `None` when
/// it names neither.
fn item_path(bx: &BoxInfo, item: &Value) -> Option<String> {
    if let Some(abs) = item["abs_path"].as_str() {
        return Some(abs.to_string());
    }
    let rel = item["rel_path"].as_str()?;
    Some(crate::util::fs::to_forward_slash(&bx.git_root.join(rel)))
}

/// Replaces `old_string` by `new_string` in the body of the live entry titled `subject`. `old_string`
/// must occur exactly once in the entry's body (its frontmatter is not touched).
pub(crate) async fn box_edit(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    old_string: &str,
    new_string: &str,
) -> Result<Value> {
    box_edit_all(
        door,
        box_key,
        subject,
        &[(old_string.to_string(), new_string.to_string())],
    )
    .await
}

/// Applies each `(old, new)` of `edits`, in order, to the body of the live entry titled `subject`:
/// each `old` must occur exactly once in the body as the earlier pairs left it. The entry is written
/// once, after the last pair, so a pair that cannot apply (the refusal names it when there are
/// several) leaves the entry as it was.
pub(crate) async fn box_edit_all(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    edits: &[(String, String)],
) -> Result<Value> {
    box_edit_all_with_distinct(door, box_key, subject, edits, &[]).await
}

pub(crate) async fn box_edit_all_with_distinct(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    edits: &[(String, String)],
    distinct_from: &[String],
) -> Result<Value> {
    box_rewrite_with_distinct(door, box_key, subject, distinct_from, |body| {
        apply_pairs(body, edits)
    })
    .await
}

/// A change of an entry's body, as `edit` takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BodyChange {
    /// Each `(old, new)` in this order ([`apply_pairs`]).
    Pairs(Vec<(String, String)>),
    /// The whole body.
    Whole(String),
}

impl BodyChange {
    fn apply(&self, body: &str) -> Result<String> {
        match self {
            BodyChange::Pairs(edits) => apply_pairs(body, edits),
            BodyChange::Whole(next) => Ok(next.clone()),
        }
    }
}

/// `body` after each `(old, new)` of `edits`: each `old` must occur exactly once in the body as the
/// earlier pairs left it, and the refusal names the pair when there are several.
fn apply_pairs(body: &str, edits: &[(String, String)]) -> Result<String> {
    let mut text = body.to_string();
    for (at, (old, new)) in edits.iter().enumerate() {
        text = edit_in_entry(&text, old, new).map_err(|e| {
            if edits.len() == 1 {
                e
            } else {
                refuse(
                    format!("pair {} of {}: {e}", at + 1, edits.len()),
                    "nothing was written; fix that pair and repeat the call",
                )
            }
        })?;
    }
    Ok(text)
}

/// `body` with the `**Relates to:**` lines of `distinct_from`, or `None` when they would take it past
/// the cap: next to a body change the edge is left out, and the change is not refused for it.
fn distinct_within_cap(
    root: &Path,
    body: &str,
    distinct_from: &[String],
    cap: Option<u32>,
    overlay_ctx: &crate::librarian::kg::overlay::OverlayContext,
) -> Option<String> {
    let spliced = crate::librarian::kg::hydrate::splice_distinct_from_relations(
        root,
        body,
        distinct_from,
        Some(overlay_ctx),
    );
    cap.is_none_or(|cap| spliced.trim().len() <= cap as usize)
        .then_some(spliced)
}

/// Writes `change` of the whole body of the live entry titled `subject` (its frontmatter is not
/// touched), checking closed-world Knowledge Graph constraints before writing.
pub(crate) async fn box_rewrite(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    change: impl FnOnce(&str) -> Result<String>,
) -> Result<Value> {
    box_rewrite_with_distinct(door, box_key, subject, &[], change).await
}

pub(crate) async fn box_rewrite_with_distinct(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    distinct_from: &[String],
    change: impl FnOnce(&str) -> Result<String>,
) -> Result<Value> {
    let bx = open_box(door, box_key, Opening::Write).await?;
    let entry = find_entry(&bx, subject)?;
    let root = door.root().to_path_buf();
    let box_addr = bx
        .collection_dir
        .strip_prefix("docs/boxes/")
        .unwrap_or(&bx.key)
        .to_owned();
    let schema = bx.schema.clone();
    let entry_key = entry_key_of(&entry.path);
    let entry_kind = entry.kind.clone();
    let entry_status = entry.status.clone();
    let entry_anchors = entry.anchor_targets.clone();
    let overlay_for_closure = door_overlay_ctx(door);
    let (distinct_owned, distinct_understood) =
        crate::librarian::kg::hydrate::resolve_distinct_from_targets(
            &root,
            distinct_from,
            Some(&overlay_for_closure),
        )?;
    let is_live = entry.live;
    let can_supersede_in_box = bx.entry_kinds.iter().any(|k| k == "decision")
        && bx.statuses.get("superseded").map(String::as_str) == Some("terminal");
    let has_proposed = bx.statuses.contains_key("proposed");
    let box_key_owned = box_key.to_owned();
    let box_addr_for_closure = box_addr.clone();
    let schema_for_closure = schema.clone();
    let entry_key_for_closure = entry_key.clone();
    let entry_kind_for_closure = entry_kind.clone();
    let entry_anchors_for_closure = entry_anchors.clone();
    let distinct_for_closure = distinct_owned.clone();
    let mut final_body = String::new();
    let bytes = rewrite(door, &bx, &entry, None, |body| {
        let mut next = change(body)?;
        if !distinct_for_closure.is_empty() {
            if let Some(spliced) = distinct_within_cap(
                &root,
                &next,
                &distinct_for_closure,
                bx.entry_cap,
                &overlay_for_closure,
            ) {
                next = spliced;
            }
        }
        if is_live {
            let clashes = crate::librarian::kg::hydrate::check_judged_anchor_clashes_with_overlay(
                &root,
                &box_addr_for_closure,
                &schema_for_closure,
                Some(&entry_key_for_closure),
                &entry_kind_for_closure,
                &entry_status,
                &entry_anchors_for_closure,
                &next,
                &distinct_for_closure,
                &[],
                Some(&overlay_for_closure),
            );
            if !clashes.is_empty() {
                let matches = clashes
                    .into_iter()
                    .map(|c| NearMatch {
                        key: c.key,
                        collection: (c.collection != box_addr_for_closure).then_some(c.collection),
                        kind: c.entry_kind,
                        title: c.title,
                        anchors: c.anchors,
                    })
                    .collect();
                return Err(NearDuplicate {
                    box_key: box_key_owned.clone(),
                    verb: NearVerb::Edit,
                    subject: Some(entry_key_for_closure.clone()),
                    target_status: None,
                    can_supersede_in_box,
                    has_proposed,
                    matches,
                }
                .into());
            }
            if let Err(witness) = crate::librarian::kg::hydrate::validate_body_rewrite_on_edit(
                &root,
                &box_addr_for_closure,
                &schema_for_closure,
                &entry_key_for_closure,
                &entry_kind_for_closure,
                &entry_status,
                body,
                &next,
                None,
                Some(&overlay_for_closure),
            ) {
                let (reason, hint) = witness.to_reason_and_hint();
                return Err(refuse(reason, hint));
            }
        }
        final_body = next.clone();
        Ok(next)
    })
    .await?;
    let mut out = written(&bx, &entry, Some(bytes));
    append_understood(&mut out, &distinct_understood);
    let overlay_ctx = door_overlay_ctx(door);
    if is_live {
        let entry_rel = Path::new(&entry.path)
            .strip_prefix(door.root())
            .ok()
            .map(crate::util::fs::to_forward_slash);
        let exclude: std::collections::BTreeSet<String> = distinct_owned.iter().cloned().collect();
        let is_judged_kind = schema.judged().contains(&entry_kind.as_str());
        let shortlist = crate::librarian::kg::shortlist::compute_write_shortlist_with_overlay(
            door.root(),
            &crate::librarian::kg::shortlist::ShortlistQuery {
                self_collection: &box_addr,
                self_key: &entry_key,
                self_rel_path: entry_rel.as_deref(),
                self_is_judged: is_judged_kind,
                title: &entry.title,
                body: &final_body,
                anchors: &entry_anchors,
                exclude_keys: &exclude,
            },
            Some(&overlay_ctx),
        );
        shortlist.attach_json(&mut out);
        if is_judged_kind && !matches!(entry.status.as_str(), "dropped" | "superseded" | "promoted")
        {
            let custom_rels: std::collections::BTreeSet<String> =
                schema.relations.keys().cloned().collect();
            let conflicts = extract_conflicts_with_keys(&final_body, &custom_rels);
            let merged_distinct = merge_distinct_keys(&final_body, &custom_rels, &distinct_owned);
            let _ = crate::librarian::kg::overlay::upsert_decision(
                door.root(),
                &crate::librarian::kg::overlay::UpsertDecision {
                    entry_key: &entry_key,
                    box_key: &box_addr,
                    entry_kind: &entry_kind,
                    status: &entry.status,
                    title: &entry.title,
                    anchors: &entry_anchors,
                    conflicts_with: &conflicts,
                    distinct_from: &merged_distinct,
                },
                &overlay_ctx,
            );
        }
    }
    Ok(out)
}
/// Sets the `title`, the declared `fields` and the `status` of the live entry titled `subject`, without
/// touching its body. A declared field set to `null` is deleted. The box's own rules decide what is
/// accepted: `doc(update)` checks every name and value against the readme's `fields`, accepts `valid`,
/// `revisit_by` and `revisit_when` too (only for a status that needs a revisit: `revisit_by` can be
/// moved to a date that is not past but not set to null, and an event given without a date replaces
/// it), and refuses a reserved name (`status`, `created`, `entry_kind`, …)
/// and a title that is not one line with a slug. A title that another live entry has is refused here,
/// as `add` refuses it, so that a title names one entry (a key names one either way). The file keeps its name when the title changes, so the key of the entry
/// stays. A `status` is one the box declares and does not class terminal (`close` moves an entry to
/// a terminal one), for an entry that is not closed; `doc(update)` logs the move, or `<status>
/// confirmed` when the entry has that status already, and a blocked status also needs its
/// `revisit_by`. The set is one write: a refusal of any part writes nothing.
#[cfg(test)]
pub(crate) async fn box_set(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    title: Option<&str>,
    fields: &serde_json::Map<String, Value>,
    status: Option<&str>,
    planned: &[PlannedFile],
) -> Result<Value> {
    box_set_with_force(
        door, box_key, subject, title, fields, status, planned, false,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn box_set_with_force(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    title: Option<&str>,
    fields: &serde_json::Map<String, Value>,
    status: Option<&str>,
    planned: &[PlannedFile],
    force: bool,
) -> Result<Value> {
    box_set_with_tags_relations_distinct_and_force(
        door,
        box_key,
        subject,
        title,
        fields,
        status,
        None,
        None,
        &[],
        planned,
        force,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn box_set_with_tags_relations_distinct_and_force(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    title: Option<&str>,
    fields: &serde_json::Map<String, Value>,
    status: Option<&str>,
    tags: Option<&[String]>,
    relations: Option<&crate::librarian::kg::hydrate::PreparedRelationEdits>,
    distinct_from: &[String],
    planned: &[PlannedFile],
    force: bool,
    body: Option<&BodyChange>,
) -> Result<Value> {
    let has_relations = relations.is_some_and(|r| !r.adds.is_empty() || !r.removes.is_empty())
        || !distinct_from.is_empty();
    if title.is_none()
        && fields.is_empty()
        && status.is_none()
        && tags.is_none()
        && !has_relations
        && body.is_none()
    {
        return Err(refuse(
            "nothing to change: neither a title, a field, a status, a tag nor a relation was given",
            "give `title`, `status`, `fields` such as {\"confidence\": \"medium\"}, `--tag T` / `--untag T`, or `--rel R=K` / `--unrel R=K`",
        ));
    }
    let bx = open_box(door, box_key, Opening::Write).await?;
    let entry = find_entry(&bx, subject)?;
    let gitignored = is_gitignored_regular_file(door.root(), Path::new(&entry.path));
    if let Some(status) = status {
        let key = Path::new(&entry.path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&entry.path);
        let class = bx.statuses.get(status).map(String::as_str);
        if class == Some("terminal") {
            return Err(refuse(
                format!("{status} is terminal; use close {key} {status}"),
                format!("`edit` moves an entry to a status that is not terminal; `close {key} {status}` closes it"),
            ));
        }
        if class.is_none() {
            let open_words: Vec<&str> = bx
                .statuses
                .iter()
                .filter(|(_, class)| class.as_str() != "terminal")
                .map(|(word, _)| word.as_str())
                .collect();
            return Err(refuse(
                format!("`{status}` is not a status that box `{box_key}` declares"),
                format!(
                    "the statuses `edit` can set: {}",
                    held_by_kind(&bx, &entry.kind, open_words).join(", ")
                ),
            ));
        }
        if bx
            .statuses
            .get(entry.status.as_str())
            .is_some_and(|c| c == "terminal")
            && !gitignored
        {
            return Err(refuse(
                format!(
                    "the entry {key} is closed: its status is `{}`; `edit` does not reopen it",
                    entry.status
                ),
                format!(
                    "a status change of a closed entry is codescout call doc '{{\"action\":\"update\",\"id\":\"{}\",\"patch\":{{\"status\":\"…\"}}}}'",
                    entry.id
                ),
            ));
        }
        if status != entry.status {
            gate_move(door, &bx, &entry, "edit", status, planned)?;
        }
    }
    if let Some(title) = title {
        let wanted = normalise(title);
        if let Some(other) = live_entries(&bx)
            .into_iter()
            .find(|e| e.id != entry.id && normalise(&e.title) == wanted)
        {
            return Err(refuse(
                format!(
                    "a live entry already has the title {title:?}: {} (`{}`)",
                    other.path, other.title
                ),
                "give the entry a title that no other live entry has",
            ));
        }
    }

    let overlay_ctx = door_overlay_ctx(door);
    let (resolved_distinct, distinct_understood) =
        crate::librarian::kg::hydrate::resolve_distinct_from_targets(
            door.root(),
            distinct_from,
            Some(&overlay_ctx),
        )?;
    let distinct_from = resolved_distinct.as_slice();
    // The body as it was and as this write leaves it, when the call touches the body.
    let mut rewritten: Option<(String, String)> = None;
    let wants_rel_edit = relations.is_some_and(|r| !r.adds.is_empty() || !r.removes.is_empty())
        || !distinct_from.is_empty();
    if wants_rel_edit || body.is_some() {
        let old_body = match door
            .call(json!({ "action": "get", "id": entry.id, "full": true }))
            .await
        {
            Ok(got) => match body {
                Some(_) => whole_body(&got, &entry.path, cut_body_hint(&entry.id))?,
                None => whole_body(
                    &got,
                    &entry.path,
                    "split the entry before editing its relations",
                )?,
            },
            Err(_err) if gitignored => {
                let raw = std::fs::read_to_string(&entry.path)?;
                let (_, body) = crate::markdown::frontmatter::parse(&raw)?;
                body.to_owned()
            }
            Err(err) => return Err(err),
        };
        let mut spliced = match body {
            Some(change) => change
                .apply(&old_body)
                .map_err(|e| in_scope(&body_scope(&entry.path, box_key, &old_body), e))?,
            None => old_body.clone(),
        };
        if let Some(rel_edits) = relations.filter(|r| !r.adds.is_empty() || !r.removes.is_empty()) {
            spliced =
                crate::librarian::kg::hydrate::apply_relation_edits_to_body(&spliced, rel_edits)?;
        }
        if !distinct_from.is_empty() {
            // Next to a body change as `edit` of the body alone does it: left out past the cap.
            let cap = bx.entry_cap.filter(|_| body.is_some());
            if let Some(with) =
                distinct_within_cap(door.root(), &spliced, distinct_from, cap, &overlay_ctx)
            {
                spliced = with;
            }
        }
        refuse_growth_past_cap(&entry.path, box_key, bx.entry_cap, &old_body, &spliced)?;
        rewritten = Some((old_body, spliced));
    }
    let new_bytes = rewritten.as_ref().map(|(_, new)| new.trim().len());
    let new_body_opt = rewritten
        .as_ref()
        .filter(|(old, new)| old != new)
        .map(|(_, new)| new.clone());

    let box_addr = bx
        .collection_dir
        .strip_prefix("docs/boxes/")
        .unwrap_or(&bx.key);
    let entry_key = entry_key_of(&entry.path);
    if status == Some("taken") {
        check_double_take_gate(door, &bx, box_addr, &entry, &entry_key, &overlay_ctx, force)?;
    }
    let next_status = status.unwrap_or(entry.status.as_str());
    let next_is_live = bx.statuses.get(next_status).map(String::as_str) != Some("terminal");
    let disk_body = || -> String {
        crate::librarian::read_door::for_project(door.root())
            .text(Path::new(&entry.path))
            .ok()
            .and_then(|raw| {
                crate::markdown::frontmatter::parse(&raw)
                    .ok()
                    .map(|(_, b)| b.to_owned())
            })
            .unwrap_or_default()
    };
    let effective_body_for_checks = rewritten
        .as_ref()
        .map(|(_, new)| new.clone())
        .unwrap_or_else(disk_body);
    if next_is_live && !entry.anchor_targets.is_empty() {
        let clashes = crate::librarian::kg::hydrate::check_judged_anchor_clashes_with_overlay(
            door.root(),
            box_addr,
            &bx.schema,
            Some(&entry_key),
            &entry.kind,
            next_status,
            &entry.anchor_targets,
            &effective_body_for_checks,
            distinct_from,
            &[],
            Some(&overlay_ctx),
        );
        if !clashes.is_empty() {
            let matches = clashes
                .into_iter()
                .map(|c| NearMatch {
                    key: c.key,
                    collection: (c.collection != box_addr).then_some(c.collection),
                    kind: c.entry_kind,
                    title: c.title,
                    anchors: c.anchors,
                })
                .collect();
            let can_supersede_in_box = bx.entry_kinds.iter().any(|k| k == "decision")
                && bx.statuses.get("superseded").map(String::as_str) == Some("terminal");
            return Err(NearDuplicate {
                box_key: box_key.to_owned(),
                verb: NearVerb::Edit,
                subject: Some(entry_key),
                target_status: None,
                can_supersede_in_box,
                has_proposed: bx.statuses.contains_key("proposed"),
                matches,
            }
            .into());
        }
    }

    // The relation checks of both halves of a call that changes the body and the frontmatter, on the
    // result: the new body with the new status and fields. Without a body change the command line
    // asks them of the body on disk.
    if let (Some(_), Some((old_body, new_body))) = (body, &rewritten) {
        let refused = |witness: Box<crate::librarian::kg::witness::FailureWitness>| {
            let (reason, hint) = witness.to_reason_and_hint();
            refuse(reason, hint)
        };
        if next_is_live {
            crate::librarian::kg::hydrate::validate_body_rewrite_on_edit(
                door.root(),
                box_addr,
                &bx.schema,
                &entry_key,
                &entry.kind,
                next_status,
                old_body,
                new_body,
                Some(fields),
                Some(&overlay_ctx),
            )
            .map_err(refused)?;
        }
        crate::librarian::kg::hydrate::validate_and_prepare_relations_on_edit(
            door.root(),
            box_addr,
            &bx.schema,
            &entry_key,
            &entry.path,
            &entry.kind,
            &entry.status,
            next_status,
            Some(fields),
            &[],
            &[],
            Some(&overlay_ctx),
            Some(new_body),
        )
        .map_err(refused)?;
    }

    let mut patch = json!({});
    if let Some(title) = title {
        patch["title"] = json!(title);
    }
    if !fields.is_empty() {
        patch["extra"] = Value::Object(fields.clone());
    }
    if let Some(status) = status {
        patch["status"] = json!(status);
    }
    if let Some(tags) = tags {
        patch["tags"] = json!(tags);
    }
    if let Some(body_text) = &new_body_opt {
        patch["body"] = json!(body_text);
    }

    let updated = if patch.as_object().is_some_and(serde_json::Map::is_empty) {
        // Idempotent relation edit (for example adding a relation already present, or removing one
        // already absent) with no frontmatter changes: no disk write required.
        json!({})
    } else {
        let mut req = json!({ "action": "update", "id": entry.id, "patch": patch });
        if new_body_opt.is_some() {
            req["force"] = json!(true);
        }
        match door.call(req).await {
            Ok(updated) => updated,
            Err(err) => {
                if gitignored {
                    set_gitignored_entry(
                        door.root(),
                        Path::new(&entry.path),
                        title,
                        fields,
                        status,
                        tags,
                        new_body_opt.as_deref(),
                    )
                    .map_err(|e| naming_the_declared(&bx, e))?
                } else {
                    return Err(naming_the_declared(&bx, err));
                }
            }
        }
    };

    let mut answer = written(&bx, &entry, new_bytes);
    if let Some(status) = status {
        answer["status"] = json!(status);
    }
    let mut all_understood: Vec<String> = updated["understood"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    if let Some(rel_edits) = relations {
        for note in &rel_edits.understood {
            if !all_understood.contains(note) {
                all_understood.push(note.clone());
            }
        }
    }
    for note in &distinct_understood {
        if !all_understood.contains(note) {
            all_understood.push(note.clone());
        }
    }
    if !all_understood.is_empty() {
        answer["understood"] = json!(all_understood);
    }
    let effective_title = title.unwrap_or(&entry.title);
    let should_upsert_claim = if status == Some("taken") {
        true
    } else if next_status == "taken" {
        let caller_sid = overlay_ctx.caller_session().trim();
        let caller_wt = crate::librarian::kg::overlay::resolve_location(
            door.root(),
            overlay_ctx.resident_root.as_deref(),
        )
        .map(|l| l.worktree_root)
        .unwrap_or_else(|| door.root().display().to_string());
        crate::librarian::kg::overlay::find_active_claim_readonly(
            door.root(),
            &entry_key,
            &overlay_ctx,
        )
        .is_some_and(|claim| {
            let claim_sid = claim.session_id.trim();
            let is_other = if !claim_sid.is_empty() && !caller_sid.is_empty() {
                claim_sid != caller_sid
            } else {
                claim_sid != caller_sid
                    || (!caller_wt.is_empty() && claim.worktree_root != caller_wt)
            };
            !is_other
        })
    } else {
        false
    };
    if should_upsert_claim {
        let _ = crate::librarian::kg::overlay::upsert_claim(
            door.root(),
            &entry_key,
            box_addr,
            effective_title,
            &overlay_ctx,
        );
    } else if entry.status == "taken" && next_status != "taken" {
        let _ = crate::librarian::kg::overlay::remove_claim(door.root(), &entry_key, &overlay_ctx);
    }

    let is_judged_kind = bx.schema.judged().contains(&entry.kind.as_str());
    if is_judged_kind {
        if next_is_live && !matches!(next_status, "dropped" | "superseded" | "promoted") {
            let custom_rels: std::collections::BTreeSet<String> =
                bx.schema.relations.keys().cloned().collect();
            let conflicts = extract_conflicts_with_keys(&effective_body_for_checks, &custom_rels);
            let merged_distinct =
                merge_distinct_keys(&effective_body_for_checks, &custom_rels, distinct_from);
            let _ = crate::librarian::kg::overlay::upsert_decision(
                door.root(),
                &crate::librarian::kg::overlay::UpsertDecision {
                    entry_key: &entry_key,
                    box_key: box_addr,
                    entry_kind: &entry.kind,
                    status: next_status,
                    title: effective_title,
                    anchors: &entry.anchor_targets,
                    conflicts_with: &conflicts,
                    distinct_from: &merged_distinct,
                },
                &overlay_ctx,
            );
        } else {
            let _ = crate::librarian::kg::overlay::remove_decision(
                door.root(),
                &entry_key,
                &overlay_ctx,
            );
        }
    }

    if next_is_live {
        let entry_rel = Path::new(&entry.path)
            .strip_prefix(door.root())
            .ok()
            .map(crate::util::fs::to_forward_slash);
        let exclude: std::collections::BTreeSet<String> = distinct_from.iter().cloned().collect();
        let shortlist = crate::librarian::kg::shortlist::compute_write_shortlist_with_overlay(
            door.root(),
            &crate::librarian::kg::shortlist::ShortlistQuery {
                self_collection: box_addr,
                self_key: &entry_key,
                self_rel_path: entry_rel.as_deref(),
                self_is_judged: is_judged_kind,
                title: effective_title,
                body: &effective_body_for_checks,
                anchors: &entry.anchor_targets,
                exclude_keys: &exclude,
            },
            Some(&overlay_ctx),
        );
        shortlist.attach_json(&mut answer);
    }
    Ok(answer)
}

/// `words` cut to the statuses of the type that holds `kind`; all of them when no type holds it.
fn held_by_kind<'a>(bx: &BoxInfo, kind: &str, words: Vec<&'a str>) -> Vec<&'a str> {
    match bx.schema.kind_statuses.get(kind) {
        Some(held) => words.into_iter().filter(|w| held.contains(*w)).collect(),
        None => words,
    }
}

/// The entry's body with `old_string` replaced once. The section functions of [`super::text`] edit
/// inside one named section; a box edit names an entry, so its scope is the entry's whole body.
fn edit_in_entry(body: &str, old_string: &str, new_string: &str) -> Result<String> {
    if old_string.is_empty() {
        return Err(refuse(
            "`old_string` is empty",
            "pass the text to replace, copied from the entry",
        ));
    }
    match body.matches(old_string).count() {
        0 => Err(refuse(
            "`old_string` was not found in the entry",
            "read the entry and copy the text to replace exactly, whitespace included",
        )),
        1 => Ok(body.replacen(old_string, new_string, 1)),
        n => Err(refuse(
            format!("`old_string` was found {n} times in the entry"),
            "add the text around it until it occurs once",
        )),
    }
}

/// Replaces the `## Now` section of the live entry titled `subject`, of any entry kind, or adds the
/// section when the entry has none. A `Now` at another level than the entry's sections is the one
/// replaced ([`entry_section`]).
pub(crate) async fn box_now(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    content: &str,
) -> Result<Value> {
    let bx = open_box(door, box_key, Opening::Write).await?;
    let entry = find_entry(&bx, subject)?;
    // What the replaced section held when it held more than the new text: `now` replaces the whole
    // section, so the caller says what went, and git still has it.
    let mut replaced = None;
    let bytes = rewrite(door, &bx, &entry, None, |body| {
        let change = replace_section(body, &entry_section(body, "Now"), content)?;
        let old = change
            .old_section
            .split_once('\n')
            .map_or("", |(_, rest)| rest)
            .trim();
        if old.len() > content.trim().len() {
            let paragraphs = old.split("\n\n").filter(|p| !p.trim().is_empty()).count();
            replaced = Some((paragraphs, old.len()));
        }
        Ok(change.content)
    })
    .await?;
    let mut answer = written(&bx, &entry, Some(bytes));
    if let Some((paragraphs, old_bytes)) = replaced {
        answer["replaced_now"] = json!({ "paragraphs": paragraphs, "bytes": old_bytes });
    }
    Ok(answer)
}

/// The subject that names the entry section `name` (`Now`, `Closed`) where the entry has it. The
/// verb fixes the name, so the caller cannot spell its level: when headings of that name exist at
/// levels from `##` down, the name spelled at the shallowest of them (`### Now`); when none does,
/// the bare name, so the section is created at the entry's section level. When the only heading of
/// that name is the entry's `# ` title, the name is spelled at the entry's section level instead.
pub(crate) fn entry_section(body: &str, name: &str) -> String {
    if let Some(heading) = entry_section_heading(body, name) {
        return format!("{} {name}", "#".repeat(heading.level));
    }
    // No section of that name. A bare name that is the entry's `# ` title would be refused as the
    // document title, and the verb cannot choose another name: spell it at the level the entry's
    // sections have (`##` when it has none), so the section is created beside them.
    let wanted = name.to_lowercase();
    let headings = parse_all_headings(body);
    if !headings
        .iter()
        .any(|h| h.level == 1 && heading_is_named(h, &wanted))
    {
        return name.to_string();
    }
    let level = headings
        .iter()
        .map(|h| h.level)
        .filter(|level| *level >= 2)
        .min()
        .unwrap_or(2);
    format!("{} {name}", "#".repeat(level))
}

/// Whether the text of `heading` is `wanted` (lowercase) once case and inline formatting are set
/// aside.
fn heading_is_named(heading: &HeadingInfo, wanted: &str) -> bool {
    strip_inline_formatting(heading.text.trim_start_matches('#')).to_lowercase() == wanted
}

/// The heading of `body` that [`entry_section`] spells for `name`, as the entry has it: the first,
/// in document order, of the shallowest headings from `##` down whose text is `name` once case and
/// inline formatting are set aside. `None` when the entry has no such heading.
pub(crate) fn entry_section_heading(body: &str, name: &str) -> Option<HeadingInfo> {
    let wanted = name.to_lowercase();
    let mut found: Option<HeadingInfo> = None;
    for heading in parse_all_headings(body) {
        let named = heading.level >= 2 && heading_is_named(&heading, &wanted);
        if named
            && found
                .as_ref()
                .is_none_or(|first| heading.level < first.level)
        {
            found = Some(heading);
        }
    }
    found
}

/// Closes the live entry titled `subject`: writes `content` as its `## Closed` section (replacing
/// one that is there, at the level the entry has it: [`entry_section`]) and sets `status` in the
/// same `doc(update)`. `status` must be a terminal
/// status the box's readme declares. `doc(update)` accepts a declared non-terminal status (`open`),
/// so this check is ours. An entry in a terminal status already is refused ([`already_closed`]).
pub(crate) async fn box_close(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    status: &str,
    content: &str,
) -> Result<Value> {
    box_close_with(door, box_key, subject, status, Some(content), &[]).await
}

/// [`box_close`] with the reason optional: without one the entry's body is written back as it is
/// and only its status changes.
pub(crate) async fn box_close_with(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
    status: &str,
    content: Option<&str>,
    planned: &[PlannedFile],
) -> Result<Value> {
    let bx = open_box(door, box_key, Opening::Write).await?;
    let terminal: Vec<&str> = bx
        .statuses
        .iter()
        .filter(|(_, class)| class.as_str() == "terminal")
        .map(|(word, _)| word.as_str())
        .collect();
    if !terminal.contains(&status) {
        let message = match bx.statuses.get(status) {
            Some(class) => {
                format!("`{status}` is a `{class}` status of box `{box_key}`, not a terminal one")
            }
            None => format!("`{status}` is not a status that box `{box_key}` declares"),
        };
        let hint = if terminal.is_empty() {
            format!("box `{box_key}` declares no terminal status, so it cannot close an entry")
        } else {
            let offered = match find_entry(&bx, subject) {
                Ok(entry) => held_by_kind(&bx, &entry.kind, terminal),
                Err(_) => terminal,
            };
            format!("close with a terminal status: {}", offered.join(", "))
        };
        return Err(refuse(message, hint));
    }
    let entry = find_entry(&bx, subject)?;
    if terminal.contains(&entry.status.as_str()) {
        return Err(already_closed(&entry));
    }
    if status != entry.status {
        gate_move(door, &bx, &entry, "close", status, planned)?;
    }
    let closes_into_in_force = bx.schema.judged().contains(&entry.kind.as_str())
        && crate::librarian::lifecycle::timeline::is_in_force_status(status);
    let root = door.root().to_path_buf();
    let box_addr = bx
        .collection_dir
        .strip_prefix("docs/boxes/")
        .unwrap_or(&bx.key)
        .to_owned();
    let entry_key = entry_key_of(&entry.path);
    let can_supersede_in_box = bx.entry_kinds.iter().any(|k| k == "decision")
        && bx.statuses.get("superseded").map(String::as_str) == Some("terminal");
    let has_proposed = bx.statuses.contains_key("proposed");
    let overlay_ctx = door_overlay_ctx(door);
    let overlay_for_closure = overlay_ctx.clone();
    let mut closed_body = String::new();
    let bytes = rewrite(door, &bx, &entry, Some(status), |body| {
        let post_body = match content {
            Some(content) => {
                replace_section(body, &entry_section(body, "Closed"), content)?.content
            }
            None => body.to_string(),
        };
        if closes_into_in_force {
            let clashes = crate::librarian::kg::hydrate::check_judged_anchor_clashes_with_overlay(
                &root,
                &box_addr,
                &bx.schema,
                Some(&entry_key),
                &entry.kind,
                status,
                &entry.anchor_targets,
                &post_body,
                &[],
                &[],
                Some(&overlay_for_closure),
            );
            if !clashes.is_empty() {
                let matches = clashes
                    .into_iter()
                    .map(|c| NearMatch {
                        key: c.key,
                        collection: (c.collection != box_addr).then_some(c.collection),
                        kind: c.entry_kind,
                        title: c.title,
                        anchors: c.anchors,
                    })
                    .collect();
                return Err(NearDuplicate {
                    box_key: box_key.to_owned(),
                    verb: NearVerb::Close,
                    subject: Some(entry_key.clone()),
                    target_status: Some(status.to_owned()),
                    can_supersede_in_box,
                    has_proposed,
                    matches,
                }
                .into());
            }
            if let Err(witness) = crate::librarian::kg::hydrate::validate_close_into_in_force(
                &root,
                &box_addr,
                &bx.schema,
                &entry_key,
                &entry.kind,
                status,
                &post_body,
                Some(&overlay_for_closure),
            ) {
                let (reason, hint) = witness.to_reason_and_hint();
                return Err(refuse(reason, hint));
            }
        }
        closed_body = post_body.clone();
        Ok(post_body)
    })
    .await?;
    let _ = crate::librarian::kg::overlay::remove_claim(door.root(), &entry_key, &overlay_ctx);
    if bx.schema.judged().contains(&entry.kind.as_str()) {
        if closes_into_in_force {
            let custom_rels: std::collections::BTreeSet<String> =
                bx.schema.relations.keys().cloned().collect();
            let conflicts = extract_conflicts_with_keys(&closed_body, &custom_rels);
            let merged_distinct = merge_distinct_keys(&closed_body, &custom_rels, &[]);
            let _ = crate::librarian::kg::overlay::upsert_decision(
                door.root(),
                &crate::librarian::kg::overlay::UpsertDecision {
                    entry_key: &entry_key,
                    box_key: &box_addr,
                    entry_kind: &entry.kind,
                    status,
                    title: &entry.title,
                    anchors: &entry.anchor_targets,
                    conflicts_with: &conflicts,
                    distinct_from: &merged_distinct,
                },
                &overlay_ctx,
            );
        } else {
            let _ = crate::librarian::kg::overlay::remove_decision(
                door.root(),
                &entry_key,
                &overlay_ctx,
            );
        }
    }
    let mut answer = written(&bx, &entry, Some(bytes));
    answer["status"] = json!(status);
    Ok(answer)
}

/// The refusal of a `close` on `entry`, which is in a terminal status already: `close` moves an
/// entry that is not closed, so a second close would only rewrite its `## Closed` section, which
/// `edit` does on both routes. It is raised before anything is read for a write. The entry is
/// named by its file stem, as the command line's other verbs name it.
fn already_closed(entry: &Entry) -> anyhow::Error {
    let key = Path::new(&entry.path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&entry.path);
    refuse(
        format!(
            "the entry {key} is closed already: its status is `{}`; `close` moves an entry that \
             is not closed",
            entry.status
        ),
        format!(
            "`edit` changes what a closed entry says; a status change of a closed entry is \
             codescout call doc '{{\"action\":\"update\",\"id\":\"{}\",\"patch\":{{\"status\":\"…\"}}}}', \
             and a blocked status also takes \"extra\":{{\"revisit_when\":\"<the event>\"}} or \"extra\":{{\"revisit_by\":\"YYYY-MM-DD\"}} in that object",
            entry.id
        ),
    )
}

/// Lists the live entries of the box: title, status, path and id of each. The answer always carries
/// `not_listed`, `{terminal, archived}`: how many closed and how many archived entries the listing
/// leaves out (0 when none). An empty listing's note also names them, with the entry files that do
/// not parse and the files that could not be read.
pub(crate) async fn box_list(door: &dyn DocDoor, box_key: &str) -> Result<Value> {
    let bx = open_box(door, box_key, Opening::Read).await?;
    let entries = live_entries(&bx);
    let terminal = bx.entries.iter().filter(|e| !e.live).count();
    let mut note = format!(
        "box `{}` has no live entry in {}; not listed: {terminal} terminal and {} archived entries",
        bx.key, bx.dir, bx.archived
    );
    if !bx.unparsed.is_empty() {
        let n = bx.unparsed.len();
        let files = if n == 1 { "file does" } else { "files do" };
        note.push_str(&format!(
            "; {n} {files} not parse (`unparsed`): codescout box {} check",
            bx.key
        ));
    }
    if !bx.unread.is_empty() {
        let n = bx.unread.len();
        let files = if n == 1 { "file" } else { "files" };
        note.push_str(&format!("; {n} {files} not read (`unread`)"));
    }
    let mut answer = listing(&bx, &entries, note);
    answer["not_listed"] = json!({ "terminal": terminal, "archived": bx.archived });
    if let Some(contract) = &bx.contract {
        answer["contract"] = json!(contract);
    }
    Ok(answer)
}

/// The answer of a listing or a query: the box, its folder, the entries. An empty answer carries
/// `note`, which names the scope that was examined, so a zero is not read as an absence elsewhere.
/// Entry files of the folder that do not parse are named in `unparsed`, and files that could not
/// be read in `unread` (`{path, reason}`, as `codescout box <key> list --json` has them), each key
/// only when it names one.
fn listing(bx: &BoxInfo, entries: &[Entry], empty_note: String) -> Value {
    let mut answer = json!({
        "box": bx.key,
        "dir": bx.dir,
        "count": entries.len(),
        "entries": entries
            .iter()
            .map(|e| json!({ "title": e.title, "status": e.status, "path": e.path, "id": e.id }))
            .collect::<Vec<_>>(),
    });
    if entries.is_empty() {
        answer["note"] = json!(empty_note);
    }
    if !bx.unparsed.is_empty() {
        answer["unparsed"] = json!(bx.unparsed);
    }
    if !bx.unread.is_empty() {
        answer["unread"] = json!(crate::librarian::lifecycle::listing::unread_json(
            &bx.unread
        ));
    }
    answer
}

/// Searches the box by meaning: `doc(find, semantic=query)` restricted to the box folder, at most
/// `limit` entries that are not archived, terminal (closed) ones included: a query asks for
/// meaning, not state, and each row carries its status. Entries of other boxes are never returned.
/// `has_more` says whether more entries may match than `limit` let through: one entry past `limit`
/// came back, or `doc` filled its page, so rows past it were not seen. `more_hint` then says what
/// to do: a larger `limit` below the top one, a narrower `query` at the top (see [`more_hint`]).
/// Coverage describes the checkout's derived index. A repair hint accompanies incomplete coverage
/// or an empty vector store.
pub(crate) async fn box_query(
    door: &dyn DocDoor,
    box_key: &str,
    query: &str,
    limit: usize,
) -> Result<Value> {
    let bx = open_box(door, box_key, Opening::Read).await?;
    let (ranked, page_full, page) =
        ranked_entries(door, std::slice::from_ref(&bx), query, limit).await?;
    let mut entries: Vec<Entry> = ranked.into_iter().map(|(_, entry)| entry).collect();
    let has_more = entries.len() > limit || page_full;
    entries.truncate(limit);
    let mut answer = listing(
        &bx,
        &entries,
        format!(
            "no entry of box `{}` (folder {}) came back for `{query}`; archived entries and \
             entries of other boxes are not searched",
            bx.key, bx.dir
        ),
    );
    answer["query"] = json!(query);
    answer["has_more"] = json!(has_more);
    if has_more {
        answer["more_hint"] = json!(more_hint(&bx.key, limit));
    }
    add_coverage(&mut answer, &page);
    Ok(answer)
}

/// Copies the diagnostics of a semantic `page` into `answer`: the coverage of the checkout's derived
/// index and the one hint about it: that the store lost vectors, else that some chunks have none. A
/// plain `reindex` repairs both, because it embeds each chunk whose vector is absent.
fn add_coverage(answer: &mut Value, page: &Value) {
    if let Some(coverage) = page.get("semantic_coverage") {
        answer["semantic_coverage"] = coverage.clone();
    }
    for key in ["semantic_store_empty_hint", "semantic_coverage_hint"] {
        if let Some(hint) = page["hints"].get(key) {
            answer["hints"][key] = hint.clone();
            break;
        }
    }
}

/// Searches the boxes `keys` by meaning with one `doc(find, semantic=query)` over their folders, so
/// the rank is global: at most `limit` entries that are not archived, terminal ones included, each
/// with its `box` (the key as given). A key that does not open is not searched: `not_searched`
/// lists it with its reason, and the others are ranked. When no key opens, the index is not asked.
/// The answer has `boxes` (how many opened), `count`, `entries`, `has_more` (as [`box_query`] has
/// it), `not_searched`, and `unparsed` and `unread` summed over the boxes, with the coverage
/// diagnostics of the page when it has them.
pub(crate) async fn boxes_query(
    door: &dyn DocDoor,
    keys: &[String],
    query: &str,
    limit: usize,
) -> Result<Value> {
    let mut opened = Vec::new();
    let mut not_searched = Vec::new();
    for key in keys {
        match open_box(door, key, Opening::Read).await {
            Ok(bx) => opened.push(bx),
            Err(e) => {
                let reason = match e.downcast_ref::<RecoverableError>() {
                    Some(refusal) => refusal.message.clone(),
                    None => format!("{e:#}"),
                };
                not_searched.push(json!({ "key": key, "reason": reason }));
            }
        }
    }
    let mut entries: Vec<(usize, Entry)> = Vec::new();
    let mut has_more = false;
    let mut page = Value::Null;
    if !opened.is_empty() {
        let (ranked, page_full, got) = ranked_entries(door, &opened, query, limit).await?;
        has_more = ranked.len() > limit || page_full;
        entries = ranked;
        entries.truncate(limit);
        page = got;
    }
    let mut answer = json!({
        "query": query,
        "boxes": opened.len(),
        "count": entries.len(),
        "entries": entries
            .iter()
            .map(|(i, e)| json!({
                "box": opened[*i].key, "title": e.title, "status": e.status,
                "path": e.path, "id": e.id,
            }))
            .collect::<Vec<_>>(),
        "has_more": has_more,
        "not_searched": not_searched,
        "unparsed": opened.iter().flat_map(|bx| bx.unparsed.iter().cloned()).collect::<Vec<_>>(),
        "unread": opened
            .iter()
            .flat_map(|bx| crate::librarian::lifecycle::listing::unread_json(&bx.unread))
            .collect::<Vec<_>>(),
    });
    add_coverage(&mut answer, &page);
    Ok(answer)
}

/// The largest `limit` whose page of `doc(find)` rows has room for that many entries at their most
/// hits: past it, the rows a box query asks of `doc(find)` exceed `doc(find)`'s own cap, so
/// `doc(find)` returns the same capped page. A larger `limit` can still show more entries of that
/// page (the query truncates after the dedupe), but no row past it.
fn largest_useful_limit() -> usize {
    (crate::librarian::tools::find::MAX_LIMIT / HITS_PER_ARTIFACT)
        .saturating_sub(1 + NOT_ENTRIES.len())
}

/// What to do when more entries of box `key` may match than `limit` let through. Below the top it
/// names a larger `limit`, never one past the top; at the top it says the page is capped and names
/// `query`.
fn more_hint(key: &str, limit: usize) -> String {
    let top = largest_useful_limit();
    if limit < top {
        format!(
            "more entries of box `{key}` may match than the {limit} shown; pass limit={} or refine \
             `query`",
            limit.saturating_mul(2).min(top)
        )
    } else {
        format!(
            "more entries of box `{key}` may match than the {limit} shown; past limit={top} the \
             page `doc(find)` returns is capped, so a larger limit reaches no row past that page; \
             refine `query`"
        )
    }
}

/// How many rows a semantic page asks of `doc(find)` to show `limit` entries and see one more:
/// every entry and every file that is not an entry may take `HITS_PER_ARTIFACT` rows.
fn rows_asked(limit: usize) -> usize {
    limit
        .saturating_add(1 + NOT_ENTRIES.len())
        .saturating_mul(HITS_PER_ARTIFACT)
}

/// Where the box functions would write for the title `subject`, over entries given as `(path, title,
/// live)`: the path of the entry [`find_entry`] ends on, or its refusal. The tests of the command line
/// tie its own landing rule (`cli::boxes::write::lands_elsewhere`) to this one through it.
#[cfg(test)]
pub(crate) fn title_lands_on(entries: &[(&str, &str, bool)], subject: &str) -> Result<String> {
    let bx = BoxInfo {
        key: "k".to_string(),
        dir: String::new(),
        rel_dir: String::new(),
        git_root: std::path::PathBuf::new(),
        entry_kinds: Vec::new(),
        anchored_kinds: Vec::new(),
        shared_anchor_kinds: Vec::new(),
        entry_cap: None,
        key_style: KeyStyle::Dated,
        contract: None,
        fields: Vec::new(),
        statuses: BTreeMap::new(),
        schema: crate::librarian::lifecycle::schema::parse_schema(
            &crate::librarian::lifecycle::testkit::fm(
                "title: K\nlifetime: ledger\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n",
            ),
        )
        .expect("a schema"),
        collection_dir: String::new(),
        entries: entries
            .iter()
            .map(|(path, title, live)| Entry {
                id: String::new(),
                title: (*title).to_string(),
                status: String::new(),
                kind: String::new(),
                path: (*path).to_string(),
                live: *live,
                anchor_targets: Vec::new(),
            })
            .collect(),
        archived: 0,
        unparsed: Vec::new(),
        unread: Vec::new(),
    };
    find_entry(&bx, subject).map(|e| e.path)
}

/// The entry of the box folder that `subject` names, among the entries that are not archived: the
/// entry whose key (its file stem, as `box list` prints it) is `subject`, else the entries whose
/// normalised title equals the normalised `subject`. A key names one entry even when another entry
/// has its title. Among title matches a live one wins over terminal ones, as it does in
/// `cli::boxes::read::resolve`, so a closed entry is still found (`close` refuses it, naming its
/// status, and `now` replaces its `Now`) while no live entry has its title. No match is refused
/// with the nearest live titles and the box; two matches of the same liveness are refused naming
/// both paths.
fn find_entry(bx: &BoxInfo, subject: &str) -> Result<Entry> {
    let wanted = normalise(subject);
    let key = subject.trim();
    let key = key.strip_suffix(".md").unwrap_or(key);
    let (mut hits, mut others): (Vec<Entry>, Vec<Entry>) = bx
        .entries
        .iter()
        .cloned()
        .partition(|e| Path::new(&e.path).file_stem().and_then(|s| s.to_str()) == Some(key));
    if hits.is_empty() {
        (hits, others) = others
            .into_iter()
            .partition(|e| normalise(&e.title) == wanted);
    }
    let (mut live, terminal): (Vec<Entry>, Vec<Entry>) = hits.into_iter().partition(|e| e.live);
    let (mut hits, which) = if live.is_empty() {
        (terminal, "terminal entries")
    } else {
        (std::mem::take(&mut live), "live entries")
    };
    match hits.len() {
        1 => Ok(hits.remove(0)),
        0 => {
            let others: Vec<Entry> = others.into_iter().filter(|e| e.live).collect();
            let near = nearest_titles(&others, &wanted);
            let seen = if near.is_empty() {
                format!("the box has no live entry in {}", bx.dir)
            } else {
                format!("nearest live titles: {}", near.join(" | "))
            };
            Err(refuse(
                format!("box `{}` has no entry titled `{subject}`; {seen}", bx.key),
                format!(
                    "use a title or a key as memory(action=\"list\", box=\"{}\") shows it, or create the \
                     entry with memory(action=\"add\", box=\"{}\", kind=…, subject=\"{subject}\", \
                     content=…)",
                    bx.key, bx.key
                ),
            ))
        }
        n => Err(refuse(
            format!(
                "box `{}` has {n} {which} titled `{subject}`: {}",
                bx.key,
                hits.iter()
                    .map(|e| e.path.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            // A live tie can be closed down to one entry; a tie of closed entries cannot, because a close
            // of an entry that is closed already is refused.
            if which == "live entries" {
                "retitle or close all but one of them, so that the title names one entry"
            } else {
                "retitle all but one of them, so that the title names one entry"
            },
        )),
    }
}

/// Up to five titles of `entries`, those sharing the most words with `wanted` (normalised) first.
fn nearest_titles(entries: &[Entry], wanted: &str) -> Vec<String> {
    let words: Vec<&str> = wanted.split(' ').collect();
    let mut scored: Vec<(usize, &str)> = entries
        .iter()
        .map(|e| {
            let title = normalise(&e.title);
            let shared = title.split(' ').filter(|w| words.contains(w)).count();
            (shared, e.title.as_str())
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    scored
        .into_iter()
        .take(5)
        .map(|(_, title)| title.to_string())
        .collect()
}

/// The 1-based line of the entry file `path` on which `body` starts: the text `doc(get)` returned,
/// found in the file after its frontmatter, so the blank line a box writes below the closing `---`
/// (and any a hand-written file has or lacks) is counted as the file has it. `None` when the file
/// cannot be read, has no frontmatter that parses, or does not hold the body after it: the scope
/// then makes no claim about lines.
fn body_start_line(path: &str, body: &str) -> Option<usize> {
    let file = std::fs::read_to_string(path).ok()?;
    let (_, rest) = crate::markdown::frontmatter::parse(&file).ok()?;
    let from = file.len() - rest.len();
    let at = from + file[from..].find(body)?;
    Some(file[..at].matches('\n').count() + 1)
}

/// [`rewrite_entry`] for an entry of an opened box.
async fn rewrite(
    door: &dyn DocDoor,
    bx: &BoxInfo,
    entry: &Entry,
    status: Option<&str>,
    change: impl FnOnce(&str) -> Result<String>,
) -> Result<usize> {
    rewrite_entry(
        door,
        &bx.key,
        &entry.id,
        &entry.path,
        status,
        bx.entry_cap,
        change,
    )
    .await
}

/// Reads the body of the entry `id` (its key) names, applies `change` to it and writes the
/// result back with `status` when one is given. `path` and `box_key` only word the refusals: a
/// refusal of `change` names the entry and the box. The decision verbs (`decisions.rs`) call it
/// for an entry that a box key and a title cannot name (one in an archived stream folder).
/// Whether `path` is a regular (non-symlink) file inside `root` that git ignores.
fn is_gitignored_regular_file(root: &Path, path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() {
        return false;
    }
    let Ok(rel) = path.strip_prefix(root) else {
        return false;
    };
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .arg("check-ignore")
        .arg("-q")
        .arg("--")
        .arg(rel);
    for var in crate::util::git_env::GIT_REDIRECTING_ENV {
        cmd.env_remove(var);
    }
    cmd.status().is_ok_and(|s| s.success())
}

/// Atomically write `content` to `path` via a temp file in the same directory.
fn write_entry_atomically(path: &Path, content: &str) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("entry path has no parent directory: {}", path.display()))?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    std::io::Write::write_all(&mut tmp, content.as_bytes())?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Atomically update frontmatter fields of a git-ignored entry file on disk when the derived
/// index skips it, using the same lifecycle validation and rendering rules as `doc(update)`.
fn set_gitignored_entry(
    root: &Path,
    path: &Path,
    title: Option<&str>,
    fields: &serde_json::Map<String, Value>,
    status: Option<&str>,
    tags: Option<&[String]>,
    new_body: Option<&str>,
) -> Result<Value> {
    let rel = path
        .strip_prefix(root)
        .map(crate::util::fs::to_forward_slash)
        .map_err(|_| anyhow::anyhow!("entry path is outside project root: {}", path.display()))?;
    let mut raw = std::fs::read_to_string(path)?;
    if let Some(body_text) = new_body {
        raw = crate::markdown::frontmatter::replace_body(&raw, body_text)
            .unwrap_or_else(|| body_text.to_owned());
    }
    if title.is_none() && fields.is_empty() && status.is_none() && tags.is_none() {
        write_entry_atomically(path, &raw)?;
        return Ok(json!({}));
    }
    let extra: Option<BTreeMap<String, Value>> =
        (!fields.is_empty()).then(|| fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
    let today = chrono::Utc::now().date_naive();
    let actor = crate::session_key::resolve_actor();
    let updated = crate::librarian::tools::lifecycle_update::update_entry_frontmatter(
        root,
        &rel,
        &raw,
        title,
        extra.as_ref(),
        status,
        tags,
        today,
        &actor,
    )?;
    let Some(updated) = updated else {
        return Err(anyhow::anyhow!(
            "entry `{rel}` did not resolve as a lifecycle entry for frontmatter update"
        ));
    };
    write_entry_atomically(path, &updated.text)?;
    let mut answer = json!({});
    if !updated.understood.is_empty() {
        answer["understood"] = json!(updated.understood);
    }
    Ok(answer)
}

/// Atomically rewrite a git-ignored entry file on disk when the derived index skips it.
fn rewrite_gitignored_entry(
    root: &Path,
    path: &Path,
    box_key: &str,
    status: Option<&str>,
    cap: Option<u32>,
    change: impl FnOnce(&str) -> Result<String>,
) -> Result<usize> {
    let raw = std::fs::read_to_string(path)?;
    let (fm_opt, body) = crate::markdown::frontmatter::parse(&raw)?;
    let shown = path.display().to_string();
    let new_body = change(body).map_err(|e| in_scope(&body_scope(&shown, box_key, body), e))?;
    let new_len = new_body.trim().len();
    let cap = cap.filter(|_| status.is_none());
    refuse_growth_past_cap(&shown, box_key, cap, body, &new_body)?;
    let with_body = crate::markdown::frontmatter::replace_body(&raw, &new_body).unwrap_or(new_body);
    let rendered = match status {
        Some(next_status) => {
            let rel = path
                .strip_prefix(root)
                .map(crate::util::fs::to_forward_slash)
                .ok();
            let today = chrono::Utc::now().date_naive();
            let actor = crate::session_key::resolve_actor();
            match rel.as_deref().map(|rel| {
                crate::librarian::tools::lifecycle_update::update_entry_frontmatter(
                    root,
                    rel,
                    &with_body,
                    None,
                    None,
                    Some(next_status),
                    None,
                    today,
                    &actor,
                )
            }) {
                Some(Ok(Some(updated))) => updated.text,
                Some(Err(err)) => return Err(err),
                _ => match fm_opt {
                    Some(mut fm) => {
                        let today_str = today.format("%Y-%m-%d").to_string();
                        let prev = fm.status.as_deref().unwrap_or("open").to_string();
                        fm.status = Some(next_status.to_string());
                        fm.extra
                            .insert("status_since".to_string(), json!(today_str));
                        let line = format!("{today_str} {prev} -> {next_status} {actor}");
                        match fm.extra.get_mut("log") {
                            Some(Value::Array(items)) => items.push(json!(line)),
                            _ => {
                                fm.extra.insert("log".to_string(), json!([line]));
                            }
                        }
                        let (_, body_after) =
                            crate::markdown::frontmatter::parse(&with_body).unwrap_or((None, ""));
                        crate::markdown::frontmatter::write(&fm, body_after)
                    }
                    None => with_body,
                },
            }
        }
        None => with_body,
    };
    write_entry_atomically(path, &rendered)?;
    Ok(new_len)
}

/// The body of a `doc(get, full)` answer `got` for the entry at `path`, whole: one `doc` cut short
/// must never be written back, or the rest of it would be lost. `hint` says what to do then.
fn whole_body(got: &Value, path: &str, hint: impl Into<String>) -> Result<String> {
    if got.get("overflow").is_some_and(|o| !o.is_null()) {
        return Err(refuse(
            format!(
                "the entry {path} is longer than `doc` returns in one read, so it cannot be \
                 rewritten here",
            ),
            hint.into(),
        ));
    }
    got["body"].as_str().map(str::to_owned).ok_or_else(|| {
        anyhow::anyhow!(
            "doc(get) returned no body for {path}: {}",
            got["body_error"]
        )
    })
}

/// The hint of [`whole_body`] for a change of the body of the entry `id`.
fn cut_body_hint(id: &str) -> String {
    format!(
        "change one section of it with codescout call doc '{{\"action\":\"update\",\"id\":\"{id}\",\
         \"patch\":{{\"body_edits\":[{{\"heading\":\"Now\",\"action\":\"edit\",\
         \"old_string\":\"…\",\"new_string\":\"…\"}}]}}}}' (any heading of the entry), \
         or split the entry",
    )
}

/// How a refusal of a body change names the entry: a refusal names lines of the body, and the file
/// holds its frontmatter before them.
fn body_scope(path: &str, box_key: &str, body: &str) -> String {
    let mut scope = format!("entry `{path}` of box `{box_key}`");
    if let Some(line) = body_start_line(path, body) {
        scope.push_str(&format!(" (line 1 of its body is line {line} of the file)"));
    }
    scope
}

/// A change that grows an entry past the cap of its box is refused; one that does not grow the body
/// passes, so an entry over the cap stays editable, shorter. The cap counts the text of the body, as
/// `add` does: the line break the stored body ends with, which `doc(get)` keeps, is not counted.
fn refuse_growth_past_cap(
    path: &str,
    box_key: &str,
    cap: Option<u32>,
    before: &str,
    after: &str,
) -> Result<()> {
    let len = after.trim().len();
    match cap {
        Some(cap) if len > cap as usize && len > before.trim().len() => Err(refuse(
            format!(
                "the change would make the entry `{path}` {len} B, and box `{box_key}` caps an \
                 entry at {cap} B",
            ),
            "move a section to a new entry with add, and link it from this one",
        )),
        _ => Ok(()),
    }
}

pub(super) async fn rewrite_entry(
    door: &dyn DocDoor,
    box_key: &str,
    id: &str,
    path: &str,
    status: Option<&str>,
    cap: Option<u32>,
    change: impl FnOnce(&str) -> Result<String>,
) -> Result<usize> {
    let got = match door
        .call(json!({ "action": "get", "id": id, "full": true }))
        .await
    {
        Ok(got) => got,
        Err(err) => {
            let p = Path::new(path);
            if is_gitignored_regular_file(door.root(), p) {
                return rewrite_gitignored_entry(door.root(), p, box_key, status, cap, change);
            }
            return Err(err);
        }
    };
    let body = whole_body(&got, path, cut_body_hint(id))?;
    let new_body = change(&body).map_err(|e| in_scope(&body_scope(path, box_key, &body), e))?;
    // A close (`status` given) passes the cap: its reason is written whatever the size.
    let new_len = new_body.trim().len();
    refuse_growth_past_cap(
        path,
        box_key,
        cap.filter(|_| status.is_none()),
        &body,
        &new_body,
    )?;
    let mut patch = json!({ "body": new_body });
    if let Some(status) = status {
        patch["status"] = json!(status);
    }
    // `force` lifts the whole-body shrink guard of `doc(update)`. The guard is there for a caller
    // that overwrites a body it did not read; this body was read a moment ago and `change` touched
    // one section of it, so a smaller section can only shrink the entry by what the caller
    // replaced. The topic route writes without that guard for the same reason.
    door.call(json!({ "action": "update", "id": id, "patch": patch, "force": true }))
        .await?;
    Ok(new_len)
}

/// What the readme of a box declares, as a decision verb checks it before it writes.
pub(super) struct Declared {
    /// The folder of the box, repo-relative and `/`-separated, without a trailing separator.
    pub(super) dir: String,
    pub(super) entry_kinds: Vec<String>,
    /// The kind of an entry that names none (`CollectionSchema::default_kind`).
    pub(super) default_kind: Option<String>,
    /// The kinds whose entries take anchors: `anchored_kinds` of the readme, else `decision`.
    pub(super) anchored_kinds: Vec<String>,
    /// Status word to class (`open`, `blocked`, `deferred`, `terminal`).
    pub(super) statuses: BTreeMap<String, String>,
}

/// The declarations of the live box `key`, or the refusal [`open_box`] gives for a key that
/// opens no box or a box that cannot be read whole.
pub(super) async fn box_declarations(door: &dyn DocDoor, key: &str) -> Result<Declared> {
    let bx = open_box(door, key, Opening::Write).await?;
    let dir = Path::new(&bx.dir)
        .strip_prefix(door.root())
        .map(crate::util::fs::to_forward_slash)
        .unwrap_or_else(|_| bx.dir.clone());
    Ok(Declared {
        dir,
        default_kind: bx.schema.default_kind().map(String::from),
        entry_kinds: bx.entry_kinds,
        anchored_kinds: bx.anchored_kinds,
        statuses: bx.statuses,
    })
}

/// An entry of a box as a decision verb names it: the catalog id of its file, its key (the file
/// stem) and its repo-relative path.
pub(super) struct EntryRef {
    pub(super) id: String,
    pub(super) key: String,
    pub(super) rel_path: String,
}

/// The entry of the live box `box_key` that `subject` names: the entry whose key is `subject`
/// (live or terminal, not archived), else an entry file of the folder that does not parse as an
/// entry and whose key is `subject` (so a decision whose `anchors` list is corrupt can still be
/// repaired), else the entry whose normalised title is `subject` ([`find_entry`]).
pub(super) async fn locate_entry(
    door: &dyn DocDoor,
    box_key: &str,
    subject: &str,
) -> Result<EntryRef> {
    let bx = open_box(door, box_key, Opening::Write).await?;
    let root = door.root();
    let stem_of = |path: &str| {
        let name = path.rsplit('/').next().unwrap_or(path);
        name.strip_suffix(".md").unwrap_or(name).to_string()
    };
    let rel_of = |abs: &str| {
        Path::new(abs)
            .strip_prefix(root)
            .map(crate::util::fs::to_forward_slash)
            .unwrap_or_else(|_| abs.to_string())
    };
    if let Some(e) = bx.entries.iter().find(|e| stem_of(&e.path) == subject) {
        return Ok(EntryRef {
            id: e.id.clone(),
            key: stem_of(&e.path),
            rel_path: rel_of(&e.path),
        });
    }
    if let Some(rel) = bx.unparsed.iter().find(|p| stem_of(p) == subject) {
        return Ok(EntryRef {
            id: entry_handle(&root.join(rel)),
            key: stem_of(rel),
            rel_path: rel.clone(),
        });
    }
    let e = find_entry(&bx, subject)?;
    Ok(EntryRef {
        id: e.id.clone(),
        key: stem_of(&e.path),
        rel_path: rel_of(&e.path),
    })
}

/// The answer of a verb that changed an entry: not committed, as every box write through MCP. With
/// `bytes`, the size of the body the write left (and the box's `entry_cap` when it has one), so the
/// agent sees how close the entry is to its cap.
fn written(bx: &BoxInfo, entry: &Entry, bytes: Option<usize>) -> Value {
    let mut answer = json!({
        "box": bx.key,
        "entry": { "title": entry.title, "path": entry.path, "id": entry.id },
        "committed": false,
        "hint": "the change is in the working tree and is not committed",
    });
    if let Some(bytes) = bytes {
        answer["bytes"] = json!(bytes);
        if let Some(cap) = bx.entry_cap {
            answer["entry_cap"] = json!(cap);
        }
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use serde_json::json;
    use tempfile::TempDir;

    use crate::librarian::derived_vectors::test_support::{
        InMemoryDerivedFactory, InMemoryDerivedStore,
    };
    use crate::librarian::derived_vectors::{DerivedVector, DerivedVectorStore};
    use crate::librarian::embedding::EmbeddingService;
    use crate::librarian::tools::TestToolContextBuilder;

    /// A page whose store lacks vectors leaves out an entry whose title is the query. The fusion
    /// puts that entry first; an entry that shares few words with the query does not enter.
    /// docs/boxes/quality/bugs/2026-12-18-box-find-meaning-leaves-out-an-entry-whose-title-is-the.md
    #[test]
    fn an_exact_title_enters_a_page_that_the_store_left_it_out_of() {
        let entry = |id: &str, title: &str| Entry {
            id: id.to_string(),
            title: title.to_string(),
            status: "open".to_string(),
            kind: String::new(),
            path: format!("/r/{id}.md"),
            live: true,
            anchor_targets: Vec::new(),
        };
        let query = "box promote drops the source's own field values";
        let vector = vec![
            (0, entry("a", "box close prints a git line")),
            (0, entry("b", "box scratch add refusals")),
        ];
        let pool = vec![
            (0, entry("a", "box close prints a git line")),
            (0, entry("b", "box scratch add refusals")),
            (0, entry("exact", query)),
            (0, entry("far", "box promote refuses a title")),
        ];
        let ids = |v: &[(usize, Entry)]| v.iter().map(|(_, e)| e.id.clone()).collect::<Vec<_>>();
        let fused = fuse_title_rank(vector.clone(), pool.clone(), query);
        assert_eq!(ids(&fused)[0], "exact", "{:?}", ids(&fused));
        assert!(
            !ids(&fused).contains(&"far".to_string()),
            "{:?}",
            ids(&fused)
        );
        // An entry on both lists is listed once.
        assert_eq!(ids(&fused).iter().filter(|i| *i == "a").count(), 1);
        // No title shares the words: the vector order stands.
        let kept = fuse_title_rank(vector.clone(), pool, "zebra quantum");
        assert_eq!(ids(&kept), ids(&vector));
    }
    use crate::librarian::workspace::Root;
    use crate::tools::librarian_adapter::adapters_for;
    use crate::tools::{Tool, ToolContext};

    const VECTOR: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

    /// One vector for every text, so which entries a query returns is a property of the filter,
    /// not of an embedding model.
    struct UnitEmbedder;

    #[async_trait::async_trait]
    impl codescout_embed::Embedder for UnitEmbedder {
        fn dimensions(&self) -> usize {
            VECTOR.len()
        }
        async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
            Ok(texts.iter().map(|_| VECTOR.to_vec()).collect())
        }
    }

    /// A git checkout in a tempdir, the real `doc` tool (the registered adapter) over a catalog
    /// that has the checkout as its one root and a derived vector store, and the core context a
    /// `memory` call hands down. The boxes are made through `doc` itself.
    struct Fixture {
        _tmp: TempDir,
        root: PathBuf,
        doc: Arc<dyn Tool>,
        ctx: ToolContext,
        store: Arc<InMemoryDerivedStore>,
    }

    /// Mirrors `core_ctx_for_guard` in `src/librarian/adapter.rs`: the adapter reads the active
    /// project from the core context's agent.
    async fn core_ctx(root: &Path) -> ToolContext {
        ToolContext {
            agent: crate::agent::Agent::new(Some(root.to_path_buf()))
                .await
                .unwrap(),
            lsp: crate::lsp::LspManager::new_arc(),
            output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: Arc::new(parking_lot::Mutex::new(
                crate::tools::guide_ledger::GuideLedger::mid_session(),
            )),
            workspace_override: None,
        }
    }

    /// The fixture of a test whose instrument is the box route: an opted-in checkout (E7c-1, R1)
    /// in an umbrella whose other member has not opted in, so `create` rows its files
    /// ([`mixed_derived_fixture`]).
    async fn fixture() -> Fixture {
        mixed_derived_fixture().await
    }

    /// [`fixture`] over a checkout that has opted in to the derived read (a committed root
    /// `.gitignore` that holds `/.codescout/derived.db*`): `doc` reads its derived index, so `find`
    /// and `get` answer with `key` and `rel_path`, and leave out `id` and `abs_path` where the key
    /// addresses the document (E4c-2).
    async fn derived_fixture() -> Fixture {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        assemble(tmp, root, true, vec![]).await
    }

    /// [`derived_fixture`] in an umbrella whose other member has not opted in.
    async fn mixed_derived_fixture() -> Fixture {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        let sibling = std::fs::canonicalize(tmp.path()).unwrap().join("sibling");
        crate::librarian::derived::testkit::committed_checkout(
            &sibling,
            &[("docs/sibling.md", "# Sibling\n")],
        );
        let umbrella = crate::librarian::workspace::Umbrella {
            name: "u".into(),
            members: vec![root.clone(), sibling],
        };
        assemble(tmp, root, true, vec![umbrella]).await
    }

    async fn assemble(
        tmp: TempDir,
        root: PathBuf,
        vectors: bool,
        umbrellas: Vec<crate::librarian::workspace::Umbrella>,
    ) -> Fixture {
        let store = Arc::new(InMemoryDerivedStore::new());
        let mut builder = TestToolContextBuilder::new()
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_umbrellas(umbrellas)
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(UnitEmbedder))));
        if vectors {
            let derived_store: Arc<dyn DerivedVectorStore> = store.clone();
            builder =
                builder.with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(derived_store)));
        }
        let lib = Arc::new(builder.build());
        let doc = adapters_for(lib)
            .into_iter()
            .find(|t| t.name() == "doc")
            .expect("the `doc` tool must be registered");
        let ctx = core_ctx(&root).await;
        FIXTURE_ROOT.with(|r| *r.borrow_mut() = root.clone());
        Fixture {
            _tmp: tmp,
            root,
            doc,
            ctx,
            store,
        }
    }

    /// The door `memory(box=…)` builds, over the fixture's `doc` tool and core context.
    async fn door(fx: &Fixture) -> crate::tools::memory::AdapterDoor<'_> {
        crate::tools::memory::AdapterDoor::new(fx.doc.clone(), &fx.ctx)
            .await
            .unwrap_or_else(|e| panic!("the memory route's door: {e:#}"))
    }

    /// The timeline verbs are command-line verbs: the memory route's door keeps the trait's
    /// default, which refuses with the `codescout box` text.
    #[tokio::test]
    async fn the_memory_route_door_refuses_set_anchors() {
        let fx = fixture().await;
        let door = door(&fx).await;
        let anchor = crate::librarian::lifecycle::anchor::Anchor::parse(&format!(
            "src/a.rs#f sha256:{}",
            "a".repeat(64)
        ))
        .unwrap();

        let err = door
            .set_anchors("an-id", &[anchor])
            .await
            .expect_err("the memory route must not write anchors");

        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal the agent can read, not a failure: {err:#}"));
        assert!(
            refusal
                .message
                .contains("anchors are written by `codescout box` only"),
            "{refusal:?}"
        );
    }

    /// The directory of the box `key`, as the catalog spells it.
    fn box_dir(fx: &Fixture, key: &str) -> String {
        format!("{}/docs/boxes/{key}/{key}", fx.root.display())
    }

    /// A box `key`: one entry kind (`finding`), a terminal pair (`done`, `dropped`), a blocked
    /// word (`parked`) and the initial `open`.
    async fn make_box(fx: &Fixture, key: &str) {
        fx.doc
            .call(
                json!({
                    "action": "create",
                    "kind": "collection",
                    "rel_path": format!("docs/boxes/{key}/{key}/readme.md"),
                    "title": format!("Box {key}"),
                    "extra": {
                        "lifetime": "ledger",
                "entry_kinds": ["finding"],
                        "statuses": {
                            "open": "open", "parked": "blocked",
                            "done": "terminal", "dropped": "terminal"
                        },
                        "initial_status": "open"
                    },
                    "body": "A box.\n"
                }),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("making box {key}: {e:#}"));
    }

    /// Adds a `finding` entry through the box route and returns the answer.
    async fn add(fx: &Fixture, key: &str, title: &str, body: &str) -> Value {
        box_add(&door(fx).await, key, "finding", title, body, None)
            .await
            .unwrap_or_else(|e| panic!("adding {title}: {e:#}"))
    }

    fn path_of(answer: &Value) -> String {
        answer["entry"]["path"]
            .as_str()
            .unwrap_or_else(|| panic!("the answer names no entry path: {answer}"))
            .to_string()
    }

    thread_local! {
        /// The root of the fixture this test thread built last: what a relative path of a derived
        /// answer is read against.
        static FIXTURE_ROOT: std::cell::RefCell<PathBuf> = const { std::cell::RefCell::new(PathBuf::new()) };
    }

    fn read(path: &str) -> String {
        // A derived answer names a file by its path below the checkout, not an absolute one.
        let root = FIXTURE_ROOT.with(|r| r.borrow().clone());
        let full = root.join(path);
        std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("read {full:?}: {e}"))
    }

    fn err_text(result: Result<Value>) -> String {
        format!("{:#}", result.unwrap_err())
    }

    /// The files directly in the box folder, sorted.
    fn files_in(fx: &Fixture, key: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(box_dir(fx, key))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Embeds every chunk of the checkout's derived index into its derived vector store, as a
    /// derived reindex with an embedder does, so `doc(find, semantic=…)` has something to hit.
    async fn embed_all(fx: &Fixture) {
        let chunks: Vec<(String, String)> = {
            let fresh = crate::librarian::derived::reader::open_fresh(&fx.root).unwrap();
            let mut stmt = fresh
                .conn
                .prepare("SELECT chunk_id, rel_path FROM chunk")
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            rows
        };
        let items: Vec<DerivedVector<'_>> = chunks
            .iter()
            .map(|(id, rel)| DerivedVector {
                chunk_id: id,
                rel_path: rel,
                vector: &VECTOR,
            })
            .collect();
        fx.store.upsert(&items).await.unwrap();
        // The markers a derived reindex records beside the vectors: the page reports full coverage.
        let mut markers = crate::librarian::derived::vectors::open_in(&fx.root).unwrap();
        crate::librarian::derived::vectors::record(
            &mut markers,
            "in-memory",
            "",
            &chunks
                .iter()
                .map(|(id, _)| (id.clone(), "hash".to_string()))
                .collect::<Vec<_>>(),
        )
        .unwrap();
    }

    fn titles(answer: &Value) -> Vec<String> {
        let mut t: Vec<String> = answer["entries"]
            .as_array()
            .unwrap_or_else(|| panic!("the answer has no entries: {answer}"))
            .iter()
            .map(|e| e["title"].as_str().unwrap().to_string())
            .collect();
        t.sort();
        t
    }

    /// The file's text up to and including the closing `---` of its frontmatter.
    fn head(text: &str) -> &str {
        let end = text[4..].find("\n---\n").expect("a frontmatter block") + 4 + 5;
        &text[..end]
    }

    /// The box domain module sits below the CLI: `cli::boxes` imports it, never the reverse. The
    /// guard reads the non-test code of every file under `src/memory/`: the text before its
    /// `#[cfg(test)]` + `mod tests` pair, and no file named `*tests.rs`.
    #[test]
    fn memory_intent_imports_nothing_from_the_cli() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/memory");
        let mut offenders = Vec::new();
        for entry in walkdir::WalkDir::new(&root)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.ends_with(".rs") || name.ends_with("tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(path).unwrap();
            let code = text
                .split("#[cfg(test)]\nmod tests")
                .next()
                .unwrap_or(&text);
            for (n, line) in code.lines().enumerate() {
                if line.contains("crate::cli::") {
                    offenders.push(format!(
                        "{}:{}: {}",
                        path.strip_prefix(env!("CARGO_MANIFEST_DIR"))
                            .unwrap()
                            .display(),
                        n + 1,
                        line.trim()
                    ));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "the box domain module imports the CLI; move the shared piece into \
             `librarian::lifecycle`:\n{}",
            offenders.join("\n")
        );
    }

    const SECTIONS: &str = "## Goal\n\nship it\n\n## Now\n\nold state\n\n## Notes\n\nkeep me\n";

    #[tokio::test]
    async fn box_add_creates_an_entry_and_says_it_is_not_committed() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;

        let answer = add(&fx, "notes", "Cache policy", SECTIONS).await;

        assert_eq!(answer["committed"], json!(false), "{answer}");
        let path = path_of(&answer);
        let hint = answer["hint"].as_str().unwrap();
        assert!(
            hint.contains(&path) && hint.contains("commit it with git"),
            "the answer names the uncommitted file and a commit route that works: {answer}"
        );
        assert!(
            !hint.contains("codescout box"),
            "the box's own `add` files a new entry and cannot commit this one: {answer}"
        );
        let text = read(&path);
        assert!(text.contains(SECTIONS), "the body is the entry's: {text}");
        let (fm, _) = crate::markdown::frontmatter::parse(&text).unwrap();
        assert_eq!(
            fm.unwrap().extra.get("entry_kind"),
            Some(&json!("finding")),
            "{text}"
        );
        // Not committed means exactly this: a new file in the working tree, nothing staged.
        let repo = git2::Repository::open(&fx.root).unwrap();
        let rel = path
            .strip_prefix(&format!("{}/", fx.root.display()))
            .unwrap_or(&path);
        assert_eq!(
            repo.status_file(Path::new(rel)).unwrap(),
            git2::Status::WT_NEW,
            "the entry is untracked"
        );
    }

    #[tokio::test]
    async fn box_add_refuses_a_live_entry_with_the_same_normalised_title() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let first = add(&fx, "notes", "Cache policy!", "first\n").await;
        let before = files_in(&fx, "notes");

        let err = err_text(
            box_add(
                &door(&fx).await,
                "notes",
                "finding",
                "  cache   POLICY",
                "second\n",
                None,
            )
            .await,
        );

        assert!(
            err.contains(&path_of(&first)),
            "the refusal names the existing entry's path: {err}"
        );
        assert_eq!(
            files_in(&fx, "notes"),
            before,
            "no second file was written: {before:?}"
        );
        assert_eq!(before.len(), 2, "the readme and the one entry: {before:?}");
    }

    #[tokio::test]
    async fn box_add_with_an_undeclared_kind_lists_the_allowed_kinds() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;

        let err =
            err_text(box_add(&door(&fx).await, "notes", "bogus", "Title", "body\n", None).await);

        assert!(
            err.contains("bogus") && err.contains("finding"),
            "the refusal of `doc` passes through and names the allowed kind: {err}"
        );
        assert_eq!(files_in(&fx, "notes"), ["readme.md"]);
    }

    #[tokio::test]
    async fn box_now_replaces_only_the_now_section() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        let answer = box_now(&door(&fx).await, "notes", "cache policy", "fresh state")
            .await
            .unwrap();

        let after = read(&path);
        assert_eq!(
            after,
            before.replace("old state", "fresh state"),
            "only the Now section's text changed, byte for byte, frontmatter included"
        );
        assert!(
            answer["entry"]["path"].as_str().unwrap().ends_with(&path),
            "{answer}"
        );
        assert_eq!(answer["committed"], json!(false), "{answer}");
    }

    /// Gives the box `key` the readme line `entry_cap: <cap>`; the box is read from disk, so an entry
    /// filed before this call is over the cap when it is bigger.
    fn set_cap(fx: &Fixture, key: &str, cap: u32) {
        let readme = format!("{}/readme.md", box_dir(fx, key));
        let text = std::fs::read_to_string(&readme).unwrap();
        assert!(text.contains("initial_status: open\n"), "{text}");
        let text = text.replacen(
            "initial_status: open\n",
            &format!("initial_status: open\nentry_cap: {cap}\n"),
            1,
        );
        std::fs::write(readme, text).unwrap();
    }

    /// An intro and `n` sections `## Part 1` … of `size` bytes each.
    fn parts(n: usize, size: usize) -> String {
        let mut body = String::from("Intro text.\n");
        for i in 1..=n {
            body.push_str(&format!("\n## Part {i}\n\n{}\n", "x".repeat(size)));
        }
        body
    }

    #[tokio::test]
    async fn an_add_over_the_cap_with_sections_files_an_index_and_one_child_per_section() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);

        let answer = add(&fx, "notes", "Big note", &parts(3, 120)).await;

        // The readme, the index and one file per section.
        assert_eq!(
            files_in(&fx, "notes").len(),
            5,
            "{:?}",
            files_in(&fx, "notes")
        );
        let index_key = answer["entry"]["key"].as_str().unwrap();
        let index = read(&path_of(&answer));
        assert!(index.contains("## Parts"), "{index}");
        let children = answer["children"].as_array().unwrap();
        assert_eq!(children.len(), 3, "{answer}");
        let mut at = index.find("## Parts").unwrap();
        for (i, child) in children.iter().enumerate() {
            let key = child["key"].as_str().unwrap();
            let line = format!("- [[{key}]] Part {}", i + 1);
            let found = index[at..]
                .find(&line)
                .unwrap_or_else(|| panic!("`{line}` is missing or out of order in {index}"));
            at += found + line.len();
            let file = read(child["path"].as_str().unwrap());
            assert!(
                file.contains(&format!("**Part of:** [[{index_key}]]")),
                "{file}"
            );
            assert!(file.contains(&"x".repeat(120)), "{file}");
        }
        assert!(
            answer["split"].as_str().unwrap().contains("3 sections"),
            "{answer}"
        );
    }

    // mutation: leave trailing `**Promoted from:**` inside the last child section during
    // `file_split` instead of keeping it on the parent index entry.
    #[tokio::test]
    async fn file_split_keeps_promoted_from_on_the_parent_index_entry_and_not_in_children() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 350);

        let prov = "**Promoted from:** scratch box of session gone-1, entry 2026-12-27-big-note (moved by the root view of session caller-1)";
        let body = format!(
            "Intro.\n\n## Alpha\n\n{}\n\n## Beta\n\n{}\n\n{prov}\n",
            "a".repeat(200),
            "b".repeat(200)
        );
        let answer = add(&fx, "notes", "Big note", &body).await;
        let index_key = answer["entry"]["key"].as_str().unwrap();
        let index = read(&path_of(&answer));
        assert!(index.contains("## Parts"), "{index}");
        assert_eq!(
            index.matches("**Promoted from:**").count(),
            1,
            "parent index entry must carry exactly one Promoted from line: {index}"
        );
        assert!(index.contains(prov), "{index}");
        let children = answer["children"].as_array().unwrap();
        assert_eq!(children.len(), 2, "{answer}");
        for child in children {
            let file = read(child["path"].as_str().unwrap());
            assert!(
                !file.contains("**Promoted from:**"),
                "child entry must not carry Promoted from: {file}"
            );
            assert!(
                file.contains(&format!("**Part of:** [[{index_key}]]")),
                "{file}"
            );
        }
    }

    #[tokio::test]
    async fn an_add_over_the_cap_without_sections_is_refused_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        let before = files_in(&fx, "notes");

        let why = err_text(
            box_add(
                &door(&fx).await,
                "notes",
                "finding",
                "Big",
                &"y".repeat(300),
                None,
            )
            .await,
        );

        assert!(
            why.contains("caps an entry at 200 B") && why.contains("300 B"),
            "{why}"
        );
        assert_eq!(files_in(&fx, "notes"), before);
    }

    /// An intro and one section of 110 B per title: over the cap of 200 B as a whole, each section
    /// well under it.
    fn sections_over_the_cap(titles: &[&str]) -> String {
        let mut body = String::from("Intro.\n");
        for title in titles {
            body.push_str(&format!("\n## {title}\n\n{}\n", "f".repeat(109)));
        }
        body
    }

    /// Adds `body` as a `finding` titled `title` to the box `notes` and returns the refusal text; the
    /// folder must hold the files it held before the call.
    async fn a_split_refusal(fx: &Fixture, title: &str, body: &str) -> String {
        let before = files_in(fx, "notes");
        let why = err_text(box_add(&door(fx).await, "notes", "finding", title, body, None).await);
        assert_eq!(files_in(fx, "notes"), before, "a refusal writes nothing");
        why
    }

    #[tokio::test]
    async fn a_split_refuses_two_sections_with_one_key_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        let body = sections_over_the_cap(&["A-B notes", "A B notes"]);

        let why = a_split_refusal(&fx, "Big", &body).await;

        assert!(
            why.contains("the section `A B notes` would become a child entry with the key of the section `A-B notes`"),
            "the refusal names the one holder: {why}"
        );
    }

    #[tokio::test]
    async fn a_split_refuses_a_section_that_has_the_key_of_the_index_title_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        let body = sections_over_the_cap(&["Cache-policy", "Other part"]);

        let why = a_split_refusal(&fx, "Cache policy", &body).await;

        assert!(
            why.contains("`Cache-policy`") && why.contains("`Cache policy`"),
            "{why}"
        );
    }

    #[tokio::test]
    async fn a_split_refuses_a_heading_with_no_slug_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        let body = sections_over_the_cap(&["First part", "日本語"]);

        let why = a_split_refusal(&fx, "Big", &body).await;

        assert!(why.contains("`日本語`"), "{why}");
    }

    #[tokio::test]
    async fn a_split_refuses_a_section_with_the_key_of_a_live_entry_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        add(&fx, "notes", "A-B notes", "already here\n").await;
        let body = sections_over_the_cap(&["A B notes", "Other part"]);

        let why = a_split_refusal(&fx, "Big", &body).await;

        assert!(why.contains("`A B notes`"), "{why}");
    }

    #[tokio::test]
    async fn a_split_refuses_an_index_title_with_no_slug_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        let body = sections_over_the_cap(&["First part", "Second part"]);

        let why = a_split_refusal(&fx, "日本語", &body).await;

        assert!(why.contains("`日本語`"), "{why}");
    }

    #[tokio::test]
    async fn a_split_refuses_an_index_title_with_the_key_of_a_live_entry_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        add(&fx, "notes", "A-B notes", "already here\n").await;
        let body = sections_over_the_cap(&["First part", "Second part"]);

        let why = a_split_refusal(&fx, "A B notes", &body).await;

        assert!(
            why.contains("`A B notes`") && why.contains("`A-B notes`"),
            "{why}"
        );
    }

    #[tokio::test]
    async fn a_split_leaves_room_for_the_part_of_line() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        // The text of a section is its body and a newline: `cap - 10` bytes fit alone, not with the line.
        let tight = format!(
            "Intro.\n\n## Part 1\n\n{}\n\n## Part 2\n\nshort\n",
            "x".repeat(200 - 10 - 1)
        );

        let why = a_split_refusal(&fx, "Big", &tight).await;

        assert!(
            why.contains("`Part 1`") && why.contains("Part of") && why.contains("200 B"),
            "{why}"
        );

        let roomy = format!(
            "Intro.\n\n## Part 1\n\n{}\n\n## Part 2\n\n{}\n",
            "x".repeat(200 - 80 - 1),
            "y".repeat(200 - 80 - 1)
        );
        let answer = add(&fx, "notes", "Big", &roomy).await;

        let children = answer["children"].as_array().unwrap();
        assert_eq!(children.len(), 2, "{answer}");
        for child in children {
            let file = read(child["path"].as_str().unwrap());
            let body = file.splitn(3, "---\n").nth(2).unwrap();
            assert!(body.contains("**Part of:**"), "{file}");
            assert!(body.len() <= 200, "{} B in {file}", body.len());
        }
    }

    #[tokio::test]
    async fn a_split_section_that_fits_with_its_part_of_line_exactly_is_filed() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        // Index key `YYYY-MM-DD-big` is 14 B, the text of the line 19 B more (the line break that ends
        // the body is not counted): the text of a section has `200 - 33` bytes at most.
        let section = |n: usize| {
            format!(
                "Intro.\n\n## Part 1\n\n{}\n\n## Part 2\n\n{}\n",
                "x".repeat(n),
                "y".repeat(n)
            )
        };

        let why = a_split_refusal(&fx, "Big", &section(200 - 33 + 1)).await;
        assert!(
            why.contains("`Part 1` is 168 B, 201 B with its Part of line"),
            "{why}"
        );

        let answer = add(&fx, "notes", "Big", &section(200 - 33)).await;
        for child in answer["children"].as_array().unwrap() {
            let file = read(child["path"].as_str().unwrap());
            let body = file.splitn(3, "---\n").nth(2).unwrap();
            // The text of the child, as the cap counts it, is exactly at the cap.
            assert_eq!(body.trim().len(), 200, "{} B in {file}", body.len());
        }
    }

    /// Moves the entry `answer` names to an earlier day (`2020-01-01-<slug>.md`), as an entry filed
    /// long ago would be.
    fn backdated(answer: &Value) {
        let root = FIXTURE_ROOT.with(|r| r.borrow().clone());
        let from = root.join(path_of(answer));
        let name = from.file_name().unwrap().to_string_lossy().into_owned();
        let to = from.with_file_name(format!("2020-01-01-{}", &name[11..]));
        std::fs::rename(&from, &to).unwrap();
    }

    #[tokio::test]
    async fn a_split_section_with_the_slug_of_a_live_entry_of_an_earlier_day_is_filed() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        backdated(&add(&fx, "notes", "A-B notes", "already here\n").await);
        let body = sections_over_the_cap(&["A B notes", "Other part"]);

        let answer = add(&fx, "notes", "Big", &body).await;

        assert_eq!(answer["children"].as_array().unwrap().len(), 2, "{answer}");
    }

    #[tokio::test]
    async fn a_split_index_with_the_slug_of_a_live_entry_of_an_earlier_day_is_filed() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        backdated(&add(&fx, "notes", "A-B notes", "already here\n").await);
        let body = sections_over_the_cap(&["First part", "Second part"]);

        let answer = add(&fx, "notes", "A B notes", &body).await;

        assert_eq!(answer["children"].as_array().unwrap().len(), 2, "{answer}");
    }

    #[tokio::test]
    async fn a_split_refuses_a_section_with_the_slug_of_a_live_entry_of_today_and_names_it() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        // Two live entries that differ only in slug: the one `A B notes` is refused for is the second.
        add(&fx, "notes", "Unrelated", "already here\n").await;
        add(&fx, "notes", "A-B notes", "already here\n").await;
        let body = sections_over_the_cap(&["A B notes", "Other part"]);

        let why = a_split_refusal(&fx, "Big", &body).await;

        assert!(why.contains("`A-B notes`"), "{why}");
    }

    #[tokio::test]
    async fn a_split_refuses_a_section_whose_title_a_live_entry_has_apart_from_punctuation() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        // `A.B notes` has the key `...-a-b-notes`, `AB notes` the key `...-ab-notes`: only the
        // normalised titles are equal.
        add(&fx, "notes", "A.B notes", "already here\n").await;
        let body = sections_over_the_cap(&["AB notes", "Other part"]);

        let why = a_split_refusal(&fx, "Big", &body).await;

        assert!(why.contains("`A.B notes`"), "{why}");
    }

    /// Gives the box `key` the readme line `key_style: name`: the key of an entry is the slug of its
    /// title, with no date.
    fn set_name_keys(fx: &Fixture, key: &str) {
        let readme = format!("{}/readme.md", box_dir(fx, key));
        let text = std::fs::read_to_string(&readme).unwrap();
        assert!(text.contains("initial_status: open\n"), "{text}");
        let text = text.replacen(
            "initial_status: open\n",
            "initial_status: open\nkey_style: name\n",
            1,
        );
        std::fs::write(readme, text).unwrap();
    }

    #[tokio::test]
    async fn a_split_in_a_name_style_box_files_each_part_under_the_slug_of_its_title() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        set_name_keys(&fx, "notes");
        let body = sections_over_the_cap(&["First part", "Second part"]);

        let answer = add(&fx, "notes", "Big", &body).await;

        assert_eq!(answer["entry"]["key"], json!("big"), "{answer}");
        let keys: Vec<&str> = answer["children"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys, ["first-part", "second-part"], "{answer}");
    }

    // mutation: `file_split` builds the would-be key without `entry_stem`, so its refusals are not met.
    #[tokio::test]
    async fn a_split_in_a_name_style_box_refuses_a_key_no_entry_can_have_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        set_name_keys(&fx, "notes");
        // `readme` is the name of the box's readme; 16 hex characters are the shape of a repo id.
        for name in ["Readme", "0123456789abcdef"] {
            let body = sections_over_the_cap(&["First part", name]);
            let why = a_split_refusal(&fx, "Big", &body).await;
            assert!(why.contains(&format!("`{name}`")), "{name}: {why}");

            let body = sections_over_the_cap(&["First part", "Second part"]);
            let why = a_split_refusal(&fx, name, &body).await;
            assert!(why.contains(&format!("`{name}`")), "{name}: {why}");
        }
    }

    #[tokio::test]
    async fn a_split_refuses_an_index_title_of_two_lines_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        let body = sections_over_the_cap(&["First part", "Second part"]);

        let why = a_split_refusal(&fx, "Big\nnote", &body).await;

        assert!(why.contains("one line"), "{why}");
    }

    /// A closed entry does not block its title, but its key is the one a part of the same title and
    /// day would take.
    // mutation: the key check of `file_split` looks at the live entries only.
    #[tokio::test]
    async fn a_split_refuses_a_part_with_the_key_of_a_closed_entry_of_today_and_names_it() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "A-B notes", "already here\n").await;
        box_close(&door(&fx).await, "notes", "A-B notes", "done", "shipped")
            .await
            .unwrap();
        set_cap(&fx, "notes", 200);

        let section = sections_over_the_cap(&["A B notes", "Other part"]);
        let why = a_split_refusal(&fx, "Big", &section).await;
        assert!(
            why.contains("`A B notes`") && why.contains("`A-B notes` (status `done`)"),
            "{why}"
        );

        let index = sections_over_the_cap(&["First part", "Second part"]);
        let why = a_split_refusal(&fx, "A B notes", &index).await;
        assert!(
            why.contains("`A B notes`") && why.contains("`A-B notes` (status `done`)"),
            "{why}"
        );
    }

    /// When the first part is refused nothing was written: the refusal of `doc(create)` is the answer,
    /// with its own remedy, and says nothing of entries in the working tree.
    // mutation: `after_writes` wraps the cause when no key was written.
    #[tokio::test]
    async fn a_split_whose_first_part_is_refused_answers_with_that_refusal_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        let before = files_in(&fx, "notes");
        let body = sections_over_the_cap(&["First part", "Second part"]);
        let fields = json!({"colour": "red"});
        let entry = NewBoxEntry {
            kind: Some("finding"),
            title: "Big",
            body: &body,
            status: None,
            fields: Some(&fields),
            tags: &[],
        };

        let err = file_entry(&door(&fx).await, "notes", &entry)
            .await
            .unwrap_err();

        let text = format!("{err:#}");
        assert!(text.contains("colour"), "{text}");
        assert!(!text.contains("stopped after"), "{text}");
        let hint = err
            .downcast_ref::<RecoverableError>()
            .and_then(|r| r.hint())
            .unwrap_or_default()
            .to_string();
        assert!(!hint.contains("working tree"), "{hint}");
        assert_eq!(files_in(&fx, "notes"), before);
    }

    #[tokio::test]
    async fn a_split_with_one_section_over_the_cap_is_refused_naming_it_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        let before = files_in(&fx, "notes");
        let body = format!("{}\n## Part 3\n\n{}\n", parts(2, 120), "z".repeat(250));

        let why = err_text(box_add(&door(&fx).await, "notes", "finding", "Big", &body, None).await);

        assert!(why.contains("Part 3") && why.contains("200 B"), "{why}");
        assert_eq!(files_in(&fx, "notes"), before);
    }

    #[tokio::test]
    async fn a_split_whose_section_title_a_live_entry_has_is_refused_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        add(&fx, "notes", "Part 1", "already here\n").await;
        let before = files_in(&fx, "notes");

        let why = err_text(
            box_add(
                &door(&fx).await,
                "notes",
                "finding",
                "Big",
                &parts(2, 120),
                None,
            )
            .await,
        );

        assert!(why.contains("Part 1"), "{why}");
        assert_eq!(files_in(&fx, "notes"), before);
    }

    #[tokio::test]
    async fn an_edit_that_grows_an_entry_past_the_cap_is_refused() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 200);
        let path = path_of(&add(&fx, "notes", "Short note", "short\n").await);
        let before = read(&path);

        let why = err_text(
            box_edit(
                &door(&fx).await,
                "notes",
                "Short note",
                "short",
                &"s".repeat(300),
            )
            .await,
        );
        assert!(why.contains("200 B"), "{why}");
        let now =
            err_text(box_now(&door(&fx).await, "notes", "Short note", &"n".repeat(300)).await);
        assert!(now.contains("200 B"), "{now}");

        assert_eq!(read(&path), before, "nothing was written");
    }

    #[tokio::test]
    async fn an_edit_of_an_entry_over_the_cap_that_does_not_grow_it_passes() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(
            &add(
                &fx,
                "notes",
                "Long note",
                &format!("START {}\n", "L".repeat(400)),
            )
            .await,
        );
        set_cap(&fx, "notes", 200);

        let answer = box_edit(&door(&fx).await, "notes", "Long note", "START", "BEGIN")
            .await
            .unwrap();

        assert!(read(&path).contains("BEGIN"), "the entry was edited");
        assert_eq!(answer["entry_cap"], json!(200), "{answer}");
    }

    #[tokio::test]
    async fn close_of_an_entry_over_the_cap_passes() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let path =
            path_of(&add(&fx, "notes", "Long note", &format!("{}\n", "L".repeat(400))).await);
        set_cap(&fx, "notes", 200);

        box_close(
            &door(&fx).await,
            "notes",
            "Long note",
            "done",
            &"c".repeat(300),
        )
        .await
        .unwrap();

        assert!(read(&path).contains("status: done"), "closed");
    }

    #[tokio::test]
    async fn the_cap_counts_bytes_not_chars() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        set_cap(&fx, "notes", 10);

        // 12 bytes, 6 chars; the line break at the end is not counted.
        let why = err_text(
            box_add(
                &door(&fx).await,
                "notes",
                "finding",
                "Accents",
                "éééééé\n",
                None,
            )
            .await,
        );

        assert!(why.contains("12 B") && why.contains("10 B"), "{why}");
    }

    #[tokio::test]
    async fn a_write_answer_names_its_bytes_and_the_cap() {
        let fx = derived_fixture().await;
        make_box(&fx, "capped").await;
        set_cap(&fx, "capped", 200);
        make_box(&fx, "free").await;

        let capped = add(&fx, "capped", "A note", "short\n").await;
        assert_eq!(capped["bytes"], json!(5), "{capped}");
        assert_eq!(capped["entry_cap"], json!(200), "{capped}");

        let free = add(&fx, "free", "Another note", "short\n").await;
        assert_eq!(free["bytes"], json!(5), "{free}");
        assert!(free.get("entry_cap").is_none(), "{free}");

        let now = box_now(&door(&fx).await, "capped", "A note", "state")
            .await
            .unwrap();
        assert!(
            now["bytes"].as_u64().unwrap() >= 5,
            "the new body has at least `state`: {now}"
        );
    }

    #[tokio::test]
    async fn box_list_carries_the_write_contract() {
        let fx = fixture().await;
        make_box(&fx, "plain").await;
        make_box(&fx, "capped").await;
        set_cap(&fx, "capped", 200);
        let readme = format!("{}/readme.md", box_dir(&fx, "capped"));
        let text = std::fs::read_to_string(&readme).unwrap();
        std::fs::write(
            &readme,
            text.replacen(
                "entry_cap: 200\n",
                "entry_cap: 200\nanchored_kinds: [finding]\n",
                1,
            ),
        )
        .unwrap();

        let capped = box_list(&door(&fx).await, "capped").await.unwrap();
        let plain = box_list(&door(&fx).await, "plain").await.unwrap();

        assert_eq!(
            capped["contract"],
            json!("write: entry_cap 200 B; anchors on finding"),
            "{capped}"
        );
        assert!(
            plain.get("contract").is_none(),
            "a box that sets neither key says nothing new: {plain}"
        );
    }

    /// An entry file of kind `finding` with `anchors` (targets) in its frontmatter, written by hand.
    /// Returns its key.
    fn write_anchored_entry(
        fx: &Fixture,
        key: &str,
        stem: &str,
        title: &str,
        anchors: &[&str],
    ) -> String {
        write_anchored_entry_of(fx, key, "finding", stem, title, anchors)
    }

    /// [`write_anchored_entry`] for an entry of the kind `kind`.
    fn write_anchored_entry_of(
        fx: &Fixture,
        key: &str,
        kind: &str,
        stem: &str,
        title: &str,
        anchors: &[&str],
    ) -> String {
        let list: String = anchors
            .iter()
            .map(|a| format!("- {a} sha256:{}\n", "a".repeat(64)))
            .collect();
        std::fs::write(
            format!("{}/{stem}.md", box_dir(fx, key)),
            format!(
                "---\nentry_kind: {kind}\ntitle: {title}\nstatus: open\nstatus_since: 2026-11-20\n\
                 created: 2026-11-20\nanchors:\n{list}---\n## Now\n\nby hand\n"
            ),
        )
        .unwrap();
        stem.to_string()
    }

    /// `file_entry_in` for a `finding` titled `title`, with `anchors` and `distinct_from`.
    async fn add_near(
        fx: &Fixture,
        title: &str,
        anchors: &[&str],
        distinct_from: &[&str],
    ) -> Result<Value> {
        let anchors: Vec<String> = anchors.iter().map(|s| s.to_string()).collect();
        let distinct_from: Vec<String> = distinct_from.iter().map(|s| s.to_string()).collect();
        let entry = NewBoxEntry {
            kind: Some("finding"),
            title,
            body: "body\n",
            status: None,
            fields: None,
            tags: &[],
        };
        let ctx = AddContext {
            anchors: &anchors,
            distinct_from: &distinct_from,
            ..AddContext::default()
        };
        file_entry_in(&door(fx).await, "notes", &entry, &ctx).await
    }

    #[tokio::test]
    async fn an_add_whose_anchor_a_live_entry_holds_is_refused_naming_it_and_writes_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let held = write_anchored_entry(
            &fx,
            "notes",
            "2026-11-20-held",
            "Held finding",
            &["src/a.rs#f"],
        );
        let before = files_in(&fx, "notes");

        let err = add_near(&fx, "A different title", &["src/a.rs#f"], &[])
            .await
            .unwrap_err();

        let near = err
            .downcast_ref::<NearDuplicate>()
            .unwrap_or_else(|| panic!("a near-duplicate refusal: {err:#}"));
        assert_eq!(near.matches.len(), 1, "{near}");
        assert_eq!(near.matches[0].key, held);
        assert!(near.to_string().contains("src/a.rs#f"), "{near}");
        assert_eq!(files_in(&fx, "notes"), before, "nothing was written");
    }

    #[tokio::test]
    async fn anchors_on_other_symbols_of_one_file_do_not_clash_but_the_whole_file_does() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        write_anchored_entry(
            &fx,
            "notes",
            "2026-11-20-held",
            "Held finding",
            &["src/a.rs#f"],
        );

        // Another symbol of the same file is another subject.
        add_near(&fx, "About g", &["src/a.rs#g"], &[])
            .await
            .unwrap();
        // The whole file overlaps every symbol of it.
        let err = add_near(&fx, "About the whole file", &["src/a.rs"], &[])
            .await
            .unwrap_err();
        assert!(err.downcast_ref::<NearDuplicate>().is_some(), "{err:#}");
    }

    #[tokio::test]
    async fn an_add_that_names_the_held_entry_in_distinct_from_is_filed_and_lists_it_as_related() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let held = write_anchored_entry(
            &fx,
            "notes",
            "2026-11-20-held",
            "Held finding",
            &["src/a.rs#f"],
        );

        let answer = add_near(&fx, "A different title", &["src/a.rs#f"], &[&held])
            .await
            .unwrap();

        assert_eq!(
            answer["related"],
            json!([{"key": held, "title": "Held finding", "why": "anchor"}]),
            "{answer}"
        );
    }

    #[tokio::test]
    async fn distinct_from_that_misses_a_holder_still_refuses_for_it() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let one =
            write_anchored_entry(&fx, "notes", "2026-11-20-one", "Entry one", &["src/a.rs#f"]);
        let two =
            write_anchored_entry(&fx, "notes", "2026-11-20-two", "Entry two", &["src/a.rs#f"]);

        let err = add_near(&fx, "A different title", &["src/a.rs#f"], &[&one])
            .await
            .unwrap_err();

        let near = err
            .downcast_ref::<NearDuplicate>()
            .expect("a near-duplicate refusal");
        let keys: Vec<&str> = near.matches.iter().map(|m| m.key.as_str()).collect();
        assert_eq!(
            keys,
            [two.as_str()],
            "only the holder that was not declared: {near}"
        );
    }

    /// In a default box, the holders named in `distinct_from` are listed by the words they share with the
    /// new title, best first, not in the order the box lists them.
    // mutation: `near_entries` drops the sort of the declared anchor matches.
    #[tokio::test]
    async fn distinct_from_holders_are_listed_by_the_words_they_share_with_the_title() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let first =
            write_anchored_entry(&fx, "notes", "2026-11-20-one", "Entry one", &["src/a.rs#f"]);
        let second = write_anchored_entry(
            &fx,
            "notes",
            "2026-11-20-two",
            "Cache policy drift",
            &["src/a.rs#f"],
        );

        let answer = add_near(
            &fx,
            "Cache policy again",
            &["src/a.rs#f"],
            &[&first, &second],
        )
        .await
        .unwrap();

        let keys: Vec<&str> = answer["related"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys, [second.as_str(), first.as_str()], "{answer}");
    }

    /// Rewrites the readme of the box `key` so it declares the kinds `finding` and `note`, and lets
    /// `finding` share an anchor (`shared_anchor_kinds`). `finding` and `note` are both in
    /// `anchored_kinds`, the configuration a CLI `add --anchor` reaches.
    fn let_findings_share_anchors(fx: &Fixture, key: &str) {
        std::fs::write(
            format!("{}/readme.md", box_dir(fx, key)),
            "---\nkind: collection\ntitle: Box notes\nlifetime: ledger\nentry_kinds: [finding, note]\n\
         anchored_kinds: [finding, note]\n\
         statuses: {open: open, parked: blocked, done: terminal, dropped: terminal}\n\
         initial_status: open\nshared_anchor_kinds: [finding]\n---\nA box.\n",
        )
        .unwrap();
    }

    /// `file_entry_in` for an entry of `kind` titled `title` that anchors `anchor`.
    async fn add_anchored_kind(
        fx: &Fixture,
        kind: &str,
        title: &str,
        anchor: &str,
    ) -> Result<Value> {
        let anchors = vec![anchor.to_string()];
        let entry = NewBoxEntry {
            kind: Some(kind),
            title,
            body: "body\n",
            status: None,
            fields: None,
            tags: &[],
        };
        let ctx = AddContext {
            anchors: &anchors,
            distinct_from: &[],
            ..AddContext::default()
        };
        file_entry_in(&door(fx).await, "notes", &entry, &ctx).await
    }

    #[tokio::test]
    async fn a_kind_in_shared_anchor_kinds_is_filed_beside_a_live_entry_that_holds_its_anchor() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let_findings_share_anchors(&fx, "notes");
        let held = write_anchored_entry(
            &fx,
            "notes",
            "2026-11-20-held",
            "Held finding",
            &["src/a.rs#f"],
        );
        let before = files_in(&fx, "notes");

        let answer = add_anchored_kind(&fx, "finding", "A different title", "src/a.rs#f")
            .await
            .unwrap_or_else(|e| panic!("a shared anchor is filed, not refused: {e:#}"));

        assert_eq!(
            answer["related"],
            json!([{"key": held, "title": "Held finding", "why": "anchor"}]),
            "{answer}"
        );
        let after = files_in(&fx, "notes");
        assert_eq!(after.len(), before.len() + 1, "{after:?} after {before:?}");
        assert!(
            fx.root
                .join(answer["rel_path"].as_str().expect("a rel_path"))
                .exists(),
            "the entry file exists: {answer}"
        );
    }

    #[tokio::test]
    async fn a_kind_not_in_shared_anchor_kinds_still_refuses_an_overlapping_anchor() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let_findings_share_anchors(&fx, "notes");
        let held = write_anchored_entry(
            &fx,
            "notes",
            "2026-11-20-held",
            "Held finding",
            &["src/a.rs#f"],
        );
        let before = files_in(&fx, "notes");

        let err = add_anchored_kind(&fx, "note", "A different title", "src/a.rs#f")
            .await
            .unwrap_err();

        let near = err
            .downcast_ref::<NearDuplicate>()
            .unwrap_or_else(|| panic!("a near-duplicate refusal: {err:#}"));
        assert_eq!(near.matches.len(), 1, "{near}");
        assert_eq!(near.matches[0].key, held);
        assert_eq!(files_in(&fx, "notes"), before, "nothing was written");
    }

    #[tokio::test]
    async fn the_kind_of_the_new_entry_decides_not_the_kind_of_the_held_one() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let_findings_share_anchors(&fx, "notes");
        // The held entry is of a kind the box does NOT list in `shared_anchor_kinds`.
        let held = write_anchored_entry_of(
            &fx,
            "notes",
            "note",
            "2026-11-20-held-note",
            "Held note",
            &["src/a.rs#f"],
        );

        let answer = add_anchored_kind(&fx, "finding", "A different title", "src/a.rs#f")
            .await
            .unwrap_or_else(|e| panic!("the new entry's kind is shared, so it is filed: {e:#}"));

        assert_eq!(
            answer["related"],
            json!([{"key": held, "title": "Held note", "why": "anchor"}]),
            "{answer}"
        );
    }

    #[tokio::test]
    async fn the_related_list_ranks_its_anchor_matches_so_the_best_word_match_is_not_cut() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let_findings_share_anchors(&fx, "notes");
        // Five live entries on one file, in the order the box lists them; the fourth shares the
        // most words with the new title, so an unranked cut to three would drop it.
        let titles = [
            "Alpha rollout",
            "Cache layout",
            "Policy cache",
            "Retry budget cache policy",
            "Retry budget",
        ];
        let keys: Vec<String> = titles
            .iter()
            .enumerate()
            .map(|(i, title)| {
                write_anchored_entry(
                    &fx,
                    "notes",
                    &format!("2026-11-2{i}-held"),
                    title,
                    &["src/a.rs#f"],
                )
            })
            .collect();

        let answer = add_anchored_kind(
            &fx,
            "finding",
            "Cache policy for retry budget",
            "src/a.rs#f",
        )
        .await
        .unwrap_or_else(|e| panic!("a shared anchor is filed: {e:#}"));

        let related = answer["related"].as_array().expect("a related list");
        assert_eq!(related.len(), 3, "{answer}");
        assert_eq!(
            related[0]["key"], keys[3],
            "the best word match leads: {answer}"
        );
        // `Policy cache` and `Retry budget` tie on two shared words; the tie order is pinned.
        assert_eq!(related[1]["key"], keys[2], "first of the tie: {answer}");
        assert_eq!(related[2]["key"], keys[4], "second of the tie: {answer}");
    }

    #[tokio::test]
    async fn an_add_whose_title_shares_words_with_a_live_entry_lists_it_as_related() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Cache policy for the retry budget", "one\n").await;
        add(&fx, "notes", "Unrelated release checklist", "two\n").await;

        let answer = add(&fx, "notes", "Retry budget cache policy", "three\n").await;

        let related = answer["related"].as_array().expect("a related list");
        assert_eq!(related.len(), 1, "{answer}");
        assert_eq!(related[0]["why"], json!("words"), "{answer}");
        assert_eq!(
            related[0]["title"],
            json!("Cache policy for the retry budget")
        );
    }

    #[tokio::test]
    async fn an_add_that_shares_no_words_with_a_live_entry_answers_no_related_list() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Cache policy for the retry budget", "one\n").await;

        let answer = add(&fx, "notes", "Release checklist", "two\n").await;

        assert!(answer.get("related").is_none(), "{answer}");
    }

    #[test]
    fn two_titles_are_related_when_they_share_two_words_and_half_of_the_shorter_one() {
        assert_eq!(
            related_by_words("Retry budget cache", "Cache policy for the retry budget"),
            Some(3)
        );
        // One shared word is not enough, however short the titles are.
        assert_eq!(related_by_words("Cache", "Cache policy"), None);
        // Stop words and short words count for nothing: only `dog` is shared here.
        assert_eq!(
            related_by_words("The cat and the dog", "The dog and the bird"),
            None
        );
        // Two shared words out of a long title: under half of the shorter one.
        assert_eq!(
            related_by_words("alpha beta gamma delta", "alpha beta epsilon zeta"),
            Some(2)
        );
        assert_eq!(
            related_by_words(
                "alpha beta gamma delta epsilon",
                "alpha beta zeta eta theta"
            ),
            None
        );
    }

    #[tokio::test]
    async fn box_now_adds_a_now_section_when_missing() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", "## Goal\n\nship it\n").await);
        let before = read(&path);

        box_now(&door(&fx).await, "notes", "Cache policy", "fresh state")
            .await
            .unwrap();

        let after = read(&path);
        assert_eq!(head(&after), head(&before), "the frontmatter is untouched");
        assert!(
            after.contains("## Goal\n\nship it\n"),
            "the other section is untouched: {after}"
        );
        assert!(
            after.contains("## Now\n\nfresh state"),
            "the Now section was added: {after}"
        );
    }

    #[test]
    fn entry_section_spells_the_shallowest_level_the_entry_has_the_name_at() {
        assert_eq!(
            entry_section("## Goal\n\ng\n\n### Now\n\ns\n", "Now"),
            "### Now"
        );
        assert_eq!(
            entry_section("## Now\n\na\n\n### Now\n\nb\n", "Now"),
            "## Now"
        );
        assert_eq!(
            entry_section("## Goal\n\ng\n\n#### **now**\n", "Now"),
            "#### Now"
        );
        // Absent: the bare name, created at the entry's level.
        assert_eq!(entry_section("## Goal\n\ng\n", "Now"), "Now");
        assert_eq!(entry_section("# Title\n\ng\n", "Now"), "Now");
    }

    /// A bare name that is the entry's `# ` title is refused by `replace_section` as the document
    /// title, and a verb that fixes its name cannot choose another. So the name is spelled, at the
    /// level the entry's sections have (`##` when it has none), and the section is created beside
    /// them; the title is not touched.
    #[test]
    fn a_name_the_entry_has_only_as_its_title_is_spelled_at_the_entry_s_section_level() {
        for (body, spelled) in [
            ("# Now\n\ntitle text\n", "## Now"),
            ("# Now\n\ntitle text\n\n## Goal\n\ng\n", "## Now"),
            ("# Now\n\ntitle text\n\n### Goal\n\ng\n", "### Now"),
            ("# **now**\n\ntitle text\n\n## Goal\n\ng\n", "## Now"),
        ] {
            let subject = entry_section(body, "Now");
            assert_eq!(subject, spelled, "{body:?}");
            let content = replace_section(body, &subject, "fresh")
                .unwrap_or_else(|e| panic!("{body:?}: {e:#}"))
                .content;
            assert!(
                content.starts_with(body.trim_end())
                    && content.ends_with(&format!("{spelled}\n\nfresh\n")),
                "{body:?}: the title is kept and the section is added after it: {content:?}"
            );
        }
        // A section of that name, wherever it is, wins over the title.
        assert_eq!(
            entry_section("# Now\n\nt\n\n### Now\n\ns\n", "Now"),
            "### Now"
        );
    }
    /// `entry_section` and `locate` (behind `replace_section`) must agree on names: whatever
    /// heading `entry_section` spells for, `replace_section` replaces that one section instead of
    /// adding a second. Covers case, extra whitespace and inline formatting.
    #[test]
    fn entry_section_names_the_section_replace_section_finds() {
        for heading in [
            "### Now",
            "### now",
            "### NOW",
            "###   Now  ",
            "### **Now**",
            "### `Now`",
            "### _now_",
        ] {
            let body = format!("## Goal\n\ng\n\n{heading}\n\nold state\n\n## Notes\n\nn\n");
            let subject = entry_section(&body, "Now");
            assert_eq!(subject, "### Now", "{heading:?}");
            let content = replace_section(&body, &subject, "fresh")
                .unwrap_or_else(|e| panic!("{heading:?}: {e:#}"))
                .content;
            assert_eq!(
                content,
                format!("## Goal\n\ng\n\n{heading}\n\nfresh\n\n## Notes\n\nn\n"),
                "{heading:?}: the section was replaced in place, not added"
            );
        }
    }

    #[tokio::test]
    async fn box_now_on_a_missing_entry_names_add() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Cache policy", SECTIONS).await;
        add(&fx, "notes", "Retry budget", SECTIONS).await;

        let err = err_text(box_now(&door(&fx).await, "notes", "Cache polcy", "x").await);

        assert!(err.contains("`notes`"), "the refusal names the box: {err}");
        assert!(
            err.contains("Cache policy") && err.contains("Retry budget"),
            "the refusal lists the nearest live titles: {err}"
        );
        assert!(err.contains("add"), "the refusal names `add`: {err}");
    }

    #[tokio::test]
    async fn box_close_with_a_non_terminal_status_is_refused() {
        // Probed 2026-11-19 against `doc(update)` alone: it refuses an undeclared status (`bogus`)
        // without listing the words, refuses a blocked one (`parked`) only for its missing
        // `revisit_by`, and ACCEPTS a declared non-terminal one (`open`). So the check that a close
        // takes a terminal status, and the list of them, is `box_close`'s own, made from the
        // readme's `statuses`.
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        for status in ["open", "parked", "bogus"] {
            let err =
                err_text(box_close(&door(&fx).await, "notes", "Cache policy", status, "why").await);
            assert!(
                err.contains(status),
                "the refusal names the status it refuses: {err}"
            );
            assert!(
                err.contains("done") && err.contains("dropped"),
                "the refusal lists the terminal statuses: {err}"
            );
        }
        assert_eq!(read(&path), before, "a refused close writes nothing");
    }

    #[tokio::test]
    async fn box_close_writes_the_closed_section_and_the_status() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        let answer = box_close(
            &door(&fx).await,
            "notes",
            "Cache policy",
            "done",
            "shipped in 1.2",
        )
        .await
        .unwrap();

        let after = read(&path);
        let (fm, body) = crate::markdown::frontmatter::parse(&after).unwrap();
        assert_eq!(fm.unwrap().status.as_deref(), Some("done"), "{after}");
        let (_, old_body) = crate::markdown::frontmatter::parse(&before).unwrap();
        assert!(
            body.starts_with(old_body.trim_end()),
            "the sections the entry had are untouched: {after}"
        );
        assert!(
            body.contains("## Closed\n\nshipped in 1.2"),
            "the reason is in a Closed section: {after}"
        );
        assert_eq!(answer["status"], json!("done"), "{answer}");

        // A second close is refused: the entry is closed, and its `## Closed` section stays.
        let err = err_text(
            box_close(
                &door(&fx).await,
                "notes",
                "Cache policy",
                "dropped",
                "changed my mind",
            )
            .await,
        );
        assert!(
            err.contains("closed already") && err.contains("`done`"),
            "the refusal names the entry's status: {err}"
        );
        assert_eq!(read(&path), after, "a refused second close writes nothing");
        assert_eq!(after.matches("## Closed").count(), 1, "{after}");
        assert!(after.contains("shipped in 1.2") && !after.contains("changed my mind"));
    }

    #[tokio::test]
    async fn a_closed_entry_is_refused_a_second_close_for_every_terminal_status() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        for (title, first) in [("Shipped one", "done"), ("Dropped one", "dropped")] {
            let path = path_of(&add(&fx, "notes", title, SECTIONS).await);
            // An entry that is not closed is closed, with and without a reason.
            box_close_with(&door(&fx).await, "notes", title, first, None, &[])
                .await
                .unwrap_or_else(|e| panic!("closing {title}: {e:#}"));
            let closed = read(&path);
            assert!(closed.contains(&format!("status: {first}")), "{closed}");
            for again in ["done", "dropped"] {
                for reason in [None, Some("a second reason")] {
                    let err = err_text(
                        box_close_with(&door(&fx).await, "notes", title, again, reason, &[]).await,
                    );
                    let stem = Path::new(&path).file_stem().unwrap().to_string_lossy();
                    assert!(
                        err.contains(&format!("the entry {stem} is closed already"))
                            && err.contains(&format!("its status is `{first}`")),
                        "{title} closed `{first}`, closed again with `{again}`: {err}"
                    );
                    assert!(
                        err.contains("`edit`")
                            && err.contains("codescout call doc '{\"action\":\"update\""),
                        "the refusal says what to do instead: {err}"
                    );
                    assert!(
                        err.contains("\"extra\":{\"revisit_by\""),
                        "the hint names the date a blocked status needs: {err}"
                    );
                    assert_eq!(
                        read(&path),
                        closed,
                        "{title} closed `{first}`, closed again with `{again}`: nothing is written"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn a_blocked_entry_is_closed_and_a_closed_entry_meets_the_status_check_first() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let parked = add(&fx, "notes", "Parked one", SECTIONS).await;
        fx.doc
            .call(
                json!({"action": "update", "id": parked["entry"]["id"],
                       "patch": {"status": "parked"}, "extra": {"revisit_by": "2099-01-01"}}),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("parking: {e:#}"));
        let path = path_of(&parked);
        assert!(read(&path).contains("status: parked"), "{}", read(&path));

        box_close(&door(&fx).await, "notes", "Parked one", "done", "settled")
            .await
            .unwrap_or_else(|e| panic!("a blocked entry is not closed, so it closes: {e:#}"));

        let closed = read(&path);
        assert!(closed.contains("status: done"), "{closed}");
        // A status that is not terminal is refused as such, whether the entry is closed or not.
        let err =
            err_text(box_close(&door(&fx).await, "notes", "Parked one", "open", "reopen").await);
        assert!(err.contains("not a terminal one"), "{err}");
        assert_eq!(read(&path), closed);
    }
    #[tokio::test]
    async fn box_close_without_a_reason_sets_the_status_and_keeps_the_body_as_it_is() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        let answer = box_close_with(&door(&fx).await, "notes", "Cache policy", "done", None, &[])
            .await
            .unwrap();

        let after = read(&path);
        let (fm, body) = crate::markdown::frontmatter::parse(&after).unwrap();
        assert_eq!(fm.unwrap().status.as_deref(), Some("done"), "{after}");
        let (_, old_body) = crate::markdown::frontmatter::parse(&before).unwrap();
        assert_eq!(body, old_body, "the body is as it was: {after}");
        assert!(!after.contains("## Closed"), "{after}");
        assert_eq!(answer["status"], json!("done"), "{answer}");

        // The terminal-status rule is the same with or without a reason.
        let err = err_text(
            box_close_with(&door(&fx).await, "notes", "Cache policy", "open", None, &[]).await,
        );
        assert!(err.contains("not a terminal one"), "{err}");
    }

    #[tokio::test]
    async fn box_query_returns_entries_of_that_box_only() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        add(&fx, "notes", "Beta two", "beta\n").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;
        embed_all(&fx).await;
        // The precondition: with no box filter the other box's entry is a hit, so its absence
        // below is the filter's doing.
        let unfiltered = fx
            .doc
            .call(json!({"action": "find", "semantic": "alpha"}), &fx.ctx)
            .await
            .unwrap();
        assert!(
            unfiltered.to_string().contains("Alpha elsewhere"),
            "precondition: {unfiltered}"
        );

        let answer = box_query(&door(&fx).await, "notes", "alpha", 10)
            .await
            .unwrap();

        assert_eq!(titles(&answer), ["Alpha one", "Beta two"], "{answer}");
        assert_eq!(answer["box"], json!("notes"), "{answer}");
    }

    /// A door that records every input it is given and passes it to `inner`.
    struct CountingDoor<'a> {
        inner: &'a dyn DocDoor,
        calls: std::sync::Mutex<Vec<Value>>,
    }

    impl<'a> CountingDoor<'a> {
        fn over(inner: &'a dyn DocDoor) -> Self {
            CountingDoor {
                inner,
                calls: std::sync::Mutex::new(Vec::new()),
            }
        }

        /// The `doc(find, semantic=…)` inputs the door was given.
        fn semantic_finds(&self) -> Vec<Value> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|c| c["action"] == "find" && c.get("semantic").is_some())
                .cloned()
                .collect()
        }
    }

    #[async_trait::async_trait]
    impl DocDoor for CountingDoor<'_> {
        async fn call(&self, input: Value) -> Result<Value> {
            self.calls.lock().unwrap().push(input.clone());
            self.inner.call(input).await
        }

        fn root(&self) -> &Path {
            self.inner.root()
        }
    }

    /// The `box` of the entry of `answer` titled `title`.
    fn box_of(answer: &Value, title: &str) -> String {
        answer["entries"]
            .as_array()
            .unwrap_or_else(|| panic!("the answer has no entries: {answer}"))
            .iter()
            .find(|e| e["title"] == title)
            .unwrap_or_else(|| panic!("no entry titled {title}: {answer}"))["box"]
            .as_str()
            .unwrap_or_else(|| panic!("the entry names no box: {answer}"))
            .to_string()
    }

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[tokio::test]
    async fn boxes_query_ranks_two_boxes_with_one_door_call() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        make_box(&fx, "quiet").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;
        add(&fx, "quiet", "Alpha unasked", "alpha\n").await;
        embed_all(&fx).await;
        let inner = door(&fx).await;
        let counting = CountingDoor::over(&inner);

        let answer = boxes_query(&counting, &keys(&["notes", "other"]), "alpha", 10)
            .await
            .unwrap();

        // Both boxes asked are ranked; the box that was not asked is not.
        assert_eq!(
            titles(&answer),
            ["Alpha elsewhere", "Alpha one"],
            "{answer}"
        );
        assert_eq!(box_of(&answer, "Alpha one"), "notes", "{answer}");
        assert_eq!(box_of(&answer, "Alpha elsewhere"), "other", "{answer}");
        assert_eq!(answer["boxes"], json!(2), "{answer}");
        // One page for the two boxes: a filter of one branch per box folder.
        let finds = counting.semantic_finds();
        assert_eq!(finds.len(), 1, "{finds:?}");
        let branches = finds[0]["filter"]["or"]
            .as_array()
            .unwrap_or_else(|| panic!("the filter has no `or`: {finds:?}"));
        assert_eq!(branches.len(), 2, "{finds:?}");
        assert!(
            branches[0]["rel_path"]["contains"]
                .as_str()
                .is_some_and(|s| s.ends_with("docs/boxes/notes/notes/")),
            "{finds:?}"
        );
    }

    #[tokio::test]
    async fn boxes_query_lists_a_box_that_does_not_open_and_ranks_the_rest() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        embed_all(&fx).await;

        let answer = boxes_query(&door(&fx).await, &keys(&["notes", "nonesuch"]), "alpha", 10)
            .await
            .unwrap();

        assert_eq!(titles(&answer), ["Alpha one"], "{answer}");
        assert_eq!(answer["boxes"], json!(1), "{answer}");
        assert_eq!(
            answer["not_searched"][0]["key"],
            json!("nonesuch"),
            "{answer}"
        );
        assert!(
            !answer["not_searched"][0]["reason"]
                .as_str()
                .unwrap_or_default()
                .is_empty(),
            "the box that did not open says why: {answer}"
        );
    }

    #[tokio::test]
    async fn boxes_query_keeps_the_entries_of_two_boxes_that_share_a_file_stem() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        // `add` refuses a key a second box holds (keys are repository-wide), so the second file
        // is copied by hand: a hand-made or imported duplicate. A derived item names its file by
        // its key, which is the file stem, so two such files have one key.
        let first = path_of(&add(&fx, "notes", "Alpha shared", "alpha\n").await);
        let name = Path::new(&first)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        // The path of an answer is below the checkout: copy through the root of the fixture.
        std::fs::write(format!("{}/{name}", box_dir(&fx, "other")), read(&first)).unwrap();
        embed_all(&fx).await;

        let answer = boxes_query(&door(&fx).await, &keys(&["notes", "other"]), "alpha", 10)
            .await
            .unwrap();

        let mut boxes: Vec<&str> = answer["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["box"].as_str().unwrap())
            .collect();
        boxes.sort();
        assert_eq!(
            boxes,
            ["notes", "other"],
            "one hit per file, none dropped: {answer}"
        );
    }

    #[tokio::test]
    async fn boxes_query_with_no_box_that_opens_asks_the_index_nothing() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        let inner = door(&fx).await;
        let counting = CountingDoor::over(&inner);

        let answer = boxes_query(&counting, &keys(&["nonesuch"]), "alpha", 10)
            .await
            .unwrap();

        assert_eq!(answer["count"], json!(0), "{answer}");
        assert_eq!(answer["boxes"], json!(0), "{answer}");
        assert_eq!(
            answer["not_searched"][0]["key"],
            json!("nonesuch"),
            "{answer}"
        );
        assert!(counting.semantic_finds().is_empty(), "no box, no page");
    }

    #[tokio::test]
    async fn box_query_of_one_box_keeps_the_plain_filter() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        embed_all(&fx).await;
        let inner = door(&fx).await;
        let counting = CountingDoor::over(&inner);

        box_query(&counting, "notes", "alpha", 10).await.unwrap();

        let finds = counting.semantic_finds();
        assert_eq!(finds.len(), 1, "{finds:?}");
        assert!(finds[0]["filter"].get("or").is_none(), "{finds:?}");
        assert!(
            finds[0]["filter"]["rel_path"]["contains"]
                .as_str()
                .is_some_and(|s| s.ends_with("docs/boxes/notes/notes/")),
            "{finds:?}"
        );
    }

    #[tokio::test]
    async fn box_edit_with_two_live_entries_of_that_title_names_both_paths() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let a = add(&fx, "notes", "Cache policy", "one\n").await;
        let b = add(&fx, "notes", "Cache policy draft", "two\n").await;
        // `box_add` refuses a second live entry of one title, so the second is retitled through
        // `doc`, which has no such rule.
        fx.doc
            .call(
                json!({"action": "update", "id": b["entry"]["id"], "patch": {"title": "cache policy"}}),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("retitling: {e:#}"));

        let err = err_text(box_edit(&door(&fx).await, "notes", "Cache policy", "one", "uno").await);

        assert!(
            err.contains(&path_of(&a)) && err.contains(&path_of(&b)),
            "the refusal names both paths: {err}"
        );
        assert_eq!(
            read(&path_of(&a)).matches("uno").count(),
            0,
            "nothing was written"
        );
    }

    #[tokio::test]
    async fn box_query_with_no_hit_names_the_box_key_and_its_directory() {
        let fx = fixture().await;
        make_box(&fx, "quiet").await;
        make_box(&fx, "other").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;
        embed_all(&fx).await;

        let answer = box_query(&door(&fx).await, "quiet", "alpha", 10)
            .await
            .unwrap();

        assert_eq!(answer["count"], json!(0), "{answer}");
        let text = answer.to_string();
        assert!(text.contains("`quiet`"), "the zero names the box: {text}");
        assert!(
            text.contains(&box_dir(&fx, "quiet")),
            "the zero names the box's directory: {text}"
        );
        assert!(
            !text.contains("Alpha elsewhere"),
            "another box's entry is not an answer: {text}"
        );
    }
    /// The default `limit` of `memory(action="read", box=…, query=…)` (5, `DEFAULT_BOX_QUERY_LIMIT` in
    /// `src/tools/memory/intent.rs`) bites: six matching entries, read through the real tool with no
    /// `limit`, come back as five with `has_more` and a hint naming a larger `limit`. With room for all
    /// six the marker is false, so it is not a constant.
    #[tokio::test]
    async fn a_box_query_past_its_default_limit_says_more_entries_match() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        for i in 0..6 {
            add(&fx, "notes", &format!("Alpha {i}"), "alpha\n").await;
        }
        embed_all(&fx).await;
        fx.ctx.agent.set_box_doc(fx.doc.clone());

        let capped = crate::tools::memory::Memory
            .call(
                json!({ "action": "read", "box": "notes", "query": "alpha" }),
                &fx.ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            capped["count"],
            json!(5),
            "the default limit is 5: {capped}"
        );
        assert_eq!(
            capped["has_more"],
            json!(true),
            "the cap says it bit: {capped}"
        );
        assert!(
            capped["more_hint"]
                .as_str()
                .is_some_and(|h| h.contains("limit=10")),
            "the hint names a larger limit: {capped}"
        );

        let whole = crate::tools::memory::Memory
            .call(
                json!({ "action": "read", "box": "notes", "query": "alpha", "limit": 10 }),
                &fx.ctx,
            )
            .await
            .unwrap();
        assert_eq!(whole["count"], json!(6), "{whole}");
        assert_eq!(
            whole["has_more"],
            json!(false),
            "nothing was held back: {whole}"
        );
        assert!(whole.get("more_hint").is_none(), "{whole}");
    }
    /// A body with two sections, so the default chunking splits the entry into two chunks and
    /// `doc(find, semantic=…)` can return the entry twice (it keeps up to two hits per artifact).
    const TWO_SECTIONS: &str = "## Part one\n\nalpha first\n\n## Part two\n\nalpha second\n";

    /// Three two-chunk entries, embedded, with the precondition checked: the raw semantic page holds
    /// some entry twice. Without it the dedupe tests below would pass on a page that never repeats.
    async fn three_two_chunk_entries(fx: &Fixture) -> Vec<String> {
        make_box(fx, "notes").await;
        let mut paths = Vec::new();
        for i in 0..3 {
            paths.push(path_of(
                &add(fx, "notes", &format!("Alpha {i}"), TWO_SECTIONS).await,
            ));
        }
        embed_all(fx).await;
        let raw = fx
            .doc
            .call(
                json!({
                    "action": "find", "semantic": "alpha", "limit": 50,
                    "filter": { "rel_path": { "contains": "docs/boxes/notes/notes/" } }
                }),
                &fx.ctx,
            )
            .await
            .unwrap();
        let ids: Vec<&str> = raw["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|i| i["rel_path"].as_str())
            .collect();
        let distinct: std::collections::HashSet<&str> = ids.iter().copied().collect();
        assert!(
            ids.len() > distinct.len(),
            "precondition: some artifact comes back as two chunk hits: {raw}"
        );
        paths
    }

    /// Every returned entry is a distinct artifact, and `count` counts entries, not chunk hits.
    #[tokio::test]
    async fn box_query_returns_each_entry_once_when_its_chunks_hit_twice() {
        let fx = fixture().await;
        let paths = three_two_chunk_entries(&fx).await;

        let answer = box_query(&door(&fx).await, "notes", "alpha", 5)
            .await
            .unwrap();

        let mut got: Vec<&str> = answer["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["path"].as_str().unwrap())
            .collect();
        got.sort_unstable();
        // The add answers name the entries by `rel_path`; the query lists the box folder.
        let absolute: Vec<String> = paths
            .iter()
            .map(|p| fx.root.join(p).display().to_string())
            .collect();
        let mut want: Vec<&str> = absolute.iter().map(String::as_str).collect();
        want.sort_unstable();
        assert_eq!(got, want, "each entry once: {answer}");
        assert_eq!(answer["count"], json!(3), "{answer}");
        assert_eq!(answer["has_more"], json!(false), "{answer}");
    }

    /// `has_more` counts distinct entries: a `limit` equal to the number of entries holds them all,
    /// although their chunk hits outnumber it.
    #[tokio::test]
    async fn box_query_has_no_more_when_limit_equals_the_distinct_entries() {
        let fx = fixture().await;
        three_two_chunk_entries(&fx).await;

        let answer = box_query(&door(&fx).await, "notes", "alpha", 3)
            .await
            .unwrap();

        assert_eq!(answer["count"], json!(3), "{answer}");
        assert_eq!(
            answer["has_more"],
            json!(false),
            "nothing was held back: {answer}"
        );
        assert!(answer.get("more_hint").is_none(), "{answer}");
    }
    /// `doc(find)` drops rows after it fills a page (a main twin in a worktree session, a row the
    /// read door refuses) and says how many in `hints.dropped_after_page`. Those rows were on the
    /// page the query asked for, so the page was full although fewer rows came back: reading a
    /// short page as the last one would answer `has_more: false` while more entries match.
    #[test]
    fn a_page_that_lost_rows_after_it_was_filled_counts_as_full() {
        let lost_one = json!({"items": [{}, {}, {}], "hints": {"dropped_after_page": 1}});
        assert!(
            page_full(&lost_one, 4),
            "3 rows and 1 dropped fill a page of 4"
        );

        let short = json!({"items": [{}, {}, {}], "hints": {}});
        assert!(
            !page_full(&short, 4),
            "nothing dropped: a short page is the last one"
        );

        let full = json!({"items": [{}, {}, {}, {}]});
        assert!(
            page_full(&full, 4),
            "a full page is full, with no hints at all"
        );
    }

    /// The second half of the marker: rows of the box folder that are not entries (here, readmes of
    /// nested folders) fill the page `doc` returns, so entries past it are unseen. `has_more` is then
    /// true however few entries made the page.
    #[tokio::test]
    async fn box_query_says_more_may_match_when_rows_that_are_not_entries_fill_the_page() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Alpha entry", "alpha\n").await;
        // Files in a nested folder of the box are rows of the box folder that are not entries.
        // `doc(create)` refuses to make one, so they are written on disk; the derived index lists
        // the working tree.
        for i in 0..12 {
            let dir = fx.root.join(format!("docs/boxes/notes/notes/sub{i}"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("page.md"),
                format!("# Nested {i}\n\nalpha nested\n"),
            )
            .unwrap();
        }
        embed_all(&fx).await;
        let raw = fx
            .doc
            .call(
                json!({
                    "action": "find", "semantic": "alpha", "limit": 50,
                    "filter": { "rel_path": { "contains": "docs/boxes/notes/notes/" } }
                }),
                &fx.ctx,
            )
            .await
            .unwrap();
        let nested = raw["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| {
                i["rel_path"]
                    .as_str()
                    .is_some_and(|p| p.ends_with("page.md"))
            })
            .count();
        assert!(
            nested >= 12,
            "precondition: the nested files are rows of the box folder: {raw}"
        );

        let answer = box_query(&door(&fx).await, "notes", "alpha", 1)
            .await
            .unwrap();

        assert!(answer["count"].as_u64().unwrap() <= 1, "{answer}");
        assert_eq!(
            answer["has_more"],
            json!(true),
            "a full page of rows that are not entries hides what is past it: {answer}"
        );
    }

    /// The hint never advises a `limit` that `doc(find)`'s own cap would cut. At the top it says
    /// the page is capped and names `query`; it never claims a larger limit returns no more (the
    /// box query truncates after the dedupe, so a larger limit can show more of the same page).
    #[test]
    fn more_hint_never_advises_a_limit_past_what_doc_find_can_return() {
        let top = largest_useful_limit();
        assert!(top > 5, "{top}");
        assert!(more_hint("b", 5).contains("limit=10"));
        let near = more_hint("b", top - 1);
        assert!(near.contains(&format!("pass limit={top}")), "{near}");
        for limit in [top, top + 1, 10_000] {
            let h = more_hint("b", limit);
            assert!(!h.contains("pass limit="), "{limit}: {h}");
            assert!(h.contains("refine `query`"), "{limit}: {h}");
            assert!(
                h.contains(&format!(
                    "past limit={top} the page `doc(find)` returns is capped"
                )),
                "{limit}: {h}"
            );
            assert!(!h.contains("returns no more"), "{limit}: {h}");
        }
    }

    /// An entry longer than one `doc(get)` read is never rewritten from a cut body; the refusal
    /// names the `doc` section edit that works on it, and that call, run as the hint spells it,
    /// changes the section.
    #[tokio::test]
    async fn a_box_write_on_an_entry_longer_than_one_read_names_the_doc_section_edit() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let mut body = String::from("## Now\n\nold state\n\n## Log\n\n");
        for n in 0..600 {
            body.push_str(&format!("line {n}\n"));
        }
        let answer = add(&fx, "notes", "Long entry", &body).await;
        let path = path_of(&answer);
        // The hint addresses the entry by its key, the file's stem (K1).
        let id = std::path::Path::new(&path)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        let before = read(&path);

        let err = err_text(box_now(&door(&fx).await, "notes", "Long entry", "new state").await);
        assert!(
            err.contains(&format!(
                "codescout call doc '{{\"action\":\"update\",\"id\":\"{id}\""
            )) && err.contains("body_edits"),
            "the hint names the `doc` section edit of this entry: {err}"
        );
        assert!(!err.contains("edit_file"), "{err}");
        assert_eq!(read(&path), before, "nothing was written");

        fx.doc
            .call(
                json!({
                    "action": "update", "id": id,
                    "patch": { "body_edits": [{
                        "heading": "Now", "action": "edit",
                        "old_string": "old state", "new_string": "new state"
                    }] }
                }),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("the named remedy: {e:#}"));
        let after = read(&path);
        assert!(after.contains("## Now\n\nnew state"), "{after}");
        assert!(after.contains("line 599"), "the rest of the entry is kept");
    }

    #[tokio::test]
    async fn box_edit_replaces_one_occurrence_in_the_entry_and_refuses_an_ambiguous_one() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        box_edit(&door(&fx).await, "notes", "Cache policy", "keep me", "kept")
            .await
            .unwrap();

        assert_eq!(
            read(&path),
            before.replace("keep me", "kept"),
            "only the named text changed, frontmatter included"
        );

        // `s` occurs several times in the body: refused, scope named, nothing written.
        let after = read(&path);
        let err = err_text(box_edit(&door(&fx).await, "notes", "Cache policy", "s", "z").await);
        assert!(
            err.contains("times") && err.contains(&path) && err.contains("`notes`"),
            "the refusal counts the occurrences and names the entry and the box: {err}"
        );
        let err = err_text(
            box_edit(
                &door(&fx).await,
                "notes",
                "Cache policy",
                "absent text",
                "z",
            )
            .await,
        );
        assert!(err.contains("not found"), "{err}");
        assert_eq!(read(&path), after, "a refused edit writes nothing");
    }
    /// A box `key` like [`make_box`] that also declares the enum field `severity` (low or high).
    async fn make_box_with_severity(fx: &Fixture, key: &str) {
        fx.doc
            .call(
                json!({
                    "action": "create",
                    "kind": "collection",
                    "rel_path": format!("docs/boxes/{key}/{key}/readme.md"),
                    "title": format!("Box {key}"),
                    "extra": {
                        "lifetime": "ledger",
                "entry_kinds": ["finding"],
                        "fields": {"severity": {"type": "enum", "values": ["low", "high"]}},
                        "statuses": {
                            "open": "open", "parked": "blocked",
                            "done": "terminal", "dropped": "terminal"
                        },
                        "initial_status": "open"
                    },
                    "body": "A box.\n"
                }),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("making box {key}: {e:#}"));
    }

    /// `fields` as the map `box_set` takes.
    fn field_map(fields: Value) -> serde_json::Map<String, Value> {
        fields.as_object().expect("a JSON object").clone()
    }

    // mutation: `box_set` writes the body, or the title, or a field, and not the others.
    #[tokio::test]
    async fn box_set_changes_a_declared_field_and_the_title_and_keeps_the_body() {
        let fx = derived_fixture().await;
        make_box_with_severity(&fx, "notes").await;
        let answer = box_add(
            &door(&fx).await,
            "notes",
            "finding",
            "Cache policy",
            SECTIONS,
            Some(&json!({"severity": "low"})),
        )
        .await
        .unwrap();
        let path = path_of(&answer);
        let before_text = read(&path);
        let (_, body_before) = crate::markdown::frontmatter::parse(&before_text).unwrap();

        box_set(
            &door(&fx).await,
            "notes",
            "Cache policy",
            Some("Cache policy, v2"),
            &field_map(json!({"severity": "high"})),
            None,
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("box_set: {e:#}"));

        let after = read(&path);
        let (fm, body) = crate::markdown::frontmatter::parse(&after).unwrap();
        let fm = fm.unwrap();
        assert_eq!(fm.title.as_deref(), Some("Cache policy, v2"), "{after}");
        assert_eq!(fm.extra.get("severity"), Some(&json!("high")), "{after}");
        assert_eq!(body, body_before, "the body is as it was: {after}");
        // The edit leaves one log line for each field it changed, and none for the body.
        assert!(after.contains("edited:severity"), "{after}");
        assert!(after.contains("edited:title"), "{after}");

        // `null` deletes a field.
        box_set(
            &door(&fx).await,
            "notes",
            "Cache policy, v2",
            None,
            &field_map(json!({"severity": null})),
            None,
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("box_set: {e:#}"));
        assert!(!read(&path).contains("\nseverity:"), "{}", read(&path));
    }

    /// The box `cases` with one open entry, `Case A`, and the box `runs` whose field `case` is a
    /// `ref` to `cases`. Returns the answer of the add of `Case A`.
    async fn ref_boxes(fx: &Fixture) -> Value {
        ref_boxes_with(fx, json!({"type": "ref", "to": "cases"})).await
    }

    /// [`ref_boxes`] with `field` as the declaration of `case`.
    async fn ref_boxes_with(fx: &Fixture, field: Value) -> Value {
        make_box(fx, "cases").await;
        let case = add(fx, "cases", "Case A", "A case.\n").await;
        fx.doc
            .call(
                json!({
                    "action": "create",
                    "kind": "collection",
                    "rel_path": "docs/boxes/runs/runs/readme.md",
                    "title": "Box runs",
                    "extra": {
                        "lifetime": "ledger",
                        "entry_kinds": ["finding"],
                        "fields": {"case": field},
                        "statuses": {
                            "open": "open", "parked": "blocked",
                            "done": "terminal", "dropped": "terminal"
                        },
                        "initial_status": "open"
                    },
                    "body": "A box.\n"
                }),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("making box runs: {e:#}"));
        case
    }

    /// The refusal of a `case` value that names no entry of `cases`: the text the command line prints
    /// after `NOT DONE — ` (`the_real_binary_refuses_a_ref_that_names_no_entry` in `tests/cli_box.rs`).
    const NO_ENTRY: &str = "case: \"2026-11-09-nope\" is no entry of collection cases; give the key of an entry of cases, as `codescout box cases list` shows it";

    // mutation: drop the ref gate from `entry_mode` or `entry_update`, or let the memory route word
    // the refusal apart from the command line.
    #[tokio::test]
    async fn memory_box_set_refuses_an_unfit_ref_with_the_same_text() {
        let fx = derived_fixture().await;
        let case = ref_boxes(&fx).await;
        let key = case["entry"]["key"].as_str().unwrap().to_string();

        let err = box_add(
            &door(&fx).await,
            "runs",
            "finding",
            "Run zero",
            SECTIONS,
            Some(&json!({"case": "2026-11-09-nope"})),
        )
        .await
        .expect_err("an add with an unfit ref is refused");
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal the agent can read: {err:#}"));
        assert_eq!(refusal.message, NO_ENTRY);
        assert_eq!(
            files_in(&fx, "runs"),
            ["readme.md"],
            "the add wrote nothing"
        );

        let answer = box_add(
            &door(&fx).await,
            "runs",
            "finding",
            "Run one",
            SECTIONS,
            Some(&json!({"case": key})),
        )
        .await
        .unwrap_or_else(|e| panic!("an add with a fit ref: {e:#}"));
        let path = path_of(&answer);
        let before = read(&path);

        let err = box_set(
            &door(&fx).await,
            "runs",
            "Run one",
            None,
            &field_map(json!({"case": "2026-11-09-nope"})),
            None,
            &[],
        )
        .await
        .expect_err("a set with an unfit ref is refused");
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal the agent can read: {err:#}"));
        assert_eq!(refusal.message, NO_ENTRY);
        assert_eq!(read(&path), before, "the set wrote nothing");
    }

    // mutation: leave `understood` out of the copy list of `box_add`, or out of the answer of
    // `box_set`.
    #[tokio::test]
    async fn the_memory_route_says_which_ref_it_read_as_a_bare_key() {
        let fx = derived_fixture().await;
        let a = ref_boxes(&fx).await;
        let a = a["entry"]["key"].as_str().unwrap().to_string();
        let b = add(&fx, "cases", "Case B", "Another case.\n").await;
        let b = b["entry"]["key"].as_str().unwrap().to_string();

        // A bare key holds and the answer says nothing more.
        let answer = box_add(
            &door(&fx).await,
            "runs",
            "finding",
            "Run one",
            SECTIONS,
            Some(&json!({"case": a})),
        )
        .await
        .unwrap_or_else(|e| panic!("an add with a bare key: {e:#}"));
        assert!(answer.get("understood").is_none(), "{answer}");

        let answer = box_add(
            &door(&fx).await,
            "runs",
            "finding",
            "Run two",
            SECTIONS,
            Some(&json!({"case": format!("[[{a}]]")})),
        )
        .await
        .unwrap_or_else(|e| panic!("an add with a wrapped key: {e:#}"));
        assert_eq!(
            answer["understood"],
            json!([format!("case: [[{a}]] read as {a}")]),
            "{answer}"
        );

        let answer = box_set(
            &door(&fx).await,
            "runs",
            "Run one",
            None,
            &field_map(json!({"case": format!("[[{b}]]")})),
            None,
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("a set with a wrapped key: {e:#}"));
        assert_eq!(
            answer["understood"],
            json!([format!("case: [[{b}]] read as {b}")]),
            "{answer}"
        );
    }

    // mutation: let `naming_the_declared` append the statuses of the writing box to every refusal
    // that holds `status "`.
    #[tokio::test]
    async fn a_ref_status_refusal_names_the_target_and_not_the_statuses_of_its_own_box() {
        let fx = derived_fixture().await;
        let case = ref_boxes_with(
            &fx,
            json!({"type": "ref", "to": "cases", "status": ["done"]}),
        )
        .await;
        let key = case["entry"]["key"].as_str().unwrap().to_string();

        let err = box_add(
            &door(&fx).await,
            "runs",
            "finding",
            "Run one",
            SECTIONS,
            Some(&json!({"case": key})),
        )
        .await
        .expect_err("an add whose ref names an entry of another status is refused");
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal the agent can read: {err:#}"));
        assert_eq!(
            refusal.message,
            format!(
                "case: entry \"{key}\" of cases has status \"open\", not done; give an entry of cases whose status is done"
            )
        );

        // A status the box does not declare still gets the list of the ones it does.
        let entry = NewBoxEntry {
            kind: Some("finding"),
            title: "Run two",
            body: SECTIONS,
            status: Some("bogus"),
            fields: None,
            tags: &[],
        };
        let err = file_entry(&door(&fx).await, "runs", &entry)
            .await
            .expect_err("an undeclared status is refused");
        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal the agent can read: {err:#}"));
        assert!(
            refusal
                .message
                .ends_with("(box `runs` declares statuses: done, dropped, open, parked)"),
            "{}",
            refusal.message
        );
    }

    // mutation: run the ref gate on every `ref` field an entry holds, not only on the ones a write
    // sets.
    #[tokio::test]
    async fn a_close_and_a_now_are_not_gated() {
        let fx = derived_fixture().await;
        let case = ref_boxes(&fx).await;
        let key = case["entry"]["key"].as_str().unwrap().to_string();
        let answer = box_add(
            &door(&fx).await,
            "runs",
            "finding",
            "Run one",
            SECTIONS,
            Some(&json!({"case": key})),
        )
        .await
        .unwrap_or_else(|e| panic!("an add with a fit ref: {e:#}"));
        let path = path_of(&answer);
        // The target entry goes: the ref of `Run one` names no entry now.
        std::fs::remove_file(fx.root.join(path_of(&case))).unwrap();

        box_now(&door(&fx).await, "runs", "Run one", "new state\n")
            .await
            .unwrap_or_else(|e| panic!("a now: {e:#}"));
        box_set(
            &door(&fx).await,
            "runs",
            "Run one",
            Some("Run one, v2"),
            &serde_json::Map::new(),
            None,
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("a title edit: {e:#}"));
        box_close_with(
            &door(&fx).await,
            "runs",
            "Run one, v2",
            "done",
            Some("ran"),
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("a close: {e:#}"));

        let text = read(&path);
        assert!(text.contains("new state"), "{text}");
        assert!(text.contains("status: done"), "{text}");
        assert!(
            text.contains(&format!("case: {key}")),
            "the stale ref stays: {text}"
        );
    }

    /// A box `key` like [`make_box`] that also declares the open status `zombie` and the scalar
    /// field `last_observed`.
    async fn make_box_with_zombie(fx: &Fixture, key: &str) {
        fx.doc
            .call(
                json!({
                    "action": "create",
                    "kind": "collection",
                    "rel_path": format!("docs/boxes/{key}/{key}/readme.md"),
                    "title": format!("Box {key}"),
                    "extra": {
                        "lifetime": "ledger",
                        "entry_kinds": ["finding"],
                        "fields": {"last_observed": {"type": "scalar"}},
                        "statuses": {
                            "open": "open", "zombie": "open", "parked": "blocked",
                            "done": "terminal", "dropped": "terminal"
                        },
                        "initial_status": "open"
                    },
                    "body": "A box.\n"
                }),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("making box {key}: {e:#}"));
    }

    /// The log items of an entry file, in order: every frontmatter line that reads as one.
    fn log_items(text: &str) -> Vec<crate::librarian::lifecycle::log::LogItem> {
        let head = text.split("\n---\n").next().unwrap_or(text);
        head.lines()
            .filter_map(|l| {
                let l = l.trim().trim_start_matches("- ");
                crate::librarian::lifecycle::log::LogItem::parse(l.trim_matches(['"', '\'']))
            })
            .collect()
    }

    fn status_of_file(text: &str) -> String {
        let (fm, _) = crate::markdown::frontmatter::parse(text).unwrap();
        fm.unwrap().status.unwrap()
    }

    // mutation: `box_set` ignores the status, or writes it without the log item.
    #[tokio::test]
    async fn box_set_moves_an_open_entry_to_another_open_status_and_logs_it() {
        let fx = fixture().await;
        make_box_with_zombie(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);

        let answer = box_set(
            &door(&fx).await,
            "notes",
            "Cache policy",
            None,
            &serde_json::Map::new(),
            Some("zombie"),
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("box_set: {e:#}"));

        let after = read(&path);
        assert_eq!(status_of_file(&after), "zombie", "{after}");
        let log = log_items(&after);
        assert_eq!(
            log.last().and_then(|i| i.status_after()),
            Some("zombie"),
            "{after}"
        );
        assert_eq!(
            crate::librarian::lifecycle::log::log_disagreement("zombie", &log),
            None,
            "{after}"
        );
        assert!(after.contains("open -> zombie"), "{after}");
        assert_eq!(answer["status"], json!("zombie"), "{answer}");
    }

    // mutation: a terminal status goes through `edit`, or the refusal does not name `close`.
    #[tokio::test]
    async fn edit_status_to_a_terminal_status_is_refused_naming_close() {
        let fx = fixture().await;
        make_box_with_zombie(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        let err = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Cache policy",
                None,
                &serde_json::Map::new(),
                Some("done"),
                &[],
            )
            .await,
        );
        assert!(
            err.contains("done is terminal; use close ") && err.contains("-cache-policy done"),
            "{err}"
        );
        assert_eq!(read(&path), before, "a refused edit writes nothing");
    }

    // mutation: an undeclared status is written, or the refusal lists the terminal words.
    #[tokio::test]
    async fn edit_status_to_an_undeclared_status_lists_the_non_terminal_ones() {
        let fx = fixture().await;
        make_box_with_zombie(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        let err = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Cache policy",
                None,
                &serde_json::Map::new(),
                Some("bogus"),
                &[],
            )
            .await,
        );
        assert!(err.contains("bogus"), "{err}");
        assert!(err.contains("open") && err.contains("zombie"), "{err}");
        assert!(!err.contains("done"), "{err}");
        assert_eq!(read(&path), before, "a refused edit writes nothing");
    }

    // mutation: a closed entry is reopened by `edit`.
    #[tokio::test]
    async fn edit_status_of_a_terminal_entry_is_refused() {
        let fx = fixture().await;
        make_box_with_zombie(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        box_close_with(&door(&fx).await, "notes", "Cache policy", "done", None, &[])
            .await
            .unwrap();
        let before = read(&path);

        let err = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Cache policy",
                None,
                &serde_json::Map::new(),
                Some("open"),
                &[],
            )
            .await,
        );
        assert!(err.contains("done"), "{err}");
        assert_eq!(read(&path), before, "a refused edit writes nothing");
    }

    // mutation: a blocked status is accepted without a `revisit_by`.
    #[tokio::test]
    async fn edit_status_to_a_blocked_status_without_revisit_by_is_refused() {
        let fx = fixture().await;
        make_box_with_zombie(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        let err = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Cache policy",
                None,
                &serde_json::Map::new(),
                Some("parked"),
                &[],
            )
            .await,
        );
        assert!(err.contains("revisit_by"), "{err}");
        assert_eq!(read(&path), before, "a refused edit writes nothing");
    }

    // mutation: the same status is refused, or confirms without a log item or a fresh `status_since`.
    #[tokio::test]
    async fn edit_status_to_the_same_status_confirms_it() {
        let fx = fixture().await;
        make_box_with_zombie(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        // An older `status_since`, so a refresh to today shows.
        let text = read(&path);
        let old_line = text
            .lines()
            .find(|l| l.starts_with("status_since:"))
            .unwrap_or_else(|| panic!("no status_since: {text}"))
            .to_string();
        // The answer names the file by its path below the checkout, as `read` resolves it.
        let root = FIXTURE_ROOT.with(|r| r.borrow().clone());
        std::fs::write(
            root.join(&path),
            text.replace(&old_line, "status_since: 2026-11-01"),
        )
        .unwrap();

        box_set(
            &door(&fx).await,
            "notes",
            "Cache policy",
            None,
            &serde_json::Map::new(),
            Some("open"),
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("box_set: {e:#}"));

        let after = read(&path);
        assert_eq!(status_of_file(&after), "open", "{after}");
        let log = log_items(&after);
        assert_eq!(
            crate::librarian::lifecycle::log::log_disagreement("open", &log),
            None,
            "{after}"
        );
        let last = log.last().unwrap();
        assert!(
            last.render().is_some_and(|l| l.contains("open confirmed")),
            "{after}"
        );
        assert!(
            after.contains(&format!("status_since: {}", last.date)),
            "status_since is the date of the log item: {after}"
        );
        assert!(
            !after.contains("status_since: 2026-11-01"),
            "the older status_since is refreshed: {after}"
        );
    }

    // mutation: the status is written before the fields are checked.
    #[tokio::test]
    async fn edit_status_with_an_invalid_field_writes_nothing() {
        let fx = fixture().await;
        make_box_with_zombie(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        let _ = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Cache policy",
                None,
                &field_map(json!({"nope": 1})),
                Some("zombie"),
                &[],
            )
            .await,
        );
        assert_eq!(read(&path), before, "a refused edit writes nothing");
        assert_eq!(status_of_file(&read(&path)), "open");
    }

    // mutation: the status and the field are two writes, or the status log item is lost.
    #[tokio::test]
    async fn edit_status_and_a_field_in_one_write() {
        let fx = fixture().await;
        make_box_with_zombie(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let items_before = log_items(&read(&path)).len();

        box_set(
            &door(&fx).await,
            "notes",
            "Cache policy",
            None,
            &field_map(json!({"last_observed": "2026-11-11"})),
            Some("zombie"),
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("box_set: {e:#}"));

        let after = read(&path);
        let (fm, _) = crate::markdown::frontmatter::parse(&after).unwrap();
        let fm = fm.unwrap();
        assert_eq!(fm.status.as_deref(), Some("zombie"), "{after}");
        assert_eq!(
            fm.extra.get("last_observed"),
            Some(&json!("2026-11-11")),
            "{after}"
        );
        let items = log_items(&after);
        let status_items = items.iter().filter(|i| i.status_after().is_some()).count();
        assert_eq!(status_items, 2, "created, then one move: {after}");
        assert!(items.len() > items_before, "{after}");
    }

    // mutation: `box_set` skips the box's declarations, or writes before it has refused.
    #[tokio::test]
    async fn box_set_refuses_what_the_box_does_not_declare_and_writes_nothing() {
        let fx = derived_fixture().await;
        make_box_with_severity(&fx, "notes").await;
        let path = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let before = read(&path);

        for (fields, word) in [
            (json!({"bogus": 1}), "bogus"),
            // A valid part beside a bad one: the set is one write, so the valid part is not written.
            (json!({"severity": "high", "bogus": 1}), "bogus"),
            (json!({"severity": "medium"}), "severity"),
            (json!({"status": "done"}), "status"),
            (json!({"entry_kind": "other"}), "entry_kind"),
            (json!({"created": "2020-01-01"}), "created"),
        ] {
            let err = err_text(
                box_set(
                    &door(&fx).await,
                    "notes",
                    "Cache policy",
                    None,
                    &field_map(fields),
                    None,
                    &[],
                )
                .await,
            );
            assert!(err.contains(word), "the refusal names `{word}`: {err}");
            assert_eq!(read(&path), before, "a refused set writes nothing ({word})");
        }

        // A title that is not one line with a slug, and a set that changes nothing.
        let err = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Cache policy",
                Some("a\nb"),
                &Default::default(),
                None,
                &[],
            )
            .await,
        );
        assert!(err.contains("title"), "{err}");
        let err = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Cache policy",
                None,
                &Default::default(),
                None,
                &[],
            )
            .await,
        );
        assert!(err.contains("nothing to change"), "{err}");
        assert_eq!(read(&path), before);
    }

    // mutation: `box_set` lets `revisit_by` through for a status that has none, or never re-dates one.
    #[tokio::test]
    async fn box_set_moves_the_revisit_date_of_a_blocked_entry_and_refuses_one_on_an_open_entry() {
        let fx = derived_fixture().await;
        make_box_with_severity(&fx, "notes").await;
        let blocked = file_entry(
            &door(&fx).await,
            "notes",
            &NewBoxEntry {
                kind: Some("finding"),
                title: "Parked thing",
                body: SECTIONS,
                status: Some("parked"),
                fields: Some(&json!({"revisit_by": "2099-01-01"})),
                tags: &[],
            },
        )
        .await
        .unwrap_or_else(|e| panic!("filing the blocked entry: {e:#}"));
        let blocked_path = blocked["rel_path"]
            .as_str()
            .unwrap_or_else(|| panic!("{blocked}"))
            .to_string();

        box_set(
            &door(&fx).await,
            "notes",
            "Parked thing",
            None,
            &field_map(json!({"revisit_by": "2099-02-01"})),
            None,
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("moving the date: {e:#}"));
        let after = read(&blocked_path);
        assert!(after.contains("2099-02-01"), "{after}");
        assert!(!after.contains("2099-01-01"), "{after}");

        let open_path = path_of(&add(&fx, "notes", "Open thing", SECTIONS).await);
        let before = read(&open_path);
        let err = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Open thing",
                None,
                &field_map(json!({"revisit_by": "2099-02-01"})),
                None,
                &[],
            )
            .await,
        );
        assert!(err.contains("revisit_by"), "{err}");
        assert_eq!(read(&open_path), before, "a refused set writes nothing");
    }

    // mutation: `box_set` lets a title through that another live entry has, or writes the valid title
    // beside a bad field.
    #[tokio::test]
    async fn box_set_refuses_a_title_that_another_live_entry_has_and_a_valid_part_beside_a_bad_one()
    {
        let fx = derived_fixture().await;
        make_box_with_severity(&fx, "notes").await;
        let a = path_of(&add(&fx, "notes", "Cache policy", SECTIONS).await);
        let b = path_of(&add(&fx, "notes", "Retry budget", SECTIONS).await);
        let (before_a, before_b) = (read(&a), read(&b));

        // The title of the other live entry, in another spelling of the same words.
        let err = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Cache policy",
                Some("retry  BUDGET"),
                &Default::default(),
                None,
                &[],
            )
            .await,
        );
        assert!(
            err.contains(&b) && err.contains("already has the title"),
            "the refusal names the entry that has the title: {err}"
        );
        // A valid title next to an undeclared field: nothing of the set is written.
        let err = err_text(
            box_set(
                &door(&fx).await,
                "notes",
                "Cache policy",
                Some("Cache policy v2"),
                &field_map(json!({"bogus": 1})),
                None,
                &[],
            )
            .await,
        );
        assert!(err.contains("bogus"), "{err}");
        assert_eq!(
            (read(&a), read(&b)),
            (before_a, before_b),
            "nothing was written"
        );
    }

    #[tokio::test]
    async fn box_list_lists_the_live_entries_of_that_box_only() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        add(&fx, "notes", "Beta two", "beta\n").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;

        let answer = box_list(&door(&fx).await, "notes").await.unwrap();

        assert_eq!(titles(&answer), ["Alpha one", "Beta two"], "{answer}");
        assert_eq!(answer["dir"], json!(box_dir(&fx, "notes")), "{answer}");
        assert_eq!(answer["entries"][0]["status"], json!("open"), "{answer}");
    }
    /// A box written to disk by hand, as a box committed on a branch or created before the catalog
    /// was indexed: its readme has no catalog row. Two entry kinds, one declared field, three
    /// status words.
    fn write_box_on_disk(fx: &Fixture, key: &str) {
        let dir = fx.root.join(format!("docs/boxes/{key}/{key}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("readme.md"),
            "---\nkind: collection\ntitle: Box on disk\nlifetime: ledger\nentry_kinds: [finding, question]\n\
             fields:\n  severity: {type: enum, values: [low, high]}\n\
             statuses: {open: open, parked: blocked, done: terminal}\ninitial_status: open\n---\n\
             A box.\n",
        )
        .unwrap();
    }

    #[tokio::test]
    async fn open_box_reads_the_readme_on_disk() {
        let fx = fixture().await;
        write_box_on_disk(&fx, "probe");
        // The precondition the test names: the catalog does not know the key.
        let lookup = fx
            .doc
            .call(json!({ "action": "get", "id": "probe" }), &fx.ctx)
            .await;
        assert!(
            lookup.is_err(),
            "the catalog must have no row for the key: {lookup:?}"
        );

        let bx = open_box(&door(&fx).await, "probe", Opening::Write)
            .await
            .unwrap_or_else(|e| panic!("open_box of a box on disk: {e:#}"));

        assert_eq!(bx.key, "probe");
        assert_eq!(bx.dir, box_dir(&fx, "probe"));
        assert_eq!(bx.entry_kinds, ["finding", "question"]);
        assert_eq!(bx.fields, ["severity"]);
        let statuses: Vec<(&str, &str)> = bx
            .statuses
            .iter()
            .map(|(w, c)| (w.as_str(), c.as_str()))
            .collect();
        assert_eq!(
            statuses,
            [
                ("done", "terminal"),
                ("open", "open"),
                ("parked", "blocked")
            ]
        );
    }

    #[tokio::test]
    async fn open_box_of_a_key_that_is_no_box_names_the_kinds_it_found() {
        let fx = fixture().await;
        fx.doc
            .call(
                json!({
                    "action": "create", "kind": "spec", "rel_path": "docs/specs/plain.md",
                    "title": "Plain", "body": "Not a box.\n"
                }),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("making a spec: {e:#}"));

        let err = match open_box(&door(&fx).await, "plain", Opening::Write).await {
            Ok(bx) => panic!("a spec opened as box {}", bx.dir),
            Err(e) => e,
        };

        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal, not a failure: {err:#}"));
        assert_eq!(
            refusal.message,
            "`plain` names a document of kind `spec`, not a box"
        );
        assert!(
            refusal
                .hint()
                .is_some_and(|h| h.contains("such as `residuals`")),
            "the hint names a box key: {refusal:?}"
        );
    }

    #[tokio::test]
    async fn open_box_of_a_key_nothing_has_names_the_folders_it_searched() {
        let fx = fixture().await;

        let err = match open_box(&door(&fx).await, "nothing", Opening::Write).await {
            Ok(bx) => panic!("an unknown key opened as box {}", bx.dir),
            Err(e) => e,
        };

        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal, not a failure: {err:#}"));
        assert!(
            refusal.message.contains("\"nothing\"")
                && refusal.message.contains("docs/boxes/<box>/"),
            "the refusal names the key and the folders searched: {err:#}"
        );
        assert!(
            refusal
                .hint()
                .is_some_and(|h| h.contains("such as `residuals`")),
            "the hint names a box key: {refusal:?}"
        );
    }

    /// An entry file of kind `finding` written into the box folder by hand. Returns its absolute
    /// path, spelled as the box functions spell it.
    fn write_entry_on_disk(fx: &Fixture, key: &str, stem: &str, title: &str) -> String {
        let path = format!("{}/{stem}.md", box_dir(fx, key));
        std::fs::write(
            &path,
            format!(
                "---\nentry_kind: finding\ntitle: {title}\nstatus: open\n\
                 status_since: 2026-11-20\ncreated: 2026-11-20\n---\n## Now\n\nby hand\n"
            ),
        )
        .unwrap();
        path
    }

    #[tokio::test]
    async fn find_entry_finds_an_entry_file_written_by_hand() {
        let fx = fixture().await;
        write_box_on_disk(&fx, "probe");
        let path = write_entry_on_disk(&fx, "probe", "2026-11-20-by-hand", "Written by hand");
        let door = door(&fx).await;
        let bx = open_box(&door, "probe", Opening::Write).await.unwrap();

        let entry = find_entry(&bx, "written BY hand")
            .unwrap_or_else(|e| panic!("find_entry of an entry file on disk: {e:#}"));

        assert_eq!(entry.path, path);
        assert_eq!(entry.title, "Written by hand");
        assert_eq!(entry.status, "open");
        assert_eq!(
            entry.id, "2026-11-20-by-hand",
            "the entry is named by its key, the file's stem (K1)"
        );
    }

    #[test]
    fn find_entry_accepts_the_key_a_list_prints_for_the_title() {
        let entries = [
            ("/b/2026-11-21-foo-bar.md", "Foo bar title", true),
            ("/b/2026-11-22-other.md", "Unrelated words", true),
        ];
        // The key `box list` prints (the file stem) names the entry.
        assert_eq!(
            title_lands_on(&entries, "2026-11-21-foo-bar").unwrap(),
            "/b/2026-11-21-foo-bar.md"
        );
        assert_eq!(
            title_lands_on(&entries, "2026-11-21-foo-bar.md").unwrap(),
            "/b/2026-11-21-foo-bar.md"
        );
        // A title still wins, and a key that names nothing is still refused.
        assert_eq!(
            title_lands_on(&entries, "unrelated WORDS").unwrap(),
            "/b/2026-11-22-other.md"
        );
        assert!(title_lands_on(&entries, "2026-11-21-nothing").is_err());
        // A live entry wins over a terminal one for the same key.
        let two = [
            ("/b/a/2026-11-21-x.md", "One", false),
            ("/b/b/2026-11-21-x.md", "Two", true),
        ];
        assert_eq!(
            title_lands_on(&two, "2026-11-21-x").unwrap(),
            "/b/b/2026-11-21-x.md"
        );
    }

    #[tokio::test]
    async fn box_list_lists_an_entry_file_written_by_hand() {
        let fx = fixture().await;
        write_box_on_disk(&fx, "probe");
        let path = write_entry_on_disk(&fx, "probe", "2026-11-20-by-hand", "Written by hand");

        let answer = box_list(&door(&fx).await, "probe").await.unwrap();

        assert_eq!(answer["count"], json!(1), "{answer}");
        assert_eq!(answer["entries"][0]["path"], json!(path), "{answer}");
        assert_eq!(answer["entries"][0]["title"], json!("Written by hand"));
    }

    #[tokio::test]
    async fn box_add_refuses_the_title_of_an_entry_file_written_by_hand() {
        let fx = fixture().await;
        write_box_on_disk(&fx, "probe");
        let path = write_entry_on_disk(&fx, "probe", "2026-11-20-by-hand", "Written by hand");
        let before = files_in(&fx, "probe");

        let err = err_text(
            box_add(
                &door(&fx).await,
                "probe",
                "finding",
                "Written by hand!",
                "again\n",
                None,
            )
            .await,
        );

        assert!(
            err.contains("already has a live entry") && err.contains(&path),
            "the refusal names the entry file: {err}"
        );
        assert_eq!(files_in(&fx, "probe"), before, "no second file was written");
    }

    #[tokio::test]
    async fn a_closed_entry_is_not_listed_and_close_still_finds_it() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Open one", "a\n").await;
        add(&fx, "notes", "Closed one", "b\n").await;
        let closed_path = path_of(&add(&fx, "notes", "Closed two", "c\n").await);
        box_close(&door(&fx).await, "notes", "Closed one", "done", "shipped")
            .await
            .unwrap();
        box_close(
            &door(&fx).await,
            "notes",
            "Closed two",
            "dropped",
            "shelved",
        )
        .await
        .unwrap();
        let closed = read(&closed_path);

        let answer = box_list(&door(&fx).await, "notes").await.unwrap();

        assert_eq!(
            titles(&answer),
            ["Open one"],
            "a terminal entry is not live, as `codescout box <key> list` has it: {answer}"
        );
        // `close` still finds a closed entry (no live entry has its title), so it can refuse it
        // naming its status, instead of saying that the box has no such entry.
        let err =
            err_text(box_close(&door(&fx).await, "notes", "Closed two", "done", "no longer").await);
        assert!(
            err.contains("closed already") && err.contains("its status is `dropped`"),
            "{err}"
        );
        assert!(
            !err.contains("no live entry"),
            "the closed entry is found, not missed: {err}"
        );
        assert_eq!(read(&closed_path), closed, "a refused close writes nothing");
    }

    #[tokio::test]
    async fn a_live_entry_wins_over_a_closed_one_of_its_title() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let closed = path_of(&add(&fx, "notes", "Cache policy", "old\n").await);
        box_close(&door(&fx).await, "notes", "Cache policy", "done", "shipped")
            .await
            .unwrap();
        // A second entry of the title, live: filed under another title and retitled through `doc`,
        // because its key would be the closed entry's.
        let second = add(&fx, "notes", "Cache policy again", "new\n").await;
        fx.doc
            .call(
                json!({"action": "update", "id": second["entry"]["id"], "patch": {"title": "Cache policy"}}),
                &fx.ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("retitling: {e:#}"));
        let live = path_of(&second);
        let closed_text = read(&closed);

        box_now(&door(&fx).await, "notes", "Cache policy", "fresh state")
            .await
            .unwrap_or_else(|e| panic!("now with a live and a closed entry of one title: {e:#}"));

        assert!(
            read(&live).contains("## Now\n\nfresh state"),
            "{}",
            read(&live)
        );
        assert_eq!(read(&closed), closed_text, "the closed entry is untouched");
    }

    /// An entry file of the box `key` whose bytes are not UTF-8, so no loader can read it.
    fn write_unreadable_entry(fx: &Fixture, key: &str) -> String {
        let rel = format!("docs/boxes/{key}/{key}/2026-11-20-unreadable.md");
        std::fs::write(fx.root.join(&rel), [0xff, 0xfe, 0x00]).unwrap();
        rel
    }

    #[tokio::test]
    async fn the_read_verbs_read_a_box_with_an_unreadable_entry_file_and_name_it() {
        let fx = fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        embed_all(&fx).await;
        let bad = write_unreadable_entry(&fx, "notes");

        let listed = box_list(&door(&fx).await, "notes")
            .await
            .unwrap_or_else(|e| panic!("list of a box with an unreadable file: {e:#}"));
        assert_eq!(titles(&listed), ["Alpha one"], "{listed}");
        assert_eq!(
            listed["unread"][0]["path"],
            json!(bad),
            "the listing names it: {listed}"
        );
        assert!(listed["unread"][0]["reason"]
            .as_str()
            .is_some_and(|r| !r.is_empty()));

        let found = box_query(&door(&fx).await, "notes", "alpha", 5)
            .await
            .unwrap_or_else(|e| panic!("query of a box with an unreadable file: {e:#}"));
        assert_eq!(titles(&found), ["Alpha one"], "{found}");

        // A write must see every title, so it still refuses the box.
        let err = err_text(box_now(&door(&fx).await, "notes", "Alpha one", "x").await);
        assert!(
            err.contains(&bad),
            "the write names the file it cannot read: {err}"
        );
    }

    #[tokio::test]
    async fn box_list_counts_the_closed_and_archived_entries_it_leaves_out_in_every_answer() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Open one", "a\n").await;
        add(&fx, "notes", "Closed one", "b\n").await;
        add(&fx, "notes", "Closed two", "c\n").await;

        // Nothing is left out yet: the key is there, with zeros.
        let answer = box_list(&door(&fx).await, "notes").await.unwrap();
        assert_eq!(
            answer["not_listed"],
            json!({ "terminal": 0, "archived": 0 }),
            "{answer}"
        );

        for title in ["Closed one", "Closed two"] {
            box_close(&door(&fx).await, "notes", title, "done", "shipped")
                .await
                .unwrap();
        }
        let dir = fx.root.join("docs/boxes/notes/notes");
        std::fs::write(
            dir.join("2026-10-01-old.md"),
            "---\nentry_kind: finding\ntitle: Old\nstatus: done\nstatus_since: 2026-10-01\n\
             created: 2026-10-01\nclosed: 2026-10-01\narchived: 2026-10-02\n---\nold\n",
        )
        .unwrap();

        let answer = box_list(&door(&fx).await, "notes").await.unwrap();

        assert_eq!(titles(&answer), ["Open one"], "{answer}");
        assert_eq!(
            answer["not_listed"],
            json!({ "terminal": 2, "archived": 1 }),
            "a non-empty answer counts what it leaves out: {answer}"
        );
        assert!(answer.get("note").is_none(), "{answer}");
    }

    #[tokio::test]
    async fn an_empty_listing_names_the_closed_archived_and_unparsed_entries_it_hides() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Closed one", "a\n").await;
        box_close(&door(&fx).await, "notes", "Closed one", "done", "shipped")
            .await
            .unwrap();
        let dir = fx.root.join("docs/boxes/notes/notes");
        std::fs::write(
            dir.join("2026-10-01-old.md"),
            "---\nentry_kind: finding\ntitle: Old\nstatus: done\nstatus_since: 2026-10-01\n\
             created: 2026-10-01\nclosed: 2026-10-01\narchived: 2026-10-02\n---\nold\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("2026-11-20-broken.md"),
            "---\ntitle: Broken\n---\nno kind\n",
        )
        .unwrap();

        let answer = box_list(&door(&fx).await, "notes").await.unwrap();

        assert_eq!(answer["count"], json!(0), "{answer}");
        assert_eq!(
            answer["not_listed"],
            json!({ "terminal": 1, "archived": 1 }),
            "{answer}"
        );
        let note = answer["note"].as_str().unwrap();
        assert!(
            note.contains("1 terminal") && note.contains("1 archived"),
            "the note counts the closed and the archived entries it hides: {note}"
        );
        assert!(
            note.contains("1 file does not parse"),
            "the note counts the entry file that does not parse: {note}"
        );
        assert_eq!(
            answer["unparsed"],
            json!(["docs/boxes/notes/notes/2026-11-20-broken.md"]),
            "{answer}"
        );
    }

    #[tokio::test]
    async fn a_query_by_meaning_returns_a_closed_entry_with_its_status_and_claims_no_liveness() {
        let fx = mixed_derived_fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "quiet").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        box_close(&door(&fx).await, "notes", "Alpha one", "done", "shipped")
            .await
            .unwrap();
        embed_all(&fx).await;

        let answer = box_query(&door(&fx).await, "notes", "alpha", 5)
            .await
            .unwrap();
        assert_eq!(titles(&answer), ["Alpha one"], "{answer}");
        assert_eq!(answer["entries"][0]["status"], json!("done"), "{answer}");

        let empty = box_query(&door(&fx).await, "quiet", "alpha", 5)
            .await
            .unwrap();
        let note = empty["note"].as_str().unwrap();
        assert!(
            !note.contains("live"),
            "a query returns closed entries too, so its zero does not say `live`: {note}"
        );
        assert!(
            note.contains("archived"),
            "the zero names what it does not search: {note}"
        );
    }

    #[tokio::test]
    async fn add_of_a_title_a_closed_entry_of_today_holds_names_that_entry() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let closed = path_of(&add(&fx, "notes", "Cache policy", "old\n").await);
        box_close(&door(&fx).await, "notes", "Cache policy", "done", "shipped")
            .await
            .unwrap();

        let err = box_add(
            &door(&fx).await,
            "notes",
            "finding",
            "Cache policy",
            "new\n",
            None,
        )
        .await
        .unwrap_err();

        let refusal = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal, not a failure: {err:#}"));
        assert!(
            refusal.message.contains(&closed) && refusal.message.contains("closed"),
            "the refusal names the closed entry that holds the key: {refusal:?}"
        );
        let hint = refusal.hint().unwrap_or_default();
        assert!(
            hint.contains("another title") && hint.contains("reopen"),
            "the hint says to change the title or reopen the entry: {refusal:?}"
        );
    }

    /// A box write on an entry file written by hand (no `doc(create)` made it) runs on the derived
    /// arm: the refreshed index lays the working-tree file over the commit, and the change is
    /// written to the file.
    #[tokio::test]
    async fn a_write_on_an_entry_file_written_by_hand_writes_it() {
        let fx = fixture().await;
        write_box_on_disk(&fx, "probe");
        let path = write_entry_on_disk(&fx, "probe", "2026-11-20-by-hand", "Written by hand");
        let before = read(&path);

        let answer = box_now(&door(&fx).await, "probe", "Written by hand", "x")
            .await
            .unwrap_or_else(|e| panic!("a write on an entry file written by hand: {e:#}"));

        assert_eq!(answer["box"], json!("probe"), "{answer}");
        let after = read(&path);
        assert_ne!(after, before, "the file was written");
        assert!(
            after.contains("## Now\n\nx") && !after.contains("\nby hand"),
            "the `## Now` section reads `x`: {after}"
        );
    }

    /// `doc` as the derived path answers once a key can address every document (E4c-2): the same
    /// tool, with `id` and `abs_path` taken out of every object it returns (the head of a `get`,
    /// the result of a `create`, each item of a `find`). The box function under test then has only
    /// `key` and `rel_path` to go by in what `doc` answers.
    struct WithoutIds(Arc<dyn Tool>);

    impl WithoutIds {
        fn strip(value: &mut Value) {
            if let Some(obj) = value.as_object_mut() {
                obj.remove("id");
                obj.remove("abs_path");
            }
        }
    }

    #[async_trait::async_trait]
    impl Tool for WithoutIds {
        fn name(&self) -> &str {
            self.0.name()
        }
        fn description(&self) -> &str {
            self.0.description()
        }
        fn input_schema(&self) -> Value {
            self.0.input_schema()
        }
        async fn call(&self, input: Value, ctx: &ToolContext) -> Result<Value> {
            let mut answer = self.0.call(input, ctx).await?;
            Self::strip(&mut answer);
            if let Some(items) = answer["items"].as_array_mut() {
                items.iter_mut().for_each(Self::strip);
            }
            Ok(answer)
        }
    }

    /// The memory route's door over `doc`, a wrapper of the fixture's `doc` tool.
    async fn door_over(fx: &Fixture, doc: Arc<dyn Tool>) -> crate::tools::memory::AdapterDoor<'_> {
        crate::tools::memory::AdapterDoor::new(doc, &fx.ctx)
            .await
            .unwrap_or_else(|e| panic!("the memory route's door: {e:#}"))
    }

    /// The door whose `doc` answers with no `id` and no `abs_path`.
    async fn keyed_only(fx: &Fixture) -> crate::tools::memory::AdapterDoor<'_> {
        door_over(fx, Arc::new(WithoutIds(fx.doc.clone()))).await
    }

    /// The path an answer names, read as a path under the checkout: on the derived path with no
    /// `abs_path` the answer's `path` is the repository-relative one.
    fn on_disk(fx: &Fixture, path: &str) -> PathBuf {
        fx.root.join(path)
    }

    /// The precondition of the derived-path tests: the fixture is an opted-in checkout, so `doc`
    /// reads its derived index: the head of a `get` (after `make_box`) names the readme of the
    /// collection `notes/notes` (key `notes-notes`) by `rel_path` and carries no `abs_path`
    /// (E4c1-R4).
    async fn assert_opted_in(fx: &Fixture) {
        let ignore = std::fs::read_to_string(fx.root.join(".gitignore")).unwrap_or_default();
        assert!(
            ignore
                .lines()
                .any(|l| l.trim() == "/.codescout/derived.db*"),
            "precondition: the checkout opts in to the derived read: {ignore:?}"
        );
        let readme = fx
            .doc
            .call(json!({"action": "get", "id": "notes-notes"}), &fx.ctx)
            .await
            .unwrap();
        assert!(
            readme.get("abs_path").is_none() && readme["rel_path"].is_string(),
            "precondition: `doc` reads the derived index: {readme}"
        );
    }

    /// E4c-2: on an opted-in checkout, a `create` that names the new entry by `key` and `rel_path`
    /// only. The answer's `entry.id` is the key (what `memory` hands to the next `doc` call), its
    /// `path` the repository-relative one, and the file is there.
    #[tokio::test]
    async fn box_add_on_the_derived_path_names_the_entry_by_key() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        assert_opted_in(&fx).await;
        let door = keyed_only(&fx).await;

        let answer = box_add(&door, "notes", "finding", "Cache policy", SECTIONS, None)
            .await
            .unwrap_or_else(|e| panic!("adding to a box with a doc that names no id: {e:#}"));

        let key = answer["entry"]["key"]
            .as_str()
            .unwrap_or_else(|| panic!("the entry has a key: {answer}"));
        assert_eq!(
            answer["entry"]["id"],
            json!(key),
            "with no `id` in the create result the entry is named by its key: {answer}"
        );
        let path = path_of(&answer);
        assert!(
            path.starts_with("docs/boxes/notes/notes/") && !path.starts_with('/'),
            "the path is the repository-relative one: {answer}"
        );
        assert!(
            on_disk(&fx, &path).is_file(),
            "the entry file is at {path}: {answer}"
        );
        assert!(
            answer["hint"].as_str().unwrap().contains(&path),
            "the hint names the file: {answer}"
        );
    }

    /// E4c-2: on an opted-in checkout, `edit`, `list` and `close` reach an entry whose `create`
    /// answer named it by key only. The entry is found in the folder, read and written back
    /// through `doc`, and the listing and the edit name it by the same id.
    #[tokio::test]
    async fn box_writes_on_the_derived_path_reach_an_entry_added_by_key() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        assert_opted_in(&fx).await;
        let door = keyed_only(&fx).await;
        let added = box_add(&door, "notes", "finding", "Cache policy", SECTIONS, None)
            .await
            .unwrap();
        let path = on_disk(&fx, &path_of(&added));
        let before = read(path.to_str().unwrap());

        let answer = box_edit(&door, "notes", "cache policy", "keep me", "kept")
            .await
            .unwrap_or_else(|e| panic!("editing an entry added by key: {e:#}"));

        assert_eq!(
            read(path.to_str().unwrap()),
            before.replace("keep me", "kept"),
            "only the named text changed: {answer}"
        );
        let listed = box_list(&door, "notes").await.unwrap();
        assert_eq!(titles(&listed), ["Cache policy"], "{listed}");
        assert_eq!(
            listed["entries"][0]["id"], answer["entry"]["id"],
            "{listed}"
        );

        box_close(&door, "notes", "cache policy", "done", "fixed")
            .await
            .unwrap_or_else(|e| panic!("closing an entry added by key: {e:#}"));
        assert!(
            read(path.to_str().unwrap()).contains("status: done"),
            "the entry is closed"
        );
    }

    /// A door whose `doc(find)` answers as the derived semantic page does (E5a-R6): each item
    /// names its file by `rel_path` (git-root relative) and its document by `key`, with no `id`
    /// and no `abs_path`. It records the `find` input it was given.
    struct DerivedFindDoor<'a> {
        inner: crate::tools::memory::AdapterDoor<'a>,
        items: Vec<Value>,
        asked: std::sync::Mutex<Vec<Value>>,
    }

    #[async_trait::async_trait]
    impl DocDoor for DerivedFindDoor<'_> {
        async fn call(&self, input: Value) -> Result<Value> {
            if input["action"] == json!("find") {
                self.asked.lock().unwrap().push(input);
                return Ok(json!({ "items": self.items }));
            }
            self.inner.call(input).await
        }
        fn root(&self) -> &Path {
            self.inner.root()
        }
    }

    /// I7 and E5a-R6: on an opted-in checkout a semantic `find` reads the derived index, which
    /// compares a `rel_path` filter with the repository-relative path, so the box folder is passed
    /// repository-relative (an absolute one matched no row there, and the box looked empty). Its
    /// items carry `rel_path` and `key` and no `id` or `abs_path`: the entries of the box are still
    /// found, named by key, with their absolute path; the readme, a nested file and an entry of
    /// another box are not entries.
    // mutation: pass `bx.dir` (absolute) as the filter; read only `abs_path` from an item; take the
    // item's `rel_path` as the entry's path without the git root.
    #[tokio::test]
    async fn a_box_query_reads_derived_items_named_by_rel_path_and_key() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        let a = add(&fx, "notes", "Alpha one", "alpha\n").await;
        let b = add(&fx, "notes", "Beta two", "beta\n").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;
        let rel = |answer: &Value| {
            path_of(answer)
                .trim_start_matches(&format!("{}/", fx.root.display()))
                .to_owned()
        };
        let key_of = |rel_path: &str| {
            rel_path
                .rsplit('/')
                .next()
                .unwrap()
                .trim_end_matches(".md")
                .to_owned()
        };
        let item = |rel_path: String, title: &str| json!({"rel_path": rel_path, "key": key_of(&rel_path), "title": title, "status": "open"});
        let items = vec![
            item(rel(&a), "Alpha one"),
            item(rel(&a), "Alpha one"),
            item("docs/boxes/notes/notes/readme.md".into(), "Box notes"),
            item("docs/boxes/notes/notes/sub/page.md".into(), "Nested"),
            item("docs/boxes/other/other/x.md".into(), "Alpha elsewhere"),
            item(rel(&b), "Beta two"),
        ];
        let door = DerivedFindDoor {
            inner: door(&fx).await,
            items,
            asked: std::sync::Mutex::new(Vec::new()),
        };

        let answer = box_query(&door, "notes", "alpha", 10).await.unwrap();

        assert_eq!(titles(&answer), ["Alpha one", "Beta two"], "{answer}");
        assert_eq!(answer["count"], json!(2), "each entry once: {answer}");
        let asked = door.asked.lock().unwrap().clone();
        assert_eq!(
            asked[0]["filter"]["rel_path"]["contains"],
            json!("docs/boxes/notes/notes/"),
            "the folder is passed repository-relative: {asked:?}"
        );
        let first = &answer["entries"][0];
        assert_eq!(first["id"], json!(key_of(&rel(&a))), "{answer}");
        assert_eq!(
            first["path"],
            json!(format!("{}/{}", fx.root.display(), rel(&a))),
            "the entry's path is absolute: {answer}"
        );
    }

    /// `add` on the derived path finds the live entry of the same title (the duplicate check reads
    /// the box folder), so a derived box refuses a second entry of one title.
    #[tokio::test]
    async fn box_add_on_the_derived_path_refuses_a_live_entry_with_the_same_title() {
        let fx = derived_fixture().await;
        make_box(&fx, "notes").await;
        let first = add(&fx, "notes", "Cache policy", "first\n").await;

        let err = err_text(
            box_add(
                &keyed_only(&fx).await,
                "notes",
                "finding",
                "cache policy!",
                "second\n",
                None,
            )
            .await,
        );

        let first_rel = path_of(&first)
            .trim_start_matches(&format!("{}/", fx.root.display()))
            .to_owned();
        assert!(err.contains(&first_rel), "{err}");
        assert_eq!(
            files_in(&fx, "notes").len(),
            2,
            "no second entry was written"
        );
    }

    /// `doc` as the derived path answers, whose `get` head carries no `abs_path` (E4c2-R3): the same
    /// tool, with `abs_path` taken out of the result of a `get` only.
    struct GetWithoutAbsPath(Arc<dyn Tool>);

    #[async_trait::async_trait]
    impl Tool for GetWithoutAbsPath {
        fn name(&self) -> &str {
            self.0.name()
        }
        fn description(&self) -> &str {
            self.0.description()
        }
        fn input_schema(&self) -> Value {
            self.0.input_schema()
        }
        async fn call(&self, input: Value, ctx: &ToolContext) -> Result<Value> {
            let is_get = input["action"] == json!("get");
            let mut answer = self.0.call(input, ctx).await?;
            if is_get {
                if let Some(obj) = answer.as_object_mut() {
                    obj.remove("abs_path");
                }
            }
            Ok(answer)
        }
    }

    /// E4c-2: a box query on an opted-in checkout reads the derived semantic page (items with
    /// `rel_path`, no `abs_path`) while the readme's `get` head carries `rel_path` and no
    /// `abs_path` (E4c2-R3): the repository-relative folder filter matches the entries' paths and
    /// the entries are found. The checkout is in a mixed umbrella (E6b Task 12). With no
    /// derived vector store the query is refused
    /// ([`box_query_on_a_checkout_with_no_derived_vector_store_is_refused_for_the_backend`]).
    #[tokio::test]
    async fn box_query_on_the_derived_path_finds_its_entries() {
        let fx = mixed_derived_fixture().await;
        make_box(&fx, "notes").await;
        make_box(&fx, "other").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;
        add(&fx, "notes", "Beta two", "beta\n").await;
        add(&fx, "other", "Alpha elsewhere", "alpha\n").await;
        embed_all(&fx).await;
        let doc: Arc<dyn Tool> = Arc::new(GetWithoutAbsPath(fx.doc.clone()));
        let readme = doc
            .call(json!({"action": "get", "id": "notes-notes"}), &fx.ctx)
            .await
            .unwrap();
        assert!(
            readme.get("abs_path").is_none() && readme["rel_path"].is_string(),
            "precondition: the readme is named by rel_path only: {readme}"
        );
        let semantic = doc
            .call(json!({"action": "find", "semantic": "alpha"}), &fx.ctx)
            .await
            .unwrap();
        assert!(
            semantic["items"][0]["rel_path"].is_string()
                && semantic["items"][0].get("abs_path").is_none(),
            "precondition: a semantic item has rel_path and no abs_path: {semantic}"
        );

        let answer = box_query(&door_over(&fx, doc).await, "notes", "alpha", 10)
            .await
            .unwrap();

        assert_eq!(titles(&answer), ["Alpha one", "Beta two"], "{answer}");
        assert!(
            answer["entries"][0]["path"]
                .as_str()
                .is_some_and(|p| p.starts_with(&format!("{}/", box_dir(&fx, "notes")))),
            "the entry's shown path is the item's abs_path: {answer}"
        );
    }

    /// A box query on a checkout whose context has no derived vector store is refused for the
    /// missing backend, naming the offline one: the semantic page is ranked from that store, and an
    /// empty answer would read as a box with nothing in it.
    #[tokio::test]
    async fn box_query_on_a_checkout_with_no_derived_vector_store_is_refused_for_the_backend() {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[]);
        let fx = assemble(tmp, root, false, vec![]).await;
        make_box(&fx, "notes").await;
        add(&fx, "notes", "Alpha one", "alpha\n").await;

        let err = err_text(box_query(&door(&fx).await, "notes", "alpha", 10).await);

        assert!(
            err.contains("artifact semantic search backend unavailable"),
            "{err}"
        );
    }

    #[test]
    fn anchors_overlap_normalizes_symbol_granularity_scopes() {
        assert!(anchors_overlap(
            "src/lib.rs#init",
            "src/lib.rs#init@signature"
        ));
        assert!(anchors_overlap(
            "src/lib.rs#init@contract",
            "src/lib.rs#init@proof"
        ));
        assert!(anchors_overlap("src/lib.rs", "src/lib.rs#init@signature"));
        assert!(!anchors_overlap(
            "src/lib.rs#init@signature",
            "src/lib.rs#other@signature"
        ));
        assert!(anchors_overlap(
            "docs/spec.md#@seg-a",
            "docs/spec.md#@seg-a"
        ));
        assert!(!anchors_overlap(
            "docs/spec.md#@seg-a",
            "docs/spec.md#seg-a"
        ));
    }

    #[test]
    fn split_by_sections_preserves_relations_heading_for_parent_index_entry() {
        let body = "Intro.\n\n## Alpha\n\npart a\n\n## Beta\n\npart b\n\n## Relations\n\n**Depends on:** [[dep-1]]\n";
        let SplitSections {
            intro,
            sections,
            relations_tail: rel_tail,
            provenance_tail: prov_tail,
        } = split_by_sections(body).expect("2 real sections");
        assert!(prov_tail.is_none(), "{prov_tail:?}");
        assert_eq!(intro, "Intro.\n");
        let titles: Vec<&str> = sections.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            titles,
            ["Alpha", "Beta"],
            "Relations must not become a child entry"
        );
        assert_eq!(
            rel_tail.as_deref(),
            Some("## Relations\n\n**Depends on:** [[dep-1]]\n")
        );

        // Only 1 real section + `## Relations` cannot split into `< 2` child entries.
        let one_sec = "Intro.\n\n## Only\n\npart\n\n## Relations\n\n**Depends on:** [[dep-1]]\n";
        assert!(split_by_sections(one_sec).is_none());
    }

    #[test]
    fn split_by_sections_extracts_trailing_promoted_from_for_parent_index_entry() {
        // Plain 2-section body with trailing `**Promoted from:**`.
        let prov = "**Promoted from:** scratch box of session s-1, entry 2026-12-27-k";
        let body = format!("Intro.\n\n## Alpha\n\npart a\n\n## Beta\n\npart b\n\n{prov}\n");
        let split = split_by_sections(&body).expect("2 sections");
        assert_eq!(split.sections[0], ("Alpha".into(), "part a\n".into()));
        assert_eq!(split.sections[1], ("Beta".into(), "part b\n".into()));
        assert!(split.relations_tail.is_none());
        assert_eq!(
            split.provenance_tail.as_deref(),
            Some(&*format!("{prov}\n"))
        );

        // `## Relations` spliced after `**Promoted from:**` (as with `--distinct-from`).
        let with_rel_after = format!(
            "Intro.\n\n## Alpha\n\npart a\n\n## Beta\n\npart b\n\n{prov}\n\n## Relations\n\n**Distinct from:** [[other]]\n"
        );
        let split = split_by_sections(&with_rel_after).expect("2 sections");
        assert_eq!(split.sections[1], ("Beta".into(), "part b\n".into()));
        assert_eq!(
            split.relations_tail.as_deref(),
            Some("## Relations\n\n**Distinct from:** [[other]]\n")
        );
        assert_eq!(
            split.provenance_tail.as_deref(),
            Some(&*format!("{prov}\n"))
        );

        // `## Relations` already at the end with `**Promoted from:**` appended after it: stays in
        // `relations_tail` (which also lands on the parent index entry) and leaves children clean.
        let with_rel_before = format!(
            "Intro.\n\n## Alpha\n\npart a\n\n## Beta\n\npart b\n\n## Relations\n\n**Depends on:** [[dep-1]]\n\n{prov}\n"
        );
        let split = split_by_sections(&with_rel_before).expect("2 sections");
        assert_eq!(split.sections[1], ("Beta".into(), "part b\n".into()));
        assert!(split.relations_tail.as_deref().unwrap().contains(prov));
        assert!(split.provenance_tail.is_none());

        // `**Promoted from:**` inside a balanced fenced code block at the end of a section is NOT
        // stripped.
        let fenced =
            "Intro.\n\n## Alpha\n\npart a\n\n## Beta\n\n```md\n**Promoted from:** example\n```\n";
        let split = split_by_sections(fenced).expect("2 sections");
        assert!(split.provenance_tail.is_none());
        assert!(split.sections[1].1.contains("**Promoted from:** example"));

        // An unclosed fence in the last section matches `parse_all_headings` (`code_lines` treats
        // unbalanced fences as plain text), so trailing `**Promoted from:**` still lands on the
        // parent index entry instead of being trapped inside the last child.
        let unclosed =
            format!("Intro.\n\n## Alpha\n\npart a\n\n## Beta\n\n```md\nsnippet\n\n{prov}\n");
        let split = split_by_sections(&unclosed).expect("2 sections");
        assert_eq!(
            split.provenance_tail.as_deref(),
            Some(&*format!("{prov}\n"))
        );
        assert!(!split.sections[1].1.contains("**Promoted from:**"));

        // Indented code lines (4 spaces or tab) are NOT stripped as provenance.
        for indented in [
            "Intro.\n\n## Alpha\n\npart a\n\n## Beta\n\n    **Promoted from:** example\n",
            "Intro.\n\n## Alpha\n\npart a\n\n## Beta\n\n\t**Promoted from:** example\n",
        ] {
            let split = split_by_sections(indented).expect("2 sections");
            assert!(split.provenance_tail.is_none(), "{indented:?}");
            assert!(
                split.sections[1].1.contains("**Promoted from:** example"),
                "{indented:?}"
            );
        }
    }
}
