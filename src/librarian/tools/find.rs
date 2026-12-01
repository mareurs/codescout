use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::scope::{apply_scope, resolve_scope, Scope, ScopeApplied, UmbrellaPolicy};
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::augmentation;
use crate::librarian::filter::FilterNode;

// cap-class: RESULT_CAP artifact.find_limit — probed
pub(crate) const MAX_LIMIT: usize = 500;
// cap-class: RESULT_CAP artifact.find_offset — probed
const MAX_OFFSET: usize = 100_000;
use super::HIDDEN_STATUSES;

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    filter: Option<FilterNode>,
    /// Shortcut: equivalent to filter `{kind: {eq: value}}`. Combined with `filter` via AND.
    #[serde(default)]
    kind: Option<String>,
    /// Shortcut: equivalent to filter `{status: {eq: value}}`. Disables archived-hide default.
    #[serde(default)]
    status: Option<String>,
    #[serde(default = "default_limit")]
    limit: usize,
    #[serde(default)]
    offset: usize,
    /// Natural-language query for semantic search. Requires embedding service.
    #[serde(default)]
    semantic: Option<String>,
    #[serde(default)]
    scope: Option<Scope>,
    /// Include archived/superseded/retired rows. Ignored when the user filter
    /// already constrains `status`.
    /// `retired` covers the in-place redirect pattern (MRV `2-lane-strategy.md`):
    /// the file stays at its original path with `status: retired` and a body
    /// that forwards to the canonical successor, so incoming links keep
    /// resolving while the tracker stops showing in active listings.
    #[serde(default)]
    include_archived: bool,
    /// Filter to augmented (true) or non-augmented (false) artifacts. Omit to return all.
    #[serde(default)]
    augmented: Option<bool>,
    /// Advertised top-level in the shared `artifact` schema for `create`, and honored
    /// here too rather than discarded. `Args` cannot carry `deny_unknown_fields` — the
    /// dispatcher passes `action` through and the shared schema holds sibling actions'
    /// keys — so an advertised param absent from this struct is dropped by serde while
    /// the query still runs, at defaults, and answers with an unfiltered first page.
    /// `call()` lifts this into `filter` and reports the lift.
    /// BUG docs/issues/archive/2026-08-17-find-silently-drops-top-level-rel-path.md
    #[serde(default)]
    rel_path: Option<String>,
}

fn default_limit() -> usize {
    50
}

/// One page row plus the per-HIT data that belongs to it.
///
/// This type exists because the two facts a semantic hit carries — its distance
/// and the chunk that matched — are properties of the HIT, while everything else
/// on the page (augmentation) is a property of the ARTIFACT. They used to be
/// carried in two `HashMap<artifact_id, _>` side maps, which is only sound while
/// at most one hit per artifact reaches the page. At `max_per_artifact = 2` a
/// second hit silently overwrote the first and every item for that artifact
/// rendered the last chunk's span — a wrong `matched` on a plausible-looking
/// item, never an error. Pinned by
/// `two_chunks_of_one_artifact_keep_their_own_matched_span`.
///
/// Carrying the data on the record rather than beside it also survives the
/// read-door `retain` below by construction; a parallel `Vec` would desync
/// there, which is the same defect one refactor later.
///
/// `augmentation_by_id` stays artifact-keyed on purpose: two chunks of one
/// ledger genuinely share its augmentation, so a lookup by id is correct there
/// and a per-hit copy would only duplicate it.
pub(super) struct PageItem {
    pub(super) row: crate::librarian::preview::row::ArtifactRow,
    /// `None` on a structured page, which has no distance to report.
    pub(super) distance: Option<f32>,
    pub(super) chunk: Option<crate::librarian::derived::chunk::ChunkHit>,
    /// What a document of the checkout's derived index adds to its row (E4a-R9). Rendering reads
    /// its `updated_at_ms`, not the row's `updated_at`.
    pub(super) derived: super::find_derived::DerivedFacts,
}

fn merge_kind_status(
    filter: Option<FilterNode>,
    kind: Option<&str>,
    status: Option<&str>,
) -> Option<FilterNode> {
    let mut parts: Vec<FilterNode> = Vec::new();
    if let Some(k) = kind {
        parts.push(FilterNode::Leaf(
            [("kind".to_string(), json!({"eq": k}))]
                .into_iter()
                .collect(),
        ));
    }
    if let Some(s) = status {
        parts.push(FilterNode::Leaf(
            [("status".to_string(), json!({"eq": s}))]
                .into_iter()
                .collect(),
        ));
    }
    if let Some(f) = filter {
        parts.push(f);
    }
    match parts.len() {
        0 => None,
        1 => parts.into_iter().next(),
        _ => Some(FilterNode::And { and: parts }),
    }
}

fn combine_user_with_archived_hide(
    user: Option<FilterNode>,
    include_archived: bool,
    user_constrains_status: bool,
) -> Option<FilterNode> {
    if include_archived || user_constrains_status {
        return user;
    }
    let hide = FilterNode::Leaf(
        [("status".to_string(), json!({"nin": HIDDEN_STATUSES}))]
            .into_iter()
            .collect(),
    );
    Some(match user {
        Some(u) => FilterNode::And { and: vec![u, hide] },
        None => hide,
    })
}

/// Recursively check whether any leaf in `node` constrains the `status` field.
fn filter_mentions_status(node: &FilterNode) -> bool {
    match node {
        FilterNode::And { and } => and.iter().any(filter_mentions_status),
        FilterNode::Or { or } => or.iter().any(filter_mentions_status),
        FilterNode::Not { not } => filter_mentions_status(not),
        FilterNode::Leaf(map) => map.contains_key("status"),
    }
}

/// The pre-filled claim call for unclaimed bugs on a bug-triage page.
///
/// **Why this exists, and why it is the SECOND-best shape.**
/// `docs/issues/archive/2026-09-08-the-taken-clause-in-the-triage-query-cannot-match.md`
/// measured the `taken` field at 0 writes across 79 open bugs, and its corrected root
/// cause is *not* that the claiming protocol is unpublished. `get_guide("tracker-
/// conventions")` auto-injects the complete protocol on this very call, and two
/// sessions received it in full and still did not claim. The audience is not the
/// variable.
///
/// What changed the behaviour, both times, was a peer naming the action in the second
/// person at the moment of picking work up. That is what this reproduces: the caller's
/// **own** sessionId, already substituted, beside the specific rows it applies to.
/// The guide asks the reader to notice a general rule applies, recall their id, and
/// compose a call; this collapses all three.
///
/// `CLAUDE.md` § *Observer Blindness* ranks remedies, and this is the second rung —
/// "an unconditional policy tied to a trigger that happens anyway" — not the first,
/// "make the correct path end in a safe state". The first rung is unavailable: no tool
/// call means *"I am starting work on bug X"*, so nothing can carry the claim as a side
/// effect. Auto-stamping on any catalog edit was rejected rather than overlooked — it
/// would claim bugs a session is merely annotating, and a false `taken` names the wrong
/// session, which is this defect inverted and worse, because it stops the next reader
/// asking the peer directly.
///
/// Returns `None` when nothing is claimable, so the hint never becomes furniture on
/// pages it cannot act on — a signal present on every response is one nobody reads.
fn claim_hint(items: &[Value], self_session: Option<&str>, today: &str) -> Option<Value> {
    // The non-terminal, unheld states. `taken` is excluded because it IS the claim;
    // terminal states (`fixed`/`mitigated`/`wontfix`) are excluded because prompting a
    // claim on finished work trains the reader to dismiss the hint.
    const CLAIMABLE: [&str; 3] = ["open", "investigating", "zombie"];

    // Each bug by the reference a follow-up call takes: its `id` when the item keeps one, else
    // its `key` (a derived item drops `id` where the key addresses the document, E4c2-R3).
    let unclaimed: Vec<String> = items
        .iter()
        .filter(|i| i["kind"].as_str() == Some("bug"))
        .filter(|i| i["status"].as_str().is_some_and(|s| CLAIMABLE.contains(&s)))
        .filter_map(super::derived_read::reference_of)
        .collect();
    if unclaimed.is_empty() {
        return None;
    }

    // `<id>` stays a placeholder on purpose — the reader chooses which bug. The
    // sessionId is the part they cannot cheaply supply, so it is the part that must
    // arrive concrete.
    let sid = self_session.unwrap_or("<your-session-id>");
    let call = format!(
        "doc(action=\"update\", id=\"<id>\", patch={{\"status\": \"taken\", \"extra\": \
         {{\"claimed_by\": \"{sid}\", \"claimed_at\": \"{today}\"}}}})"
    );

    // The claim writes THREE fields; this used to print its inverse as a SENTENCE
    // ("release with status `investigating`"), which names one of them and leaves the
    // reader to invent the clear for the other two. `extra` writes what it is given, so
    // a wrong invention lands as DATA and never as an error — measured 2026-09-19,
    // eleven bug files released with `{"__delete__": true}` (another tool's sentinel),
    // `updated: true` every time, found only by grepping `claimed_by` afterwards.
    //
    // `null` is this server's only deletion value for an `extra` key. Printing the call
    // is what removes the invention step; saying "use null" in prose would not, because
    // the reader who needs it is composing a call, not reading a paragraph.
    // docs/issues/archive/2026-09-19-the-served-claim-hint-names-the-claim-call-and-never-the-release-call.md
    let release_call = "doc(action=\"update\", id=\"<id>\", patch={\"status\": \
                        \"investigating\", \"extra\": {\"claimed_by\": null, \
                        \"claimed_at\": null}})";

    let mut hint = serde_json::Map::new();
    hint.insert(
        "note".into(),
        json!(format!(
            "{} of these are held by nobody. If you are picking one up, claim it FIRST: a \
             peer running this same query sees `open` and cannot tell it is yours. When you \
             stop, release it with `release_call` below — it clears both fields the claim \
             wrote, and `null` is the only value that deletes one.",
            unclaimed.len()
        )),
    );
    hint.insert("unclaimed".into(), json!(unclaimed));
    hint.insert("call".into(), json!(call));
    hint.insert("release_call".into(), json!(release_call));
    // Null, never a fabricated value. `resolve_self` declines on Windows, on an
    // ambiguous pid, and when no registry row matches; each of those must read as
    // "unknown" here rather than as some other session's id.
    hint.insert("your_session_id".into(), json!(self_session));
    if self_session.is_none() {
        hint.insert(
            "how_to_find_your_session_id".into(),
            json!("This server could not resolve its own session (no matching registry row, \
                   an ambiguous parent pid, or a platform without getppid). Your id is a path \
                   component of your scratchpad directory: /tmp/claude-<uid>/<project>/<SESSION-ID>/scratchpad"),
        );
    }
    Some(Value::Object(hint))
}

/// The hints of a structured page, counted from the derived index the page came from: the page's
/// own total is the count of this scope (E4a-R9), `more_in_repo` is the index's own count
/// (E4b2-R11), and the widening hints that would compare two stores are never computed: the page
/// says `widen_to_umbrella` instead. `cat` is read for the one fact only the old catalog's reindex
/// records, `catalog_degraded`.
#[allow(clippy::too_many_arguments)]
fn build_hints(
    cat: &crate::librarian::catalog::Catalog,
    applied: &ScopeApplied,
    ws: &crate::librarian::workspace::WorkspaceConfig,
    current: Option<&crate::librarian::current_project::CurrentProject>,
    scope_fallback: bool,
    returned_count: usize,
    offset: usize,
    counts: super::find_derived::DerivedCounts,
) -> Result<Value> {
    let mut hints = serde_json::Map::new();

    if scope_fallback {
        hints.insert(
            "scope_fallback".into(),
            json!("cwd is outside all workspace roots; defaulted to scope=all"),
        );
    }

    // More matched in THIS scope than were returned on this page? The result
    // set is capped by `limit`/`offset`; without this signal an agent reads the
    // returned page as the complete set (silent-cap bug — see
    // docs/issues/archive/2026-07-10-silent-cap-missing-overflow-signals-audit.md).
    let shown_through = offset.saturating_add(returned_count);
    let more_in_scope = counts.total.saturating_sub(shown_through);
    if more_in_scope > 0 {
        hints.insert("more_in_scope".into(), json!(more_in_scope));
        hints.insert(
            "more_in_scope_hint".into(),
            json!(
                "more artifacts match in this scope than were returned; \
                 raise `limit`, page with `offset`, or narrow the filter"
            ),
        );
    }

    // `more_in_repo` is counted from the same index as the page (E4b2-R11): the matches of the
    // whole checkout less this scope's, so following `expand` to `repo` delivers it, for any
    // filter (a `key` one too). A linked worktree's index holds its own documents only, so no
    // main twin is counted there.
    if !matches!(applied.scope, Scope::Repo | Scope::All) && current.is_some() {
        let extra = counts.in_repo.saturating_sub(counts.total);
        if extra > 0 {
            hints.insert("more_in_repo".into(), json!(extra));
        }
    }

    // A project or repo scope offers the umbrella, as one call and the number of members the
    // umbrella has (E4b2-R11). The count is the length of the `[[umbrella]]` block in
    // `workspace.toml`: no git read and no failure path, so it costs the call nothing and a
    // sibling repository git cannot read cannot fail it. It is not a count of documents, and it
    // counts a member whatever store the widened call would be answered from. Scope `umbrella` and
    // `all` already read the umbrella; a project with no umbrella, or one whose umbrella the
    // widened call would refuse, has nothing to widen to. No `expand` entry: `expand` lists rungs
    // whose rows were counted, and nothing here says the umbrella holds more matches.
    if matches!(applied.scope, Scope::Project | Scope::Repo) {
        if let Some(members) = super::scope::umbrella_member_count(ws, current) {
            hints.insert(
                "widen_to_umbrella".into(),
                json!({"members": members, "call": "scope=\"umbrella\""}),
            );
        }
    }

    // The documents the caller's filter matches without the archived-hide, less the page's total
    // (`derived_page`).
    let hidden = counts.hidden_archived.unwrap_or(0);
    if hidden > 0 {
        hints.insert("hidden_archived".into(), json!(hidden));
        hints.insert(
            "include_archived_hint".into(),
            json!("pass include_archived=true to surface archived/superseded rows"),
        );
    }

    // Read the durable degraded marker `reindex.rs` persists into `catalog_meta`
    // (see docs/issues/archive/2026-08-26-catalog-reindex-fails-closed-on-embedding-error.md
    // step 2). Global, not scope-filtered — the marker is one call's aggregate
    // across every target that call walked, not a per-artifact fact, so it
    // surfaces unconditionally.
    if let Some(count_str) =
        crate::librarian::catalog::gc::get_meta(&cat.conn, "last_reindex_embed_error_count")?
    {
        let count: usize = count_str.parse().unwrap_or(0);
        if count > 0 {
            hints.insert("catalog_degraded".into(), json!(count));
            hints.insert(
                "catalog_degraded_hint".into(),
                json!(format!(
                    "the last librarian(action=\"reindex\") left {count} artifact(s) without a \
                     vector; semantic_find will not surface them until reindex succeeds cleanly"
                )),
            );
        }
    }

    // `more_in_repo` is the one rung whose rows were counted. No entry for the umbrella: its
    // count is `widen_to_umbrella`'s member count, not a match count.
    if hints.contains_key("more_in_repo") {
        hints.insert("expand".into(), json!(["scope=\"repo\""]));
    }

    Ok(Value::Object(hints))
}

/// The refusal of a semantic `find` whose derived index cannot be ranked from vectors: the context
/// has an embedder and no vector store (`cause` is `None`), or the checkout's configured vector
/// backend cannot be reached (`cause` is the reason).
fn semantic_backend_unavailable_refusal(cause: Option<&str>) -> anyhow::Error {
    let cause = cause.map_or(String::new(), |c| format!(" ({c})"));
    LibrarianRecoverableError::new(format!(
        "artifact semantic search backend unavailable — the configured vector backend \
         cannot be reached{cause}. Set `[librarian] vector_backend = \"sqlite-vec\"` (or \
         CODESCOUT_ARTIFACT_BACKEND=sqlite-vec) for the offline backend."
    ))
}

/// `e`, a semantic page's error, as the backend refusal when it says the checkout's vector backend
/// cannot be reached, and unchanged otherwise.
fn unreachable_backend_as_refusal(e: anyhow::Error) -> anyhow::Error {
    match e.downcast_ref::<super::find_semantic_derived::VectorBackendUnavailable>() {
        Some(unavailable) => semantic_backend_unavailable_refusal(Some(&unavailable.cause)),
        None => e,
    }
}

/// The `unresolved_hint` of a semantic page (E5a-R6): a derived `reindex` removes the vectors of
/// chunks that are gone from the index, so the remedy is named.
fn derived_unresolved_hint_text(unresolved: usize) -> String {
    format!(
        "{unresolved} of this query's candidate vector(s) belong to chunks that are no longer in \
         this checkout's derived index (their documents changed since they were embedded) and \
         were discarded before ranking. This count is per query, not a store total. Run \
         librarian(action=\"reindex\", scope=\"project\"): it removes the vectors of the chunks \
         that are gone and embeds the current ones."
    )
}

/// The text of `semantic_exhausted_hint`, for a semantic page that came back short.
///
/// `capped` is `SemanticPage::candidates_capped`: the search stopped at its candidate budget, so
/// farther matches may exist and the page is not the whole answer. Without it the corpus itself ran
/// out, and the page is every artifact that matches. The two must not share a sentence: the first
/// used to claim completeness for both.
fn exhausted_hint(capped: bool) -> &'static str {
    if capped {
        "the KNN candidate cap was reached before the page filled -- this page is short, but \
         farther matches may exist that it does not show. Narrow the semantic query, or list \
         with the same filter without `semantic`."
    } else {
        "the search ran out of candidates before the page filled -- this is every matching \
         ARTIFACT that exists, not a truncated page."
    }
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let mut a: Args = serde_json::from_value(args)?;
    // Repair-and-continue: fix the deterministic inverted-leaf filter mistake
    // ({op:{field,value}} -> {field:{op:value}}) in place rather than erroring,
    // so a malformed filter costs zero retry round-trips. The corrections ride
    // back in the response so the agent still learns the canonical shape.
    let mut filter_corrections = a
        .filter
        .as_mut()
        .map(crate::librarian::filter::repair_inverted_leaves)
        .unwrap_or_default();

    // Lift a top-level `rel_path` into the filter, on the same Repair-and-Continue
    // grounds as the inverted-leaf fix above: one unambiguous reading, so repair it and
    // say so. `contains`, not `eq` — the catalog stores absolute paths while responses
    // display the relative form, so `eq` on a path as displayed matches nothing (U-35).
    // Lifting here, before `is_cold_call`, is deliberate: the
    // call stops counting as a cold call (it is a filtered query).
    let mut lift_corrections: Vec<String> = Vec::new();
    if let Some(rp) = a.rel_path.take() {
        let leaf = FilterNode::Leaf(
            [("rel_path".to_string(), json!({"contains": rp.clone()}))]
                .into_iter()
                .collect(),
        );
        a.filter = Some(match a.filter.take() {
            Some(existing) => FilterNode::And {
                and: vec![existing, leaf],
            },
            None => leaf,
        });
        lift_corrections.push(format!(
            "top-level `rel_path` lifted into the filter: {{\"rel_path\": {{\"contains\": \"{rp}\"}}}}"
        ));
    }

    let is_cold_call = a.filter.is_none()
        && a.semantic.is_none()
        && a.kind.is_none()
        && a.status.is_none()
        && a.augmented.is_none();
    let limit = a.limit.min(MAX_LIMIT);
    let offset = a.offset.min(MAX_OFFSET);

    // The scope, and with it the refusal of a checkout that has not opted in
    // (`derived_checkout_for_read`), come before anything embeds a query: a structured and a
    // semantic `find` read the derived index of the checkout (scope `project` or `repo`) or of
    // the opted-in members (scope `umbrella` or `all`), and a semantic one its vector store.
    super::refuse_no_project(ctx)?;
    let (effective_scope, scope_fallback) = resolve_scope(
        a.scope,
        ctx.current_project.as_deref(),
        UmbrellaPolicy::Require,
        Scope::Project,
    )?;
    let read_scope = super::derived_scope_for_read(ctx, effective_scope, UmbrellaPolicy::Require)?;
    let (read_checkout, opted_in_members, skipped_members) = match read_scope {
        super::DerivedScope::Checkout(project) => (Some(project), None, None),
        // E4b2-R9: at scope `umbrella` (which `all` is aliased to when the project has one) a call
        // reads the indexes of the umbrella's member checkouts that
        // have opted in. A member that has not (no git, an unborn `HEAD`, no committed ignore line)
        // is skipped and named in the response (E7e-1 R5); with no member opted in the call is
        // refused. E5c-R1: a semantic call reads them too, through the members' vector stores, when
        // the context has a derived vector store and an embedder. Decided here, before the query
        // is embedded: it reads `workspace.toml` and git only.
        super::DerivedScope::Members(members) => {
            let skipped = (!members.not_opted_in.is_empty())
                .then(|| (members.not_opted_in.clone(), members.no_git.clone()));
            (None, Some(members), skipped)
        }
    };

    // Resolve semantic query → embedding vector (if requested and available). A semantic page is
    // ranked from the derived vector store, so a context without one is refused before the query
    // is embedded.
    let semantic_vec: Option<Vec<f32>> = if let Some(ref query) = a.semantic {
        match ctx.embedding.as_ref() {
            Some(svc) if ctx.derived_vectors.is_some() => {
                Some(svc.embedder.embed_query(query).await?)
            }
            Some(_) => return Err(semantic_backend_unavailable_refusal(None)),
            // Correctable by the caller — drop `semantic` and the same query runs
            // as a plain filter. Recoverable, not a hard failure that aborts
            // sibling calls (omnibus 49ee6a03, F11).
            None => {
                return Err(LibrarianRecoverableError::with_hint(
                    "semantic search requires an embedding service, which is not configured",
                    "Retry without the `semantic` param (use `filter` with a `contains` op on \
                     title/rel_path for a literal match), or configure an embedder.",
                ));
            }
        }
    } else {
        None
    };

    // Merge kind/status shortcut params into the base filter.
    let status_shortcut_set = a.status.is_some();
    let base_filter = merge_kind_status(a.filter, a.kind.as_deref(), a.status.as_deref());

    // Build augmented pre-filter if requested, then merge with user filter.
    //
    // `augmented=true` with nothing augmented ANYWHERE cannot be expressed as a
    // filter — `compile()` and `eval()` both reject an empty `in` list
    // (filter.rs::eval_and_compile_both_reject_empty_in) — so the rows are forced
    // empty further down instead. Deliberately NOT an early return: a bare
    // `{count: 0, scope: null, hints: {}}` reads identically whether nothing is
    // augmented, the scope resolved to another project, or this session opened a
    // different catalog file. Augmentation lives only in the catalog DB — no on-disk
    // form, not rebuildable by reindex — so that ambiguity is the difference between
    // "nothing to see" and "data loss". Falling through preserves the scope block,
    // the hints, and the catalog counts that tell those apart.
    // docs/issues/archive/2026-08-23-research-index-tracker-has-no-augmentation.md
    let mut no_augmentations_anywhere = false;
    let mut augmented_in_catalog: Option<usize> = None;
    let user_filter: Option<FilterNode> = if let Some(want_augmented) = a.augmented {
        let ids = {
            let cat = ctx.catalog.lock();
            augmentation::list_all_ids(&cat)?
        };
        if want_augmented {
            augmented_in_catalog = Some(ids.len());
            if ids.is_empty() {
                no_augmentations_anywhere = true;
                base_filter
            } else {
                let id_values: Vec<Value> = ids.into_iter().map(|id| json!(id)).collect();
                let in_node = FilterNode::Leaf(
                    [("id".to_string(), json!({"in": id_values}))]
                        .into_iter()
                        .collect(),
                );
                Some(match base_filter {
                    Some(f) => FilterNode::And {
                        and: vec![f, in_node],
                    },
                    None => in_node,
                })
            }
        } else if ids.is_empty() {
            // Nothing is augmented → "non-augmented" = everything; base filter unchanged.
            base_filter
        } else {
            let id_values: Vec<Value> = ids.into_iter().map(|id| json!(id)).collect();
            let nin_node = FilterNode::Leaf(
                [("id".to_string(), json!({"nin": id_values}))]
                    .into_iter()
                    .collect(),
            );
            Some(match base_filter {
                Some(f) => FilterNode::And {
                    and: vec![f, nin_node],
                },
                None => nin_node,
            })
        }
    } else {
        base_filter
    };

    let user_constrains_status = status_shortcut_set
        || user_filter
            .as_ref()
            .map(filter_mentions_status)
            .unwrap_or(false);
    // The caller's filter without the archived-hide, kept for the derived path's
    // `hidden_archived` count: `Some` exactly when the hide below is applied.
    let unhidden_filter: Option<Option<FilterNode>> =
        (!a.include_archived && !user_constrains_status).then(|| user_filter.clone());
    let base =
        combine_user_with_archived_hide(user_filter, a.include_archived, user_constrains_status);

    // `Scope::Project` is `find`'s documented default: a search surface answers
    // about the project you are in, and widening is a `scope` param away — the
    // response's `more_in_repo` hint names the next rung.
    let current = ctx.current_project.as_deref();
    let applied = apply_scope(effective_scope, &ctx.workspace, current)?;

    // E4a-R9: a structured `find` at effective scope `project` lists the checkout's committed
    // files and working tree from its derived index; at scope `repo` it lists the whole checkout
    // from the same index (E4b2-R9). A `semantic` call reads it at both only through the
    // checkout's vector store (E5a-R6, below). The page is filtered by `base`: the index holds
    // this checkout's documents only. Built here, before any catalog lock is taken: a refresh can
    // take seconds (E4a-R20).
    let derived_project = read_checkout.filter(|_| a.semantic.is_none());
    // E5a-R6: a semantic `find` at scope `project` or `repo` reads the checkout's vector store beside
    // its derived index; at scope `umbrella` or `all` it reads the members' stores
    // (`semantic_members`, below). A checkout whose store lacks vectors answers from what it has,
    // with its coverage. A checkout that has not opted in, or whose opt-in git cannot read, was
    // refused above. Decided before any catalog lock is taken.
    let derived_semantic = read_checkout.filter(|_| semantic_vec.is_some());
    let (derived_members, semantic_members) = if a.semantic.is_some() {
        (None, opted_in_members)
    } else {
        (opted_in_members, None)
    };
    let archived = match &unhidden_filter {
        Some(unhidden) => super::find_derived::ArchivedCount::Hidden(unhidden.as_ref()),
        None => super::find_derived::ArchivedCount::NotHidden,
    };
    let mut fanout_notes: Option<super::find_derived::FanoutNotes> = None;
    let mut derived_page = match (derived_project, &derived_members) {
        (Some(project), _) => Some(
            super::find_derived::derived_page(
                ctx,
                project,
                effective_scope,
                base.as_ref(),
                archived,
                limit,
                offset,
            )
            .await?,
        ),
        (None, Some(members)) => {
            let (page, notes) = super::find_derived::derived_page_scoped(
                ctx,
                members,
                base.as_ref(),
                archived,
                limit,
                offset,
            )
            .await?;
            fanout_notes = Some(notes);
            Some(page)
        }
        (None, None) => None,
    };
    let derived_counts = derived_page.as_ref().map(|page| page.counts);

    // The derived semantic page (E5a-R6): filtered by `base`, as the derived structured page is, and
    // capped at two chunks per document (BL-72).
    let mut member_coverage: Vec<super::find_semantic_derived::MemberCoverage> = Vec::new();
    let derived_semantic_page = match (&semantic_vec, derived_semantic, &semantic_members) {
        (Some(vec), Some(project), _) => Some(
            super::find_semantic_derived::semantic_page(
                ctx,
                project,
                effective_scope,
                vec,
                base.as_ref(),
                2,
                limit,
                offset,
            )
            .await
            .map_err(unreachable_backend_as_refusal)?,
        ),
        (Some(vec), None, Some(members)) => {
            let (page, notes, coverage) = super::find_semantic_derived::semantic_page_scoped(
                ctx,
                members,
                vec,
                base.as_ref(),
                2,
                limit,
                offset,
            )
            .await
            .map_err(unreachable_backend_as_refusal)?;
            fanout_notes = Some(notes);
            member_coverage = coverage;
            Some(page)
        }
        _ => None,
    };
    let semantic_scoped = semantic_members.is_some();
    let mixed_metrics = derived_semantic_page
        .as_ref()
        .is_some_and(|page| page.mixed_metrics);
    let semantic_coverage = derived_semantic_page
        .as_ref()
        .map(|page| (page.embedded, page.chunks));
    let derived_store_empty = derived_semantic_page
        .as_ref()
        .is_some_and(|page| page.store_empty);

    let (items, hints, catalog_value) = {
        let cat = ctx.catalog.lock();

        // Also on the empty-augmentation path: `total` is what distinguishes a
        // populated catalog that genuinely holds no augmentations from an empty or
        // unexpected one, and it is the reader's cheapest substrate check.
        let catalog_value: Option<serde_json::Value> = if is_cold_call || no_augmentations_anywhere
        {
            derived_page
                .as_ref()
                .map(|page| page.catalog_summary(&cat))
                .transpose()?
        } else {
            None
        };

        // Split the page: `rows` feeds the augmentation pipeline unchanged, while each hit's
        // distance and matched chunk ride ON the row rather than in a side map. Keeping
        // `ArtifactRow` free of a score is deliberate — it is the row type every read path
        // shares, and a query-relative number does not belong on a record that outlives the
        // query. `PageItem` is the wrapper that keeps the two apart without keying the second by
        // something that is not unique per hit.
        //
        // This replaces two `HashMap<artifact_id, _>` side maps that were only
        // correct while this caller passed `max_per_artifact = 1`; see `PageItem`.
        let (semantic_items, starvation, cap_suppressed, unresolved) = match derived_semantic_page {
            Some(page) => (
                Some(page.items),
                Some((
                    page.widenings as usize,
                    page.exhausted,
                    page.candidates_capped,
                )),
                page.cap_suppressed,
                page.unresolved,
            ),
            None => (None, None, 0usize, 0usize),
        };

        let mut rows: Vec<PageItem> = if no_augmentations_anywhere {
            // The "match nothing" filter the engine refuses to compile, applied here
            // instead. Everything downstream — scope, hints, catalog — still runs.
            Vec::new()
        } else if let Some(page) = derived_page.take() {
            page.items
        } else {
            semantic_items.unwrap_or_default()
        };

        // What the page held when it was filled; the read-door filter below drops rows from it,
        // and the caller is told how many (`dropped_after_page`), because a page shorter than its
        // `limit` otherwise reads as the last one.
        let page_len = rows.len();

        // A row whose file the read door refuses and which still holds values a walk took from
        // that file (an older catalog's outward link, before the next reindex clears or reclaims
        // it) is DROPPED, not just masked: its presence under a filter on those fields, under
        // the default hiding of archived statuses, or in a semantic ranking answers a question
        // about the outside file (review round 2, R2-3). A cleared row stays, with nothing to leak.
        let door = crate::librarian::read_door::ReadDoor::new(super::managed_roots(ctx));
        rows.retain(|it| crate::librarian::read_door::listing_refusal(&door, &it.row).is_none());
        let dropped_after_page = page_len - rows.len();

        // Batched, not per-row: a caller deciding "append_entry(entry_collection=…)
        // (rows) or append_entry(anchor_heading=…) (body sections)" needs this fact
        // without a separate `get` probe per candidate tracker.
        // docs/issues/archive/2026-08-16-adding-one-tracker-entry-makes-the-agent-resolve-identity-and-rendering-by-hand.md
        let row_ids: Vec<String> = rows.iter().map(|it| it.row.id.clone()).collect();
        let augmentation_by_id = augmentation::get_batch(&cat, &row_ids)?;
        // A refused row that is left (a cleared one) still withholds its snippet and title:
        // asked of the file as it is now, without opening it.

        let items: Vec<Value> = rows
            .into_iter()
            .map(|it| {
                let PageItem {
                    row: r,
                    distance,
                    chunk,
                    derived,
                } = it;
                let refusal = door.refusal(&r.abs_path);
                // `updated_at` is a value of the history CACHE (E4a-R15): milliseconds of the
                // newest `doc_history.committed_at`, `null` without history.
                let mut item = json!({
                    "id": r.id,
                    "kind": r.kind,
                    "status": r.status,
                    "title": r.title,
                    "abs_path": r.abs_path.display().to_string(),
                    "updated_at": derived.updated_at_ms,
                });
                // `key` (`null` when the file name gives none) and the `rel_path` relative to
                // the item's own checkout (E4c1-R4); no `abs_path`, and `id` only where the key
                // cannot address the document (E4c2-R3).
                if let Some(obj) = item.as_object_mut() {
                    // `shared`: another document holds the key, so at least two do.
                    let holders = if derived.shared { 2 } else { 1 };
                    super::derived_read::DocNames::new(derived.rel_path, derived.key)
                        .shared(holders)
                        .foreign(derived.foreign)
                        .put(obj);
                }
                if derived.uncommitted {
                    item["uncommitted"] = json!(true);
                }
                if let Some(repo) = derived.repo {
                    item["repo"] = json!(repo);
                }
                if let Some(e) = &refusal {
                    crate::librarian::read_door::withhold_row_fields(&mut item, e);
                }
                // Artifact-level, so an id lookup is the RIGHT shape here: two chunks of one
                // ledger share its augmentation.
                if let Some(aug) = augmentation_by_id.get(&r.id) {
                    item["entry_collection"] = json!(aug.entry_collection);
                }
                // Lower is closer, backend-scaled. Present only on the semantic
                // path, and only as a WITHIN-response comparison: it is what lets a
                // reader tell the top hit from the least-bad remainder, which the
                // response could not express at all before.
                if let Some(d) = distance {
                    if d.is_finite() {
                        item["distance"] = json!((d * 1000.0).round() / 1000.0);
                    }
                }
                // The chunk that matched, not the artifact's opening lines. On a
                // ledger those are the same thing only by accident: the preamble
                // is the one part of the file that says nothing about the entry
                // the query actually found.
                if let Some(chunk) = chunk.filter(|_| refusal.is_none()) {
                    // Bounded, and it SAYS SO when it cuts. A 2 KB chunk x a
                    // 50-item page is a 100 KB response, so the bound is not
                    // optional — but an unmarked 480-char snippet is
                    // indistinguishable from a chunk that happens to end there,
                    // which is `cluster/capped-result-presented-as-complete`. The
                    // line range travels alongside precisely so the caller can
                    // read the full span with
                    // `doc(action="get", id=…, start_line=…, end_line=…)`.
                    const SNIPPET_CHARS: usize = 480;
                    let snippet = if chunk.content.chars().count() > SNIPPET_CHARS {
                        let mut s: String = chunk.content.chars().take(SNIPPET_CHARS).collect();
                        s.push_str(
                            " … [snippet truncated — read the span with doc(action=\"get\")]",
                        );
                        s
                    } else {
                        chunk.content.clone()
                    };
                    item["matched"] = json!({
                        "start_line": chunk.start_line,
                        "end_line": chunk.end_line,
                        "entry_token": chunk.entry_token,
                        "snippet": snippet,
                    });
                    // "You are holding part 3 of 7." A hit on the fourth chunk of
                    // a long entry was previously indistinguishable from a hit on
                    // a whole short one, and the span cannot carry the difference:
                    // `end_line - start_line` describes the FRAGMENT, never the
                    // entry it came from. Emitted only when both are known — a row
                    // indexed before these columns existed reports neither, and
                    // absence must read as "unknown" rather than "part 1 of 1".
                    if let (Some(part), Some(parts)) = (chunk.entry_part, chunk.entry_parts) {
                        item["matched"]["part"] = json!(part);
                        item["matched"]["of"] = json!(parts);
                    }
                    // The recovery action, addressed by TOKEN rather than by line.
                    //
                    // The line range is the wrong handle for this and has been
                    // measurably wrong: 378 of 3,729 entry-bearing chunks publish a
                    // `start_line` that resolves to the PREVIOUS entry
                    // (docs/issues/archive/2026-09-02-chunk-line-ranges-are-body-
                    // relative-but-published-as-file-lines.md, fixed at 36afd405 —
                    // the 378/3,729 figure predates that fix). A token is
                    // resolved by `doc(action="get", heading=…)`'s fuzzy match, so
                    // it survives every edit above it — which is exactly the class
                    // of change that breaks a line number. Cheap, too: no title
                    // text, so this is ~55 chars whatever the entry is called.
                    // Named as the item names its document: the old id, or on the derived path
                    // the key where the item drops `id` for it (E4c2-R3).
                    if let Some(tok) = &chunk.entry_token {
                        item["matched"]["retrieve"] = json!(format!(
                            "doc(action=\"get\", id=\"{}\", heading=\"{tok}\")",
                            super::derived_read::reference_of(&item).unwrap_or_default()
                        ));
                    }
                }
                item
            })
            .collect();

        // Count-based hints stay off the semantic path: `more_in_repo` and friends
        // compare against a total the KNN never computed, so they would mislead.
        // But emptying the whole channel is what left starvation unreportable --
        // the widen-and-retry loop knows it is scraping the barrel and had no way
        // to say so. These two hints are KNN-native and carry no such comparison.
        //
        // BUG docs/issues/archive/2026-08-27-semantic-find-fills-the-page-past-relevance-with-no-score.md
        let mut hints = if a.semantic.is_some() {
            let mut h = serde_json::Map::new();
            if let Some((widenings, exhausted, capped)) = starvation {
                if widenings > 0 {
                    h.insert("semantic_starved".into(), json!(widenings));
                    h.insert(
                        "semantic_starved_hint".into(),
                        json!(format!(
                            "the filter excluded the nearest matches, so the KNN was widened \
                             {widenings}x to fill this page -- these are the best REMAINING \
                             rows, not necessarily close ones. Compare `distance` across items, \
                             and re-run without the filter before concluding the corpus does \
                             not cover the query."
                        )),
                    );
                }
                if exhausted {
                    h.insert("semantic_exhausted".into(), json!(true));
                    h.insert(
                        "semantic_exhausted_hint".into(),
                        json!(exhausted_hint(capped)),
                    );
                    if capped {
                        h.insert("semantic_candidates_capped".into(), json!(true));
                    }
                }
            }
            // Silent at zero, and that silence is the point: on a corpus where
            // every artifact contributed one chunk there is nothing suppressed,
            // and a hint that fired anyway would train readers to ignore it. When
            // it does fire it names a RECOVERY, not just a condition — the whole
            // artifact is one `get` away, and without this the page is a capped
            // result presented as a complete one.
            if cap_suppressed > 0 {
                h.insert("cap_suppressed".into(), json!(cap_suppressed));
                h.insert(
                    "cap_suppressed_hint".into(),
                    json!(format!(
                        "{cap_suppressed} further chunk(s) belonging to artifacts already on \
                         this page were dropped -- this page carries AT MOST TWO chunks per \
                         artifact, so an artifact answering the query in more places than that \
                         is under-represented here. Read the whole thing with \
                         doc(action=\"get\", id=…), or narrow the query if you wanted breadth."
                    )),
                );
            }
            // Also silent at zero, and for a DIFFERENT reason than the cap above:
            // zero here is the healthy steady state, so a hint that fired anyway
            // would be noise on every well-formed query. When it fires it names a
            // store/reader GRAIN MISMATCH, which is not something the caller can
            // fix by rephrasing — it is an operator-facing fact, so the hint says
            // where to look rather than what to retype.
            if unresolved > 0 {
                h.insert("unresolved".into(), json!(unresolved));
                h.insert(
                    "unresolved_hint".into(),
                    json!(derived_unresolved_hint_text(unresolved)),
                );
            }
            Value::Object(h)
        } else {
            let counts = derived_counts
                .ok_or_else(|| anyhow::anyhow!("a structured find reads a derived page"))?;
            build_hints(
                &cat,
                &applied,
                &ctx.workspace,
                current,
                scope_fallback,
                items.len(),
                offset,
                counts,
            )?
        };

        // Silent at zero: a page that dropped nothing is the common case, and a hint on every
        // query would be ignored. Both paths drop a row after the page was cut when the read door
        // refuses its file.
        if dropped_after_page > 0 {
            hints["dropped_after_page"] = json!(dropped_after_page);
            hints["dropped_after_page_hint"] = json!(format!(
                "{dropped_after_page} row(s) were dropped after this page was filled (a row the \
                 read door refuses), so the page may be shorter than `limit` without being the \
                 last one. Do not read a short page as the end of the results: more rows may \
                 match."
            ));
        }

        (items, hints, catalog_value)
    };

    let mut response = serde_json::json!({
        "count": items.len(),
        "items": items,
        "scope": applied.to_json(),
        "hints": hints,
    });
    if let Some(cat_val) = catalog_value {
        response["catalog"] = cat_val;
    }
    // E5a-R6: a derived semantic page carries the coverage of the checkout's store, and names the
    // remedy when the store lacks vectors for some chunks under the current model: those chunks
    // are left out of the page or ranked by an earlier model's vector, so a short or empty page is
    // not the checkout's whole answer (negative results name their scope, ADR 2026-08-27). Silent
    // when every chunk is embedded.
    if let Some((embedded, chunks)) = semantic_coverage {
        response["semantic_coverage"] = json!({"embedded": embedded, "chunks": chunks});
        if semantic_scoped {
            response["semantic_coverage_members"] = json!(member_coverage
                .iter()
                .map(
                    |c| json!({"checkout": c.checkout, "embedded": c.embedded, "chunks": c.chunks})
                )
                .collect::<Vec<_>>());
        }
        let (whose, remedy_scope) = if semantic_scoped {
            ("the answering member checkouts'", "umbrella")
        } else {
            ("this checkout's", "project")
        };
        if embedded < chunks {
            response["hints"]["semantic_coverage_hint"] = json!(format!(
                "{embedded} of the {chunks} chunks of {whose} derived index have a \
                 vector made by the current embedding model in its vector store; the other {} \
                 have none, so this page either leaves them out or ranks them by a vector an \
                 earlier embedding model made. Run librarian(action=\"reindex\", \
                 scope=\"{remedy_scope}\") to embed them under the current model.",
                chunks - embedded
            ));
        }
        // A store that answers no candidate while the markers record embedded chunks has lost
        // its vectors (a wiped volume, a deleted collection): the empty page is the store's, not
        // the corpus's, and a plain reindex trusts the markers and embeds nothing. Silent when
        // the store answered or when no chunk is marked (the coverage hint speaks there).
        if derived_store_empty && embedded > 0 {
            let scope = match effective_scope {
                Scope::Repo => "repo",
                Scope::Umbrella | Scope::All => "umbrella",
                _ => "project",
            };
            response["hints"]["semantic_store_empty_hint"] = json!(format!(
                "{whose} derived vector store returned no vector for this semantic \
                 search (scope `{scope}`), though its markers record {embedded} of the {chunks} \
                 chunks as embedded under the current embedding model: the page is empty because \
                 the store holds no vectors, not because no document matches. A plain reindex \
                 trusts the markers and embeds nothing; run librarian(action=\"reindex\", \
                 scope=\"{remedy_scope}\", reembed=true) to re-embed every chunk into the store."
            ));
        }
        if mixed_metrics {
            response["hints"]["semantic_mixed_metrics_hint"] = json!(
                "the member checkouts of this scope keep their vectors in stores that measure \
                 distance differently, so the `distance` of one member's item cannot be compared \
                 with another's: this page lists the members' items by rank, the closest of each \
                 member first, then the second of each, and not by distance. Within one \
                 `repo` the order is by distance."
            );
        }
    }
    // E7e-1 R5: an umbrella answered without the members that have not opted in names them, by
    // repo name (a member with no git by its directory name), with one remedy line.
    if let Some((names, no_git)) = skipped_members {
        super::find_derived::mark_skipped_members(&mut response, &names, &no_git);
    }
    // E4b2-R10: a member left out of the page by the deadline or a failure makes the answer
    // partial, and the hints name those members and the scope the counts cover (negative results
    // name their scope, ADR 2026-08-27). Silent when every member answered.
    if let Some(partial) = fanout_notes.as_ref().and_then(|n| {
        if semantic_scoped {
            n.partial_hints_covering(
                "`count`, the items, `semantic_coverage` and `semantic_coverage_members`",
            )
        } else {
            n.partial_hints()
        }
    }) {
        super::find_derived::mark_partial(&mut response, partial);
    }
    // `augmented=true` matched nothing, but the catalog DOES hold augmentations —
    // they are simply outside the filter or the scope. Say the count out loud: it is
    // the single fact that separates "these were destroyed" from "you are not looking
    // where they live", and without it a zero here is indistinguishable from loss.
    // On 2026-08-23 this exact shape — count 0 with a populated scope block — was read
    // as repo-wide augmentation loss and filed high-severity; the rows had been present
    // since 2026-07-05 throughout.
    // docs/issues/archive/2026-08-23-research-index-tracker-has-no-augmentation.md
    if let Some(total) = augmented_in_catalog {
        if total > 0 && response["count"] == 0 {
            response["hints"]["augmented_present_but_out_of_scope"] = serde_json::json!({
                "augmented_in_catalog": total,
                "note": format!(
                    "This catalog holds {total} augmented artifact(s) — none matched this \
                     query. That is a filter/scope result, NOT evidence that augmentations \
                     were lost. Reconcile the `scope` block above against the project you \
                     meant, and widen with scope=\"repo\"/\"umbrella\" before concluding loss."
                ),
            });
        }
    }
    if no_augmentations_anywhere {
        response["hints"]["augmented_zero_is_catalog_wide"] = serde_json::json!({
            "note": "No artifact in this catalog carries an augmentation, at any scope — \
                     so this zero is catalog-wide, not a limit of the scope you queried.",
            "before_concluding_loss": "Augmentation lives only in the catalog DB and has no \
                     on-disk form, so reindex cannot rebuild it — and a zero here looks the \
                     same whether augmentations were destroyed or this session simply opened \
                     a different catalog file. Read `catalog.total` and the `scope` block \
                     above to tell those apart before reporting data loss.",
        });
    }
    // Two independent repairs can fire, and each needs its own explanation — a lift
    // reported under the inverted-leaf hint would tell the caller to fix a shape they
    // never wrote.
    let inverted_fired = !filter_corrections.is_empty();
    let lift_fired = !lift_corrections.is_empty();
    filter_corrections.extend(lift_corrections);
    if !filter_corrections.is_empty() {
        let mut hint = String::new();
        if inverted_fired {
            hint.push_str("Filter leaf shape is {field: {op: value}}, not {op: {field, value}}. ");
        }
        if lift_fired {
            hint.push_str(
                "`rel_path` is a create-time param; on find it was read as a \
                 filter clause. Pass filter={\"rel_path\": {\"contains\": …}} directly \
                 next time. ",
            );
        }
        hint.push_str("The query ran as corrected; use the canonical form next time.");
        response["corrections"] = serde_json::json!({
            "filter": filter_corrections,
            "hint": hint,
        });
    }
    // The claim nudge. Placed last so it reads after the result, at the moment a
    // reader is choosing a row — which is the timing the whole mechanism rests on.
    // Resolved per call rather than cached: the registry is written by other processes
    // and a session's row can appear or move between calls.
    if let Some(items) = response["items"].as_array() {
        let home = crate::platform::home_dir();
        let registry = home.map(|h| {
            crate::librarian::session_registry::SessionRegistry::load(
                &crate::librarian::session_registry::default_profile_dirs(&h),
            )
        });
        let self_session = registry
            .as_ref()
            .and_then(|r| r.resolve_self(crate::tools::rendezvous::parent_pid() as i64));
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        if let Some(hint) = claim_hint(items, self_session, &today) {
            response["hints"]["claimable"] = hint;
        }
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bug_item(id: &str, status: &str) -> serde_json::Value {
        serde_json::json!({"id": id, "kind": "bug", "status": status, "title": "t"})
    }

    #[test]
    fn claim_hint_is_absent_for_a_non_bug_query() {
        let items = vec![serde_json::json!({"id": "a", "kind": "tracker", "status": "active"})];
        assert!(claim_hint(&items, Some("sid-mine"), "2026-09-08").is_none());
    }

    #[test]
    fn claim_hint_is_absent_when_every_returned_bug_is_already_claimed() {
        let items = vec![bug_item("a", "taken"), bug_item("b", "taken")];
        assert!(
            claim_hint(&items, Some("sid-mine"), "2026-09-08").is_none(),
            "nothing is claimable, so the hint would be noise on every future query"
        );
    }

    #[test]
    fn claim_hint_is_absent_for_terminal_bugs() {
        // `fixed`/`wontfix` are done. Prompting a claim on them would train the reader
        // to dismiss the hint, which is how a signal stops being read.
        let items = vec![bug_item("a", "fixed"), bug_item("b", "wontfix")];
        assert!(claim_hint(&items, Some("sid-mine"), "2026-09-08").is_none());
    }

    #[test]
    fn claim_hint_prefills_the_callers_own_session_id_and_names_the_unclaimed_ids() {
        // The whole point: the guide already documents this call in full and two sessions
        // read it without acting. What this adds is the caller's OWN id, already
        // substituted, beside the specific rows it applies to -- address, specificity and
        // timing, which is the only difference the evidence identified.
        let items = vec![
            bug_item("a", "open"),
            bug_item("b", "taken"),
            bug_item("c", "investigating"),
        ];
        let hint = claim_hint(&items, Some("sid-mine"), "2026-09-08").expect("hint expected");
        let call = hint["call"].as_str().unwrap();
        assert!(
            call.contains("sid-mine"),
            "caller's id must be substituted: {call}"
        );
        assert!(
            call.contains("2026-09-08"),
            "claimed_at must be filled: {call}"
        );
        // `<id>` legitimately stays a placeholder -- the reader picks WHICH bug. The
        // session id is the part they cannot cheaply supply, so that is the part that
        // must arrive concrete.
        assert!(
            !call.contains("<your-session-id>"),
            "the session placeholder must be gone when the id is known: {call}"
        );
        let ids: Vec<&str> = hint["unclaimed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["a", "c"], "taken row must be excluded");
    }

    #[test]
    fn claim_hint_degrades_to_a_placeholder_rather_than_inventing_a_session_id() {
        // `resolve_self` returns None on Windows, on an ambiguous pid, and when no row
        // matches. The hint must still fire -- the rows really are unclaimed -- but it
        // must never emit a sessionId, because a wrong `claimed_by` makes `taken` name
        // the wrong session, which is the defect this exists to fix, inverted.
        let items = vec![bug_item("a", "open")];
        let hint = claim_hint(&items, None, "2026-09-08").expect("hint still expected");
        let call = hint["call"].as_str().unwrap();
        assert!(
            call.contains("<your-session-id>"),
            "must be an obvious placeholder, not a guess: {call}"
        );
        assert!(
            hint["your_session_id"].is_null(),
            "an unknown id must be null, never a fabricated value"
        );
        assert!(
            hint["how_to_find_your_session_id"].is_string(),
            "a placeholder the reader cannot resolve is worse than no hint"
        );
    }

    // mutation: return the same text for both states; claim completeness in the capped one.
    #[test]
    fn the_exhausted_hint_claims_completeness_only_when_the_corpus_ran_out() {
        let ran_out = exhausted_hint(false);
        assert!(
            ran_out.contains("every matching ARTIFACT that exists"),
            "{ran_out}"
        );
        let capped = exhausted_hint(true);
        assert!(!capped.contains("every matching"), "{capped}");
        assert!(capped.contains("farther matches may exist"), "{capped}");
        assert!(
            capped.contains("without `semantic`"),
            "names the recovery: {capped}"
        );
    }
}
