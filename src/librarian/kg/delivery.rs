//! Post-S2 priority-budgeted Knowledge Graph path-delivery planner & formatter (§ 8.1).
//!
//! Protected by [`S2_KG_DELIVERY_ENABLED`] (`false` during S2's blind measurement window; see
//! `2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit`). Do not wire into
//! `src/engines/emitters.rs` or `src/cli/boxes/at.rs` until S2 closes or reaches `150/150`.
//!
//! Priority tiers across the KG for a touched `rel_path` (and optional touched `symbols`):
//! 1. **Tier 1:** Active normative conflicts (`CONFLICT`) anchored on `rel_path` (symbol match
//!    before file match).
//! 2. **Tier 2:** `in_force` symbol-matched `judged` entries (`law`, `decision`, `memory`,
//!    `gotcha`, `fragment`), fresh before suspect (with suspect reason noted).
//! 3. **Tier 3:** 1-hop upstream `rests_on` `in_force` ADRs/laws of entries anchored on `rel_path`
//!    (even when the upstream ADR anchors a different file).
//! 4. **Tier 4:** File-level anchored live entries and live `docs/superpowers/{specs,plans}`
//!    documents.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use super::datalog::{evaluate_kg, DocFact, KgDerived, KgInput};
use super::hydrate::load_kg_input_readonly;
use super::overlay::{query_peer_path_collisions_readonly, OverlayContext, PeerPathCollision};
use crate::librarian::lifecycle::anchor::document::in_scope as is_spec_or_plan_doc;
use crate::librarian::lifecycle::anchor::parse_target;
use crate::librarian::lifecycle::timeline::load::WorktreeHasher;
use crate::librarian::lifecycle::timeline::{anchor_list_reasons, is_in_force_status};
use crate::librarian::read_door;

/// Guardrail flag keeping the live `anchored-entries` emitter untouched while S2 runs.
pub const S2_KG_DELIVERY_ENABLED: bool = false;

/// Hard byte ceiling (`<= 2,048 B`) for one rendered post-S2 KG path-delivery block.
// cap-class: NOT_A_CAP — bounds the post-S2 anchored KG hint block; the tool result it follows reaches the caller whole, and overflowed items stay unstamped for the next call
pub const POST_S2_PATH_DELIVERY_CAP: usize = 2048;

/// Maximum characters of an entry/document title kept on one rendered delivery line.
// cap-class: NOT_A_CAP — bounds title preview length inside an advisory hint line; the entry address and key are always printed whole
const DELIVERY_TITLE_MAX: usize = 72;

/// Maximum characters of a suspect reason preview inside a delivery line.
// cap-class: NOT_A_CAP — bounds the suspect reason snippet inside an advisory hint line; `codescout box <box> show <key>` shows the full chain
const SUSPECT_REASON_MAX: usize = 64;

/// Priority tier of one path-delivery candidate (lower variant sorts earlier).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeliveryTier {
    /// Tier 1: Active normative conflict (`CONFLICT`) anchored on `rel_path`.
    ActiveConflict = 1,
    /// Tier 2: `in_force` symbol-matched `judged` entry (`law`, `decision`, `memory`, `gotcha`, `fragment`).
    SymbolJudged = 2,
    /// Tier 3: 1-hop upstream `rests_on` `in_force` judged entry of an entry anchored on `rel_path`.
    UpstreamRestsOn = 3,
    /// Tier 4: File-level anchored entry or live `docs/superpowers/{specs,plans}` document.
    FileAnchored = 4,
}

/// Structured result of planning and packing one path-delivery emission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathDeliveryResult {
    /// Rendered block (`<= POST_S2_PATH_DELIVERY_CAP` bytes), or `None` when nothing new is due.
    pub rendered_block: Option<String>,
    /// Ledger keys (`anchored:<coll>/<key>` or `anchored:<doc>`) packed into `rendered_block`.
    pub stamped_keys: Vec<String>,
    /// Count of remaining due items deferred unstamped to the next call.
    pub deferred_count: usize,
}

#[derive(Debug, Clone)]
struct Candidate {
    tier: DeliveryTier,
    /// Sub-ordering key inside `tier` (smaller sorts first).
    /// - Tier 1: `0` = symbol match, `1` = file match
    /// - Tier 2: `0` = fresh, `1` = suspect
    /// - Tier 3: `0` = upstream of symbol match (fresh), `1` = upstream of symbol match (suspect),
    ///   `2` = upstream of file match (fresh), `3` = upstream of file match (suspect)
    /// - Tier 4: `0` = file-anchored `in_force` judged (fresh), `1` = file-anchored `in_force`
    ///   judged (suspect), `2` = non-judged live box entry, `3` = live spec/plan document
    sub_rank: u8,
    sort_addr: String,
    sort_key: String,
    ledger_key: String,
    line: String,
    /// Minimum byte prefix of `line` (including `- [<tag>] <coll> <key>` or `- <rel_path>`) that
    /// must remain intact before `"..."` if a single-item block is ever truncated under a tiny
    /// custom `byte_cap`.
    min_identity_bytes: usize,
}

fn entry_stem_of(doc: &DocFact) -> &str {
    if doc.has_key {
        doc.key.as_str()
    } else {
        Path::new(&doc.rel_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(doc.key.as_str())
    }
}

fn normalize_rel_path(rel_path: &str) -> String {
    rel_path
        .replace('\\', "/")
        .split('/')
        .filter(|seg| !seg.is_empty() && *seg != ".")
        .collect::<Vec<_>>()
        .join("/")
}

fn clip_chars(text: &str, max_chars: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if flat.chars().count() <= max_chars {
        flat
    } else if max_chars <= 1 {
        "…".to_owned()
    } else {
        let mut out: String = flat.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

fn fragment_matches_symbols(fragment: Option<&str>, symbols: &[&str]) -> bool {
    let Some(raw_frag) = fragment else {
        return false;
    };
    if symbols.is_empty() {
        return false;
    }
    let base_frag = raw_frag
        .rsplit_once('@')
        .map_or(raw_frag, |(b, _)| b)
        .trim();
    let leaf_frag = base_frag.rsplit('/').next().unwrap_or(base_frag);
    symbols.iter().any(|sym| {
        let sym = sym.trim();
        !sym.is_empty() && (base_frag == sym || leaf_frag == sym || raw_frag == sym)
    })
}

/// Inspect anchor drift on `doc` through `ReadDoor` (`WorktreeHasher`), returning the first direct
/// suspect reason string if any stored anchor on `doc` has changed or gone missing.
fn direct_anchor_suspect_reason(root: &Path, doc: &DocFact) -> Option<String> {
    if !doc.is_judged || !is_in_force_status(&doc.status) {
        return None;
    }
    let door = read_door::for_project(root);
    let raw = door.text(&root.join(&doc.rel_path)).ok()?;
    let (fm_opt, _) = crate::markdown::frontmatter::parse(&raw).ok()?;
    let fm = fm_opt?;
    let anchors_val = fm.extra.get("anchors")?.as_array()?;
    let mut parsed_anchors = Vec::new();
    for item in anchors_val {
        if let Some(s) = item.as_str() {
            if let Some(a) = crate::librarian::lifecycle::anchor::Anchor::parse(s) {
                parsed_anchors.push(a);
            }
        }
    }
    if parsed_anchors.is_empty() {
        return None;
    }
    let hasher = WorktreeHasher::new(root);
    let reasons = anchor_list_reasons(&parsed_anchors, &|t| hasher.hash(t));
    reasons.first().map(ToString::to_string)
}

/// Plan and pack priority-ranked KG context for `rel_path` (and optional touched `symbols`) within
/// [`POST_S2_PATH_DELIVERY_CAP`] (`<= 2,048 B`), returning `(rendered_block, stamped_keys, deferred_count)`.
pub fn deliver_for_path(
    root: &Path,
    rel_path: &str,
    symbols: &[&str],
    already_delivered: impl Fn(&str) -> bool,
) -> (Option<String>, Vec<String>, usize) {
    let plan = plan_path_delivery(root, rel_path, symbols, already_delivered);
    (plan.rendered_block, plan.stamped_keys, plan.deferred_count)
}

/// Structured equivalent of [`deliver_for_path`].
pub fn plan_path_delivery(
    root: &Path,
    rel_path: &str,
    symbols: &[&str],
    already_delivered: impl Fn(&str) -> bool,
) -> PathDeliveryResult {
    let overlay_ctx = OverlayContext::from_env();
    plan_kg_path_delivery(root, rel_path, symbols, &overlay_ctx, already_delivered)
}

/// Post-S2 priority-budgeted KG path-delivery planner inspecting both the deterministic repository
/// Knowledge Graph and active peer `overlay.db` collisions (`overlay_plan` anchors, sibling-worktree
/// `overlay_decision` anchors, and observed `overlay_edit` rows) in Tier 1 (§ 8.1).
pub fn plan_kg_path_delivery(
    root: &Path,
    rel_path: &str,
    symbols: &[&str],
    overlay_ctx: &OverlayContext,
    already_delivered: impl Fn(&str) -> bool,
) -> PathDeliveryResult {
    let kg = load_kg_input_readonly(root);
    let derived = evaluate_kg(&kg);
    let norm_path = normalize_rel_path(rel_path);

    // Precompute suspect flags for in-force judged docs relevant to `norm_path` (anchored on
    // `norm_path` or transitively reachable along `rests_on` / `implements`, 2+ hops included).
    let mut foundation_adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (rel, src, dst) in derived.norm_edges.iter() {
        if matches!(rel.as_str(), "rests_on" | "implements") && src != dst {
            foundation_adj
                .entry(src.as_str())
                .or_default()
                .push(dst.as_str());
        }
    }
    let mut relevant_keys: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    for a in &kg.anchors {
        let ap = parse_target(&a.target_path)
            .map(|t| t.path().to_owned())
            .unwrap_or_else(|_| normalize_rel_path(&a.target_path));
        if ap == norm_path && relevant_keys.insert(a.src_key.clone()) {
            queue.push_back(a.src_key.clone());
        }
    }
    while let Some(curr) = queue.pop_front() {
        if let Some(nexts) = foundation_adj.get(curr.as_str()) {
            for &dst in nexts {
                if relevant_keys.insert(dst.to_owned()) {
                    queue.push_back(dst.to_owned());
                }
            }
        }
    }

    let mut suspect_by_key: BTreeMap<String, String> = BTreeMap::new();
    for doc in &kg.docs {
        if relevant_keys.contains(&doc.key) {
            if let Some(reason) = direct_anchor_suspect_reason(root, doc) {
                suspect_by_key.insert(doc.key.clone(), reason);
            }
        }
    }

    let peer_collisions =
        query_peer_path_collisions_readonly(root, &norm_path, symbols, overlay_ctx);

    plan_with_kg_and_overlay(
        &kg,
        &derived,
        &norm_path,
        symbols,
        &suspect_by_key,
        &peer_collisions,
        POST_S2_PATH_DELIVERY_CAP,
        already_delivered,
    )
}

/// Pure, deterministic priority planner & byte-budget packer over a hydrated [`KgInput`] and
/// [`KgDerived`].
pub fn plan_with_kg(
    kg: &KgInput,
    derived: &KgDerived,
    rel_path: &str,
    symbols: &[&str],
    suspect_by_key: &BTreeMap<String, String>,
    byte_cap: usize,
    already_delivered: impl Fn(&str) -> bool,
) -> PathDeliveryResult {
    plan_with_kg_and_overlay(
        kg,
        derived,
        rel_path,
        symbols,
        suspect_by_key,
        &[],
        byte_cap,
        already_delivered,
    )
}

/// Pure, deterministic priority planner & byte-budget packer over [`KgInput`], [`KgDerived`], and
/// Tier 1 live peer `overlay.db` collisions (`active conflicts & live peer overlay.db collisions >
/// symbol-matched laws/ADRs > 1-hop rests_on ADRs > file-level specs/plans`).
#[allow(clippy::too_many_arguments)]
pub fn plan_with_kg_and_overlay(
    kg: &KgInput,
    derived: &KgDerived,
    rel_path: &str,
    symbols: &[&str],
    suspect_by_key: &BTreeMap<String, String>,
    peer_collisions: &[PeerPathCollision],
    byte_cap: usize,
    already_delivered: impl Fn(&str) -> bool,
) -> PathDeliveryResult {
    let norm_path = normalize_rel_path(rel_path);
    let docs_by_key: BTreeMap<&str, &DocFact> =
        kg.docs.iter().map(|d| (d.key.as_str(), d)).collect();
    let docs_by_rel_path: BTreeMap<&str, &DocFact> =
        kg.docs.iter().map(|d| (d.rel_path.as_str(), d)).collect();

    // Map active conflict peers (`conflicts_with` where both sides are live & non-proposed/draft).
    let is_conflict_active_doc = |d: &DocFact| {
        !d.archived
            && (d.live || (d.is_judged && is_in_force_status(&d.status)))
            && !matches!(d.status.as_str(), "proposed" | "draft")
    };
    let mut active_conflicts_of: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (rel, src, dst) in derived.norm_edges.iter() {
        if rel != "conflicts_with" {
            continue;
        }
        let (Some(s_doc), Some(d_doc)) =
            (docs_by_key.get(src.as_str()), docs_by_key.get(dst.as_str()))
        else {
            continue;
        };
        if is_conflict_active_doc(s_doc) && is_conflict_active_doc(d_doc) {
            let peer_stem = entry_stem_of(d_doc);
            let list = active_conflicts_of.entry(src.as_str()).or_default();
            if !list.contains(&peer_stem) {
                list.push(peer_stem);
            }
        }
    }

    // Propagate direct `suspect_by_key` reasons downstream across multi-hop `rests_on` and
    // `implements` edges (shortest provenance chain, cycle-safe).
    let mut rev_foundation: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for (rel, src, dst) in derived.norm_edges.iter() {
        if matches!(rel.as_str(), "rests_on" | "implements") && src != dst {
            rev_foundation
                .entry(dst.as_str())
                .or_default()
                .push((src.as_str(), rel.as_str()));
        }
    }
    let mut effective_suspect: BTreeMap<String, String> = suspect_by_key.clone();
    let mut bfs: VecDeque<(String, Vec<String>, String)> = suspect_by_key
        .iter()
        .map(|(k, cause)| {
            let display = docs_by_key
                .get(k.as_str())
                .map_or(k.as_str(), |d| entry_stem_of(d));
            (k.clone(), vec![display.to_owned()], cause.clone())
        })
        .collect();
    while let Some((curr_key, chain, root_cause)) = bfs.pop_front() {
        let Some(dependents) = rev_foundation.get(curr_key.as_str()) else {
            continue;
        };
        for &(dep_key, rel) in dependents {
            if effective_suspect.contains_key(dep_key) {
                continue;
            }
            let verb = if rel == "implements" {
                "implements"
            } else {
                "rests on"
            };
            let hops = chain
                .iter()
                .rev()
                .map(|h| format!("[[{h}]]"))
                .collect::<Vec<_>>()
                .join(" -> ");
            let reason = format!("{verb} {hops}: {root_cause}");
            effective_suspect.insert(dep_key.to_owned(), reason);
            let dep_display = docs_by_key
                .get(dep_key)
                .map_or(dep_key, |d| entry_stem_of(d));
            let mut next_chain = chain.clone();
            next_chain.push(dep_display.to_owned());
            bfs.push_back((dep_key.to_owned(), next_chain, root_cause.clone()));
        }
    }

    // Gather all anchors hitting `norm_path`, tracking per source `(src_rel_path)` whether any
    // anchor matched `symbols`.
    #[derive(Default)]
    struct AnchorMatch {
        symbol_match: bool,
        matched_fragment: Option<String>,
    }
    let mut matches_by_rel: BTreeMap<&str, AnchorMatch> = BTreeMap::new();
    for a in &kg.anchors {
        let ap = parse_target(&a.target_path)
            .map(|t| t.path().to_owned())
            .unwrap_or_else(|_| normalize_rel_path(&a.target_path));
        if ap != norm_path {
            continue;
        }
        let slot = matches_by_rel.entry(a.src_rel_path.as_str()).or_default();
        if fragment_matches_symbols(a.target_fragment.as_deref(), symbols) {
            slot.symbol_match = true;
            if slot.matched_fragment.is_none() {
                slot.matched_fragment = a.target_fragment.clone();
            }
        }
    }

    // Build best candidate per `ledger_key`.
    let mut best_by_ledger: BTreeMap<String, Candidate> = BTreeMap::new();
    let mut upsert = |cand: Candidate| {
        if already_delivered(&cand.ledger_key) {
            return;
        }
        let replace = match best_by_ledger.get(&cand.ledger_key) {
            None => true,
            Some(existing) => (cand.tier, cand.sub_rank) < (existing.tier, existing.sub_rank),
        };
        if replace {
            best_by_ledger.insert(cand.ledger_key.clone(), cand);
        }
    };

    // Tier 1 (alongside active normative CONFLICTs): live peer `overlay.db` collisions on `rel_path`
    // (`sub_rank = 2` for symbol-matched peer collision, `sub_rank = 3` for file-matched peer
    // collision — immediately after `0`/`1` active CONFLICTs and strictly ahead of Tier 2..4!).
    for peer in peer_collisions {
        upsert(Candidate {
            tier: DeliveryTier::ActiveConflict,
            sub_rank: if peer.symbol_match { 2 } else { 3 },
            sort_addr: String::from("overlay"),
            sort_key: peer.sort_key.clone(),
            ledger_key: peer.ledger_key.clone(),
            line: peer.line.clone(),
            min_identity_bytes: peer.min_identity_bytes,
        });
    }

    // Track anchored box entries `(doc, symbol_match)` so we can walk 1-hop `rests_on` for Tier 3.
    let mut anchored_entries: Vec<(&DocFact, bool)> = Vec::new();

    for (src_rel, am) in &matches_by_rel {
        let Some(&doc) = docs_by_rel_path.get(src_rel) else {
            continue;
        };
        if doc.archived {
            continue;
        }

        // Case A: Box entry (`collection: Some(coll)`), including shared-stem entries (`!doc.has_key`).
        if let (Some(coll), Some(_ek)) = (doc.collection.as_deref(), doc.entry_kind.as_deref()) {
            let is_in_force_judged = doc.is_judged && is_in_force_status(&doc.status);
            if !doc.live && !is_in_force_judged {
                continue;
            }
            anchored_entries.push((doc, am.symbol_match));

            let stem = entry_stem_of(doc);
            let ledger_key = format!("anchored:{coll}/{stem}");
            let title = clip_chars(&doc.title, DELIVERY_TITLE_MAX);
            let suspect_tag = effective_suspect
                .get(&doc.key)
                .map(|r| format!(" [SUSPECT: {}]", clip_chars(r, SUSPECT_REASON_MAX)))
                .unwrap_or_default();
            let is_suspect = effective_suspect.contains_key(&doc.key);

            if let Some(peers) = active_conflicts_of.get(doc.key.as_str()) {
                let peer_list = peers
                    .iter()
                    .take(2)
                    .map(|p| format!("[[{p}]]"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let sym_tag = am
                    .matched_fragment
                    .as_deref()
                    .map(|f| format!(" (#{f})"))
                    .unwrap_or_default();
                let id_prefix = format!("- [CONFLICT with {peer_list}] {coll} {stem}");
                let min_identity_bytes = id_prefix.len();
                upsert(Candidate {
                    tier: DeliveryTier::ActiveConflict,
                    sub_rank: u8::from(!am.symbol_match),
                    sort_addr: coll.to_owned(),
                    sort_key: stem.to_owned(),
                    ledger_key,
                    line: format!("{id_prefix}{sym_tag}: {title}{suspect_tag}"),
                    min_identity_bytes,
                });
            } else if is_in_force_judged && am.symbol_match {
                let sym_tag = am
                    .matched_fragment
                    .as_deref()
                    .map(|f| format!(" (#{f})"))
                    .unwrap_or_default();
                let id_prefix = format!("- [{}] {coll} {stem}", doc.display_type());
                let min_identity_bytes = id_prefix.len();
                upsert(Candidate {
                    tier: DeliveryTier::SymbolJudged,
                    sub_rank: u8::from(is_suspect),
                    sort_addr: coll.to_owned(),
                    sort_key: stem.to_owned(),
                    ledger_key,
                    line: format!("{id_prefix}{sym_tag}: {title}{suspect_tag}"),
                    min_identity_bytes,
                });
            } else if is_in_force_judged {
                let id_prefix = format!("- [{}] {coll} {stem}", doc.display_type());
                let min_identity_bytes = id_prefix.len();
                upsert(Candidate {
                    tier: DeliveryTier::FileAnchored,
                    sub_rank: u8::from(is_suspect),
                    sort_addr: coll.to_owned(),
                    sort_key: stem.to_owned(),
                    ledger_key,
                    line: format!("{id_prefix}: {title}{suspect_tag}"),
                    min_identity_bytes,
                });
            } else {
                let id_prefix = format!("- {coll} {stem}");
                let min_identity_bytes = id_prefix.len();
                upsert(Candidate {
                    tier: DeliveryTier::FileAnchored,
                    sub_rank: 2,
                    sort_addr: coll.to_owned(),
                    sort_key: stem.to_owned(),
                    ledger_key,
                    line: format!("{id_prefix}: {title}"),
                    min_identity_bytes,
                });
            }
            continue;
        }

        // Case B: Standalone live `docs/superpowers/{specs,plans}` document (excluding self).
        if doc.live && is_spec_or_plan_doc(&doc.rel_path) && doc.rel_path != norm_path {
            let ledger_key = format!("anchored:{}", doc.rel_path);
            let title = clip_chars(&doc.title, DELIVERY_TITLE_MAX);
            let id_prefix = format!("- {}", doc.rel_path);
            let min_identity_bytes = id_prefix.len();
            upsert(Candidate {
                tier: DeliveryTier::FileAnchored,
                sub_rank: 3,
                sort_addr: doc.rel_path.clone(),
                sort_key: String::new(),
                ledger_key,
                line: format!("{id_prefix}: {title}"),
                min_identity_bytes,
            });
        }
    }

    // Tier 3: 1-hop upstream `rests_on` `in_force` judged entries of `anchored_entries` (even when
    // the upstream ADR/law anchors a completely different file or has no anchor on `norm_path`!).
    for (anch_doc, via_symbol) in &anchored_entries {
        let anch_stem = entry_stem_of(anch_doc);
        for (rel, src, dst) in derived.norm_edges.iter() {
            if rel != "rests_on" || src != &anch_doc.key {
                continue;
            }
            let Some(&up_doc) = docs_by_key.get(dst.as_str()) else {
                continue;
            };
            if up_doc.archived || !up_doc.is_judged || !is_in_force_status(&up_doc.status) {
                continue;
            }
            let Some(up_coll) = up_doc.collection.as_deref() else {
                continue;
            };
            let up_stem = entry_stem_of(up_doc);
            let ledger_key = format!("anchored:{up_coll}/{up_stem}");
            let is_suspect = effective_suspect.contains_key(&up_doc.key);
            let suspect_tag = effective_suspect
                .get(&up_doc.key)
                .map(|r| format!(" [SUSPECT: {}]", clip_chars(r, SUSPECT_REASON_MAX)))
                .unwrap_or_default();
            let title = clip_chars(&up_doc.title, DELIVERY_TITLE_MAX);
            let sub_rank = match (*via_symbol, is_suspect) {
                (true, false) => 0,
                (true, true) => 1,
                (false, false) => 2,
                (false, true) => 3,
            };
            let id_prefix = format!("- [rests_on from {anch_stem}] {up_coll} {up_stem}");
            let min_identity_bytes = id_prefix.len();
            upsert(Candidate {
                tier: DeliveryTier::UpstreamRestsOn,
                sub_rank,
                sort_addr: up_coll.to_owned(),
                sort_key: up_stem.to_owned(),
                ledger_key,
                line: format!("{id_prefix}: {title}{suspect_tag}"),
                min_identity_bytes,
            });
        }
    }

    if best_by_ledger.is_empty() {
        return PathDeliveryResult {
            rendered_block: None,
            stamped_keys: Vec::new(),
            deferred_count: 0,
        };
    }

    let mut ordered: Vec<Candidate> = best_by_ledger.into_values().collect();
    ordered.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then_with(|| a.sub_rank.cmp(&b.sub_rank))
            .then_with(|| a.sort_addr.cmp(&b.sort_addr))
            .then_with(|| a.sort_key.cmp(&b.sort_key))
            .then_with(|| a.ledger_key.cmp(&b.ledger_key))
    });

    pack_within_cap(&norm_path, &ordered, byte_cap)
}

fn pack_within_cap(rel_path: &str, ordered: &[Candidate], byte_cap: usize) -> PathDeliveryResult {
    let head = format!(
        "<!-- kg context for {rel_path}, once per agent; read: codescout box <box> show <key> --full -->"
    );
    let footer_for = |deferred: usize| -> String {
        if deferred == 0 {
            String::new()
        } else {
            format!("\n+{deferred} more arrive on the next call that names this file")
        }
    };

    // Greedily find the largest prefix `n` (`1..=ordered.len()`) whose rendered block + footer fits
    // strictly inside `byte_cap`.
    let total = ordered.len();
    let mut best_n = 0usize;
    let mut prefix_lines = String::new();
    for (idx, item) in ordered.iter().enumerate() {
        prefix_lines.push('\n');
        prefix_lines.push_str(&item.line);
        let n = idx + 1;
        let deferred = total - n;
        let footer = footer_for(deferred);
        if head.len() + prefix_lines.len() + footer.len() <= byte_cap {
            best_n = n;
        } else {
            break;
        }
    }

    if best_n == 0 {
        // Ultra-tight `byte_cap` fallback: pack the highest-priority item alone ONLY if `room` can
        // fit its complete `<coll> <key>` identity prefix plus `"..."` (`min_identity_bytes + 3`).
        // Otherwise decline cleanly leaving every item unstamped (`rendered.len() <= byte_cap`
        // holds unconditionally for every `byte_cap >= 0`).
        let deferred = total - 1;
        let footer = footer_for(deferred);
        let overhead = head.len() + 1 + footer.len();
        let min_room = ordered[0].min_identity_bytes.saturating_add(3);
        if overhead >= byte_cap || byte_cap - overhead < min_room {
            return PathDeliveryResult {
                rendered_block: None,
                stamped_keys: Vec::new(),
                deferred_count: total,
            };
        }
        let room = byte_cap - overhead;
        let mut line = ordered[0].line.clone();
        if line.len() > room {
            let mut cut = room - 3;
            while cut > 0 && !line.is_char_boundary(cut) {
                cut -= 1;
            }
            if cut < ordered[0].min_identity_bytes {
                return PathDeliveryResult {
                    rendered_block: None,
                    stamped_keys: Vec::new(),
                    deferred_count: total,
                };
            }
            line.truncate(cut);
            line.push_str("...");
        }
        let rendered = format!("{head}\n{line}{footer}");
        assert!(rendered.len() <= byte_cap);
        return PathDeliveryResult {
            rendered_block: Some(rendered),
            stamped_keys: vec![ordered[0].ledger_key.clone()],
            deferred_count: deferred,
        };
    }

    let deferred = total - best_n;
    let mut rendered = head;
    for item in &ordered[..best_n] {
        rendered.push('\n');
        rendered.push_str(&item.line);
    }
    rendered.push_str(&footer_for(deferred));
    assert!(rendered.len() <= byte_cap);

    let stamped_keys = ordered[..best_n]
        .iter()
        .map(|c| c.ledger_key.clone())
        .collect();

    PathDeliveryResult {
        rendered_block: Some(rendered),
        stamped_keys,
        deferred_count: deferred,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::kg::datalog::{AnchorFact, EdgeFact};
    use crate::librarian::kg::ontology::{EdgeOrigin, RelationDirection};
    use crate::librarian::lifecycle::schema::StatusClass;

    fn mk_entry(
        key: &str,
        coll: &str,
        kind: &str,
        status: &str,
        title: &str,
        is_judged: bool,
    ) -> DocFact {
        let leaf = coll.rsplit('/').next().unwrap_or(coll).to_owned();
        DocFact {
            key: key.to_owned(),
            has_key: true,
            rel_path: format!("docs/boxes/{coll}/{key}.md"),
            title: title.to_owned(),
            collection: Some(coll.to_owned()),
            collection_leaf: Some(leaf),
            doc_kind: "entry".to_owned(),
            entry_kind: Some(kind.to_owned()),
            type_name: None,
            status: status.to_owned(),
            status_class: Some(StatusClass::Open),
            archived: false,
            live: true,
            is_judged,
        }
    }

    fn mk_spec(rel_path: &str, title: &str) -> DocFact {
        DocFact {
            key: rel_path.to_owned(),
            has_key: false,
            rel_path: rel_path.to_owned(),
            title: title.to_owned(),
            collection: None,
            collection_leaf: None,
            doc_kind: "spec".to_owned(),
            entry_kind: None,
            type_name: None,
            status: "active".to_owned(),
            status_class: None,
            archived: false,
            live: true,
            is_judged: false,
        }
    }

    fn mk_anchor(src_key: &str, src_rel_path: &str, path: &str, frag: Option<&str>) -> AnchorFact {
        AnchorFact {
            src_key: src_key.to_owned(),
            src_rel_path: src_rel_path.to_owned(),
            ord: 0,
            target_path: path.to_owned(),
            target_fragment: frag.map(str::to_owned),
            kind: if frag.is_some() { "symbol" } else { "file" }.to_owned(),
            anchor_scope: "full".to_owned(),
        }
    }

    fn mk_edge(src: &str, rel: &str, dir: RelationDirection, dst: &str) -> EdgeFact {
        EdgeFact {
            src_key: src.to_owned(),
            src_rel_path: format!("docs/boxes/x/y/{src}.md"),
            line: 1,
            origin: EdgeOrigin::BodyRel,
            written_rel: Some(rel.to_owned()),
            canonical_rel: Some(rel.to_owned()),
            direction: Some(dir),
            target_repo: None,
            target_key: Some(dst.to_owned()),
            target_token: None,
            dst_key: Some(dst.to_owned()),
            resolution_kind: "file".to_owned(),
            ref_many: false,
            ref_to: None,
            ref_statuses: Vec::new(),
        }
    }

    #[test]
    fn priority_orders_conflicts_then_symbol_judged_fresh_before_suspect_then_upstream_rests_on_then_file_specs(
    ) {
        const {
            assert!(!S2_KG_DELIVERY_ENABLED, "S2 guardrail must remain false");
        }
        assert_eq!(POST_S2_PATH_DELIVERY_CAP, 2048);

        let spec_doc = mk_spec("docs/superpowers/specs/2026-12-01-db-spec.md", "DB Spec");
        let file_note = mk_entry(
            "note-file",
            "runtime/tasks",
            "task",
            "open",
            "Task on db.rs",
            false,
        );
        let file_adr = mk_entry(
            "adr-file",
            "knowledge/adr",
            "decision",
            "accepted",
            "Whole-file db ADR",
            true,
        );
        let upstream_adr = mk_entry(
            "adr-upstream",
            "knowledge/adr",
            "decision",
            "accepted",
            "Foundation ADR anchored on another file",
            true,
        );
        let sym_law_suspect = mk_entry(
            "law-sym-suspect",
            "knowledge/laws",
            "law",
            "in-force",
            "Suspect law on open_db",
            true,
        );
        let sym_law_fresh = mk_entry(
            "law-sym-fresh",
            "knowledge/laws",
            "law",
            "in-force",
            "Fresh law on open_db",
            true,
        );
        let conflict_file = mk_entry(
            "adr-conflict-file",
            "knowledge/adr",
            "decision",
            "accepted",
            "File-level conflicting ADR",
            true,
        );
        let conflict_sym = mk_entry(
            "adr-conflict-sym",
            "knowledge/adr",
            "decision",
            "accepted",
            "Symbol-level conflicting ADR",
            true,
        );
        let conflict_peer = mk_entry(
            "adr-other-side",
            "knowledge/adr",
            "decision",
            "accepted",
            "Peer ADR on another file",
            true,
        );

        let kg = KgInput {
            docs: vec![
                spec_doc.clone(),
                file_note.clone(),
                file_adr.clone(),
                upstream_adr.clone(),
                sym_law_suspect.clone(),
                sym_law_fresh.clone(),
                conflict_file.clone(),
                conflict_sym.clone(),
                conflict_peer,
            ],
            edges: vec![
                mk_edge(
                    "adr-conflict-file",
                    "conflicts_with",
                    RelationDirection::Symmetric,
                    "adr-other-side",
                ),
                mk_edge(
                    "adr-conflict-sym",
                    "conflicts_with",
                    RelationDirection::Symmetric,
                    "adr-other-side",
                ),
                // `law-sym-fresh` rests on `adr-upstream` (which anchors `src/other.rs`, NOT `src/db.rs`!).
                mk_edge(
                    "law-sym-fresh",
                    "rests_on",
                    RelationDirection::Forward,
                    "adr-upstream",
                ),
            ],
            anchors: vec![
                mk_anchor(&spec_doc.key, &spec_doc.rel_path, "src/db.rs", None),
                mk_anchor(&file_note.key, &file_note.rel_path, "src/db.rs", None),
                mk_anchor(&file_adr.key, &file_adr.rel_path, "src/db.rs", None),
                mk_anchor(
                    &upstream_adr.key,
                    &upstream_adr.rel_path,
                    "src/other.rs",
                    None,
                ),
                mk_anchor(
                    &sym_law_suspect.key,
                    &sym_law_suspect.rel_path,
                    "src/db.rs",
                    Some("open_db"),
                ),
                mk_anchor(
                    &sym_law_fresh.key,
                    &sym_law_fresh.rel_path,
                    "src/db.rs",
                    Some("Pool/open_db@signature"),
                ),
                mk_anchor(
                    &conflict_file.key,
                    &conflict_file.rel_path,
                    "src/db.rs",
                    None,
                ),
                mk_anchor(
                    &conflict_sym.key,
                    &conflict_sym.rel_path,
                    "src/db.rs",
                    Some("open_db"),
                ),
            ],
            shapes: Vec::new(),
        };

        let derived = evaluate_kg(&kg);
        let suspect = BTreeMap::from([(
            "law-sym-suspect".to_owned(),
            "anchor src/db.rs#open_db changed".to_owned(),
        )]);

        let res = plan_with_kg(
            &kg,
            &derived,
            "src/db.rs",
            &["open_db"],
            &suspect,
            POST_S2_PATH_DELIVERY_CAP,
            |_| false,
        );

        let block = res.rendered_block.expect("expected rendered block");
        assert!(
            block.len() <= POST_S2_PATH_DELIVERY_CAP,
            "len={}",
            block.len()
        );
        assert_eq!(res.deferred_count, 0);
        assert_eq!(
            res.stamped_keys,
            vec![
                // Tier 1: Active conflicts (symbol match before file match)
                "anchored:knowledge/adr/adr-conflict-sym",
                "anchored:knowledge/adr/adr-conflict-file",
                // Tier 2: Symbol-matched in-force judged (fresh before suspect)
                "anchored:knowledge/laws/law-sym-fresh",
                "anchored:knowledge/laws/law-sym-suspect",
                // Tier 3: 1-hop upstream `rests_on` in-force ADR (even though anchored on `src/other.rs`!)
                "anchored:knowledge/adr/adr-upstream",
                // Tier 4: File-level judged ADR, then non-judged task, then spec doc
                "anchored:knowledge/adr/adr-file",
                "anchored:runtime/tasks/note-file",
                "anchored:docs/superpowers/specs/2026-12-01-db-spec.md",
            ]
        );
        assert!(
            block.contains("[CONFLICT with [[adr-other-side]]]"),
            "{block}"
        );
        assert!(
            block.contains("[SUSPECT: anchor src/db.rs#open_db changed]"),
            "{block}"
        );
        assert!(block.contains("[rests_on from law-sym-fresh]"), "{block}");
    }

    #[test]
    fn enforces_strict_2048_byte_cap_and_defers_overflow_items_unstamped_to_subsequent_calls() {
        let mut docs = Vec::new();
        let mut anchors = Vec::new();
        // Create 35 anchored laws on `src/big.rs` so the total far exceeds 2,048 bytes.
        for i in 0..35 {
            let key = format!("2026-12-01-law-entry-{i:02}");
            let title = format!(
                "Normative architectural law number {i:02} governing concurrency and WAL locking invariants"
            );
            let d = mk_entry(&key, "knowledge/laws", "law", "in-force", &title, true);
            anchors.push(mk_anchor(
                &d.key,
                &d.rel_path,
                "src/big.rs",
                Some("lock_fn"),
            ));
            docs.push(d);
        }
        let kg = KgInput {
            docs,
            edges: Vec::new(),
            anchors,
            shapes: Vec::new(),
        };
        let derived = evaluate_kg(&kg);
        let empty_suspect = BTreeMap::new();

        let mut ledger: BTreeSet<String> = BTreeSet::new();
        let mut rounds = 0usize;
        while ledger.len() < 35 {
            rounds += 1;
            assert!(rounds <= 10, "must drain in bounded calls");
            let res = plan_with_kg(
                &kg,
                &derived,
                "src/big.rs",
                &["lock_fn"],
                &empty_suspect,
                POST_S2_PATH_DELIVERY_CAP,
                |k| ledger.contains(k),
            );
            let block = res.rendered_block.expect("must emit while items remain");
            assert!(
                block.len() <= POST_S2_PATH_DELIVERY_CAP,
                "round {rounds} exceeded 2048 B: {} B\n{block}",
                block.len()
            );
            assert!(!res.stamped_keys.is_empty());
            if rounds == 1 {
                assert!(res.deferred_count > 0, "35 laws must overflow 2048 B");
                assert!(
                    block.contains(&format!(
                        "+{} more arrive on the next call that names this file",
                        res.deferred_count
                    )),
                    "{block}"
                );
            }
            for k in &res.stamped_keys {
                assert!(ledger.insert(k.clone()), "duplicate delivery of {k}");
            }
            assert_eq!(ledger.len() + res.deferred_count, 35);
        }
        assert!(rounds >= 2, "must have required multiple budgeted calls");

        // Once every item is stamped in `ledger`, the next call declines cleanly.
        let done = plan_with_kg(
            &kg,
            &derived,
            "src/big.rs",
            &["lock_fn"],
            &empty_suspect,
            POST_S2_PATH_DELIVERY_CAP,
            |k| ledger.contains(k),
        );
        assert_eq!(done.rendered_block, None);
        assert!(done.stamped_keys.is_empty());
        assert_eq!(done.deferred_count, 0);
    }

    #[test]
    fn tight_byte_caps_and_2030_byte_rel_path_never_overflow_or_stamp_meaningless_ellipsis() {
        let mut shared_mem = mk_entry(
            "docs/boxes/aaa/memories/conventions.md",
            "aaa/memories",
            "memory",
            "in-force",
            "Shared-stem core conventions memory with extra descriptive prose",
            true,
        );
        shared_mem.rel_path = "docs/boxes/aaa/memories/conventions.md".into();
        shared_mem.has_key = false;
        let second = mk_entry(
            "law-two",
            "knowledge/laws",
            "law",
            "in-force",
            "Second law",
            true,
        );

        let second_rel = second.rel_path.clone();

        let kg = KgInput {
            docs: vec![shared_mem, second],
            edges: Vec::new(),
            anchors: vec![
                AnchorFact {
                    src_key: "docs/boxes/aaa/memories/conventions.md".into(),
                    src_rel_path: "docs/boxes/aaa/memories/conventions.md".into(),
                    ord: 0,
                    target_path: "src/db.rs".into(),
                    target_fragment: Some("open".into()),
                    kind: "symbol".into(),
                    anchor_scope: "full".into(),
                },
                mk_anchor("law-two", &second_rel, "src/db.rs", Some("open")),
            ],
            shapes: Vec::new(),
        };
        let derived = evaluate_kg(&kg);
        let empty = BTreeMap::new();

        // 1. Sweep `byte_cap` across `0..=300`: `rendered.len() <= cap` ALWAYS holds, and any
        //    rendered block carries `aaa/memories conventions` (shared-stem entry delivered!).
        for cap in 0..=300 {
            let res = plan_with_kg(&kg, &derived, "src/db.rs", &["open"], &empty, cap, |_| {
                false
            });
            match res.rendered_block {
                None => {
                    assert!(res.stamped_keys.is_empty(), "cap={cap}");
                    assert_eq!(res.deferred_count, 2, "cap={cap}");
                }
                Some(block) => {
                    assert!(
                        block.len() <= cap,
                        "cap={cap} overflowed with {} B:\n{block}",
                        block.len()
                    );
                    assert!(
                        block.contains("aaa/memories conventions"),
                        "cap={cap} stamped without identity:\n{block}"
                    );
                    assert_eq!(
                        res.stamped_keys[0], "anchored:aaa/memories/conventions",
                        "cap={cap}"
                    );
                    assert_eq!(res.stamped_keys.len() + res.deferred_count, 2, "cap={cap}");
                }
            }
        }

        // 2. A 2,030-byte `rel_path` at `POST_S2_PATH_DELIVERY_CAP` (`2048 B`) declines cleanly
        //    instead of panicking or overflowing `2048 B`.
        let huge_path = format!("src/{}.rs", "a".repeat(2023));
        assert_eq!(huge_path.len(), 2030);
        let huge_doc = mk_entry(
            "law-huge",
            "knowledge/laws",
            "law",
            "in-force",
            "Huge path law",
            true,
        );
        let huge_doc_rel = huge_doc.rel_path.clone();
        let kg_huge = KgInput {
            docs: vec![huge_doc],
            edges: Vec::new(),
            anchors: vec![mk_anchor("law-huge", &huge_doc_rel, &huge_path, None)],
            shapes: Vec::new(),
        };
        let derived_huge = evaluate_kg(&kg_huge);
        let huge_res = plan_with_kg(
            &kg_huge,
            &derived_huge,
            &huge_path,
            &[],
            &empty,
            POST_S2_PATH_DELIVERY_CAP,
            |_| false,
        );
        assert_eq!(huge_res.rendered_block, None);
        assert!(huge_res.stamped_keys.is_empty());
        assert_eq!(huge_res.deferred_count, 1);
    }

    #[test]
    fn plan_path_delivery_propagates_two_hop_upstream_anchor_drift_as_suspect() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[(
            "src/root_mod.rs",
            "pub fn root_fn() -> u32 {\n    1\n}\n",
        )]);
        std::fs::write(
            root.join("src/leaf_mod.rs"),
            "pub fn leaf_fn() -> u32 {\n    2\n}\n",
        )
        .unwrap();
        let root_target = parse_target("src/root_mod.rs#root_fn").unwrap();
        let root_hash = crate::librarian::lifecycle::anchor::hash_text(
            &crate::librarian::lifecycle::anchor::Source::new(
                "pub fn root_fn() -> u32 {\n    1\n}\n",
            )
            .cut(&root_target)
            .unwrap(),
        );
        let leaf_target = parse_target("src/leaf_mod.rs#leaf_fn").unwrap();
        let leaf_hash = crate::librarian::lifecycle::anchor::hash_text(
            &crate::librarian::lifecycle::anchor::Source::new(
                "pub fn leaf_fn() -> u32 {\n    2\n}\n",
            )
            .cut(&leaf_target)
            .unwrap(),
        );
        let root_anchor = crate::librarian::lifecycle::anchor::Anchor {
            target: root_target,
            hash: root_hash,
        }
        .render();
        let leaf_anchor = crate::librarian::lifecycle::anchor::Anchor {
            target: leaf_target,
            hash: leaf_hash,
        }
        .render();

        std::fs::create_dir_all(root.join("docs/boxes/knowledge/adr")).unwrap();
        std::fs::create_dir_all(root.join("docs/boxes/knowledge/laws")).unwrap();
        std::fs::write(
            root.join("docs/boxes/knowledge/adr/readme.md"),
            "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n",
        )
        .unwrap();
        std::fs::write(
            root.join("docs/boxes/knowledge/laws/readme.md"),
            "---\ntitle: Laws\nlifetime: ledger\ntype: law\n---\nLaws.\n",
        )
        .unwrap();
        // 2-hop chain: `law-leaf` (anchored on `src/leaf_mod.rs#leaf_fn`)
        //   --implements--> `adr-mid` (unanchored)
        //   --rests_on-->   `adr-root` (anchored on `src/root_mod.rs#root_fn`, which we mutate!).
        std::fs::write(
            root.join("docs/boxes/knowledge/adr/2026-12-01-adr-root.md"),
            format!(
                "---\nentry_kind: decision\ntitle: Root ADR\nstatus: accepted\nstatus_since: 2026-12-01\n\
                 created: 2026-12-01\nanchors:\n  - {root_anchor}\n---\nRoot.\n"
            ),
        )
        .unwrap();
        std::fs::write(
            root.join("docs/boxes/knowledge/adr/2026-12-02-adr-mid.md"),
            "---\nentry_kind: decision\ntitle: Mid ADR\nstatus: accepted\nstatus_since: 2026-12-02\n\
             created: 2026-12-02\n---\n**Rests on:** [[2026-12-01-adr-root]]\n",
        )
        .unwrap();
        std::fs::write(
            root.join("docs/boxes/knowledge/laws/2026-12-03-law-leaf.md"),
            format!(
                "---\nentry_kind: law\ntitle: Leaf Law\nstatus: in-force\nstatus_since: 2026-12-03\n\
                 created: 2026-12-03\nanchors:\n  - {leaf_anchor}\n---\n**Implements:** [[2026-12-02-adr-mid]]\n"
            ),
        )
        .unwrap();

        // Drift `src/root_mod.rs#root_fn` (2 hops upstream from `law-leaf`!) while `src/leaf_mod.rs` stays untouched.
        std::fs::write(
            root.join("src/root_mod.rs"),
            "pub fn root_fn() -> u32 {\n    999\n}\n",
        )
        .unwrap();

        let res = plan_path_delivery(&root, "src/leaf_mod.rs", &["leaf_fn"], |_| false);
        let block = res.rendered_block.expect("must deliver law-leaf");
        assert!(
            block.contains("[SUSPECT:")
                && block.contains("2026-12-02-adr-mid")
                && block.contains("2026-12-01-adr-root"),
            "2-hop upstream anchor drift must mark downstream Tier 2 law SUSPECT:\n{block}"
        );
    }

    #[test]
    fn tier1_includes_live_peer_overlay_collisions_ahead_of_symbol_judged_and_specs() {
        let sym_law = mk_entry(
            "law-sym",
            "knowledge/laws",
            "law",
            "in-force",
            "Symbol law on verify",
            true,
        );
        let spec_doc = mk_spec(
            "docs/superpowers/specs/2026-12-24-auth-spec.md",
            "Auth Spec",
        );
        let kg = KgInput {
            docs: vec![sym_law.clone(), spec_doc.clone()],
            edges: Vec::new(),
            anchors: vec![
                mk_anchor("law-sym", &sym_law.rel_path, "src/auth.rs", Some("verify")),
                mk_anchor(&spec_doc.key, &spec_doc.rel_path, "src/auth.rs", None),
            ],
            shapes: Vec::new(),
        };
        let derived = evaluate_kg(&kg);
        let peer_plan = PeerPathCollision {
            ledger_key: "overlay:plan:peer1234:2026-12-24-auth-plan".to_owned(),
            symbol_match: true,
            sort_key: "1:peer1234:2026-12-24-auth-plan".to_owned(),
            line: "- [PEER PLAN session peer1234] 2026-12-24-auth-plan (#verify): Refactor auth"
                .to_owned(),
            min_identity_bytes: 54,
        };
        let res = plan_with_kg_and_overlay(
            &kg,
            &derived,
            "src/auth.rs",
            &["verify"],
            &BTreeMap::new(),
            &[peer_plan],
            POST_S2_PATH_DELIVERY_CAP,
            |_| false,
        );
        assert_eq!(
            res.stamped_keys,
            vec![
                "overlay:plan:peer1234:2026-12-24-auth-plan",
                "anchored:knowledge/laws/law-sym",
                "anchored:docs/superpowers/specs/2026-12-24-auth-spec.md",
            ],
            "Tier 1 live peer overlay collision must rank ahead of Tier 2 symbol law and Tier 4 spec: {res:?}"
        );
    }
}
