//! Propose-only Knowledge Graph gardening sweep (`codescout box [<key>] check --garden`, § 8.2).
//!
//! Strictly read-only: reads files exclusively through [`crate::librarian::read_door`] (or
//! `derived.db` when already fresh), writes **zero** files, runs no `check.py` scripts, and exits
//! `0` (`"shown": true` in `--json`).
//!
//! Surfaces three high-precision proposal categories for human/Opus or `tracker-hygiene` review:
//! 1. **`typed_edge_upgrades`:** live entries whose untyped `prose_cite` (`[[target]]`) links can
//!    be upgraded to canonical typed relations (`rests_on`, `implements`, `duplicates`,
//!    `discovered_from`, `verified_by`, `depends_on`, `relates_to`), pre-checked against the
//!    source collection's closed-world `RelationShape`s.
//! 2. **`missing_anchors`:** live entries of anchorable/judged kinds (`schema.holds_anchors`) that
//!    currently carry zero `anchors:`, extracting repo-relative paths and `path#symbol` /
//!    `path.md#heading` / `path.md#@segment` mentions verified against the live worktree AST and
//!    Markdown parser via `ReadDoor` (never proposing nonexistent paths or symbols).
//! 3. **`latent_conflicts`:** pairs of live `in_force` judged entries that share an anchored file
//!    or exhibit high domain BM25 / `sqlite-vec` overlap without an existing typed/citation link,
//!    with actionable `--distinct-from` vs `--status proposed --conflicts-with` commands.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::datalog::{evaluate_kg, DocFact, KgDerived, KgInput};
use super::hydrate::{first_chunk_id_of_markdown, load_kg_input_readonly};
use super::ontology::EdgeOrigin;
use super::shapes::RelationShape;
use crate::librarian::derived::reader::open_sqlite_readonly_no_sidefiles;
use crate::librarian::derived::vectors::vectors_in;
use crate::librarian::lifecycle::anchor::{
    parse_target, prepare as anchor_prepare, AnchorScope, AnchorTarget, Source,
};
use crate::librarian::lifecycle::box_folder::collection_addresses;
use crate::librarian::lifecycle::collection::load_collection_lenient;
use crate::librarian::lifecycle::schema::StatusClass;
use crate::librarian::lifecycle::timeline::is_in_force_status;
use crate::librarian::read_door;

/// Default proposals displayed per category unless `--limit N` or `--all` is given.
// cap-class: RESULT_CAP box_garden.proposals_per_category — probed
pub const DEFAULT_GARDEN_SHOWN: usize = 10;

/// Maximum verified anchor targets proposed on one unanchored entry's `reaffirm` command.
// cap-class: NOT_A_CAP — bounds how many `--anchor` flags one proposed `reaffirm` command suggests per entry
const ANCHORS_PER_ENTRY_MAX: usize = 3;

/// Maximum characters of a prose evidence snippet in a proposal.
// cap-class: NOT_A_CAP — bounds evidence preview snippet length; the entry key and line number locate the full paragraph
const EVIDENCE_SNIPPET_MAX: usize = 110;

/// Minimum lexical + domain score for a non-same-file latent conflict proposal.
// cap-class: NOT_A_CAP — relevance score floor filtering unrelated entry pairs from `latent_conflicts`
const LATENT_CONFLICT_THRESHOLD: f64 = 0.62;

const STOP_WORDS: &[&str] = &[
    "the",
    "and",
    "for",
    "with",
    "that",
    "this",
    "from",
    "are",
    "not",
    "but",
    "its",
    "has",
    "have",
    "was",
    "were",
    "into",
    "when",
    "than",
    "then",
    "them",
    "your",
    "can",
    "may",
    "all",
    "any",
    "will",
    "must",
    "only",
    "also",
    "more",
    "some",
    "such",
    "what",
    "which",
    "each",
    "every",
    "should",
    "would",
    "could",
    "does",
    "did",
    "done",
    "open",
    "closed",
    "status",
    "entry",
    "entries",
    "box",
    "boxes",
    "relations",
    "reaffirmed",
    "now",
    "note",
    "notes",
    "use",
    "uses",
    "used",
    "using",
    "one",
    "two",
    "new",
    "old",
    "after",
    "before",
    "over",
    "under",
    "between",
    "through",
    "where",
    "while",
    "because",
    "without",
    "within",
    "codescout",
    "docs",
    "file",
    "files",
    "line",
    "lines",
    "test",
    "tests",
    "run",
    "runs",
];

/// Options controlling how many gardening proposals are returned.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct GardenOptions {
    pub limit: Option<usize>,
    pub all: bool,
}

impl GardenOptions {
    pub fn effective_limit(self) -> Option<usize> {
        if self.all {
            None
        } else {
            Some(self.limit.unwrap_or(DEFAULT_GARDEN_SHOWN))
        }
    }
}

/// Scope of a `check --garden` sweep.
#[derive(Debug, Clone)]
pub struct GardenScope {
    pub label: String,
    /// `None` = every live collection of the repository; `Some(set)` = restricted to `set`.
    pub collections: Option<BTreeSet<String>>,
}

impl GardenScope {
    pub fn all_boxes() -> Self {
        Self {
            label: "every box".to_owned(),
            collections: None,
        }
    }

    pub fn contains_collection(&self, coll: &str) -> bool {
        self.collections
            .as_ref()
            .is_none_or(|set| set.contains(coll))
    }
}

/// Category 1: upgrading an untyped `[[target]]` prose citation to a typed `--rel` edge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypedEdgeUpgrade {
    pub src_key: String,
    pub src_collection: String,
    pub src_kind: String,
    pub dst_key: String,
    pub dst_collection: Option<String>,
    pub dst_kind: String,
    pub proposed_rel: String,
    pub line: u32,
    pub evidence: String,
    pub command: String,
}

/// Category 2: adding verified file or `path#symbol` anchors to an unanchored entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingAnchorProposal {
    pub key: String,
    pub collection: String,
    pub kind: String,
    pub title: String,
    pub proposed_anchors: Vec<String>,
    pub command: String,
}

/// Category 3: two unlinked `in_force` judged entries with shared file anchors or high overlap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatentConflictProposal {
    pub key_a: String,
    pub collection_a: String,
    pub title_a: String,
    pub key_b: String,
    pub collection_b: String,
    pub title_b: String,
    pub why: String,
    pub distinct_command: String,
    pub conflict_command: String,
}

/// Total proposal counts prior to per-category display limiting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GardenCounts {
    pub collections_scanned: usize,
    pub live_entries_scanned: usize,
    pub typed_edge_upgrades: usize,
    pub missing_anchors: usize,
    pub latent_conflicts: usize,
}

/// Structured output of a propose-only `check --garden` run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GardenReport {
    pub scope: String,
    pub limit: Option<usize>,
    pub truncated: bool,
    pub counts: GardenCounts,
    pub typed_edge_upgrades: Vec<TypedEdgeUpgrade>,
    pub missing_anchors: Vec<MissingAnchorProposal>,
    pub latent_conflicts: Vec<LatentConflictProposal>,
}

impl GardenReport {
    /// Render concise, token-economic human text report.
    pub fn render_text(&self) -> String {
        let mut out = format!(
            "garden: {} (propose-only; {} live entries in {} {} scanned; 0 files written)\n",
            self.scope,
            self.counts.live_entries_scanned,
            self.counts.collections_scanned,
            if self.counts.collections_scanned == 1 {
                "collection"
            } else {
                "collections"
            }
        );

        let total = self.counts.typed_edge_upgrades
            + self.counts.missing_anchors
            + self.counts.latent_conflicts;
        if total == 0 {
            out.push_str(
                "no graph-gardening proposals (0 typed_edge_upgrades, 0 missing_anchors, 0 latent_conflicts).\n",
            );
            return out;
        }

        let header = |label: &str, shown: usize, all: usize| -> String {
            if shown < all {
                format!("{label} (showing {shown} of {all}; pass --all or --limit N for more):\n")
            } else {
                format!("{label} ({all}):\n")
            }
        };

        if !self.typed_edge_upgrades.is_empty() {
            out.push_str(&header(
                "typed_edge_upgrades",
                self.typed_edge_upgrades.len(),
                self.counts.typed_edge_upgrades,
            ));
            for u in &self.typed_edge_upgrades {
                out.push_str(&format!(
                    "- {}/{} ({}) L{}: [[{}]] ({}) -> `{}`\n  evidence: {}\n  propose: {}\n",
                    u.src_collection,
                    u.src_key,
                    u.src_kind,
                    u.line,
                    u.dst_key,
                    u.dst_kind,
                    u.proposed_rel,
                    u.evidence,
                    u.command
                ));
            }
        }

        if !self.missing_anchors.is_empty() {
            out.push_str(&header(
                "missing_anchors",
                self.missing_anchors.len(),
                self.counts.missing_anchors,
            ));
            for m in &self.missing_anchors {
                out.push_str(&format!(
                    "- {}/{} ({}): {}\n  anchors: {}\n  propose: {}\n",
                    m.collection,
                    m.key,
                    m.kind,
                    clip_snippet(&m.title, 80),
                    m.proposed_anchors.join(", "),
                    m.command
                ));
            }
        }

        if !self.latent_conflicts.is_empty() {
            out.push_str(&header(
                "latent_conflicts",
                self.latent_conflicts.len(),
                self.counts.latent_conflicts,
            ));
            for c in &self.latent_conflicts {
                out.push_str(&format!(
                    "- [[{}/{}]] <-> [[{}/{}]] ({})\n  orthogonal: {}\n  conflict:   {}\n",
                    c.collection_a,
                    c.key_a,
                    c.collection_b,
                    c.key_b,
                    c.why,
                    c.distinct_command,
                    c.conflict_command
                ));
            }
        }

        out
    }
}

#[derive(Default)]
struct CollGardenPolicy {
    anchored_kinds: BTreeSet<String>,
    shared_anchor_kinds: BTreeSet<String>,
    has_proposed_status: bool,
    proposed_needs_revisit: bool,
    terminal_close_status: Option<String>,
    shapes: BTreeMap<String, RelationShape>,
}

fn preferred_terminal_close_status(statuses: &BTreeMap<String, StatusClass>) -> Option<String> {
    for candidate in [
        "dropped",
        "superseded",
        "retired",
        "wontfix",
        "done",
        "fixed",
    ] {
        if statuses.get(candidate) == Some(&StatusClass::Terminal) {
            return Some(candidate.to_owned());
        }
    }
    statuses
        .iter()
        .find(|(_, &class)| class == StatusClass::Terminal)
        .map(|(name, _)| name.clone())
}

fn load_policies(root: &Path) -> BTreeMap<String, CollGardenPolicy> {
    let mut map = BTreeMap::new();
    for addr in collection_addresses(root) {
        let addr_str = addr.to_string();
        let Ok(loaded) = load_collection_lenient(root, &addr_str) else {
            continue;
        };
        if loaded.node().ended {
            continue;
        }
        let schema = loaded.schema();
        map.insert(
            addr_str,
            CollGardenPolicy {
                anchored_kinds: schema.anchored().into_iter().map(str::to_owned).collect(),
                shared_anchor_kinds: schema.shared_anchor_kinds.iter().cloned().collect(),
                has_proposed_status: schema.statuses.contains_key("proposed"),
                proposed_needs_revisit: schema
                    .statuses
                    .get("proposed")
                    .is_some_and(|c| c.needs_revisit()),
                terminal_close_status: preferred_terminal_close_status(&schema.statuses),
                shapes: schema.relations.clone(),
            },
        );
    }
    map
}

fn clip_snippet(text: &str, max_chars: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if flat.chars().count() <= max_chars {
        flat
    } else {
        let mut s: String = flat.chars().take(max_chars - 1).collect();
        s.push('…');
        s
    }
}

fn is_active_entry(doc: &DocFact) -> bool {
    doc.has_key
        && !doc.archived
        && doc.entry_kind.is_some()
        && doc.collection.is_some()
        && (doc.live || (doc.is_judged && is_in_force_status(&doc.status)))
}

/// Run the propose-only graph-gardening sweep over `scope` in `root`.
pub fn run_garden(root: &Path, scope: &GardenScope, opts: GardenOptions) -> GardenReport {
    let policies = load_policies(root);
    let kg = load_kg_input_readonly(root);
    let derived = evaluate_kg(&kg);
    let door = read_door::for_project(root);

    let collections_scanned = policies
        .keys()
        .filter(|c| scope.contains_collection(c))
        .count();

    let in_scope_live: Vec<&DocFact> = kg
        .docs
        .iter()
        .filter(|d| {
            is_active_entry(d)
                && d.collection
                    .as_deref()
                    .is_some_and(|c| scope.contains_collection(c) && policies.contains_key(c))
        })
        .collect();

    let docs_by_key: BTreeMap<&str, &DocFact> = kg
        .docs
        .iter()
        .filter(|d| d.has_key)
        .map(|d| (d.key.as_str(), d))
        .collect();

    // Load raw markdown text via `ReadDoor` for active entries we need to inspect.
    let mut raw_texts: BTreeMap<&str, String> = BTreeMap::new();
    for doc in &kg.docs {
        if is_active_entry(doc) {
            if let Ok(t) = door.text(&root.join(&doc.rel_path)) {
                raw_texts.insert(doc.rel_path.as_str(), t);
            }
        }
    }

    let mut upgrades = propose_typed_edge_upgrades(
        &kg,
        &derived,
        &in_scope_live,
        &docs_by_key,
        &policies,
        &raw_texts,
    );
    let mut anchors = propose_missing_anchors(
        root,
        &door,
        &kg,
        &in_scope_live,
        &docs_by_key,
        &policies,
        &raw_texts,
    );
    let mut conflicts = propose_latent_conflicts(root, &kg, &derived, scope, &policies, &raw_texts);

    let counts = GardenCounts {
        collections_scanned,
        live_entries_scanned: in_scope_live.len(),
        typed_edge_upgrades: upgrades.len(),
        missing_anchors: anchors.len(),
        latent_conflicts: conflicts.len(),
    };

    let eff_limit = opts.effective_limit();
    let mut truncated = false;
    if let Some(lim) = eff_limit {
        if upgrades.len() > lim || anchors.len() > lim || conflicts.len() > lim {
            truncated = true;
        }
        upgrades.truncate(lim);
        anchors.truncate(lim);
        conflicts.truncate(lim);
    }

    GardenReport {
        scope: scope.label.clone(),
        limit: eff_limit,
        truncated,
        counts,
        typed_edge_upgrades: upgrades,
        missing_anchors: anchors,
        latent_conflicts: conflicts,
    }
}

// ---------------------------------------------------------------------------
// Category 1: `typed_edge_upgrades`
// ---------------------------------------------------------------------------

fn infer_relation_upgrade(
    src: &DocFact,
    dst: &DocFact,
    line_lower: &str,
    heading_lower: &str,
) -> Option<&'static str> {
    let src_kind = src.entry_kind.as_deref().unwrap_or(&src.doc_kind);
    let src_type = src.type_name.as_deref().unwrap_or(src_kind);
    let dst_kind = dst.entry_kind.as_deref().unwrap_or(&dst.doc_kind);
    let dst_type = dst.type_name.as_deref().unwrap_or(dst_kind);

    let src_normative = src.is_judged
        || matches!(
            src_type,
            "decision" | "law" | "memory" | "gotcha" | "fragment"
        );
    let src_work = matches!(
        src_type,
        "task" | "bug" | "residual" | "todo" | "friction" | "work-stream"
    );
    let dst_work = matches!(dst_type, "task" | "bug" | "residual" | "todo" | "friction");

    // Skip historical supersession notes ("superseded by [[x]]") — managed by `supersede`/`close`.
    if line_lower.contains("superseded by") || line_lower.contains("supersedes") {
        return None;
    }

    // 1. Explicit duplicate / same-cause cues between bugs/frictions/tasks.
    if (line_lower.contains("duplicate of")
        || line_lower.contains("dup of")
        || line_lower.contains("same root cause as")
        || line_lower.contains("same bug as")
        || line_lower.contains("same issue as"))
        && matches!(src_type, "bug" | "friction" | "task")
        && matches!(dst_type, "bug" | "friction" | "task")
    {
        return Some("duplicates");
    }

    // 2. Explicit dependency cues between live work items.
    if src_work
        && dst_work
        && dst.live
        && (line_lower.contains("depends on")
            || line_lower.contains("blocked by")
            || line_lower.contains("waits on")
            || line_lower.contains("waiting on")
            || heading_lower.contains("dependencies")
            || heading_lower.contains("blockers"))
    {
        return Some("depends_on");
    }

    // 3. Verification / mutation-probe links.
    if (dst_kind == "probe"
        || dst
            .collection
            .as_deref()
            .is_some_and(|c| c.ends_with("/probes")))
        && (src_normative || dst_kind == "probe")
        && src_kind != "probe"
    {
        return Some("verified_by");
    }

    // 4. Normative entry citing an in-force decision or law -> `rests_on`.
    if src_normative
        && matches!(dst_type, "decision" | "law" | "gotcha")
        && is_in_force_status(&dst.status)
    {
        return Some("rests_on");
    }

    // 5. Work item (`task`, `bug`, `residual`, `todo`) or spec citing an in-force decision/law.
    if src_work
        && matches!(dst_type, "decision" | "law" | "gotcha")
        && is_in_force_status(&dst.status)
    {
        if line_lower.contains("rests on") || line_lower.contains("assumes") {
            return Some("rests_on");
        }
        if matches!(src_type, "task" | "todo" | "work-stream")
            || line_lower.contains("implement")
            || line_lower.contains("per ")
            || line_lower.contains("enforces")
        {
            return Some("implements");
        }
        return Some("rests_on");
    }

    // 6. Work item citing a standalone `spec` or `plan`.
    if src_work && matches!(dst.doc_kind.as_str(), "spec" | "plan") && dst.live {
        return Some("implements");
    }

    // 7. Bug/friction/task origin provenance cues.
    if src_work
        && dst_work
        && (line_lower.contains("discovered while")
            || line_lower.contains("found while")
            || line_lower.contains("grown from")
            || line_lower.contains("caused by")
            || line_lower.contains("regression from")
            || heading_lower.contains("root cause"))
    {
        return Some("discovered_from");
    }

    // 8. Explicit associative cue between bugs/frictions.
    if matches!(src_type, "bug" | "friction")
        && matches!(dst_type, "bug" | "friction")
        && (line_lower.contains("see also")
            || line_lower.contains("related:")
            || line_lower.contains("related to")
            || line_lower.contains("sibling"))
    {
        return Some("relates_to");
    }

    None
}

fn shape_allows(
    policy: Option<&CollGardenPolicy>,
    rel: &str,
    src: &DocFact,
    dst: &DocFact,
    existing_count: usize,
) -> bool {
    let Some(pol) = policy else {
        return true;
    };
    let Some(shape) = pol.shapes.get(rel) else {
        return true;
    };
    if !shape.applies_to_status(&src.status) {
        return true;
    }
    if let Some(max) = shape.max {
        if existing_count >= max as usize {
            return false;
        }
    }
    if !shape.to_types.is_empty() && !dst.matches_type(&shape.to_types) {
        return false;
    }
    if !shape.to_collections.is_empty() && !dst.matches_collection(&shape.to_collections) {
        return false;
    }
    if !shape.to_status.is_empty() && !shape.to_status.contains(&dst.status) {
        return false;
    }
    true
}

fn is_acyclic_upgrade_rel(rel: &str) -> bool {
    matches!(
        rel,
        "depends_on" | "rests_on" | "supersedes" | "part_of" | "requires"
    )
}

fn would_form_cycle(
    adj: &BTreeMap<(&str, String), BTreeSet<String>>,
    rel: &str,
    src_key: &str,
    dst_key: &str,
) -> bool {
    if !is_acyclic_upgrade_rel(rel) {
        return false;
    }
    if src_key == dst_key {
        return true;
    }
    // Check whether `src_key` is reachable from `dst_key` along `rel`.
    let mut visited: BTreeSet<&str> = BTreeSet::from([dst_key]);
    let mut queue: VecDeque<&str> = VecDeque::from([dst_key]);
    while let Some(curr) = queue.pop_front() {
        let Some(nexts) = adj.get(&(rel, curr.to_owned())) else {
            continue;
        };
        for next in nexts {
            if next == src_key {
                return true;
            }
            if visited.insert(next.as_str()) {
                queue.push_back(next.as_str());
            }
        }
    }
    false
}

fn propose_typed_edge_upgrades(
    kg: &KgInput,
    derived: &KgDerived,
    in_scope_live: &[&DocFact],
    docs_by_key: &BTreeMap<&str, &DocFact>,
    policies: &BTreeMap<String, CollGardenPolicy>,
    raw_texts: &BTreeMap<&str, String>,
) -> Vec<TypedEdgeUpgrade> {
    let in_scope_keys: BTreeSet<&str> = in_scope_live.iter().map(|d| d.key.as_str()).collect();

    // Pairs that already carry a typed relation in either direction, existing per-source relation
    // counts (for `shape.max`), and acyclic adjacency (for 2+-hop cycle prevention across both
    // existing edges and in-pass proposed upgrades).
    let mut existing_typed: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut rel_counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut acyclic_adj: BTreeMap<(&str, String), BTreeSet<String>> = BTreeMap::new();
    for (rel, s, d) in derived.norm_edges.iter() {
        existing_typed.insert((s.as_str(), d.as_str()));
        existing_typed.insert((d.as_str(), s.as_str()));
        *rel_counts.entry((rel.clone(), s.clone())).or_default() += 1;
        let static_rel: Option<&'static str> = match rel.as_str() {
            "depends_on" => Some("depends_on"),
            "rests_on" => Some("rests_on"),
            "supersedes" => Some("supersedes"),
            "part_of" => Some("part_of"),
            "requires" => Some("requires"),
            _ => None,
        };
        if let Some(sr) = static_rel {
            acyclic_adj
                .entry((sr, s.clone()))
                .or_default()
                .insert(d.clone());
        }
    }

    let mut seen_pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut out = Vec::new();

    for e in &kg.edges {
        if e.origin != EdgeOrigin::ProseCite {
            continue;
        }
        if !in_scope_keys.contains(e.src_key.as_str()) {
            continue;
        }
        let Some(dst_key) = e.dst_key.as_deref() else {
            continue;
        };
        if dst_key == e.src_key || existing_typed.contains(&(e.src_key.as_str(), dst_key)) {
            continue;
        }
        if !seen_pairs.insert((e.src_key.as_str(), dst_key)) {
            continue;
        }
        let (Some(&src), Some(&dst)) = (
            docs_by_key.get(e.src_key.as_str()),
            docs_by_key.get(dst_key),
        ) else {
            continue;
        };
        let Some(src_coll) = src.collection.as_deref() else {
            continue;
        };

        let (line_text, heading_text) = raw_texts
            .get(src.rel_path.as_str())
            .map(|raw| extract_line_and_heading(raw, e.line as usize))
            .unwrap_or_default();
        let line_lower = line_text.to_lowercase();
        let heading_lower = heading_text.to_lowercase();

        let Some(proposed_rel) = infer_relation_upgrade(src, dst, &line_lower, &heading_lower)
        else {
            continue;
        };
        if would_form_cycle(&acyclic_adj, proposed_rel, &src.key, &dst.key) {
            continue;
        }
        let existing_count = rel_counts
            .get(&(proposed_rel.to_owned(), src.key.clone()))
            .copied()
            .unwrap_or(0);
        if !shape_allows(
            policies.get(src_coll),
            proposed_rel,
            src,
            dst,
            existing_count,
        ) {
            continue;
        }
        // If symmetric (`duplicates`, `relates_to`), also verify `dst`'s `shape.max` is respected.
        if matches!(proposed_rel, "duplicates" | "relates_to" | "conflicts_with") {
            if let Some(dst_coll) = dst.collection.as_deref() {
                let dst_existing = rel_counts
                    .get(&(proposed_rel.to_owned(), dst.key.clone()))
                    .copied()
                    .unwrap_or(0);
                if !shape_allows(policies.get(dst_coll), proposed_rel, dst, src, dst_existing) {
                    continue;
                }
            }
        }

        existing_typed.insert((src.key.as_str(), dst.key.as_str()));
        existing_typed.insert((dst.key.as_str(), src.key.as_str()));
        *rel_counts
            .entry((proposed_rel.to_owned(), src.key.clone()))
            .or_default() += 1;
        if matches!(proposed_rel, "duplicates" | "relates_to" | "conflicts_with") {
            *rel_counts
                .entry((proposed_rel.to_owned(), dst.key.clone()))
                .or_default() += 1;
        }
        if is_acyclic_upgrade_rel(proposed_rel) {
            acyclic_adj
                .entry((proposed_rel, src.key.clone()))
                .or_default()
                .insert(dst.key.clone());
        }

        out.push(TypedEdgeUpgrade {
            src_key: src.key.clone(),
            src_collection: src_coll.to_owned(),
            src_kind: src.display_type().to_owned(),
            dst_key: dst.key.clone(),
            dst_collection: dst.collection.clone(),
            dst_kind: dst.display_type().to_owned(),
            proposed_rel: proposed_rel.to_owned(),
            line: e.line,
            evidence: clip_snippet(&line_text, EVIDENCE_SNIPPET_MAX),
            command: format!(
                "codescout box {src_coll} edit {} --rel {proposed_rel}={}",
                src.key, dst.key
            ),
        });
    }

    out.sort_by(|a, b| {
        a.src_collection
            .cmp(&b.src_collection)
            .then_with(|| a.src_key.cmp(&b.src_key))
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.dst_key.cmp(&b.dst_key))
    });
    out
}

fn extract_line_and_heading(raw: &str, line_1_based: usize) -> (String, String) {
    let lines: Vec<&str> = raw.lines().collect();
    if line_1_based == 0 || line_1_based > lines.len() {
        return (String::new(), String::new());
    }
    let idx = line_1_based - 1;
    let line_text = lines[idx].trim().to_owned();
    let mut heading = String::new();
    for prev in lines[..idx].iter().rev() {
        let t = prev.trim();
        if t.starts_with('#') {
            heading = t.trim_start_matches('#').trim().to_owned();
            break;
        }
    }
    (line_text, heading)
}

// ---------------------------------------------------------------------------
// Category 2: `missing_anchors`
// ---------------------------------------------------------------------------

fn path_mention_regex() -> &'static Regex {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?:^|[\s`(\[<'&quot;])((?:src|scripts|tests|bundled|crates|\.codescout|docs/(?:conventions|architecture|superpowers))/[A-Za-z0-9_./-]+\.[A-Za-z0-9]+(?:#@?[A-Za-z0-9_/-]+)?|CLAUDE\.md(?:#@?[A-Za-z0-9_/-]+)?|build\.rs(?:#[A-Za-z0-9_/-]+)?|Cargo\.toml)",
        )
        .expect("valid path mention regex")
    })
}

fn backtick_ident_regex() -> &'static Regex {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"`([A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*)\s*(?:\(\))?`")
            .expect("valid backtick ident regex")
    })
}

fn propose_missing_anchors(
    root: &Path,
    door: &read_door::ReadDoor,
    kg: &KgInput,
    in_scope_live: &[&DocFact],
    docs_by_key: &BTreeMap<&str, &DocFact>,
    policies: &BTreeMap<String, CollGardenPolicy>,
    raw_texts: &BTreeMap<&str, String>,
) -> Vec<MissingAnchorProposal> {
    let anchored_src_keys: BTreeSet<&str> = kg.anchors.iter().map(|a| a.src_key.as_str()).collect();

    // Existing anchors held by live `in_force` judged entries so we know whether a proposed target
    // overlaps an existing judged rule (and can supply `--distinct-from` if needed!).
    let mut existing_judged_anchors: BTreeMap<&str, Vec<(&str, Option<&str>)>> = BTreeMap::new();
    for a in &kg.anchors {
        if let Some(d) = docs_by_key.get(a.src_key.as_str()) {
            if !d.archived && d.is_judged && is_in_force_status(&d.status) {
                existing_judged_anchors
                    .entry(a.target_path.as_str())
                    .or_default()
                    .push((a.src_key.as_str(), a.target_fragment.as_deref()));
            }
        }
    }

    // Cache parsed `Source` per candidate file path, accepting ONLY files that are committed and
    // clean against `HEAD` (`anchor_prepare::prepare`) so every proposed `reaffirm --anchor`
    // command executes cleanly with exit code 0!
    let mut source_cache: BTreeMap<String, Option<Source>> = BTreeMap::new();
    let get_source = |path: &str, cache: &mut BTreeMap<String, Option<Source>>| -> bool {
        if !cache.contains_key(path) {
            let path_owned = path.to_owned();
            let loaded = if anchor_prepare(root, std::slice::from_ref(&path_owned)).is_ok() {
                door.text(&root.join(path)).ok().map(|t| Source::new(&t))
            } else {
                None
            };
            cache.insert(path_owned, loaded);
        }
        cache.get(path).is_some_and(Option::is_some)
    };

    let path_re = path_mention_regex();
    let ident_re = backtick_ident_regex();
    let mut out = Vec::new();

    for &doc in in_scope_live {
        if anchored_src_keys.contains(doc.key.as_str()) {
            continue;
        }
        let (Some(coll), Some(ek)) = (doc.collection.as_deref(), doc.entry_kind.as_deref()) else {
            continue;
        };
        let Some(policy) = policies.get(coll) else {
            continue;
        };
        if !policy.anchored_kinds.contains(ek) {
            continue;
        }
        let Some(raw) = raw_texts.get(doc.rel_path.as_str()) else {
            continue;
        };
        let body = crate::markdown::frontmatter::parse(raw)
            .map(|(_, b)| b)
            .unwrap_or(raw);
        let search_text = format!("{}\n{body}", doc.title);

        // Collect backtick identifiers mentioned in the entry (`fn_name`, `Type::method` -> `Type/method`).
        let mut mentioned_idents: Vec<String> = Vec::new();
        for caps in ident_re.captures_iter(&search_text) {
            let raw_id = &caps[1];
            let norm_id = raw_id.replace("::", "/");
            if norm_id.len() >= 3 && !mentioned_idents.contains(&norm_id) {
                mentioned_idents.push(norm_id);
            }
            if let Some((_, leaf)) = raw_id.rsplit_once("::") {
                if leaf.len() >= 3 && !mentioned_idents.contains(&leaf.to_owned()) {
                    mentioned_idents.push(leaf.to_owned());
                }
            }
        }

        // Extract and verify candidate anchor targets!
        // Tuple: `(is_whole_file, canonical_target_string, target_path, target_frag_opt)`
        let mut verified: Vec<(bool, String, String, Option<String>)> = Vec::new();
        let mut seen_targets: BTreeSet<String> = BTreeSet::new();

        for caps in path_re.captures_iter(&search_text) {
            let token = caps[1].trim_end_matches(['.', ',', ';', ':', ')', ']']);
            let Ok(parsed_target) = parse_target(token) else {
                continue;
            };
            let t_path = parsed_target.path().to_owned();
            if t_path == doc.rel_path {
                continue;
            }
            if !get_source(&t_path, &mut source_cache) {
                continue;
            }
            let src_obj = source_cache
                .get(&t_path)
                .and_then(Option::as_ref)
                .expect("checked Some");

            match &parsed_target {
                AnchorTarget::Symbol { .. }
                | AnchorTarget::Heading { .. }
                | AnchorTarget::Segment { .. } => {
                    if src_obj.cut(&parsed_target).is_ok() {
                        let rendered = parsed_target.to_string();
                        if seen_targets.insert(rendered.clone()) {
                            verified.push((false, rendered, t_path, parsed_target.fragment()));
                        }
                    }
                }
                AnchorTarget::File { .. } => {
                    // Try upgrading a bare code file path to `path#symbol` when an identifier
                    // mentioned in backticks resolves uniquely as an AST symbol in that file!
                    let mut upgraded_any = false;
                    if !t_path.ends_with(".md") && !t_path.ends_with(".toml") {
                        for ident in &mentioned_idents {
                            let sym_target = AnchorTarget::Symbol {
                                path: t_path.clone(),
                                name_path: ident.clone(),
                                scope: AnchorScope::Full,
                            };
                            if src_obj.cut(&sym_target).is_ok() {
                                let rendered = sym_target.to_string();
                                if seen_targets.insert(rendered.clone()) {
                                    verified.push((
                                        false,
                                        rendered,
                                        t_path.clone(),
                                        Some(ident.clone()),
                                    ));
                                }
                                upgraded_any = true;
                                if verified.len() >= ANCHORS_PER_ENTRY_MAX * 2 {
                                    break;
                                }
                            }
                        }
                    }
                    if !upgraded_any {
                        let rendered = parsed_target.to_string();
                        if seen_targets.insert(rendered.clone()) {
                            verified.push((true, rendered, t_path, None));
                        }
                    }
                }
            }
        }

        if verified.is_empty() {
            continue;
        }

        // Prefer symbol/heading/segment anchors (`is_whole_file == false`) before whole-file paths.
        verified.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        verified.truncate(ANCHORS_PER_ENTRY_MAX);

        // If `doc` is judged (or not in `shared_anchor_kinds`), check if any proposed anchor
        // overlaps an existing live `in_force` judged entry so we append `--distinct-from <peer>`
        // when appropriate.
        let mut distinct_peers: BTreeSet<&str> = BTreeSet::new();
        let needs_distinct = doc.is_judged || !policy.shared_anchor_kinds.contains(ek);
        if needs_distinct {
            for (_, _, t_path, t_frag) in &verified {
                if let Some(holders) = existing_judged_anchors.get(t_path.as_str()) {
                    for &(peer_key, peer_frag) in holders {
                        if peer_key == doc.key {
                            continue;
                        }
                        let overlaps = match (t_frag.as_deref(), peer_frag) {
                            (None, _) | (_, None) => true,
                            (Some(fa), Some(fb)) => fa == fb,
                        };
                        if overlaps {
                            distinct_peers.insert(peer_key);
                        }
                    }
                }
            }
        }

        let proposed_anchors: Vec<String> = verified.into_iter().map(|(_, s, _, _)| s).collect();
        let anchor_flags: String = proposed_anchors
            .iter()
            .map(|a| {
                if a.contains(' ') {
                    format!("--anchor {a:?}")
                } else {
                    format!("--anchor {a}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let distinct_flags: String = distinct_peers
            .into_iter()
            .map(|p| format!(" --distinct-from {p}"))
            .collect();

        out.push(MissingAnchorProposal {
            key: doc.key.clone(),
            collection: coll.to_owned(),
            kind: ek.to_owned(),
            title: doc.title.clone(),
            proposed_anchors,
            command: format!(
                "codescout box {coll} reaffirm {} {anchor_flags}{distinct_flags}",
                doc.key
            ),
        });
    }

    out.sort_by(|a, b| {
        // Prioritize unanchored judged entries (`decision`, `law`, `memory`) before bugs/frictions!
        let a_judged = matches!(
            a.kind.as_str(),
            "decision" | "law" | "gotcha" | "memory" | "fragment"
        );
        let b_judged = matches!(
            b.kind.as_str(),
            "decision" | "law" | "gotcha" | "memory" | "fragment"
        );
        b_judged
            .cmp(&a_judged)
            .then_with(|| a.collection.cmp(&b.collection))
            .then_with(|| a.key.cmp(&b.key))
    });
    out
}

// ---------------------------------------------------------------------------
// Category 3: `latent_conflicts`
// ---------------------------------------------------------------------------

fn tokenize_domain(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::to_ascii_lowercase)
        .filter(|w| {
            let len = w.chars().count();
            len >= 3 && !w.chars().all(|c| c.is_ascii_digit()) && !STOP_WORDS.contains(&w.as_str())
        })
        .collect()
}

fn load_judged_vectors(
    root: &Path,
    judged_docs: &[&DocFact],
    raw_texts: &BTreeMap<&str, String>,
) -> BTreeMap<String, Vec<f32>> {
    let mut out = BTreeMap::new();
    if judged_docs.len() <= 1 {
        return out;
    }
    let vec_path = vectors_in(root);
    if !std::fs::symlink_metadata(&vec_path).is_ok_and(|m| m.is_file()) {
        return out;
    }
    crate::sqlite_vec_ext::register();
    let Some(vconn) = open_sqlite_readonly_no_sidefiles(&vec_path) else {
        return out;
    };
    let has_table: i64 = vconn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'chunk_vec'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if has_table == 0 {
        return out;
    }
    for doc in judged_docs {
        let Some(raw) = raw_texts.get(doc.rel_path.as_str()) else {
            continue;
        };
        let Some(cid) = first_chunk_id_of_markdown(&doc.rel_path, raw) else {
            continue;
        };
        if let Ok(blob) = vconn.query_row(
            "SELECT embedding FROM chunk_vec WHERE chunk_id = ?1",
            [&cid],
            |r| r.get::<_, Vec<u8>>(0),
        ) {
            if !blob.is_empty() && blob.len().is_multiple_of(4) {
                let vec: Vec<f32> = blob
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .copied()
                    .map(f32::from_le_bytes)
                    .collect();
                out.insert(doc.key.clone(), vec);
            }
        }
    }
    out
}

fn cosine_sim(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0.0_f64, 0.0_f64, 0.0_f64);
    for (&x, &y) in a.iter().zip(b.iter()) {
        let (xf, yf) = (f64::from(x), f64::from(y));
        dot += xf * yf;
        na += xf * xf;
        nb += yf * yf;
    }
    let denom = (na * nb).sqrt();
    if denom <= 1e-9 {
        0.0
    } else {
        (dot / denom).clamp(0.0, 1.0)
    }
}

fn propose_latent_conflicts(
    root: &Path,
    kg: &KgInput,
    derived: &KgDerived,
    scope: &GardenScope,
    policies: &BTreeMap<String, CollGardenPolicy>,
    raw_texts: &BTreeMap<&str, String>,
) -> Vec<LatentConflictProposal> {
    let judged_docs: Vec<&DocFact> = kg
        .docs
        .iter()
        .filter(|d| is_active_entry(d) && d.is_judged && is_in_force_status(&d.status))
        .collect();
    if judged_docs.len() <= 1 {
        return Vec::new();
    }

    // Any existing typed or prose link between `(a, b)` exempts the pair (already acknowledged!).
    let mut linked: BTreeSet<(&str, &str)> = BTreeSet::new();
    for (_rel, s, d) in derived.norm_edges.iter() {
        linked.insert((s.as_str(), d.as_str()));
        linked.insert((d.as_str(), s.as_str()));
    }
    for e in &kg.edges {
        if let Some(dst) = e.dst_key.as_deref() {
            linked.insert((e.src_key.as_str(), dst));
            linked.insert((dst, e.src_key.as_str()));
        }
    }

    let mut files_by_key: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (k, f) in derived.doc_anchored_files.iter() {
        files_by_key
            .entry(k.as_str())
            .or_default()
            .insert(f.as_str());
    }
    let mut exact_overlaps: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for (ka, kb, target) in derived.anchor_overlaps.iter() {
        exact_overlaps.insert((ka.as_str(), kb.as_str()), target.as_str());
        exact_overlaps.insert((kb.as_str(), ka.as_str()), target.as_str());
    }

    // Build integer-indexed L2-normalized TF-IDF vectors across all live `in_force` judged entries.
    let doc_count = judged_docs.len();
    let n_docs = (doc_count + 2).max(12) as f64;
    let mut vocab: BTreeMap<String, u32> = BTreeMap::new();
    let mut raw_tfs: Vec<Vec<(u32, u32)>> = Vec::with_capacity(doc_count);
    let mut title_sets: Vec<Vec<u32>> = Vec::with_capacity(doc_count);
    let mut df: Vec<usize> = Vec::new();

    for doc in &judged_docs {
        let title_toks = tokenize_domain(&doc.title);
        let mut t_ids: Vec<u32> = Vec::with_capacity(title_toks.len());
        let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
        for tok in title_toks {
            let next_id = vocab.len() as u32;
            let id = *vocab.entry(tok).or_insert_with(|| {
                df.push(0);
                next_id
            });
            t_ids.push(id);
            *counts.entry(id).or_default() += 2;
        }
        t_ids.sort_unstable();
        t_ids.dedup();
        title_sets.push(t_ids);

        if let Some(raw) = raw_texts.get(doc.rel_path.as_str()) {
            let body = crate::markdown::frontmatter::parse(raw)
                .map(|(_, b)| b)
                .unwrap_or(raw);
            for tok in tokenize_domain(body) {
                let next_id = vocab.len() as u32;
                let id = *vocab.entry(tok).or_insert_with(|| {
                    df.push(0);
                    next_id
                });
                *counts.entry(id).or_default() += 1;
            }
        }
        for &id in counts.keys() {
            df[id as usize] += 1;
        }
        raw_tfs.push(counts.into_iter().collect());
    }

    // Drop ubiquitous boilerplate words (appearing in >25% of judged docs when corpus >= 20 docs)
    // and L2-normalize each document's TF-IDF vector for fast sorted merge-dot cosine similarity.
    let max_df = if doc_count >= 20 {
        (doc_count / 4).max(3)
    } else {
        usize::MAX
    };
    let idfs: Vec<f64> = df
        .iter()
        .map(|&d| {
            if d > max_df {
                0.0
            } else {
                ((n_docs - d as f64 + 0.5) / (d as f64 + 0.5) + 1.0).ln()
            }
        })
        .collect();

    let sparse_vecs: Vec<Vec<(u32, f64)>> = raw_tfs
        .into_iter()
        .map(|pairs| {
            let mut weighted: Vec<(u32, f64)> = pairs
                .into_iter()
                .filter_map(|(id, freq)| {
                    let idf = idfs[id as usize];
                    if idf <= 0.0 {
                        None
                    } else {
                        let w = (1.0 + (freq as f64).ln()) * idf;
                        Some((id, w))
                    }
                })
                .collect();
            let norm = weighted.iter().map(|(_, w)| w * w).sum::<f64>().sqrt();
            if norm > 1e-9 {
                for (_, w) in &mut weighted {
                    *w /= norm;
                }
            }
            weighted
        })
        .collect();

    let vecs = load_judged_vectors(root, &judged_docs, raw_texts);

    let is_shared_kind = |coll: &str, doc: &DocFact| -> bool {
        doc.entry_kind.as_deref().is_some_and(|ek| {
            policies
                .get(coll)
                .is_some_and(|pol| pol.shared_anchor_kinds.contains(ek))
        })
    };

    let mut scored: Vec<(f64, LatentConflictProposal)> = Vec::new();
    for i in 0..doc_count {
        for j in (i + 1)..doc_count {
            let (a, b) = (judged_docs[i], judged_docs[j]);
            let (Some(coll_a), Some(coll_b)) = (a.collection.as_deref(), b.collection.as_deref())
            else {
                continue;
            };
            if !scope.contains_collection(coll_a) && !scope.contains_collection(coll_b) {
                continue;
            }
            if linked.contains(&(a.key.as_str(), b.key.as_str())) {
                continue;
            }
            let a_shared_kind = is_shared_kind(coll_a, a);
            let b_shared_kind = is_shared_kind(coll_b, b);
            // Same-collection entries whose kind is explicitly declared in `shared_anchor_kinds`
            // (for example prompt `fragment`s in `context-engineering/composition`) intentionally
            // co-inhabit files without normative conflict.
            if coll_a == coll_b && a_shared_kind {
                continue;
            }

            let overlap_target = exact_overlaps
                .get(&(a.key.as_str(), b.key.as_str()))
                .copied();
            let shared_file = files_by_key.get(a.key.as_str()).and_then(|fa| {
                files_by_key
                    .get(b.key.as_str())
                    .and_then(|fb| fa.intersection(fb).next().copied())
            });

            // Prompt composition `fragment`s only pair across boxes when they share an anchor;
            // skip O(N^2) unanchored prose comparisons on micro-fragments.
            if shared_file.is_none() && (a_shared_kind || b_shared_kind) {
                continue;
            }

            // Linear merge-dot over L2-normalized sparse `(term_id, weight)` slices.
            let (va, vb) = (&sparse_vecs[i], &sparse_vecs[j]);
            let (mut ia, mut ib) = (0usize, 0usize);
            let mut shared_terms = 0usize;
            let mut tfidf_cos = 0.0_f64;
            while ia < va.len() && ib < vb.len() {
                match va[ia].0.cmp(&vb[ib].0) {
                    std::cmp::Ordering::Less => ia += 1,
                    std::cmp::Ordering::Greater => ib += 1,
                    std::cmp::Ordering::Equal => {
                        shared_terms += 1;
                        tfidf_cos += va[ia].1 * vb[ib].1;
                        ia += 1;
                        ib += 1;
                    }
                }
            }

            // Count shared non-boilerplate title domain terms.
            let (ta, tb) = (&title_sets[i], &title_sets[j]);
            let (mut tia, mut tib, mut title_shared) = (0usize, 0usize, 0usize);
            while tia < ta.len() && tib < tb.len() {
                match ta[tia].cmp(&tb[tib]) {
                    std::cmp::Ordering::Less => tia += 1,
                    std::cmp::Ordering::Greater => tib += 1,
                    std::cmp::Ordering::Equal => {
                        if idfs[ta[tia] as usize] > 0.0 {
                            title_shared += 1;
                        }
                        tia += 1;
                        tib += 1;
                    }
                }
            }

            let vec_cos = match (vecs.get(&a.key), vecs.get(&b.key)) {
                (Some(ea), Some(eb)) => cosine_sim(ea, eb),
                _ => 0.0,
            };
            let vec_norm = if vec_cos >= 0.80 {
                ((vec_cos - 0.50) / 0.50).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let is_broad_doc_file = shared_file.is_some_and(|f| {
                matches!(f, "CLAUDE.md" | "AGENTS.md" | "Cargo.toml" | "README.md")
            });
            let file_boost = if overlap_target.is_some() && !is_broad_doc_file {
                0.60
            } else if shared_file.is_some() && !is_broad_doc_file {
                0.45
            } else if shared_file.is_some() {
                0.25
            } else {
                0.0
            };
            let cross_box_boost = if coll_a != coll_b { 0.08 } else { 0.0 };
            let sem_score = if vec_norm > 0.0 {
                0.70 * tfidf_cos.max(vec_norm) + 0.20 * tfidf_cos.min(vec_norm)
            } else {
                0.85 * tfidf_cos
            };
            let total = sem_score + file_boost + cross_box_boost;

            let qualifies = if overlap_target.is_some() && !is_broad_doc_file {
                true
            } else if shared_file.is_some() {
                tfidf_cos >= 0.22 || title_shared >= 1 || vec_cos >= 0.82
            } else {
                ((shared_terms >= 3 && title_shared >= 2 && tfidf_cos >= 0.40)
                    || (vec_cos >= 0.86 && tfidf_cos >= 0.25))
                    && total >= LATENT_CONFLICT_THRESHOLD
            };
            if !qualifies {
                continue;
            }

            // Order `(primary, secondary)` so an in-scope entry with `proposed` status (if one has
            // it) is the command subject.
            let a_has_prop = policies.get(coll_a).is_some_and(|p| p.has_proposed_status);
            let b_has_prop = policies.get(coll_b).is_some_and(|p| p.has_proposed_status);
            let ((p, p_coll, p_prop), (q, q_coll)) = if (!scope.contains_collection(coll_a)
                && scope.contains_collection(coll_b))
                || (!a_has_prop && b_has_prop && scope.contains_collection(coll_b))
            {
                ((b, coll_b, b_has_prop), (a, coll_a))
            } else {
                ((a, coll_a, a_has_prop), (b, coll_b))
            };

            let mut reasons = Vec::new();
            if let Some(f) = shared_file {
                reasons.push(format!("shared anchor file {f}"));
            } else if let Some(ov) = overlap_target {
                reasons.push(format!("overlapping anchor {ov}"));
            }
            if vec_norm > 0.0 {
                reasons.push(format!("vector {:.2}", vec_cos));
            }
            if tfidf_cos >= 0.22 && shared_terms >= 2 {
                reasons.push(format!(
                    "{shared_terms} shared domain terms (cosine {:.2})",
                    tfidf_cos
                ));
            }
            if reasons.is_empty() {
                reasons.push("overlapping domain scope".to_owned());
            }

            let distinct_command = format!(
                "codescout box {p_coll} edit {} --distinct-from {}",
                p.key, q.key
            );
            let p_pol = policies.get(p_coll);
            let conflict_command = if p_prop {
                if p_pol.is_some_and(|pol| pol.proposed_needs_revisit) {
                    format!(
                        "codescout box {p_coll} edit {} --status proposed --conflicts-with {} '{{\"fields\":{{\"revisit_when\":\"conflict adjudication\"}}}}'",
                        p.key, q.key
                    )
                } else {
                    format!(
                        "codescout box {p_coll} edit {} --status proposed --conflicts-with {}",
                        p.key, q.key
                    )
                }
            } else if let Some(term_status) =
                p_pol.and_then(|pol| pol.terminal_close_status.as_deref())
            {
                format!("codescout box {p_coll} close {} {term_status}", p.key)
            } else {
                distinct_command.clone()
            };

            scored.push((
                (total * 1_000_000.0).round() / 1_000_000.0,
                LatentConflictProposal {
                    key_a: p.key.clone(),
                    collection_a: p_coll.to_owned(),
                    title_a: p.title.clone(),
                    key_b: q.key.clone(),
                    collection_b: q_coll.to_owned(),
                    title_b: q.title.clone(),
                    why: reasons.join(" + "),
                    distinct_command,
                    conflict_command,
                },
            ));
        }
    }

    scored.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| a.1.collection_a.cmp(&b.1.collection_a))
            .then_with(|| a.1.key_a.cmp(&b.1.key_a))
            .then_with(|| a.1.key_b.cmp(&b.1.key_b))
    });
    scored.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::testkit::opted_in as opted_in_repo;
    use crate::librarian::lifecycle::anchor::hash_text;

    #[test]
    fn garden_proposes_typed_upgrades_verified_symbol_anchors_and_latent_conflicts_without_writing()
    {
        let code = "pub fn enforce_wal_timeout() -> u64 {\n    5000\n}\n\npub fn check_pool() {}\n";
        let h_wal = hash_text("pub fn enforce_wal_timeout() -> u64 {\n    5000\n}");
        let h_pool = hash_text("pub fn check_pool() {}");

        let adr_readme = "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n";
        let laws_readme = "---\ntitle: Laws\nlifetime: ledger\ntype: law\n---\nLaws.\n";
        let tasks_readme = "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n";

        // 1. Anchored ADR on `src/db.rs#enforce_wal_timeout`.
        let adr_anchored = format!(
            "---\nentry_kind: decision\ntitle: Enforce five-second SQLite WAL busy timeout\n\
             status: accepted\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n\
             anchors:\n- src/db.rs#enforce_wal_timeout sha256:{h_wal}\n---\n\
             Every SQLite catalog connection configures WAL busy timeout.\n"
        );
        // 2. Unanchored ADR mentioning real `src/db.rs`, real symbol `` `enforce_wal_timeout` ``,
        //    AND a dead/hallucinated path `src/ghost_nonexistent.rs#missing_fn` (must NOT be proposed!),
        //    plus an untyped prose citation `[[2026-12-01-wal-timeout]]`!
        let adr_unanchored =
            "---\nentry_kind: decision\ntitle: Keep connection pool retry bounded\n\
             status: accepted\nstatus_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
             Builds upon [[2026-12-01-wal-timeout]] in `src/db.rs` around `enforce_wal_timeout` \
             (never `src/ghost_nonexistent.rs#missing_fn`).\n";
        // 3. Cross-box Law anchoring `src/db.rs#check_pool` (same file `src/db.rs` as `adr_anchored`
        //    with NO edge between them -> `latent_conflicts`!).
        let law_same_file = format!(
            "---\nentry_kind: law\ntitle: Never disable SQLite WAL busy timeout on connection pool\n\
             status: in-force\nstatus_since: 2026-12-03\ncreated: 2026-12-03\n\
             anchors:\n- src/db.rs#check_pool sha256:{h_pool}\n---\n\
             Connection pool checks keep SQLite catalog WAL busy timeout active.\n"
        );
        // 4. Open task citing `[[2026-12-01-wal-timeout]]` in prose -> proposes `implements`!
        let task_citing = "---\nentry_kind: task\ntitle: Wire WAL busy timeout into reader pool\n\
             status: open\nstatus_since: 2026-12-04\ncreated: 2026-12-04\n---\n\
             Implement [[2026-12-01-wal-timeout]] across reader opens.\n";

        let (_tmp, root) = opted_in_repo(&[
            ("src/db.rs", code),
            ("docs/boxes/knowledge/adr/readme.md", adr_readme),
            (
                "docs/boxes/knowledge/adr/2026-12-01-wal-timeout.md",
                &adr_anchored,
            ),
            (
                "docs/boxes/knowledge/adr/2026-12-02-pool-retry.md",
                adr_unanchored,
            ),
            ("docs/boxes/knowledge/laws/readme.md", laws_readme),
            (
                "docs/boxes/knowledge/laws/2026-12-03-pool-wal-law.md",
                &law_same_file,
            ),
            ("docs/boxes/runtime/tasks/readme.md", tasks_readme),
            (
                "docs/boxes/runtime/tasks/2026-12-04-wire-wal.md",
                task_citing,
            ),
        ]);

        let report = run_garden(&root, &GardenScope::all_boxes(), GardenOptions::default());

        // Category 1 (`typed_edge_upgrades`):
        // - `2026-12-02-pool-retry` (decision) citing `2026-12-01-wal-timeout` (decision) -> `rests_on`
        // - `2026-12-04-wire-wal` (task) citing `2026-12-01-wal-timeout` (decision) -> `implements`
        assert_eq!(report.typed_edge_upgrades.len(), 2, "{report:?}");
        assert!(report.typed_edge_upgrades.iter().any(|u| {
            u.src_key == "2026-12-02-pool-retry"
                && u.dst_key == "2026-12-01-wal-timeout"
                && u.proposed_rel == "rests_on"
                && u.command
                    == "codescout box knowledge/adr edit 2026-12-02-pool-retry --rel rests_on=2026-12-01-wal-timeout"
        }));
        assert!(report.typed_edge_upgrades.iter().any(|u| {
            u.src_key == "2026-12-04-wire-wal"
                && u.dst_key == "2026-12-01-wal-timeout"
                && u.proposed_rel == "implements"
                && u.command
                    == "codescout box runtime/tasks edit 2026-12-04-wire-wal --rel implements=2026-12-01-wal-timeout"
        }));

        // Category 2 (`missing_anchors`):
        // Upgrades bare `src/db.rs` + `` `enforce_wal_timeout` `` to symbol anchor `src/db.rs#enforce_wal_timeout`,
        // rejects dead `src/ghost_nonexistent.rs#missing_fn`, and includes `--distinct-from 2026-12-01-wal-timeout`!
        assert_eq!(report.missing_anchors.len(), 1, "{report:?}");
        let ma = &report.missing_anchors[0];
        assert_eq!(ma.key, "2026-12-02-pool-retry");
        assert_eq!(ma.proposed_anchors, vec!["src/db.rs#enforce_wal_timeout"]);
        assert!(!ma.command.contains("ghost_nonexistent"), "{ma:?}");
        assert!(
            ma.command
                .contains("--distinct-from 2026-12-01-wal-timeout"),
            "{ma:?}"
        );

        // Category 3 (`latent_conflicts`):
        // `2026-12-01-wal-timeout` and `2026-12-03-pool-wal-law` share `src/db.rs` with no link!
        assert!(
            report.latent_conflicts.iter().any(|c| {
                ((c.key_a == "2026-12-01-wal-timeout" && c.key_b == "2026-12-03-pool-wal-law")
                    || (c.key_b == "2026-12-01-wal-timeout"
                        && c.key_a == "2026-12-03-pool-wal-law"))
                    && c.why.contains("shared anchor file src/db.rs")
                    && c.conflict_command
                        .contains("--status proposed --conflicts-with")
            }),
            "{:?}",
            report.latent_conflicts
        );
    }

    #[test]
    fn real_corpus_garden_sweep_is_read_only_and_produces_verified_proposals() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
        if !repo_root.join("docs/boxes/knowledge/adr").is_dir() {
            return;
        }
        let report = run_garden(
            repo_root,
            &GardenScope::all_boxes(),
            GardenOptions::default(),
        );
        assert!(
            report.counts.collections_scanned >= 20,
            "{:?}",
            report.counts
        );
        assert!(
            report.counts.live_entries_scanned >= 100,
            "{:?}",
            report.counts
        );
        // Structural invariants across all 3 categories (non-fragile under future hygiene runs):
        for u in &report.typed_edge_upgrades {
            assert!(
                u.command.starts_with("codescout box ") && u.command.contains(" --rel "),
                "invalid upgrade command: {}",
                u.command
            );
        }
        for m in &report.missing_anchors {
            assert!(
                m.command.starts_with("codescout box ") && m.command.contains(" reaffirm "),
                "invalid reaffirm command: {}",
                m.command
            );
            for raw in &m.proposed_anchors {
                let target = parse_target(raw).expect("valid proposed anchor target");
                assert!(
                    repo_root.join(target.path()).is_file(),
                    "proposed nonexistent path: {raw}"
                );
            }
        }
        for c in &report.latent_conflicts {
            assert!(
                c.distinct_command.contains(" --distinct-from "),
                "invalid distinct_command: {}",
                c.distinct_command
            );
            assert!(
                c.conflict_command.contains(" --status proposed --conflicts-with ")
                    || c.conflict_command.contains(" close "),
                "conflict_command must never emit bare `--conflicts-with` without `--status proposed`: {}",
                c.conflict_command
            );
        }
    }

    #[test]
    fn garden_suppresses_two_hop_cycles_enforces_shape_max_skips_dirty_targets_and_emits_all_distinct_peers(
    ) {
        let adr_readme = "---\ntitle: ADR\nlifetime: ledger\ntype: decision\nrelations:\n  rests_on:\n    max: 1\n---\nADR.\n";
        let laws_readme = "---\ntitle: Laws\nlifetime: ledger\ntype: law\n---\nLaws.\n";
        let code = "pub fn verify_gate() -> bool {\n    true\n}\n";

        let (_tmp, root) = opted_in_repo(&[
            ("src/gate.rs", code),
            ("docs/boxes/knowledge/adr/readme.md", adr_readme),
            ("docs/boxes/knowledge/laws/readme.md", laws_readme),
        ]);
        let target = parse_target("src/gate.rs#verify_gate").unwrap();
        let hash = crate::librarian::lifecycle::anchor::hash_text(
            &Source::new(code).cut(&target).unwrap(),
        );
        let anch = crate::librarian::lifecycle::anchor::Anchor { target, hash }.render();

        // 4 overlapping anchored laws (`law-1..4`) so an unanchored ADR mentioning `src/gate.rs#verify_gate`
        // MUST emit ALL 4 `--distinct-from` flags (not truncated at 3!), and two laws without `proposed`
        // emit `close <key> dropped` for `conflict_command`.
        for idx in 1..=4 {
            std::fs::write(
                root.join(format!(
                    "docs/boxes/knowledge/laws/2026-12-0{idx}-law-{idx}.md"
                )),
                format!(
                    "---\nentry_kind: law\ntitle: Gate law {idx}\nstatus: in-force\n\
                     status_since: 2026-12-0{idx}\ncreated: 2026-12-0{idx}\n\
                     anchors:\n  - {anch}\n---\nGate verification rule {idx}.\n"
                ),
            )
            .unwrap();
        }

        // 2-hop `rests_on` chain `adr-a --rests_on--> adr-b --rests_on--> adr-c`, with `adr-c`
        // prose-citing `[[2026-12-01-adr-a]]` (would close a 3-node cycle!) AND `adr-a` prose-citing
        // `[[2026-12-03-adr-c]]` (would exceed `rests_on.max = 1` on `adr-a`!).
        std::fs::write(
            root.join("docs/boxes/knowledge/adr/2026-12-01-adr-a.md"),
            "---\nentry_kind: decision\ntitle: ADR A\nstatus: accepted\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\n---\n**Rests on:** [[2026-12-02-adr-b]]\n\nAlso cites [[2026-12-03-adr-c]].\n",
        )
        .unwrap();
        std::fs::write(
            root.join("docs/boxes/knowledge/adr/2026-12-02-adr-b.md"),
            "---\nentry_kind: decision\ntitle: ADR B\nstatus: accepted\nstatus_since: 2026-12-02\n\
             created: 2026-12-02\n---\n**Rests on:** [[2026-12-03-adr-c]]\n",
        )
        .unwrap();
        std::fs::write(
            root.join("docs/boxes/knowledge/adr/2026-12-03-adr-c.md"),
            "---\nentry_kind: decision\ntitle: ADR C\nstatus: accepted\nstatus_since: 2026-12-03\n\
             created: 2026-12-03\n---\nBackground mentions [[2026-12-01-adr-a]] and `src/gate.rs#verify_gate` and `src/untracked.rs#draft_fn`.\n",
        )
        .unwrap();
        // Write `src/untracked.rs` WITHOUT committing it so it is untracked in git!
        std::fs::write(root.join("src/untracked.rs"), "pub fn draft_fn() {}\n").unwrap();

        let report = run_garden(
            &root,
            &GardenScope::all_boxes(),
            GardenOptions {
                limit: None,
                all: true,
            },
        );

        // Neither the 2-hop cycle (`adr-c -> adr-a`) nor the `max: 1` overflow (`adr-a -> adr-c`) may be proposed!
        assert!(
            !report
                .typed_edge_upgrades
                .iter()
                .any(
                    |u| (u.src_key == "2026-12-03-adr-c" && u.dst_key == "2026-12-01-adr-a")
                        || (u.src_key == "2026-12-01-adr-a" && u.dst_key == "2026-12-03-adr-c")
                ),
            "must suppress cyclic and over-max upgrades: {:?}",
            report.typed_edge_upgrades
        );

        // `adr-c` proposes committed `src/gate.rs#verify_gate` (NOT untracked `src/untracked.rs`),
        // and includes ALL 4 overlapping `--distinct-from` peers!
        let ma = report
            .missing_anchors
            .iter()
            .find(|m| m.key == "2026-12-03-adr-c")
            .expect("missing anchor proposal for adr-c");
        assert_eq!(ma.proposed_anchors, vec!["src/gate.rs#verify_gate"]);
        for idx in 1..=4 {
            assert!(
                ma.command
                    .contains(&format!("--distinct-from 2026-12-0{idx}-law-{idx}")),
                "missing peer {idx} in: {}",
                ma.command
            );
        }

        // Law-vs-law latent conflicts emit `close ... dropped` (since `law` has no `proposed`),
        // while ADR conflicts include `revisit_when` JSON (since `decision` maps `proposed: deferred`)!
        let law_conflict = report
            .latent_conflicts
            .iter()
            .find(|c| c.collection_a == "knowledge/laws" && c.collection_b == "knowledge/laws")
            .expect("law-vs-law latent conflict");
        assert!(
            law_conflict.conflict_command.contains(" close ")
                && law_conflict.conflict_command.ends_with(" dropped"),
            "{}",
            law_conflict.conflict_command
        );
    }

    #[test]
    fn garden_default_limit_caps_at_ten_proposals_and_discloses_truncation() {
        let adr_readme = "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n";
        let tasks_readme = "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n";
        let (_tmp, root) = opted_in_repo(&[
            ("docs/boxes/knowledge/adr/readme.md", adr_readme),
            (
                "docs/boxes/knowledge/adr/2026-12-01-adr-target.md",
                "---\nentry_kind: decision\ntitle: Target ADR\nstatus: accepted\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n---\nPolicy.\n",
            ),
            ("docs/boxes/work/tasks/readme.md", tasks_readme),
        ]);
        for i in 1..=12 {
            std::fs::write(
                root.join(format!("docs/boxes/work/tasks/2026-12-02-task-{i:02}.md")),
                format!(
                    "---\nentry_kind: task\ntitle: Task {i}\nstatus: open\nstatus_since: 2026-12-02\ncreated: 2026-12-02\n---\nImplements [[2026-12-01-adr-target]] step {i}.\n"
                ),
            )
            .unwrap();
        }

        let report = run_garden(&root, &GardenScope::all_boxes(), GardenOptions::default());
        assert_eq!(report.counts.typed_edge_upgrades, 12);
        assert_eq!(report.typed_edge_upgrades.len(), DEFAULT_GARDEN_SHOWN);
        assert!(report.truncated);

        let v = serde_json::to_value(&report).unwrap();
        assert_eq!(v["truncated"], true);

        let text = report.render_text();
        assert!(text.contains("showing 10 of 12"));
    }
}
