use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::derived_read::DocNames;
use super::doc_ref::{old_ids, OldIds};
use super::find_derived::{
    mark_partial, mark_skipped_members, member_opener, subdirectory_prefix, FanoutNotes,
};
use super::get_derived::{read_fresh, refuse_unless_recoverable};
use super::scope::{apply_scope, derived_members, resolve_scope, Members, Scope, UmbrellaPolicy};
use super::state_at::{
    self, history_at, replay_state_at, resolve_cutoff_ts, state_from_parsed, SupersedesKeys,
};
use super::{DerivedSource, ToolContext};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::at_commit::{self, Cutoff, CutoffSpec, Located};
use crate::librarian::derived::build::EntryDoc;
use crate::librarian::derived::fanout::{fanout_budget, read_members};
use crate::librarian::derived::query::{self, DocumentRow};
use crate::librarian::derived::reader::Fresh;
use crate::librarian::filter::FilterNode;
use crate::librarian::freshness::Freshness;
use crate::librarian::identity::key::key_of;

/// Maximum artifacts returned per call (exploring-mode cap, matches codescout convention).
// cap-class: RESULT_CAP workspace_state_at.rows — probed
const MAX_ROWS: usize = 200;
const FRESHNESS_HORIZON: i64 = crate::librarian::freshness::FRESHNESS_HORIZON_DEFAULT;

#[derive(Debug, Deserialize)]
pub struct Args {
    /// Commit hash to use as the time-travel cutoff. Exactly one of `commit`
    /// or `timestamp` must be provided.
    #[serde(default)]
    pub commit: Option<String>,
    /// Unix epoch timestamp (ms) to use as the cutoff. Exactly one of
    /// `commit` or `timestamp` must be provided.
    #[serde(default)]
    pub timestamp: Option<i64>,
    /// Scope for artifact enumeration: `project` (default), `repo`,
    /// `umbrella`, or `all`.
    #[serde(default)]
    pub scope: Option<Scope>,
    /// Filter by artifact kinds (e.g. `["spec", "adr"]`). Omit for all kinds.
    #[serde(default)]
    pub kinds: Option<Vec<String>>,
    /// Include archived / superseded artifacts. Default false.
    #[serde(default)]
    pub include_archived: bool,
    /// Filter output by freshness values at-as-of (e.g. `["stale", "unknown"]`).
    /// Omit for all freshness values.
    #[serde(default)]
    pub freshness_filter: Option<Vec<String>>,
}

fn freshness_to_str(f: Freshness) -> &'static str {
    match f {
        Freshness::Fresh => "fresh",
        Freshness::Stale => "stale",
        Freshness::Unknown => "unknown",
        Freshness::Superseded => "superseded",
    }
}

/// Build a filter for kinds + archived visibility.
/// Returns `None` if no constraints (include_archived=true + no kinds) to let
/// `apply_scope` see all artifacts.
fn build_base_filter(kinds: Option<&[String]>, include_archived: bool) -> Option<FilterNode> {
    let kind_node = kinds.and_then(|ks| {
        if ks.is_empty() {
            None
        } else {
            let values: Vec<Value> = ks.iter().map(|k| Value::String(k.clone())).collect();
            Some(FilterNode::Leaf(
                [("kind".to_string(), json!({"in": values}))]
                    .into_iter()
                    .collect(),
            ))
        }
    });

    let archive_node = if include_archived {
        None
    } else {
        Some(FilterNode::Leaf(
            [(
                "status".to_string(),
                json!({"nin": ["archived", "superseded"]}),
            )]
            .into_iter()
            .collect(),
        ))
    };

    match (kind_node, archive_node) {
        (None, None) => None,
        (Some(k), None) => Some(k),
        (None, Some(a)) => Some(a),
        (Some(k), Some(a)) => Some(FilterNode::And { and: vec![k, a] }),
    }
}
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a: Args = serde_json::from_value(args)?;

    if a.commit.is_some() == a.timestamp.is_some() {
        return Err(crate::tools::RecoverableError::with_hint(
            "supply exactly one of `commit` or `timestamp`",
            "e.g. librarian(action=\"workspace_state_at\", commit=\"<sha>\") or librarian(action=\"workspace_state_at\", timestamp=<ms epoch>). Pass one cutoff, not both and not neither.",
        )
        .into());
    }

    // E4b2-R3: a context that reads derived answers from the tree at the cutoff commit of each
    // checkout of the scope (E4b2-R6 to R10, R13) that has opted in, as `find` decides it. A
    // member of an umbrella scope that has not is left out and named (E7e-1 R5); with none opted
    // in the call is refused. A context that does not read derived replays the old catalog's
    // events.
    if ctx.derived == DerivedSource::Checkout {
        super::refuse_no_project(ctx)?;
        let (scope, scope_fallback) = resolve_scope(
            a.scope,
            ctx.current_project.as_deref(),
            UmbrellaPolicy::Require,
            Scope::Project,
        )?;
        match scope {
            Scope::Project | Scope::Repo => {
                if let Some(project) = super::derived_checkout_for_read(ctx)? {
                    return derived_checkout_state(ctx, &a, project, scope, scope_fallback).await;
                }
            }
            Scope::Umbrella | Scope::All => match derived_members(ctx, scope)? {
                Some(members) if members.checkouts.is_empty() => {
                    let name = if scope == Scope::All {
                        "all"
                    } else {
                        "umbrella"
                    };
                    return Err(super::umbrella_refusal(name, &members));
                }
                Some(members) => {
                    let mut response =
                        derived_members_state(ctx, &a, &members, scope, scope_fallback).await?;
                    if !members.not_opted_in.is_empty() {
                        mark_skipped_members(&mut response, &members.not_opted_in, &members.no_git);
                    }
                    return Ok(response);
                }
                None => {}
            },
        }
    }
    old_state_at(ctx, &a)
}

/// The state of the scope's artifacts at the cutoff `a` names, from the old catalog: today's rows
/// in scope, each with its events replayed up to the cutoff ([`replay_state_at`]).
fn old_state_at(ctx: &ToolContext, a: &Args) -> Result<Value> {
    let cutoff_ts = resolve_cutoff_ts(ctx, a.commit.as_deref(), a.timestamp)?;

    // `Scope::Project` matches `find`: `workspace_state_at` is the time-travel
    // twin of a find, and the two must answer about the same population or a
    // before/after comparison is measuring two different sets.
    let (effective_scope, scope_fallback) = resolve_scope(
        a.scope,
        ctx.current_project.as_deref(),
        UmbrellaPolicy::Require,
        Scope::Project,
    )?;

    let base_filter = build_base_filter(a.kinds.as_deref(), a.include_archived);
    let current = ctx.current_project.as_deref();
    // Worktree overlay, same contract `find` honours: exclude other sessions'
    // shadow rows, and drop main twins this session's worktree supersedes.
    //
    // Dedup rather than show-both, even though this is a forensic tool: a
    // shadow IS the artifact's state for this session, so replaying its stale
    // main twin beside it reports two states for one document. Showing both
    // would be defensible only if the pair were labelled as a lineage pair,
    // and an unlabelled duplicate is worse than either choice.
    // docs/issues/archive/2026-08-15-context-and-state-at-never-dedup-the-worktree-overlay.md
    let (shadowed_mains, worktree_exclusions) = {
        let cat = ctx.catalog.lock();
        (
            crate::librarian::tools::worktree::shadowed_main_ids(&cat, current)?,
            crate::librarian::tools::worktree::overlay_exclusions(&cat, current)?,
        )
    };
    let (scoped_filter, applied) = apply_scope(
        base_filter,
        effective_scope,
        &ctx.workspace,
        current,
        &worktree_exclusions,
    )?;

    let (total_in_scope, all_rows) = {
        let cat = ctx.catalog.lock();
        // Forensic bypass: this is a time-travel tool ("state as of T"), not a
        // live search path. The hide-from-find visibility predicate is
        // `missing_since > cutoff`; passing i64::MIN makes that true for every
        // stamped row, so nothing is hidden. A row missing TODAY (per the
        // real-clock `missing_since` column) must still surface in a
        // HISTORICAL snapshot — same forensic-fidelity contract as
        // `find_by_ids` (see its doc comment) and `get`/`doctor`.
        let total = crate::librarian::catalog::find::count_matching(
            &cat,
            scoped_filter.as_ref(),
            i64::MIN,
        )?;
        let rows = crate::librarian::catalog::find::find(
            &cat,
            &crate::librarian::catalog::find::FindOpts {
                filter: scoped_filter,
                limit: MAX_ROWS,
                offset: 0,
            },
            i64::MIN,
        )?;
        (total, rows)
    };

    let all_rows: Vec<_> = all_rows
        .into_iter()
        .filter(|r| !shadowed_mains.contains(r.id.as_str()))
        .collect();
    let more_in_scope = total_in_scope.saturating_sub(MAX_ROWS);
    let rows_to_process = &all_rows[..];

    let mut artifacts: Vec<Value> = Vec::with_capacity(rows_to_process.len());
    let door = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx));
    for art in rows_to_process {
        let (state, freshness_now) = {
            let cat = ctx.catalog.lock();

            let state = replay_state_at(&cat, art, cutoff_ts)?;

            let superseded =
                crate::librarian::catalog::events::has_kind(&cat, &art.id, "superseded_by")?;
            let latest_reviewed_now: Option<i64> = cat
                .conn
                .query_row(
                    "SELECT MAX(created_at) FROM events \
                     WHERE artifact_id=?1 AND kind='reviewed'",
                    params![art.id],
                    |r| r.get::<_, Option<i64>>(0),
                )
                .optional()?
                .flatten();

            let fn_now = crate::librarian::freshness::compute(
                crate::librarian::freshness::FreshnessInputs {
                    superseded,
                    latest_reviewed_at: latest_reviewed_now,
                    file_updated_at: art.file_mtime,
                    topo_distance_from_head: None,
                    freshness_horizon: FRESHNESS_HORIZON,
                },
            );

            (state, fn_now)
        };

        // Dropped, as `doc(find)` drops it: a row the read door refuses that still holds values a
        // walk took from the file behind the link (review round 2, R2-3).
        if crate::librarian::read_door::listing_refusal(&door, art).is_some() {
            continue;
        }
        if let Some(ref ff) = a.freshness_filter {
            let fa_str = freshness_to_str(state.freshness_at_as_of);
            if !ff.iter().any(|f| f == fa_str) {
                continue;
            }
        }

        artifacts.push(json!({
            "id": art.id,
            "kind": art.kind,
            "status_at_as_of": state.status,
            "status_from_current_row": state.seeded_from_current_row.iter().any(|f| f == "status"),
            "freshness_at_as_of": state.freshness_at_as_of,
            "freshness_now": freshness_now,
            "freshness_changed": state.freshness_at_as_of != freshness_now,
            "latest_event_at_as_of": state.latest_event_summary,
            "supersession_chain": state.supersession_chain,
            "abs_path": art.abs_path.display().to_string(),
        }));
    }

    let mut hints = json!({
        "scope_fallback": scope_fallback,
    });
    if more_in_scope > 0 {
        hints["more_in_scope"] = json!(more_in_scope);
        hints["hint"] = json!(CAP_HINT);
    }

    Ok(json!({
        "as_of": cutoff_ts,
        "scope": applied.to_json(),
        "artifacts": artifacts,
        "hints": hints,
    }))
}

/// The hint of a page the cap cut.
// cap-class: NOT_A_CAP — the text of the hint a page cut at `MAX_ROWS` carries; the cap is `MAX_ROWS` (RESULT_CAP workspace_state_at.rows), and this text bounds nothing
const CAP_HINT: &str =
    "Result capped at 200. Narrow with `kinds`, `freshness_filter`, or a tighter scope.";

/// The statuses `include_archived: false` hides, as the old path's filter hides them.
const ARCHIVED: [&str; 2] = ["archived", "superseded"];

/// The cutoff one checkout of the scope is read at (E4b2-R7).
#[derive(Debug, Clone)]
enum CheckoutCutoff {
    /// Resolved before the fan-out: the session's own checkout at a wider scope.
    Resolved(Located),
    /// A hash prefix, as the caller gave it.
    Commit(String),
    /// The newest first-parent commit of `HEAD` at or before this time (milliseconds).
    TimestampMs(i64),
}

impl CheckoutCutoff {
    /// The cutoff the caller named.
    fn of(a: &Args) -> Self {
        match (&a.commit, a.timestamp) {
            (Some(prefix), _) => CheckoutCutoff::Commit(prefix.clone()),
            (None, ms) => CheckoutCutoff::TimestampMs(ms.unwrap_or(i64::MAX)),
        }
    }

    /// The commit of `repo` this cutoff names; a refusal of [`at_commit::resolve_located`] as it
    /// is.
    fn resolve(&self, repo: &git2::Repository) -> Result<Located> {
        match self {
            CheckoutCutoff::Resolved(located) => Ok(*located),
            CheckoutCutoff::Commit(prefix) => {
                at_commit::resolve_located(repo, CutoffSpec::Commit(prefix))
            }
            CheckoutCutoff::TimestampMs(ms) => {
                at_commit::resolve_located(repo, CutoffSpec::TimestampMs(*ms))
            }
        }
    }
}

/// The caller's filters, read on the metadata at the cutoff (E4b2-R13).
#[derive(Debug, Clone)]
struct Filters {
    /// The kinds kept; empty keeps every kind (as the old path's filter reads `kinds: []`).
    kinds: Vec<String>,
    /// `false` hides an item whose reported status at the cutoff (an entry's log status, else the
    /// frontmatter's) is one of [`ARCHIVED`].
    include_archived: bool,
    /// The values of `freshness_at_as_of` kept; `None` keeps every value.
    freshness: Option<Vec<String>>,
}

impl Filters {
    fn of(a: &Args) -> Self {
        Filters {
            kinds: a.kinds.clone().unwrap_or_default(),
            include_archived: a.include_archived,
            freshness: a.freshness_filter.clone(),
        }
    }
}

/// How one checkout of the scope is read.
struct CheckoutPlan {
    /// The checkout's root as the scope gives it (in a linked worktree session, the worktree): the
    /// fan-out matches the opened index to its plan by it.
    root: PathBuf,
    cutoff: CheckoutCutoff,
    /// The `rel_path` prefixes of the scope there, each `""` (the whole checkout) or `"<dir>/"`;
    /// none starts with another ([`Member::prefixes`](super::scope::Member::prefixes)).
    prefixes: Vec<String>,
    /// The old ids of the checkout's documents: the session's own rule for its own checkout,
    /// [`OldIds::for_root`] for every other member.
    ids: OldIds,
    /// The checkout is not the session's (its root differs from the session's git root): its
    /// artifacts keep `id` (E4c2-R3 (c)).
    foreign: bool,
}

/// What one checkout's tree at its cutoff gives the answer.
struct CheckoutRead {
    cutoff: Cutoff,
    /// How many documents of the tree in scope pass every filter.
    total: usize,
    /// The first [`MAX_ROWS`] of them by `rel_path`, each with its artifact (no `repo`).
    items: Vec<(String, Map<String, Value>)>,
}

/// Read the checkout of `plan` at its cutoff (E4b2-R6 to R8, R13): the documents of the cutoff
/// commit's tree under its prefixes, each parsed once ([`at_commit::documents_at`]), kept when the
/// metadata of that blob passes `kinds`, its state at the cutoff from its text
/// ([`state_from_parsed`]; an entry's log read by [`at_commit::entry_log_at`], for an entry
/// document only), kept when the status it reports there passes `include_archived` and
/// `freshness_at_as_of` passes `freshness_filter`. The history and the current documents are read
/// from `fresh` once each, not per document.
///
/// `freshness_now` comes from the current index ([`state_at::freshness_now`]) for the first
/// [`MAX_ROWS`] by `rel_path` only, the most of this checkout any page can show: a document
/// the current index does not hold (deleted since the cutoff) is `unknown` and `present_now:
/// false`, never a fact read from an absent row.
fn read_checkout(fresh: &Fresh, plan: &CheckoutPlan, filters: &Filters) -> Result<CheckoutRead> {
    let repo = at_commit::open_checkout(&fresh.root)?;
    let located = plan.cutoff.resolve(&repo)?;
    let cutoff = located.cutoff;
    let rules = at_commit::rules_at(&repo, &cutoff)?;
    let mut documents = Vec::new();
    for prefix in &plan.prefixes {
        let under = (!prefix.is_empty()).then_some(prefix.as_str());
        documents.extend(at_commit::documents_at(&repo, &cutoff, &rules, under)?);
    }
    // The prefixes are disjoint, so each document is listed once; sorted across them.
    documents.sort_by(|(a, _), (b, _)| a.cmp(b));

    let bounded = query::history_is_bounded(&fresh.conn)?;
    let cutoff_pos = if bounded {
        None
    } else {
        located.position(&repo)?
    };
    let histories = query::histories(&fresh.conn)?;
    let current: HashMap<String, DocumentRow> = query::documents(&fresh.conn)?
        .into_iter()
        .map(|row| (row.rel_path.clone(), row))
        .collect();
    // How many documents of the CURRENT index hold each key: what a key resolves over (E4c2-R3,
    // I3). The cutoff's listing is cut to the scope's prefixes and is the past, so it is not it.
    let mut holders: HashMap<&str, usize> = HashMap::new();
    for key in current.values().filter_map(|row| row.key.as_deref()) {
        *holders.entry(key).or_insert(0) += 1;
    }
    let keys = SupersedesKeys::new(&fresh.conn)?;

    let mut total = 0usize;
    let mut items = Vec::new();
    for (rel_path, parsed) in documents {
        let meta = &parsed.metadata;
        if !filters.kinds.is_empty() && !filters.kinds.contains(&meta.kind) {
            continue;
        }
        let entry_log = match parsed.entry_doc {
            EntryDoc::NotAnEntry => None,
            EntryDoc::Unparsed | EntryDoc::Parsed(_) => {
                at_commit::entry_log_at(&repo, &cutoff, &rel_path)?
            }
        };
        let rows = histories
            .get(&rel_path)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let history = history_at(rows, bounded, cutoff_pos, &cutoff);
        let derived = state_from_parsed(
            &parsed,
            entry_log.as_deref(),
            &cutoff,
            &history,
            &plan.ids,
            &|form| keys.resolve(form),
            plan.foreign,
        );
        let state = &derived.state;
        // The status the item reports: an entry's log status at the cutoff, else the frontmatter.
        if !filters.include_archived
            && state
                .status
                .as_str()
                .is_some_and(|status| ARCHIVED.contains(&status))
        {
            continue;
        }
        if let Some(kept) = &filters.freshness {
            let at_as_of = freshness_to_str(state.freshness_at_as_of);
            if !kept.iter().any(|f| f == at_as_of) {
                continue;
            }
        }
        total += 1;
        if items.len() == MAX_ROWS {
            continue;
        }
        let now = match current.get(&rel_path) {
            Some(row) => Some(state_at::freshness_now(fresh, &rel_path, row)?),
            None => None,
        };
        let mut item = Map::new();
        item.insert("id".into(), json!(plan.ids.id_for(&rel_path)));
        // The path of the CUTOFF's tree, and the key its name gives (`null` for none). `id` stays
        // where that key cannot address the document now (E4c2-R3): a null key, a key several
        // current documents hold, another repository's checkout, or a document the current index
        // does not hold under that key (deleted since the cutoff, or keyed otherwise now), whose key
        // names no document or another one.
        let key = key_of(&rel_path).ok().map(|k| k.as_str().to_owned());
        let held_now = key
            .as_deref()
            .map_or(0, |key| holders.get(key).copied().unwrap_or(0));
        let mut names = DocNames::new(rel_path.clone(), key)
            .shared(held_now)
            .foreign(plan.foreign);
        if !current
            .get(&rel_path)
            .is_some_and(|row| row.key == names.key)
        {
            names = names.unsure();
        }
        names.put(&mut item);
        item.insert("kind".into(), json!(meta.kind));
        item.insert("status_at_as_of".into(), state.status.clone());
        // The old path's field, for one item shape: the derived status is the cutoff blob's (or its
        // entry log's), never the current row's, so this is `false` (`seeded_from_current_row` is
        // empty on the derived path).
        item.insert(
            "status_from_current_row".into(),
            json!(state.seeded_from_current_row.iter().any(|f| f == "status")),
        );
        item.insert("freshness_at_as_of".into(), json!(state.freshness_at_as_of));
        item.insert(
            "freshness_now".into(),
            json!(now.unwrap_or(Freshness::Unknown)),
        );
        item.insert(
            "freshness_changed".into(),
            json!(now != Some(state.freshness_at_as_of)),
        );
        item.insert(
            "latest_event_at_as_of".into(),
            json!(state.latest_event_summary),
        );
        item.insert("supersession_chain".into(), json!(state.supersession_chain));
        if let Some(note) = derived.freshness_note {
            item.insert("freshness_note".into(), json!(note));
        }
        if now.is_none() {
            item.insert("present_now".into(), json!(false));
        }
        items.push((rel_path, item));
    }
    keys.finish()?;
    Ok(CheckoutRead {
        cutoff,
        total,
        items,
    })
}

/// The `scope` block of the answer, as the old path gives it.
fn applied_scope(ctx: &ToolContext, scope: Scope) -> Result<Value> {
    let (_, applied) = apply_scope(
        None,
        scope,
        &ctx.workspace,
        ctx.current_project.as_deref(),
        &[],
    )?;
    Ok(applied.to_json())
}

/// The cap's hints when more than [`MAX_ROWS`] matched (`more_in_scope` counts the rest), else
/// `empty` when nothing did: a negative result names its scope (ADR 2026-08-27).
fn count_hints(response: &mut Value, total: usize, empty: impl FnOnce() -> String) {
    let more_in_scope = total.saturating_sub(MAX_ROWS);
    if more_in_scope > 0 {
        response["hints"]["more_in_scope"] = json!(more_in_scope);
        response["hints"]["hint"] = json!(CAP_HINT);
    } else if total == 0 {
        response["hints"]["hint"] = json!(empty());
    }
}

fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::Project => "project",
        Scope::Repo => "repo",
        Scope::Umbrella => "umbrella",
        Scope::All => "all",
    }
}

/// The state at the cutoff of the documents of `project`'s checkout (E4b2-R9): at scope `project`
/// those under its subdirectory (`"<dir>/"`), at scope `repo` all of them. The index is opened,
/// refreshed and read on a blocking thread with no catalog lock held ([`read_fresh`]), which
/// passes a refusal on (a cutoff git does not resolve, a bare repository).
async fn derived_checkout_state(
    ctx: &ToolContext,
    a: &Args,
    project: &CurrentProject,
    scope: Scope,
    scope_fallback: bool,
) -> Result<Value> {
    let under = match scope {
        Scope::Project => subdirectory_prefix(project)?,
        _ => None,
    };
    let plan = CheckoutPlan {
        root: project.git_root.clone(),
        cutoff: CheckoutCutoff::of(a),
        prefixes: vec![under.unwrap_or_default()],
        ids: old_ids(ctx, project)?,
        foreign: false,
    };
    let filters = Filters::of(a);
    let read = read_fresh(project, move |fresh| read_checkout(&fresh, &plan, &filters)).await?;

    let artifacts: Vec<Value> = read
        .items
        .into_iter()
        .map(|(_, item)| Value::Object(item))
        .collect();
    let mut response = json!({
        "as_of": read.cutoff.time_ms,
        "as_of_commit": read.cutoff.commit.to_string(),
        "scope": applied_scope(ctx, scope)?,
        "artifacts": artifacts,
        "hints": {"scope_fallback": scope_fallback},
    });
    let short = read.cutoff.commit.to_string()[..7].to_owned();
    count_hints(&mut response, read.total, || {
        format!(
            "no document of the tree at commit {short} matches in scope `{}`: none there passes \
             `kinds`, `include_archived` and `freshness_filter`. A later cutoff or a wider scope \
             may hold some.",
            scope_name(scope)
        )
    });
    Ok(response)
}

/// The state at the cutoff of the documents of the member checkouts of `members` (scope
/// `umbrella`, which `all` aliases; E4b2-R9, R10), every one of them opted in.
///
/// The cutoff is resolved in the session's own checkout first, and a refusal there is the
/// call's: its time and commit are the answer's `as_of` and `as_of_commit`. Every other member is
/// read at its own newest first-parent commit at or before a time: the caller's `timestamp`, or,
/// for a `commit` (a hash of the session's own history), that commit's time. `cutoffs` names each
/// answering member's commit. A member whose history holds no commit that early is failed with
/// that refusal.
///
/// The members are read concurrently against one deadline ([`fanout_budget`], [`read_members`]);
/// a member pending at the deadline or failed is named and the answer is `partial`, its artifacts
/// and `more_in_scope` covering the answering members only. Artifacts are ordered by repo name,
/// then `rel_path`, then the checkout's root (two members of one name), each with its `repo`.
async fn derived_members_state(
    ctx: &ToolContext,
    a: &Args,
    members: &Members,
    scope: Scope,
    scope_fallback: bool,
) -> Result<Value> {
    let Some(current) = ctx.current_project.as_deref() else {
        anyhow::bail!("internal: a scope of member checkouts with no current project");
    };
    let own_root = current.git_root.clone();
    let asked = CheckoutCutoff::of(a);
    let anchor = {
        let asked = asked.clone();
        tokio::task::spawn_blocking(move || asked.resolve(&at_commit::open_checkout(&own_root)?))
            .await
            .map_err(|e| anyhow::anyhow!("resolving the cutoff of this checkout failed: {e}"))?
            .map_err(refuse_unless_recoverable)?
    };
    let others = match asked {
        CheckoutCutoff::Commit(_) => CheckoutCutoff::TimestampMs(anchor.cutoff.time_ms),
        other => other,
    };

    let mut plans: Vec<(PathBuf, CheckoutPlan)> = Vec::new();
    for member in &members.checkouts {
        let own = member.git_root == current.git_root;
        let plan = CheckoutPlan {
            root: member.git_root.clone(),
            cutoff: if own {
                CheckoutCutoff::Resolved(anchor)
            } else {
                others.clone()
            },
            prefixes: member.prefixes.clone(),
            ids: if own {
                old_ids(ctx, current)?
            } else {
                OldIds::for_root(&member.git_root)
            },
            foreign: !own,
        };
        let canonical =
            std::fs::canonicalize(&member.git_root).unwrap_or_else(|_| member.git_root.clone());
        plans.push((canonical, plan));
    }
    let roots: Vec<PathBuf> = members
        .checkouts
        .iter()
        .map(|member| member.git_root.clone())
        .collect();
    let filters = Filters::of(a);
    let deadline = tokio::time::Instant::now() + fanout_budget(ctx.tool_timeout_secs);
    let fanout = read_members(&roots, deadline, member_opener(), move |fresh| {
        let Some((_, plan)) = plans
            .iter()
            .find(|(canonical, plan)| *canonical == fresh.root || plan.root == fresh.root)
        else {
            anyhow::bail!("internal: a member checkout opened that the scope does not hold");
        };
        read_checkout(&fresh, plan, &filters)
    })
    .await;

    let answering = fanout.answered.len();
    let mut total = 0usize;
    let mut cutoffs: Vec<(String, PathBuf, Cutoff)> = Vec::new();
    let mut rows: Vec<(String, String, PathBuf, Map<String, Value>)> = Vec::new();
    for answered in fanout.answered {
        let read = answered.value;
        total += read.total;
        cutoffs.push((answered.repo.clone(), answered.root.clone(), read.cutoff));
        for (rel_path, mut item) in read.items {
            item.insert("repo".into(), json!(answered.repo));
            rows.push((answered.repo.clone(), rel_path, answered.root.clone(), item));
        }
    }
    rows.sort_by(|(repo_a, rel_a, root_a, _), (repo_b, rel_b, root_b, _)| {
        repo_a
            .cmp(repo_b)
            .then_with(|| rel_a.cmp(rel_b))
            .then_with(|| root_a.cmp(root_b))
    });
    cutoffs.sort_by(|(repo_a, root_a, _), (repo_b, root_b, _)| {
        repo_a.cmp(repo_b).then_with(|| root_a.cmp(root_b))
    });
    let artifacts: Vec<Value> = rows
        .into_iter()
        .take(MAX_ROWS)
        .map(|(.., item)| Value::Object(item))
        .collect();
    let cutoffs: Vec<Value> = cutoffs
        .iter()
        .map(|(repo, _, cutoff)| {
            json!({
                "repo": repo,
                "as_of": cutoff.time_ms,
                "as_of_commit": cutoff.commit.to_string(),
            })
        })
        .collect();

    let mut response = json!({
        "as_of": anchor.cutoff.time_ms,
        "as_of_commit": anchor.cutoff.commit.to_string(),
        "scope": applied_scope(ctx, scope)?,
        "artifacts": artifacts,
        "cutoffs": cutoffs,
        "hints": {"scope_fallback": scope_fallback},
    });
    count_hints(&mut response, total, || {
        format!(
            "no document of the trees at the cutoffs of the {answering} answering member \
             checkouts (`cutoffs`) matches in scope `{}`: none there passes `kinds`, \
             `include_archived` and `freshness_filter`. A later cutoff may hold some.",
            scope_name(scope)
        )
    });
    let notes = FanoutNotes {
        pending: fanout.pending,
        failed: fanout.failed,
        members: members.checkouts.len(),
    };
    if let Some(partial) =
        notes.partial_hints_covering("the artifacts, `cutoffs` and `more_in_scope`")
    {
        mark_partial(&mut response, partial);
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{
        upsert as art_insert, ArtifactRow, TestArtifactRowBuilder,
    };
    use crate::librarian::catalog::events::{insert as ev_insert, EventRow, TestEventRowBuilder};
    use crate::librarian::tools::event_create::tests::mk_ctx;
    use tempfile::TempDir;

    fn art(id: &str, file_mtime: i64) -> ArtifactRow {
        TestArtifactRowBuilder::new(id)
            .with_file_mtime(file_mtime)
            .build()
    }

    fn ev(artifact_id: &str, kind: &str, ts: i64) -> EventRow {
        TestEventRowBuilder::new(artifact_id, kind)
            .with_created_at(ts)
            .build()
    }
    /// An entry says when its status is the one the row holds now, because no status event is at
    /// or before the cutoff.
    #[tokio::test]
    async fn an_entry_says_when_its_status_is_the_value_of_the_current_row() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            let row = TestArtifactRowBuilder::new("w1")
                .with_status("done")
                .build();
            art_insert(&cat, &row).unwrap();
            let event = TestEventRowBuilder::new("w1", "status_change")
                .with_payload(json!({"to": "done"}).to_string())
                .with_created_at(10)
                .build();
            ev_insert(&cat, &event).unwrap();
        }

        for (cutoff, from_row) in [(5, true), (20, false)] {
            let result = call(&ctx, json!({"timestamp": cutoff, "scope": "all"}))
                .await
                .unwrap();
            let entry = result["artifacts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["id"] == "w1")
                .unwrap_or_else(|| panic!("w1 missing at {cutoff}: {result}"));
            assert_eq!(entry["status_from_current_row"], json!(from_row), "{entry}");
        }
    }

    /// freshness_at_as_of vs freshness_now differ when the cutoff is before a review
    /// event, so at-as-of=unknown while now=stale (review exists but file is newer).
    ///
    /// Setup:
    ///   - 3 artifacts with file_mtime=50
    ///   - reviewed event on "a" at ts=100
    ///   - upsert "a" with file_mtime=200 (simulates file change after review)
    ///   - query at cutoff=80 (before the review)
    ///
    /// Expected:
    ///   - a.freshness_at_as_of = unknown  (review at 100 is outside cutoff window)
    ///   - a.freshness_now       = stale   (reviewed_at=100, file_mtime=200 → file newer)
    ///   - b, c: both unknown (no events)
    #[tokio::test]
    async fn freshness_diff_when_stale() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        // Seed 3 artifacts with file_mtime=50
        for id in ["a", "b", "c"] {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art(id, 50)).unwrap();
        }

        // Write a reviewed event on "a" at ts=100
        {
            let cat = ctx.catalog.lock();
            ev_insert(&cat, &ev("a", "reviewed", 100)).unwrap();
        }

        // Upsert "a" with newer file_mtime=200 (simulates file change post-review)
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("a", 200)).unwrap();
        }

        // Query at cutoff=80 (before the review at 100)
        let result = call(&ctx, json!({"timestamp": 80, "scope": "all"}))
            .await
            .unwrap();

        let arts = result["artifacts"].as_array().unwrap();

        let a_entry = arts
            .iter()
            .find(|e| e["id"] == "a")
            .expect("artifact a should be in results");

        // At cutoff=80: no reviewed events in window → unknown
        assert_eq!(
            a_entry["freshness_at_as_of"], "unknown",
            "at cutoff=80 (before review at 100), a should be unknown"
        );
        // freshness_now: reviewed_at=100, file_mtime=200 → file newer than review → stale
        assert_eq!(
            a_entry["freshness_now"], "stale",
            "now: reviewed_at=100 but file_mtime=200, so stale"
        );
        assert_eq!(
            a_entry["freshness_changed"], true,
            "freshness_changed should be true when at_as_of != now"
        );

        // b and c: no reviewed events → both unknown at-as-of and now
        let b_entry = arts.iter().find(|e| e["id"] == "b").unwrap();
        let c_entry = arts.iter().find(|e| e["id"] == "c").unwrap();
        assert_eq!(b_entry["freshness_at_as_of"], "unknown");
        assert_eq!(c_entry["freshness_now"], "unknown");
    }

    /// The xor refusal is input-driven, so it must be a recoverable error that routes to THIS
    /// action. `is_err()` cannot tell a `RecoverableError` from a bare `anyhow!`, which reaches
    /// the wire as a fatal `isError: true` with no corrected call.
    /// docs/issues/archive/2026-10-06-state-at-xor-refusals-are-bare-anyhow-errors-and-one-names-a-tool-that-does-not-exist.md
    #[tokio::test]
    async fn the_xor_refusal_is_recoverable_and_routes_to_this_action() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        for (case, args) in [
            ("both", json!({"commit": "abc", "timestamp": 5})),
            ("neither", json!({})),
        ] {
            let e = call(&ctx, args).await.expect_err(case);
            let r = e
                .downcast_ref::<crate::tools::RecoverableError>()
                .unwrap_or_else(|| panic!("{case}: expected a RecoverableError, got: {e}"));
            assert_eq!(
                r.message, "supply exactly one of `commit` or `timestamp`",
                "{case}: the refusal condition and its message are unchanged"
            );
            let hint = r.hint().unwrap_or_default();
            assert!(
                hint.contains("librarian(action=\"workspace_state_at\""),
                "{case}: the hint must name THIS action; got: {hint}"
            );
            assert!(
                hint.contains("commit=") && hint.contains("timestamp="),
                "{case}: the hint must show both ways to supply the one cutoff; got: {hint}"
            );
        }
    }

    /// Seeding 250 artifacts and querying should return ≤ 200 with hints.more_in_scope ≥ 50.
    #[tokio::test]
    async fn cap_returns_hint() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        for i in 0..250_u32 {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art(&format!("art-{i:04}"), 0)).unwrap();
        }

        let result = call(&ctx, json!({"timestamp": 999999, "scope": "all"}))
            .await
            .unwrap();

        let arts = result["artifacts"].as_array().unwrap();
        assert!(
            arts.len() <= MAX_ROWS,
            "expected ≤ {MAX_ROWS} artifacts, got {}",
            arts.len()
        );
        let more = result["hints"]["more_in_scope"]
            .as_u64()
            .expect("hints.more_in_scope should be present");
        assert!(more >= 50, "expected more_in_scope ≥ 50, got {more}");
    }

    /// Sandwich regression: a new reviewed event after the cutoff must not affect
    /// the at-as-of freshness computation. A fourth query at a wider cutoff proves
    /// the new event IS visible when the window includes it.
    #[tokio::test]
    async fn sandwich_freshness_regression() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        // Seed artifact A with file_mtime=10
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("sa", 10)).unwrap();
        }
        // Write reviewed event at ts=20
        {
            let cat = ctx.catalog.lock();
            ev_insert(&cat, &ev("sa", "reviewed", 20)).unwrap();
        }

        // Step 1: query at ts=25 → reviewed_at=20, file_mtime=10 → fresh
        let r1 = call(&ctx, json!({"timestamp": 25, "scope": "all"}))
            .await
            .unwrap();
        let entry1 = r1["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == "sa")
            .unwrap()
            .clone();
        assert_eq!(
            entry1["freshness_at_as_of"], "fresh",
            "at ts=25 with review@20 and file_mtime=10, should be fresh"
        );
        let latest_id_r1 = entry1["latest_event_at_as_of"]["id"].clone();

        // Step 2: append another reviewed event at ts=100 (after cutoff)
        {
            let cat = ctx.catalog.lock();
            ev_insert(&cat, &ev("sa", "reviewed", 100)).unwrap();
        }

        // Step 3 (stale-assertion sandwich): query at ts=25 again → must still be fresh
        // The new event at ts=100 is OUTSIDE the as-of window (25), so it must not affect result.
        let r2 = call(&ctx, json!({"timestamp": 25, "scope": "all"}))
            .await
            .unwrap();
        let entry2 = r2["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == "sa")
            .unwrap()
            .clone();
        assert_eq!(
            entry2["freshness_at_as_of"], "fresh",
            "after adding event@100, query at ts=25 must still yield fresh (event outside window)"
        );
        // latest_event_at_as_of must still be the review@20 event, not the new review@100.
        assert_eq!(
            entry2["latest_event_at_as_of"]["id"], latest_id_r1,
            "cutoff-bounded query must not see the post-cutoff event"
        );

        // Step 4: query at ts=200 → event@100 is now inside the window → latest_event id differs.
        let r3 = call(&ctx, json!({"timestamp": 200, "scope": "all"}))
            .await
            .unwrap();
        let entry3 = r3["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == "sa")
            .unwrap()
            .clone();
        assert_eq!(
            entry3["freshness_at_as_of"], "fresh",
            "at ts=200 with review@100 and file_mtime=10, should still be fresh"
        );
        // The flip: at ts=200 the at-as-of latest event is review@100, which differs from ts=25.
        assert_ne!(
            entry3["latest_event_at_as_of"]["id"], latest_id_r1,
            "query at ts=200 must see the newer event@100 (proving the at-as-of query can flip)"
        );
    }
    /// workspace_state_at is a forensic/time-travel tool and must BYPASS the
    /// hide-from-find visibility predicate entirely (i64::MIN cutoff), unlike
    /// production find()/count_matching() callers which pass the real
    /// grace-period cutoff. A row missing as of NOW (real-clock
    /// `missing_since`) must still appear in a HISTORICAL snapshot.
    #[tokio::test]
    async fn state_at_bypasses_hide_filter_for_missing_rows() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());

        // Seed an artifact, then stamp it missing far in the past — well
        // before any normal grace-period cutoff would place it.
        {
            let cat = ctx.catalog.lock();
            art_insert(&cat, &art("hidden", 10)).unwrap();
            cat.conn
                .execute(
                    "UPDATE artifact SET missing_since = ?1 WHERE id = ?2",
                    rusqlite::params![100i64, "hidden"],
                )
                .unwrap();
        }

        // Sanity: confirm a normal (production) cutoff really would hide this
        // row via find() — otherwise this test would not exercise the bypass.
        {
            let cat = ctx.catalog.lock();
            let vis_cutoff_ms = crate::librarian::catalog::gc::visibility_cutoff_ms(
                &cat.conn,
                chrono::Utc::now().timestamp_millis(),
            )
            .unwrap();
            assert!(
                100i64 <= vis_cutoff_ms,
                "test setup: missing_since must be <= a normal cutoff"
            );
            let rows = crate::librarian::catalog::find::find(
                &cat,
                &crate::librarian::catalog::find::FindOpts {
                    filter: None,
                    limit: 100,
                    offset: 0,
                },
                vis_cutoff_ms,
            )
            .unwrap();
            assert!(
                !rows.iter().any(|r| r.id == "hidden"),
                "sanity: normal find() should hide this row under a real cutoff"
            );
        }

        let result = call(&ctx, json!({"timestamp": 999999, "scope": "all"}))
            .await
            .unwrap();

        let arts = result["artifacts"].as_array().unwrap();
        assert!(
            arts.iter().any(|e| e["id"] == "hidden"),
            "workspace_state_at must bypass the hide filter: a row missing today \
             must still appear in a historical snapshot"
        );
    }

    // -----------------------------------------------------------------------------------------
    // E4b-2 Task 11: over the checkout's derived index the population is the tree at the cutoff
    // commit (E4b2-R6 to R10, R13). Every test builds temp checkouts that are their own opted-in
    // repositories, so a derived read never touches the developer's checkout.
    // -----------------------------------------------------------------------------------------

    use crate::librarian::catalog::event_text::{render_event_section, EventText};
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::derived::reader::{open_fresh, Fresh};
    use crate::librarian::derived::testkit::{git, linked_worktree, opted_in};
    use crate::librarian::tools::find_derived::find_derived_tests as fdt;
    use crate::librarian::tools::find_derived::MEMBER_OPENER;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
    use crate::librarian::tools::LibrarianRecoverableError;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    /// The commit times of the history fixtures, in seconds (2030-03-17 UTC): later than the clock
    /// time of a checkout's first commit, so a timestamp between two of them names one commit.
    const T1: i64 = fdt::LATE - 300;
    const T2: i64 = fdt::LATE - 200;
    const T3: i64 = fdt::LATE - 100;

    /// The text the cap hint has had since before the derived path.
    // cap-class: NOT_A_CAP — the tests' copy of the hint text a page cut at `MAX_ROWS` carries, to compare answers with; it bounds nothing
    const CAP_HINT: &str =
        "Result capped at 200. Narrow with `kinds`, `freshness_filter`, or a tighter scope.";

    fn head_of(root: &Path) -> String {
        git(root, &["rev-parse", "HEAD"]).trim().to_owned()
    }

    fn doc(kind: &str, status: &str) -> String {
        fdt::md(kind, status, "D", "")
    }

    /// An active spec with one `reviewed` event section created at `reviewed_ms`.
    fn reviewed(reviewed_ms: i64) -> String {
        reviews(&[("ev-review", reviewed_ms)])
    }

    /// An active spec with a `reviewed` event section `(id, created_at_ms)` for each of `events`.
    fn reviews(events: &[(&str, i64)]) -> String {
        let mut out = doc("spec", "active");
        out.push_str("\n## Events\n\n");
        for (id, created_at_ms) in events {
            out.push_str(&render_event_section(&EventText {
                id: (*id).to_owned(),
                kind: "reviewed".to_owned(),
                created_at_ms: *created_at_ms,
                author: None,
                anchor_commit: None,
                head_commit: None,
                parent: None,
                resolves: None,
                source: None,
                mutates: Vec::new(),
                payload: json!({"text": "reviewed"}),
            }));
        }
        out
    }

    /// An entry document of `status` with the `log` lines (each ending in a newline, or empty).
    fn entry(status: &str, since: &str, log: &str) -> String {
        format!(
            "---\nentry_kind: finding\ntitle: E\nstatus: {status}\nstatus_since: {since}\n\
             created: 2030-03-16\n{log}---\n# E\n"
        )
    }

    /// The opted-in checkout `alpha` of [`past`], with its commits.
    struct Past {
        _tmp: TempDir,
        root: PathBuf,
        c0: String,
        c1: String,
        c3: String,
    }

    /// An opted-in checkout whose documents differ at each commit, so a read of today's state
    /// gives another answer than a read of the cutoff's:
    ///
    /// - `c0` (clock time): no document.
    /// - `c1` (`T1`): `a` (active), `arch` (archived), `changes` (active), `deleted` (active), the
    ///   entry `entries/e` (`open`, no log), `kindchg` (a spec), `newplan` (a spec whose
    ///   `**Supersedes:**` cites `sup`), `rev` (reviewed at `T1`), `same` (reviewed at `T1`, never
    ///   changed again), `stale` (reviewed before `T1`, so stale at `c1`), `sup` (superseded).
    /// - `c2` (`T2`): `arch` active, `changes` archived, the entry `closed` with a log whose item
    ///   of 2030-03-17 says `fixed`, `kindchg` an adr, `rev` with no review, `stale` reviewed again
    ///   at `T2`, `sup` active.
    /// - `c3` (`T3`, `HEAD`): `deleted` deleted, `added` added.
    ///
    /// Every review is dated in 2030, after the clock time the working tree's files are written
    /// at, so a review in today's text makes `freshness_now` `fresh` (the file's mtime is older).
    fn past() -> Past {
        let tmp = TempDir::new().unwrap();
        let root = fdt::member(&fdt::base_of(&tmp), "alpha", "alpha", &[]);
        let c0 = head_of(&root);
        let (spec, archived) = (doc("spec", "active"), doc("spec", "archived"));
        let newplan = format!("{spec}\n## Relations\n\n**Supersedes:** [[sup]]\n");
        let stale_at_c1 = ("ev-old", (T1 - 1000) * 1000);
        fdt::commit_at(
            &root,
            &[
                ("docs/a.md", &spec),
                ("docs/arch.md", &archived),
                ("docs/changes.md", &spec),
                ("docs/deleted.md", &spec),
                ("docs/entries/e.md", &entry("open", "2030-03-16", "")),
                ("docs/kindchg.md", &spec),
                ("docs/newplan.md", &newplan),
                ("docs/rev.md", &reviewed(T1 * 1000)),
                ("docs/same.md", &reviewed(T1 * 1000)),
                ("docs/stale.md", &reviews(&[stale_at_c1])),
                ("docs/sup.md", &doc("spec", "superseded")),
            ],
            T1,
        );
        let c1 = head_of(&root);
        fdt::commit_at(
            &root,
            &[
                ("docs/arch.md", &spec),
                ("docs/changes.md", &archived),
                (
                    "docs/entries/e.md",
                    &entry(
                        "closed",
                        "2030-03-18",
                        "log:\n- 2030-03-16 open created alice\n- 2030-03-17 open -> fixed bob\n\
                         - 2030-03-18 fixed -> closed carol\n",
                    ),
                ),
                ("docs/kindchg.md", &doc("adr", "active")),
                ("docs/rev.md", &spec),
                (
                    "docs/stale.md",
                    &reviews(&[stale_at_c1, ("ev-new", T2 * 1000)]),
                ),
                ("docs/sup.md", &spec),
            ],
            T2,
        );
        git(&root, &["rm", "--quiet", "docs/deleted.md"]);
        fdt::commit_at(&root, &[("docs/added.md", &spec)], T3);
        let c3 = head_of(&root);
        Past {
            _tmp: tmp,
            root,
            c0,
            c1,
            c3,
        }
    }

    fn derived(p: &Past) -> ToolContext {
        derived_ctx(plain(&p.root), &[])
    }

    async fn state(ctx: &ToolContext, args: Value) -> Value {
        call(ctx, args.clone())
            .await
            .unwrap_or_else(|e| panic!("workspace_state_at {args}: {e:#}"))
    }

    /// The artifacts' paths relative to `root` (`fdt::rel_of`: `rel_path`, else `abs_path` under
    /// `root`), in order.
    fn listed(v: &Value, root: &Path) -> Vec<String> {
        v["artifacts"]
            .as_array()
            .unwrap_or_else(|| panic!("no artifacts: {v}"))
            .iter()
            .map(|i| fdt::rel_of(i, root))
            .collect()
    }

    /// Each artifact's `repo` (`-` when it has none) and `rel_path` (relative to its own checkout), in
    /// order.
    fn repo_paths(v: &Value) -> Vec<(String, String)> {
        v["artifacts"]
            .as_array()
            .unwrap_or_else(|| panic!("no artifacts: {v}"))
            .iter()
            .map(|i| {
                (
                    i["repo"].as_str().unwrap_or("-").to_owned(),
                    i["rel_path"]
                        .as_str()
                        .unwrap_or_else(|| panic!("a derived artifact has a rel_path: {i}"))
                        .to_owned(),
                )
            })
            .collect()
    }

    /// `(repo, rel)` as [`repo_paths`] lists it: a derived item names its checkout by `repo`.
    fn at(repo: &str, rel: &str) -> (String, String) {
        (repo.to_owned(), rel.to_owned())
    }

    /// The one artifact at `rel` (`fdt::rel_of` against `root`). A derived artifact names no
    /// absolute path, so across members `rel` must be unique in the answer; two at `rel` panic.
    fn artifact<'a>(v: &'a Value, root: &Path, rel: &str) -> &'a Value {
        let mut at = v["artifacts"]
            .as_array()
            .unwrap_or_else(|| panic!("no artifacts: {v}"))
            .iter()
            .filter(|i| fdt::rel_of(i, root) == rel);
        let found = at
            .next()
            .unwrap_or_else(|| panic!("{rel} is not listed: {v}"));
        assert!(at.next().is_none(), "{rel} is listed twice: {v}");
        found
    }

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    // mutation: list today's catalog rows or the HEAD tree instead of the cutoff tree; read the
    // status at HEAD; read an entry's status from its frontmatter instead of its current log; echo
    // the caller's cutoff as `as_of`; leave `key` out.
    #[tokio::test]
    async fn workspace_state_at_lists_the_documents_of_the_cutoff_tree() {
        let p = past();
        let ctx = derived(&p);

        let v = state(
            &ctx,
            json!({"commit": &p.c1[..10], "include_archived": true}),
        )
        .await;
        assert_eq!(
            listed(&v, &p.root),
            strings(&[
                "docs/a.md",
                "docs/arch.md",
                "docs/changes.md",
                "docs/deleted.md",
                "docs/entries/e.md",
                "docs/kindchg.md",
                "docs/newplan.md",
                "docs/rev.md",
                "docs/same.md",
                "docs/stale.md",
                "docs/sup.md",
            ]),
            "the documents of the cutoff commit's tree, by rel_path: {v}"
        );
        assert_eq!(v["as_of"], json!(T1 * 1000), "{v}");
        assert_eq!(v["as_of_commit"], json!(p.c1), "{v}");
        assert_eq!(v["scope"]["applied"], "project", "{v}");
        let changes = artifact(&v, &p.root, "docs/changes.md");
        assert_eq!(
            changes["status_at_as_of"], "active",
            "the status in the cutoff commit, not HEAD's `archived`: {v}"
        );
        // E4c2-R3: one current document holds the key `changes`, so it names the document.
        assert!(changes.get("id").is_none(), "{changes}");
        assert_eq!(changes["key"], "changes", "{v}");
        assert!(
            changes.get("repo").is_none(),
            "one checkout: no `repo`: {v}"
        );
        assert_eq!(
            artifact(&v, &p.root, "docs/kindchg.md")["kind"],
            "spec",
            "the kind at the cutoff: {v}"
        );
        assert_eq!(
            artifact(&v, &p.root, "docs/entries/e.md")["status_at_as_of"],
            "fixed",
            "an entry's status is the item of its current log dated on the cutoff's date: {v}"
        );
        assert!(v["hints"].get("more_in_scope").is_none(), "{v}");
    }

    // E4c1-R4: an item shows `key` and the `rel_path` the document has in the CUTOFF's tree, not
    // today's: `deleted` is gone from HEAD, and `Bad_Name` gives no key (`null`, not absent).
    // mutation: `put` skips `rel_path`; take the `key` from today's index; omit a `None` key.
    #[tokio::test]
    async fn workspace_state_at_items_carry_key_and_a_rel_path_of_the_cutoff_tree() {
        let p = past();
        fdt::commit_at(
            &p.root,
            &[("docs/Bad_Name.md", &doc("spec", "active"))],
            T3 + 10,
        );
        let ctx = derived(&p);

        let v = state(&ctx, json!({"timestamp": (T3 + 50) * 1000})).await;
        for rel in ["docs/a.md", "docs/entries/e.md", "docs/Bad_Name.md"] {
            assert_eq!(artifact(&v, &p.root, rel)["rel_path"], rel, "{v}");
        }
        assert_eq!(
            artifact(&v, &p.root, "docs/entries/e.md")["key"],
            "e",
            "{v}"
        );
        let bad = artifact(&v, &p.root, "docs/Bad_Name.md");
        assert_eq!(bad.get("key"), Some(&Value::Null), "{v}");

        let v = state(&ctx, json!({"commit": &p.c1[..10]})).await;
        let deleted = artifact(&v, &p.root, "docs/deleted.md");
        assert_eq!(
            (
                &deleted["key"],
                &deleted["rel_path"],
                &deleted["present_now"]
            ),
            (&json!("deleted"), &json!("docs/deleted.md"), &json!(false)),
            "the path of the cutoff tree: {v}"
        );
        let tree = git(&p.root, &["ls-tree", "-r", "--name-only", &p.c1]);
        let tree: BTreeSet<&str> = tree.lines().collect();
        for a in v["artifacts"].as_array().unwrap() {
            let rel = a["rel_path"].as_str().unwrap_or_else(|| panic!("{a}"));
            assert!(tree.contains(rel), "a path of the cutoff's tree: {a}");
        }
    }

    // E4c2-R3, I3: an artifact carries `id` exactly when its key cannot address the document, judged
    // against the CURRENT index: a null key; a key another current document holds, though the cutoff
    // tree in scope holds it once (the other holder is outside the project, or was added since the
    // cutoff); a document the current index no longer holds under that key (deleted since).
    // mutation: count the holders in the cutoff listing; `shared` ignores `holders`.
    #[tokio::test]
    async fn workspace_state_at_items_follow_the_reference_rule_with_holders_counted_in_the_current_index(
    ) {
        let text = doc("spec", "active");
        let (_tmp, root) = opted_in(&[
            ("sub/solo.md", &text),
            ("sub/agents/cursor.md", &text),
            ("other/agents/cursor.md", &text),
            ("sub/PROGRESSIVE_DISCOVERABILITY.md", &text),
            ("sub/late.md", &text),
            ("sub/gone.md", &text),
        ]);
        let c1 = head_of(&root);
        git(&root, &["rm", "--quiet", "sub/gone.md"]);
        fdt::commit_at(&root, &[("other/late.md", &text)], fdt::LATE);
        let ctx = derived_ctx(fdt::subdirectory(&root, "sub"), &[]);

        let v = state(&ctx, json!({"commit": &c1[..10]})).await;
        assert_eq!(
            listed(&v, &root),
            strings(&[
                "sub/PROGRESSIVE_DISCOVERABILITY.md",
                "sub/agents/cursor.md",
                "sub/gone.md",
                "sub/late.md",
                "sub/solo.md",
            ]),
            "{v}"
        );
        let solo = artifact(&v, &root, "sub/solo.md");
        assert!(
            solo.get("id").is_none(),
            "one current holder: no id: {solo}"
        );
        assert_eq!(solo["key"], "solo", "{solo}");
        for (rel, why) in [
            (
                "sub/agents/cursor.md",
                "the other holder is outside the project",
            ),
            ("sub/late.md", "the other holder was added since the cutoff"),
            ("sub/PROGRESSIVE_DISCOVERABILITY.md", "a null key"),
            ("sub/gone.md", "the current index holds it no more"),
        ] {
            assert_eq!(
                artifact(&v, &root, rel)["id"],
                json!(id_at(&root, rel)),
                "{why}: {v}"
            );
        }
    }

    // E4c2-R3, Task 3 review M2: a path of the cutoff tree whose key ONE current document holds,
    // but another one (the document moved and a new one took the key), keeps `id`: the key now
    // names that other document.
    // mutation: keep `id` only when no current document holds the key (`held_now == 0`).
    #[tokio::test]
    async fn workspace_state_at_keeps_id_on_a_path_whose_key_another_document_holds_now() {
        let text = doc("spec", "active");
        let (_tmp, root) = opted_in(&[("docs/moved.md", &text), ("docs/solo.md", &text)]);
        let c1 = head_of(&root);
        git(&root, &["rm", "--quiet", "docs/moved.md"]);
        fdt::commit_at(&root, &[("other/moved.md", &text)], fdt::LATE);
        let ctx = derived_ctx(plain(&root), &[]);

        let v = state(&ctx, json!({"commit": &c1[..10]})).await;
        let moved = artifact(&v, &root, "docs/moved.md");
        assert_eq!(
            (&moved["key"], &moved["present_now"]),
            (&json!("moved"), &json!(false)),
            "precondition: the cutoff's path, gone from the current index: {v}"
        );
        assert_eq!(
            moved["id"],
            json!(id_at(&root, "docs/moved.md")),
            "one current holder, but not this document: {v}"
        );
        assert!(
            artifact(&v, &root, "docs/solo.md").get("id").is_none(),
            "{v}"
        );
    }

    // E4c2-R3: no derived artifact carries `abs_path`, at scope `project` or `umbrella`.
    // mutation: keep the `abs_path` insertion after `put`; `put` keeps `abs_path`.
    #[tokio::test]
    async fn workspace_state_at_items_have_no_abs_path() {
        let p = past();
        let ctx = derived(&p);

        let v = state(
            &ctx,
            json!({"commit": &p.c1[..10], "include_archived": true}),
        )
        .await;
        let artifacts = v["artifacts"].as_array().unwrap();
        assert!(!artifacts.is_empty(), "{v}");
        for a in artifacts {
            assert!(a.get("abs_path").is_none(), "{a}");
            assert!(a["rel_path"].is_string(), "{a}");
        }
    }

    // E4c2-R3 (c): at scope `umbrella` an artifact of another repository keeps `id`; one of the
    // session's own repository drops it, though both carry `repo`.
    // mutation: never mark another member's artifacts foreign; mark the own member's foreign.
    #[tokio::test]
    async fn workspace_state_at_at_scope_umbrella_keeps_id_only_on_items_of_another_repository() {
        let tmp = TempDir::new().unwrap();
        let base = fdt::base_of(&tmp);
        let text = doc("spec", "active");
        let alpha = fdt::member(&base, "alpha", "alpha", &[("docs/a.md", &text)]);
        let beta = fdt::member(&base, "beta-dir", "beta", &[("notes/b.md", &text)]);
        let ctx = fdt::umbrella_ctx(fdt::in_umbrella(&alpha), &[&alpha, &beta], &[], true);

        let v = state(&ctx, json!({"scope": "umbrella", "timestamp": i64::MAX})).await;
        let a = artifact(&v, &alpha, "docs/a.md");
        assert_eq!(a["repo"], "alpha", "{v}");
        assert!(a.get("id").is_none() && a.get("abs_path").is_none(), "{a}");
        let b = artifact(&v, &beta, "notes/b.md");
        assert_eq!(
            (&b["repo"], &b["id"]),
            (&json!("beta"), &json!(id_at(&beta, "notes/b.md"))),
            "{v}"
        );
        assert!(b.get("abs_path").is_none(), "{b}");
    }

    // E4b2-R6, R13: `include_archived` reads the status an item REPORTS, an entry's log status at the
    // cutoff before its frontmatter.
    // mutation: filter on the frontmatter status of the cutoff blob; filter on HEAD's status; read the
    // log of a document that is no entry.
    #[tokio::test]
    async fn include_archived_hides_by_the_reported_status_an_entrys_log_status_at_the_cutoff() {
        let tmp = TempDir::new().unwrap();
        let root = fdt::member(&fdt::base_of(&tmp), "alpha", "alpha", &[]);
        fdt::commit_at(
            &root,
            &[
                ("docs/plain.md", &doc("spec", "active")),
                ("docs/plain-archived.md", &doc("spec", "archived")),
                // Open in the frontmatter; the log archives it on the cutoff's date.
                (
                    "docs/entries/hidden.md",
                    &entry(
                        "open",
                        "2030-03-16",
                        "log:\n- 2030-03-16 open created alice\n- 2030-03-17 open -> archived bob\n",
                    ),
                ),
                // Archived in the frontmatter; the log archives it only after the cutoff's date.
                (
                    "docs/entries/listed.md",
                    &entry(
                        "archived",
                        "2030-03-18",
                        "log:\n- 2030-03-16 open created alice\n- 2030-03-18 open -> archived bob\n",
                    ),
                ),
            ],
            T2,
        );
        let ctx = derived_ctx(plain(&root), &[]);
        let at = (T2 + 50) * 1000;

        let v = state(&ctx, json!({"timestamp": at})).await;
        assert_eq!(
            listed(&v, &root),
            strings(&["docs/entries/listed.md", "docs/plain.md"]),
            "{v}"
        );
        assert_eq!(
            artifact(&v, &root, "docs/entries/listed.md")["status_at_as_of"],
            "open",
            "{v}"
        );

        let v = state(&ctx, json!({"timestamp": at, "include_archived": true})).await;
        assert_eq!(
            listed(&v, &root),
            strings(&[
                "docs/entries/hidden.md",
                "docs/entries/listed.md",
                "docs/plain-archived.md",
                "docs/plain.md",
            ]),
            "{v}"
        );
        assert_eq!(
            artifact(&v, &root, "docs/entries/hidden.md")["status_at_as_of"],
            "archived",
            "{v}"
        );
    }

    // mutation: drop a document deleted since the cutoff; include one added since; read the
    // `freshness_now` of a deleted document as a fact; mark a present document absent.
    #[tokio::test]
    async fn a_document_deleted_since_the_cutoff_appears_and_one_added_since_does_not() {
        let p = past();
        let ctx = derived(&p);

        let v = state(&ctx, json!({"commit": &p.c1[..10]})).await;
        let rels = listed(&v, &p.root);
        assert!(rels.contains(&"docs/deleted.md".to_owned()), "{v}");
        assert!(!rels.contains(&"docs/added.md".to_owned()), "{v}");
        let deleted = artifact(&v, &p.root, "docs/deleted.md");
        assert_eq!(
            deleted["id"],
            json!(id_at(&p.root, "docs/deleted.md")),
            "the old id of its path: {v}"
        );
        assert_eq!(deleted["key"], "deleted", "{v}");
        assert_eq!(deleted["status_at_as_of"], "active", "{v}");
        assert_eq!(deleted["present_now"], false, "{v}");
        assert_eq!(
            deleted["freshness_now"], "unknown",
            "an absent row is never read as fact: {v}"
        );
        assert_eq!(deleted["freshness_changed"], true, "{v}");
        assert_eq!(
            deleted["freshness_note"], "no history row at or before the cutoff",
            "the current index keeps no history of a deleted path, and says so: {v}"
        );
        assert!(
            artifact(&v, &p.root, "docs/a.md")
                .get("freshness_note")
                .is_none(),
            "a note only where it applies: {v}"
        );
        assert!(
            artifact(&v, &p.root, "docs/a.md")
                .get("present_now")
                .is_none(),
            "only a document absent now says so: {v}"
        );

        let now = state(&ctx, json!({"commit": &p.c3[..10]})).await;
        let rels = listed(&now, &p.root);
        assert!(rels.contains(&"docs/added.md".to_owned()), "{now}");
        assert!(!rels.contains(&"docs/deleted.md".to_owned()), "{now}");
    }

    // mutation: evaluate `kinds` on the current kind, or `include_archived` on the current status.
    #[tokio::test]
    async fn kinds_and_include_archived_filter_on_the_metadata_at_the_cutoff() {
        let p = past();
        let ctx = derived(&p);
        let c1 = &p.c1[..10];

        let specs = state(&ctx, json!({"commit": c1, "kinds": ["spec"]})).await;
        let rels = listed(&specs, &p.root);
        assert!(
            rels.contains(&"docs/kindchg.md".to_owned()),
            "a spec at the cutoff, an adr now: {specs}"
        );
        assert!(
            rels.contains(&"docs/changes.md".to_owned()),
            "active at the cutoff, archived now: listed: {specs}"
        );
        assert!(
            !rels.contains(&"docs/arch.md".to_owned()),
            "archived at the cutoff, active now: hidden: {specs}"
        );
        assert!(
            !rels.contains(&"docs/sup.md".to_owned()),
            "superseded at the cutoff, active now: hidden: {specs}"
        );

        let adrs = state(&ctx, json!({"commit": c1, "kinds": ["adr"]})).await;
        assert_eq!(
            listed(&adrs, &p.root),
            Vec::<String>::new(),
            "no adr at the cutoff: {adrs}"
        );

        let all = state(
            &ctx,
            json!({"commit": c1, "kinds": ["spec"], "include_archived": true}),
        )
        .await;
        let rels = listed(&all, &p.root);
        assert!(rels.contains(&"docs/arch.md".to_owned()), "{all}");
        assert!(rels.contains(&"docs/sup.md".to_owned()), "{all}");
    }

    // mutation: apply `freshness_filter` to `freshness_now`; compute `freshness_now` from the
    // cutoff's text; never give `superseded` at the cutoff.
    #[tokio::test]
    async fn freshness_filter_applies_to_freshness_at_as_of_and_superseded_is_reachable() {
        let p = past();
        let ctx = derived(&p);
        let c1 = &p.c1[..10];

        let fresh = state(&ctx, json!({"commit": c1, "freshness_filter": ["fresh"]})).await;
        assert_eq!(
            listed(&fresh, &p.root),
            strings(&["docs/rev.md", "docs/same.md"]),
            "{fresh}"
        );
        let rev = &fresh["artifacts"][0];
        assert_eq!(rev["freshness_at_as_of"], "fresh", "{fresh}");
        assert_eq!(
            rev["freshness_now"], "unknown",
            "today's file holds no review: {fresh}"
        );
        assert_eq!(rev["freshness_changed"], true, "{fresh}");
        assert_eq!(rev["latest_event_at_as_of"]["id"], "ev-review", "{fresh}");

        let superseded = state(
            &ctx,
            json!({"commit": c1, "include_archived": true, "freshness_filter": ["superseded"]}),
        )
        .await;
        assert_eq!(
            listed(&superseded, &p.root),
            strings(&["docs/sup.md"]),
            "{superseded}"
        );
        assert_eq!(
            superseded["artifacts"][0]["freshness_now"], "unknown",
            "active today, with no review: {superseded}"
        );
    }

    // mutation: never read the current index (`freshness_now` always `unknown`); take
    // `freshness_now` from the cutoff; give `freshness_changed` a constant.
    #[tokio::test]
    async fn freshness_now_is_read_from_the_current_index() {
        let p = past();
        let ctx = derived(&p);

        let v = state(&ctx, json!({"commit": &p.c1[..10]})).await;
        let same = artifact(&v, &p.root, "docs/same.md");
        assert_eq!(same["freshness_at_as_of"], "fresh", "{v}");
        assert_eq!(
            same["freshness_now"], "fresh",
            "today's text holds the review, newer than the file: {v}"
        );
        assert_eq!(same["freshness_changed"], false, "{v}");
        assert!(same.get("present_now").is_none(), "{v}");

        let stale = artifact(&v, &p.root, "docs/stale.md");
        assert_eq!(
            stale["freshness_at_as_of"], "stale",
            "at the cutoff its only review is older than the commit that wrote it: {v}"
        );
        assert_eq!(
            stale["freshness_now"], "fresh",
            "the current index holds the review of `T2`: {v}"
        );
        assert_eq!(stale["freshness_changed"], true, "{v}");
        assert!(stale.get("present_now").is_none(), "present now: {v}");
    }
    // The derived item carries the old item's `status_from_current_row`, `false`: its status is the
    // cutoff blob's, never the current row's, so both paths answer one item shape.
    // mutation: leave `status_from_current_row` out of the derived item; give it `true`.
    #[tokio::test]
    async fn a_derived_item_says_its_status_is_not_from_the_current_row() {
        let p = past();
        let ctx = derived(&p);

        let v = state(&ctx, json!({"commit": &p.c1[..10]})).await;
        let items = v["artifacts"].as_array().unwrap();
        assert!(!items.is_empty(), "{v}");
        for item in items {
            assert_eq!(item["status_from_current_row"], json!(false), "{item}");
        }
    }

    // E4c2-R3, R7: a chain entry is the reference of the superseded document: its key when that
    // addresses it (one current holder, the session's repository), else its old id; at scope
    // `umbrella` a superseded document of another repository is named by its old id.
    // mutation: resolve no supersedes key (`&|_| None`); give old ids in place of keys; give the key
    // of another repository's document; give the target's path.
    #[tokio::test]
    async fn workspace_state_at_derived_supersession_chain_holds_references() {
        let p = past();
        let ctx = derived(&p);

        let v = state(&ctx, json!({"commit": &p.c1[..10]})).await;
        assert_eq!(
            artifact(&v, &p.root, "docs/newplan.md")["supersession_chain"],
            json!(["sup"]),
            "{v}"
        );
        assert_eq!(
            artifact(&v, &p.root, "docs/a.md")["supersession_chain"],
            json!([]),
            "a document that cites nothing: {v}"
        );

        let tmp = TempDir::new().unwrap();
        let base = fdt::base_of(&tmp);
        let text = doc("spec", "active");
        let superseding =
            |key: &str| format!("{text}\n## Relations\n\n**Supersedes:** [[{key}]]\n");
        let (a, b) = (superseding("a2"), superseding("b2"));
        let alpha = fdt::member(
            &base,
            "alpha",
            "alpha",
            &[("docs/a.md", &a), ("docs/a2.md", &text)],
        );
        let beta = fdt::member(
            &base,
            "beta-dir",
            "beta",
            &[("notes/b.md", &b), ("notes/b2.md", &text)],
        );
        let ctx = fdt::umbrella_ctx(fdt::in_umbrella(&alpha), &[&alpha, &beta], &[], true);

        let v = state(&ctx, json!({"scope": "umbrella", "timestamp": i64::MAX})).await;
        assert_eq!(
            artifact(&v, &alpha, "docs/a.md")["supersession_chain"],
            json!(["a2"]),
            "the session's repository: {v}"
        );
        assert_eq!(
            artifact(&v, &beta, "notes/b.md")["supersession_chain"],
            json!([id_at(&beta, "notes/b2.md")]),
            "another repository: {v}"
        );
    }

    // mutation: refuse a cutoff tree with no document; give no hint, or one that names no scope.
    #[tokio::test]
    async fn a_cutoff_before_any_document_is_empty_and_names_its_scope() {
        let p = past();
        let ctx = derived(&p);

        let v = state(&ctx, json!({"commit": &p.c0[..10]})).await;
        assert_eq!(v["artifacts"], json!([]), "{v}");
        assert_eq!(v["as_of_commit"], json!(p.c0), "{v}");
        assert_eq!(v["scope"]["applied"], "project", "{v}");
        let hint = v["hints"]["hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("`project`") && hint.contains(&p.c0[..7]),
            "the negative result names its scope and its commit: {v}"
        );
        assert!(v["hints"].get("more_in_scope").is_none(), "{v}");
    }

    // mutation: echo the caller's timestamp as `as_of`; refuse a timestamp after `HEAD`; take the
    // oldest commit at or before a time.
    #[tokio::test]
    async fn a_future_timestamp_is_head() {
        let p = past();
        let ctx = derived(&p);

        let v = state(&ctx, json!({"timestamp": (fdt::LATE + 1_000_000) * 1000})).await;
        assert_eq!(v["as_of"], json!(T3 * 1000), "HEAD's time: {v}");
        assert_eq!(v["as_of_commit"], json!(p.c3), "{v}");
        let rels = listed(&v, &p.root);
        assert!(rels.contains(&"docs/added.md".to_owned()), "{v}");
        assert!(!rels.contains(&"docs/deleted.md".to_owned()), "{v}");

        let between = state(&ctx, json!({"timestamp": (T1 + 50) * 1000})).await;
        assert_eq!(
            between["as_of"],
            json!(T1 * 1000),
            "the newest commit at or before the time: {between}"
        );
        assert_eq!(between["as_of_commit"], json!(p.c1), "{between}");
    }

    // mutation: fall back to the old catalog's cutoff, or turn a refusal into an empty answer.
    #[tokio::test]
    async fn the_cutoff_refusals_of_the_derived_path_are_recoverable() {
        let p = past();
        let ctx = derived(&p);
        for (args, text) in [
            (json!({"commit": "main"}), "hash prefix of at least 4"),
            (
                json!({"commit": "0000000"}),
                "no commit starts with 0000000",
            ),
            (
                json!({"timestamp": 1000}),
                "no commit in the first-parent history of HEAD",
            ),
        ] {
            let e = call(&ctx, args.clone()).await.expect_err("a refusal");
            let r = e
                .downcast_ref::<LibrarianRecoverableError>()
                .unwrap_or_else(|| panic!("{args}: a recoverable refusal, got: {e:#}"));
            assert!(
                r.message.contains(text),
                "{args}: the refusal of the cutoff: {}",
                r.message
            );
        }
    }

    // mutation: take the last 200, or the 200 newest (the E4a-R9 order of `find`); count
    // `more_in_scope` from the page, or before the filters.
    #[tokio::test]
    async fn the_cap_of_200_takes_the_first_200_by_rel_path_and_reports_more_in_scope() {
        let tmp = TempDir::new().unwrap();
        let root = fdt::member(&fdt::base_of(&tmp), "alpha", "alpha", &[]);
        let text = doc("spec", "active");
        let names: Vec<String> = (0..205).map(|i| format!("docs/d{i:03}.md")).collect();
        let files: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), text.as_str())).collect();
        fdt::commit_at(&root, &files[..200], T1);
        // The last five are the newest: an order by recency would list them first.
        fdt::commit_at(&root, &files[200..], T2);
        let ctx = derived_ctx(plain(&root), &[]);

        let v = state(&ctx, json!({"timestamp": fdt::LATE * 1000})).await;
        assert_eq!(listed(&v, &root), names[..200].to_vec(), "{v}");
        assert_eq!(v["hints"]["more_in_scope"], 5, "{v}");
        assert_eq!(v["hints"]["hint"], CAP_HINT, "{v}");

        let narrowed = state(
            &ctx,
            json!({"timestamp": fdt::LATE * 1000, "freshness_filter": ["fresh"]}),
        )
        .await;
        assert_eq!(narrowed["artifacts"], json!([]), "{narrowed}");
        assert!(
            narrowed["hints"].get("more_in_scope").is_none(),
            "the count is taken after the filters: {narrowed}"
        );
    }

    /// Released by [`scope_umbrella_reads_every_member_or_names_the_pending_ones`] once it has its
    /// answer.
    static SLOW_RELEASED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// Releases [`SLOW_RELEASED`] when dropped, so a failing test leaves no thread waiting.
    struct ReleaseSlow;

    impl Drop for ReleaseSlow {
        fn drop(&mut self) {
            SLOW_RELEASED.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// `open_fresh`, held for the member at a directory named `slow` until [`SLOW_RELEASED`] (at
    /// most 20 s, so a test that fails early still ends).
    fn open_slow_member(root: &Path) -> anyhow::Result<Fresh> {
        if root.file_name() == Some(std::ffi::OsStr::new("slow")) {
            let started = std::time::Instant::now();
            while !SLOW_RELEASED.load(std::sync::atomic::Ordering::SeqCst)
                && started.elapsed() < std::time::Duration::from_secs(20)
            {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        open_fresh(root)
    }

    // mutation: read only the first member; order by `rel_path` before the repo name; give every
    // member the session's ids; read the other members at the session's commit (which their
    // histories do not hold) or at the caller's time when the caller named a commit; drop the
    // pending member's name or `partial`; wait for it past the deadline.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn scope_umbrella_reads_every_member_or_names_the_pending_ones() {
        let _release = ReleaseSlow;
        let tmp = TempDir::new().unwrap();
        let base = fdt::base_of(&tmp);
        let text = doc("spec", "active");
        let alpha = fdt::member(&base, "alpha", "alpha", &[]);
        // Its directory is not its repo name: items and the order use the name.
        let beta = fdt::member(&base, "beta-dir", "beta", &[]);
        fdt::commit_at(&alpha, &[("docs/b.md", &text), ("docs/z.md", &text)], T1);
        let alpha_c1 = head_of(&alpha);
        fdt::commit_at(&alpha, &[("docs/late.md", &text)], T3);
        fdt::commit_at(&beta, &[("docs/a.md", &text)], T1);
        fdt::commit_at(&beta, &[("docs/c.md", &text)], T2);
        let beta_c2 = head_of(&beta);
        let ctx = fdt::umbrella_ctx(fdt::in_umbrella(&alpha), &[&alpha, &beta], &[], true);

        let v = state(
            &ctx,
            json!({"scope": "umbrella", "timestamp": (T2 + 50) * 1000}),
        )
        .await;
        assert_eq!(
            repo_paths(&v),
            [
                at("alpha", "docs/b.md"),
                at("alpha", "docs/z.md"),
                at("beta", "docs/a.md"),
                at("beta", "docs/c.md"),
            ],
            "each member's tree at its own newest commit at or before the time, by repo name \
             then rel_path: {v}"
        );
        assert_eq!(
            artifact(&v, &beta, "docs/a.md")["id"],
            json!(id_at(&beta, "docs/a.md")),
            "a member's artifact carries its own checkout's old id: {v}"
        );
        assert_eq!(v["scope"]["applied"], "umbrella", "{v}");
        assert_eq!(
            v["as_of"],
            json!(T1 * 1000),
            "the cutoff of the session's own checkout: {v}"
        );
        assert_eq!(v["as_of_commit"], json!(alpha_c1), "{v}");
        assert_eq!(
            v["cutoffs"],
            json!([
                {"repo": "alpha", "as_of": T1 * 1000, "as_of_commit": alpha_c1},
                {"repo": "beta", "as_of": T2 * 1000, "as_of_commit": beta_c2},
            ]),
            "{v}"
        );
        for absent in ["checkouts_pending", "checkouts_failed", "partial_hint"] {
            assert!(v["hints"].get(absent).is_none(), "{absent}: {v}");
        }
        assert!(v.get("partial").is_none(), "{v}");

        // A commit names a point of the session's own history: the other members are read at its
        // time, here before `beta`'s `docs/c.md`.
        let by_commit = state(
            &ctx,
            json!({"scope": "umbrella", "commit": &alpha_c1[..10]}),
        )
        .await;
        assert_eq!(
            repo_paths(&by_commit),
            [
                at("alpha", "docs/b.md"),
                at("alpha", "docs/z.md"),
                at("beta", "docs/a.md"),
            ],
            "{by_commit}"
        );
        assert_eq!(by_commit["as_of_commit"], json!(alpha_c1), "{by_commit}");
        assert_eq!(
            by_commit["cutoffs"][1]["as_of"],
            json!(T1 * 1000),
            "beta's newest commit at or before the commit's time: {by_commit}"
        );
        assert!(by_commit.get("partial").is_none(), "{by_commit}");

        let slow = fdt::member(&base, "slow", "slow", &[("docs/s.md", &text)]);
        open_fresh(&alpha).unwrap();
        // 4 s: a budget of 2 s, ample for the current index of `alpha`.
        let ctx = fdt::umbrella_ctx_with(
            fdt::in_umbrella(&alpha),
            &[&alpha, &slow],
            &[],
            true,
            Some(4),
        );
        let started = std::time::Instant::now();
        let v = MEMBER_OPENER
            .scope(
                open_slow_member,
                call(
                    &ctx,
                    json!({"scope": "umbrella", "timestamp": fdt::LATE * 1000}),
                ),
            )
            .await
            .unwrap();
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "the deadline was not kept: {:?}",
            started.elapsed()
        );
        assert_eq!(
            repo_paths(&v),
            [
                at("alpha", "docs/b.md"),
                at("alpha", "docs/late.md"),
                at("alpha", "docs/z.md"),
            ],
            "{v}"
        );
        assert_eq!(v["partial"], true, "{v}");
        assert_eq!(v["hints"]["checkouts_pending"], json!(["slow"]), "{v}");
        let hint = v["hints"]["partial_hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("1 of 2") && hint.contains("`more_in_scope`"),
            "the hint names how much of the scope answered and what that covers: {v}"
        );
        assert!(v["hints"].get("more_in_scope").is_none(), "{v}");
    }

    // mutation: send the whole call to the old catalog when a member has not opted in; read the
    // skipped member; drop `not_opted_in` or the hint; mark the answer `partial`.
    #[tokio::test]
    async fn a_scope_umbrella_state_skips_a_member_that_has_not_opted_in_and_names_it() {
        let tmp = TempDir::new().unwrap();
        let base = fdt::base_of(&tmp);
        let text = doc("spec", "active");
        let alpha = fdt::member(&base, "alpha", "alpha", &[]);
        let beta = fdt::member(&base, "beta-dir", "beta", &[]);
        let gamma = fdt::member_not_opted_in(&base, "gamma-dir", "gamma");
        fdt::commit_at(&alpha, &[("docs/b.md", &text)], T1);
        fdt::commit_at(&beta, &[("docs/a.md", &text)], T1);
        let notes = base.join("notes");
        std::fs::create_dir_all(&notes).unwrap();
        // The old catalog holds a row of the skipped member: it must not be replayed.
        let ctx = fdt::umbrella_ctx(
            fdt::in_umbrella(&alpha),
            &[&alpha, &beta, &gamma, &notes],
            &[fdt::old_row(&gamma, "docs/old-only.md", "Old only")],
            true,
        );

        let v = state(
            &ctx,
            json!({"scope": "umbrella", "timestamp": (T1 + 50) * 1000}),
        )
        .await;
        assert_eq!(
            repo_paths(&v),
            [at("alpha", "docs/b.md"), at("beta", "docs/a.md")],
            "the opted-in members' trees, no row of the old catalog: {v}"
        );
        assert_eq!(v["hints"]["not_opted_in"], json!(["gamma", "notes"]), "{v}");
        assert!(
            v["hints"].get("scope_store").is_none(),
            "the answer is the derived store's: {v}"
        );
        let hint = v["hints"]["not_opted_in_hint"]
            .as_str()
            .unwrap_or_else(|| panic!("no `not_opted_in_hint`: {v}"));
        assert!(
            hint.contains("`notes` (not a git repository)")
                && hint.contains("`gamma`")
                && hint.contains(crate::librarian::derived::guard::IGNORE_LINE)
                && hint.matches("git init").count() == 1,
            "both members named, the line to commit, `git init` once: {hint}"
        );
        assert!(v.get("partial").is_none(), "{v}");
        assert!(
            !v["hints"].to_string().contains(&*base.to_string_lossy()),
            "no hint names an absolute path: {v}"
        );
    }

    // mutation: answer from the old catalog when no member has opted in; refuse with another text.
    #[tokio::test]
    async fn an_umbrella_state_of_unopted_members_refuses() {
        let tmp = TempDir::new().unwrap();
        let base = fdt::base_of(&tmp);
        let beta = fdt::member_not_opted_in(&base, "beta-dir", "beta");
        let gamma = fdt::member_not_opted_in(&base, "gamma-dir", "gamma");
        let ctx = fdt::umbrella_ctx(
            fdt::in_umbrella(&beta),
            &[&beta, &gamma],
            &[fdt::old_row(&gamma, "docs/old-only.md", "Old only")],
            true,
        );

        let e = call(&ctx, json!({"scope": "umbrella", "timestamp": 12345}))
            .await
            .unwrap_err();
        let msg = e
            .downcast::<LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("a refusal must be recoverable, got: {e:#}"))
            .message;
        assert!(
            msg.contains("`umbrella` scope")
                && msg.contains("`beta`, `gamma`")
                && msg.contains("derived index")
                && msg.contains("repeat the call")
                && msg.contains(crate::librarian::derived::guard::IGNORE_LINE)
                && !msg.contains("this checkout")
                && !msg.contains('\n'),
            "{msg}"
        );
        assert!(!msg.contains(&*base.to_string_lossy()), "{msg}");
    }

    // mutation: say "this checkout" for a member; name it by its path.
    #[tokio::test]
    async fn scope_umbrella_refusal_for_a_member_git_cannot_read_names_that_member() {
        let tmp = TempDir::new().unwrap();
        let base = fdt::base_of(&tmp);
        let alpha = fdt::member(&base, "alpha", "alpha", &[("docs/plan.md", fdt::PLAN)]);
        let broken = fdt::member(&base, "broken", "broken", &[("docs/x.md", fdt::PLAN)]);
        std::fs::write(broken.join(".git/HEAD"), "not a reference\n").unwrap();
        let ctx = fdt::umbrella_ctx(fdt::in_umbrella(&alpha), &[&alpha, &broken], &[], true);

        let e = call(
            &ctx,
            json!({"scope": "umbrella", "timestamp": fdt::LATE * 1000}),
        )
        .await
        .unwrap_err();
        assert!(
            e.downcast_ref::<LibrarianRecoverableError>().is_some(),
            "{e:#}"
        );
        let msg = format!("{e:#}");
        assert!(
            msg.starts_with("umbrella member `broken`: git cannot "),
            "{msg}"
        );
        assert!(!msg.contains("this checkout"), "{msg}");
        assert!(!msg.contains(&*base.to_string_lossy()), "{msg}");
    }

    // mutation: read the derived index from a context that does not read it.
    #[tokio::test]
    async fn workspace_state_at_with_no_derived_checkout_is_unchanged() {
        let p = past();
        let ctx = fdt::old_ctx(
            plain(&p.root),
            &[fdt::old_row(&p.root, "docs/old-only.md", "Old only")],
            "r",
        );

        let v = state(&ctx, json!({"timestamp": (T1 + 50) * 1000})).await;
        let top: BTreeSet<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            top,
            BTreeSet::from(["artifacts", "as_of", "hints", "scope"]),
            "{v}"
        );
        assert_eq!(v["as_of"], json!((T1 + 50) * 1000), "{v}");
        assert_eq!(v["hints"], json!({"scope_fallback": false}), "{v}");
        let arts = v["artifacts"].as_array().unwrap();
        assert_eq!(arts.len(), 1, "the old catalog's one row: {v}");
        assert_eq!(arts[0]["id"], json!(id_at(&p.root, "docs/old-only.md")));
        let keys: BTreeSet<&str> = arts[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            BTreeSet::from([
                "abs_path",
                "freshness_at_as_of",
                "freshness_changed",
                "freshness_now",
                "id",
                "kind",
                "latest_event_at_as_of",
                "status_at_as_of",
                "status_from_current_row",
                "supersession_chain",
            ]),
            "{v}"
        );

        // `commit` reads the old catalog's commits table, which holds no commit of the checkout.
        let e = call(&ctx, json!({"commit": &p.c1[..10]}))
            .await
            .expect_err("the old path's refusal");
        let r = e
            .downcast_ref::<crate::tools::RecoverableError>()
            .unwrap_or_else(|| panic!("a recoverable refusal, got: {e:#}"));
        assert!(r.message.contains("not indexed"), "{}", r.message);
    }

    // mutation: pass the subdirectory prefix without its trailing `/`; pass it at scope `repo`.
    #[tokio::test]
    async fn scope_project_in_a_subdirectory_reads_its_own_documents_only() {
        let text = doc("spec", "active");
        let (_tmp, root) = opted_in(&[("docs/a.md", &text), ("docs-old/x.md", &text)]);
        let ctx = derived_ctx(fdt::subdirectory(&root, "docs"), &[]);

        let v = state(&ctx, json!({"timestamp": i64::MAX})).await;
        assert_eq!(listed(&v, &root), strings(&["docs/a.md"]), "{v}");
        let repo = state(&ctx, json!({"scope": "repo", "timestamp": i64::MAX})).await;
        assert_eq!(
            listed(&repo, &root),
            strings(&["docs-old/x.md", "docs/a.md"]),
            "{repo}"
        );
    }

    // The session's document is keyless, so its artifact keeps `id` (E4c2-R3 (a)) and shows which
    // rule gave it; a keyed one drops it at scope `umbrella` too.
    // mutation: give the session's own checkout `OldIds::for_root` (the worktree's own ids); mark the
    // session's own checkout foreign at scope `umbrella`.
    #[tokio::test]
    async fn a_linked_worktree_session_lists_its_own_checkout_with_the_main_checkouts_ids() {
        let (tmp, main, wt, project) = linked_worktree(&[
            (".codescout/repo.toml", "name = \"alpha\"\n"),
            ("docs/A_Doc.md", fdt::PLAN),
            ("docs/a.md", fdt::PLAN),
        ]);
        let head = json!({"timestamp": i64::MAX});

        let v = state(&derived_ctx(project.clone(), &[]), head.clone()).await;
        assert_eq!(
            artifact(&v, &wt, "docs/A_Doc.md")["id"],
            json!(id_at(&main, "docs/A_Doc.md")),
            "the session's own rule: the main checkout's id: {v}"
        );

        let beta = fdt::member(
            &fdt::base_of(&tmp),
            "beta",
            "beta",
            &[("docs/b.md", fdt::PLAN)],
        );
        let project = CurrentProject {
            umbrella: Some("u".into()),
            ..project
        };
        let ctx = fdt::umbrella_ctx(project, &[&main, &beta], &[], true);
        let v = state(&ctx, json!({"scope": "umbrella", "timestamp": i64::MAX})).await;
        assert_eq!(
            artifact(&v, &wt, "docs/A_Doc.md")["id"],
            json!(id_at(&main, "docs/A_Doc.md")),
            "{v}"
        );
        assert!(
            artifact(&v, &wt, "docs/a.md").get("id").is_none(),
            "the session's own checkout, a unique key: {v}"
        );
        assert_eq!(
            artifact(&v, &beta, "docs/b.md")["id"],
            json!(id_at(&beta, "docs/b.md")),
            "{v}"
        );
    }

    // mutation: drop `freshness_note`, or read a row of a bounded history as a fact.
    #[tokio::test]
    async fn a_bounded_history_gives_every_artifact_its_freshness_note() {
        let text = doc("spec", "active");
        let (tmp, main) = opted_in(&[("docs/a.md", &text)]);
        fdt::commit_at(&main, &[("docs/b.md", &text)], T1);
        let base = fdt::base_of(&tmp);
        let shallow = base.join("shallow");
        git(
            &base,
            &[
                "clone",
                "--quiet",
                "--depth",
                "1",
                &format!("file://{}", main.display()),
                shallow.to_str().unwrap(),
            ],
        );
        let ctx = derived_ctx(plain(&shallow), &[]);

        let v = state(&ctx, json!({"timestamp": i64::MAX})).await;
        assert_eq!(
            listed(&v, &shallow),
            strings(&["docs/a.md", "docs/b.md"]),
            "{v}"
        );
        for a in v["artifacts"].as_array().unwrap() {
            assert_eq!(a["freshness_at_as_of"], "unknown", "{v}");
            assert_eq!(a["freshness_note"], "history is bounded", "{v}");
        }
    }
}
