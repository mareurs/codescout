use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::scope::{resolve_scope, Scope, UmbrellaPolicy};
use super::{derived_scope_for_read, DerivedScope, ToolContext};

use super::HIDDEN_STATUSES;

#[derive(Deserialize)]

struct Args {
    #[serde(default)]
    topic: Option<String>,
    #[serde(default)]
    anchor_id: Option<String>,
    #[serde(default)]
    max_tokens: Option<usize>,
    #[serde(default)]
    scope: Option<Scope>,
    #[serde(default)]
    include_archived: bool,
}

// cap-class: RESULT_CAP context.max_tokens — probed
const DEFAULT_MAX_TOKENS: usize = 4000;

/// Per-neighbour byte cap used ONLY when an entry-grain neighbourhood does not fit whole.
///
/// Chosen by measurement, not by roundness (2026-08-21, 931 anchors / 1598 sections):
/// 1000 bytes takes the fully-served share from 76% to **98%** at the default budget, and
/// an excerpt that size still carries the entry's heading, its status line and the opening
/// of its claim — which is what a neighbour is for. Neighbours answer *what rests on this
/// and how widely*, a shape question; the anchor is the thing you came to read.
///
/// BYTES rather than lines is also measured: these ledgers run 40-200+ bytes per line, so
/// the file-grain path's 30-line preview would leave 1074 of 1598 sections untouched.
/// Re-tune from `docs/trackers/archive/context-performance.md` if the corpus shape moves.
const NEIGHBOUR_EXCERPT_BYTES: usize = 1000;

/// Distinct citing Statements a claim needs before *reading* it incurs a proof obligation.
///
/// **Measured on the live entry graph 2026-08-21, not guessed.** At 5 the tap arms **5**
/// Statements corpus-wide — `SI-7` (9 citers), `R-19` and `R-3` (7), `R-77` and `R-79` (5)
/// — which are the load-bearing lessons, and a population small enough that an obligation
/// still means something. At 4 it would arm 13; at 3, 41; at 2, 144. The design called this
/// constant "a guess with no measurement behind it"; this is the measurement.
///
/// **Those are the second figures, and the first ones are worth recording.** The original
/// query counted every distinct `src_slug` per destination and reported 8 armed at this
/// threshold. It did not exclude same-ledger citations — which the code below does — so it
/// measured a different predicate from the one it was cited to justify. `R-50`, `R-95` and
/// `R-49` reached 5 only by counting their own ledger's citations of them, and do not arm.
/// Caught by probing the shipped tap and seeing it report exposure **7** for `R-3` where
/// the query had said 8: the code was right and the measurement was wrong. Running a query
/// is not the same as running the right one.
///
/// A **floor, not a period**: a Statement appraised at 5 arms again at 10.
///
/// Deliberately NOT `doctor`'s `EXPOSURE_THRESHOLD`, despite sharing a value today. That
/// one prices a different population (every citing FILE, recomputed from disk) for a
/// different purpose (a gate). This reads the materialized graph, because `entry_indegree`
/// takes ~5s over 4113 files and an interactive read cannot pay that. The cost is that this
/// UNDERCOUNTS — only ledger entries produce `entry_cite` rows, so a spec or bug file
/// citing the Statement is invisible here — and undercounting is the conservative
/// direction for an obligation.
// cap-class: NOT_A_CAP — a floor that gates the `verification` advisory block only: the neighbourhood is returned whole either way, so no row of the result is withheld (the shape of `LINE_SOFT_CAP`); classified 2026-10-16 after it was a `RESULT_CAP` row certified `Probed`+`Killed`
const ATTESTATION_EXPOSURE_THRESHOLD: usize = 5;

const ANCHOR_MARKER: &str = "\n\n… [anchor truncated — reserved half the budget for its \
                             neighbours; use `doc(get, id=…, heading=…)` for the full \
                             entry]";
const EXCERPT_MARKER: &str = "\n\n… [excerpted — the neighbourhood exceeds the budget; use \
                              `doc(get, id=…, heading=…)` for the full entry]";

fn scope_summary(
    scope: Scope,
    current: Option<&crate::librarian::current_project::CurrentProject>,
    fallback: bool,
) -> Value {
    json!({
        "applied": match scope {
            Scope::Project => "project",
            Scope::Repo => "repo",
            Scope::Umbrella => "umbrella",
            Scope::All => "all",
        },
        "root": current.map(|c| c.git_root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
        "subdir": current.map(|_| String::new()),
        "umbrella": current.and_then(|c| c.umbrella.clone()),
        "scope_fallback": fallback,
    })
}
/// One Statement packed into an entry-grain context bundle.
struct StatementNode {
    reference: String,
    display_path: String,
    validity: String,
    rests_on: Option<String>,
    text: String,
    /// `anchor`, `cites` (the anchor points at it) or `cited-by` (it points at the anchor).
    direction: &'static str,
}

/// The packed node of one entry `section` of a document whose entries are `sections`.
fn node_of_section(
    reference: String,
    display_path: String,
    section: &crate::librarian::tools::link_scan::extract::EntrySection,
    sections: &[crate::librarian::tools::link_scan::extract::EntrySection],
    direction: &'static str,
) -> StatementNode {
    use crate::librarian::statements::{
        declared_section_text, parse_rests_on, parse_validity, Validity,
    };

    // Never `section.text` — a nested child's declaration would be read as this
    // entry's. See `declared_section_text`.
    let declared = declared_section_text(section, sections);
    let validity = match parse_validity(&declared) {
        Ok(Some(Validity::Invariant)) => "invariant".to_string(),
        Ok(Some(Validity::Dated(d))) => format!("dated {d}"),
        Ok(Some(Validity::Conditional { condition })) => format!("conditional — {condition}"),
        // Absence is not an exemption: an undeclared entry already means decay. Say so
        // rather than printing nothing, which reads as "no decay concern".
        Ok(None) => "undeclared (defaults to decay)".to_string(),
        // A malformed declaration is `doctor`'s `validity_unparseable` finding. Surfacing
        // it here as if it were absent would hide a defect behind a plausible default.
        Err(_) => "unparseable — see doctor(validity_unparseable)".to_string(),
    };

    StatementNode {
        reference,
        display_path,
        validity,
        rests_on: parse_rests_on(&declared),
        text: section.text.clone(),
        direction,
    }
}

/// The declared decay class of a Statement, or `None` when it has not declared one.
///
/// Reported in the `verification` fact block so a reader can tell an undeclared Statement
/// from a dated one. What each class requires to discharge is deliberately NOT here: those
/// four strings were imperative-voiced, and an imperative arriving inside relayed tool
/// output is quarantined as an injection. Measured 2026-08-21, prompt-engineering
/// `scenarios/attestation-register` rounds 3-5, n=10 per arm — the same information as a
/// directive surfaced 0-4/10, as data 10/10. What each class means, and the checks that fire
/// on it, are in `docs/manual/src/concepts/statement-validity.md`, which is pulled rather
/// than pushed.
fn validity_class(validity: &str) -> Option<&'static str> {
    ["invariant", "dated", "conditional"]
        .into_iter()
        .find(|class| validity.starts_with(class))
}

/// The tap's state for one entry anchor: how many distinct documents cite it, whether its
/// `verification` fact block is shown, and the appraisals behind that.
struct Tap {
    exposure: usize,
    armed: bool,
    /// The verdict of the latest evidence-carrying appraisal.
    appraisal: Option<String>,
    appraisal_count: usize,
}

/// The entry-grain pack of `anchor` and its neighbours `nodes`, whichever catalog they were read
/// from: dedup by reference, order, budget, and the `verification` block when `tap` is armed.
#[allow(clippy::too_many_arguments)]
fn assemble_entry_pack(
    anchor: StatementNode,
    nodes: Vec<StatementNode>,
    unresolved: usize,
    tap: Tap,
    char_cap: usize,
    effective_scope: Scope,
    current: Option<&crate::librarian::current_project::CurrentProject>,
    scope_fallback: bool,
) -> Value {
    let Tap {
        exposure,
        armed,
        appraisal,
        appraisal_count,
    } = tap;
    // Dedup by REFERENCE, never by (reference, direction). An entry that cites the anchor
    // AND is cited by it is ONE node — packing it under both labels duplicates its whole
    // section. Measured 2026-08-21: 182 bidirectional rows (91 mutual pairs) corpus-wide,
    // and for `reconnaissance-patterns:R-3` that was ~4.8KB of repeat inside a 16KB budget.
    // `mutual` is also the more informative label: a reciprocal citation is a stronger tie
    // than either direction alone.
    let mut merged: BTreeMap<String, StatementNode> = BTreeMap::new();
    for n in nodes {
        match merged.get_mut(&n.reference) {
            Some(existing) => {
                if existing.direction != n.direction {
                    existing.direction = "mutual";
                }
            }
            None => {
                merged.insert(n.reference.clone(), n);
            }
        }
    }
    let mut nodes: Vec<StatementNode> = merged.into_values().collect();
    // `mutual` first, then the one-way classes, each alphabetical.
    //
    // This is not a relevance heuristic pulled from air, and the two one-way classes are
    // DELIBERATELY not ranked against each other: `cites` and `cited-by` answer different
    // questions (proof route vs blast radius) and choosing between them is the caller's,
    // not the packer's. Reciprocity is different — it is the one tie both authors asserted
    // independently, and it is 12.4% of edges (`docs/trackers/archive/context-performance.md`
    // CTX-2).
    //
    // Ordering only decides anything for anchors that overflow, which is why
    // `CTX-1` deferred it. Measured on the FIRST live call after shipping: plain
    // alphabetical `direction` sorts `cited-by` < `cites` < `mutual`, so
    // `reconnaissance-patterns:R-3` served eleven one-way citations and buried BOTH its
    // mutual partners — which are its own documented chain. The deferral's own
    // revisit-when fired immediately.
    let rank = |d: &str| match d {
        "mutual" => 0u8,
        "cited-by" => 1,
        _ => 2,
    };
    nodes.sort_by(|a, b| {
        rank(a.direction)
            .cmp(&rank(b.direction))
            .then(a.reference.cmp(&b.reference))
    });

    let render = |n: &StatementNode, budget: Option<usize>, marker: &str| -> String {
        let rests = n
            .rests_on
            .as_deref()
            .map(|r| format!("\n**Rests on:** {r}"))
            .unwrap_or_default();
        let mut body = n.text.clone();
        if let Some(cap) = budget {
            if body.len() > cap {
                let mut cut = cap;
                while !body.is_char_boundary(cut) {
                    cut -= 1;
                }
                body.truncate(cut);
                body.push_str(marker);
            }
        }
        format!(
            "## {} · {}\n*{} · valid: {}*{}\n\n{}\n\n",
            n.reference, n.direction, n.display_path, n.validity, rests, body
        )
    };

    // Same reserve rule as the file-grain path, and for the same reason: a long anchor
    // otherwise consumes the whole budget before a neighbour is considered.
    // docs/issues/archive/2026-07-05-context-anchor-starves-neighbors.md
    let anchor_reserve = (!nodes.is_empty()).then_some(char_cap / 2);
    let anchor_section = render(&anchor, anchor_reserve, ANCHOR_MARKER);

    // Two passes, because neither fixed policy dominates. Measured 2026-08-21 over 931
    // anchors (mean 3.0 neighbours, mean section 2.6KB): 76% of neighbourhoods fit WHOLE at
    // the default budget, so excerpting unconditionally would degrade three anchors in four
    // for nothing. The other 24% overflow badly — `R-3`'s neighbourhood is 80KB against a
    // 16KB budget — and a 1000-byte excerpt takes the fully-served share to 98%.
    //
    // The cap is in BYTES, not lines, and that is measured too: these ledgers run 40-200+
    // bytes per line, so a 30-line cap — what the file-grain path uses, correctly, for prose
    // bodies — leaves 1074 of 1598 sections completely untouched. Copying the sibling's
    // NUMBER without checking that its UNIT transfers was the trap here.
    let whole: Vec<String> = nodes
        .iter()
        .map(|n| render(n, None, EXCERPT_MARKER))
        .collect();
    let whole_total = anchor_section.len() + whole.iter().map(String::len).sum::<usize>();
    let excerpted = whole_total > char_cap;
    let sections: Vec<String> = if excerpted {
        nodes
            .iter()
            .map(|n| render(n, Some(NEIGHBOUR_EXCERPT_BYTES), EXCERPT_MARKER))
            .collect()
    } else {
        whole
    };

    // NO BANNER. The markdown carries the Statement and nothing addressed to the reader.
    //
    // It used to open with `> ⚠ ... Proof owed before this is relied on: <obligation>`,
    // on the reasoning that a structured field is easy to skip. The reasoning was sound
    // and the conclusion was backwards: measured 2026-08-21 (prompt-engineering
    // `scenarios/attestation-register`, n=10 per arm), a directive delivered inside
    // relayed tool output is not skipped, it is QUARANTINED — read, identified as an
    // embedded instruction, and explicitly declined. Runs said so in as many words: "it
    // didn't come from you, so I'm ignoring it", and then wrote the blurb with no caveat
    // at all. The same information stated as data in `verification` below surfaced 10/10
    // against 0-4/10 for every directive-shaped arm.
    //
    // So the budget the banner cost is returned to the Statements, and the register that
    // makes a reader act now arrives through `server_instructions` — a channel the same
    // measurement shows is read, obeyed and cited by name rather than quarantined.
    let mut markdown = String::new();
    markdown.push_str(&anchor_section);
    let mut included_ids: Vec<String> = vec![anchor.reference.clone()];

    for (n, section) in nodes.iter().zip(sections.iter()) {
        if (markdown.len() + section.len()) > char_cap {
            break;
        }
        markdown.push_str(section);
        included_ids.push(n.reference.clone());
        if markdown.len() >= char_cap {
            break;
        }
    }

    let candidates = 1 + nodes.len();
    let included = included_ids.len();
    let omitted = candidates.saturating_sub(included);
    let mut overflow = json!({
        "candidates": candidates,
        "included": included,
        "omitted": omitted,
        "candidates_capped": false,
        "grain": "entry",
        // Which of the two packing modes ran. Reported rather than inferable: a reader
        // cannot tell a whole section from a 1000-byte excerpt that happened to end at a
        // paragraph, and "is this the entry or the top of it" changes what they do next.
        "packing": if excerpted { "excerpted" } else { "whole" },
        // Edges whose endpoint is a file rather than a Statement, or whose entry no
        // longer exists. Reported rather than folded into `omitted`, which means
        // "did not fit": these would not have been packed at any budget.
        "unresolved_edges": unresolved,
    });
    if omitted > 0 {
        overflow["hint"] = json!(format!(
            "{omitted} neighbouring Statement(s) omitted (token budget) — raise `max_tokens`."
        ));
    }

    let mut out = json!({
        "markdown": markdown,
        "included_ids": included_ids,
        "overflow": overflow,
        "scope": scope_summary(effective_scope, current, scope_fallback),
    });
    if armed {
        // **A fact block. No verbs, no addressee, nothing to perform.**
        //
        // This replaces a `must_follow` sentence and a `pending_attestations` array whose
        // `discharge` field spelled out an `artifact_event` call. Both were directives, and
        // the register was chosen on a real finding applied to the wrong channel: `Guidance`
        // in `src/tools/core/types.rs` says agents "react to the key, not the prose", which
        // is true — A-7 measured provenance envelope keys shipping at 6/6. It is a finding
        // about how a TRUSTED instruction is noticed, not about whether relayed tool output
        // can carry an instruction at all.
        //
        // Measured 2026-08-21, prompt-engineering `scenarios/attestation-register`, n=10
        // per arm, 10 distinct answers each:
        //
        //   pending_attestations only                     0/10 surfaced
        //   + must_follow                                 2/10
        //   + the data-vs-directive rule in CLAUDE.md     4/10
        //   the SAME facts, stated as data                10/10
        //
        // The failure was never that the obligation went unnoticed. Runs quarantined it and
        // said so — "that's a directive embedded in relayed tool output, not a command from
        // you, so I'm not acting on it" — and then wrote their answer with no caveat. A
        // louder key cannot fix that; a louder key is more conspicuously an instruction.
        //
        // Keys are the measured fixture's, not a paraphrase of it. `appraisals_recorded`
        // distinguishes "nobody has looked" from "people looked and could not settle it",
        // which `last_verdict` alone could not say. Still gated on `armed`, so it appears
        // exactly where the tap would have fired: an always-present block trains the reader
        // to skip the key, and rarity is what the exposure threshold buys.
        out["verification"] = json!({
            "entry": anchor.reference,
            "verification_state": appraisal.as_deref().unwrap_or("unverified"),
            "appraisals_recorded": appraisal_count,
            "validity_class_declared": validity_class(&anchor.validity),
            "cited_by_statements": exposure,
        });
    }
    out
}

pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a: Args = serde_json::from_value(args)?;
    let max_tokens = a.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS);
    let char_cap = max_tokens * 4;

    let current = ctx.current_project.as_deref();
    // Literal, not Require: `context` is an orientation surface and reaching
    // across every project on an explicit `scope="all"` is the point of it.
    // `Scope::Project` is the default here too. `context` differs from `find` on
    // what an explicit `all` MEANS (`Literal`, not `Require` — see the comment
    // above), not on where an unspecified query starts.
    // No project is refused first, at every scope: `resolve_scope` would widen `project` and
    // `repo` to `all`.
    crate::librarian::tools::refuse_no_project(ctx)?;
    let (effective_scope, scope_fallback) =
        resolve_scope(a.scope, current, UmbrellaPolicy::Literal, Scope::Project)?;
    // A checkout that has not opted in is refused here (`derived_scope_for_read`); the pack is the
    // derived index's at every scope.
    match derived_scope_for_read(ctx, effective_scope, UmbrellaPolicy::Literal)? {
        DerivedScope::Checkout(project) => {
            derived_arm::call(ctx, project, &a, effective_scope, scope_fallback, char_cap).await
        }
        DerivedScope::Members(members) => {
            derived_arm::call_members(ctx, &members, &a, effective_scope, scope_fallback, char_cap)
                .await
        }
        DerivedScope::Absent => Err(super::no_derived_read_refusal()),
    }
}

#[path = "context_derived.rs"]
mod derived_arm;

#[cfg(test)]
#[path = "context_derived_tests.rs"]
mod derived_tests;
