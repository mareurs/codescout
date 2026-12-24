//! Zero-dependency Polonius/`datafrog`-style semi-naive stratified Datalog engine and KG evaluator.
//!
//! - **Stratum 1 (Positive Fixpoints):**
//!   - Normalized directed edges `norm_edge(rel, src, dst)` (materializing inverse `blocks` ->
//!     `depends_on`, `superseded_by` -> `supersedes`, `supports` -> `rests_on`, `contains` ->
//!     `part_of`, `implemented_by` -> `implements`, `verifies` -> `verified_by`, `promoted_to` ->
//!     `promoted_from`, and symmetric `conflicts_with`, `duplicates`, `relates_to`).
//!   - Transitive closures via semi-naive delta joins: `depends_on`, `rests_on`, `part_of`,
//!     `supersedes`, `implements`, and `requires`.
//!   - Anchor fragment -> file rollups and overlapping-anchor pairs.
//! - **Stratum 2 (Closed-World Negation & Violation Predicates):**
//!   1. `shape_violation` (`min`, `max`, `to_types`, `to_collections`, `to_status`, respecting
//!      `when_status` on live entries)
//!   2. `broken_relation_target` (live entry's typed relation `origin IN ('body_rel', 'frontmatter_ref')`
//!      targets an unknown, ambiguous, malformed, or deleted local key)
//!   3. `relation_cycle` (cycles in `depends_on`, `rests_on`, `part_of`, or `requires`, reported
//!      deterministically once at the lexicographically lowest key of the cycle)
//!   4. `dependency_abandoned` (live open/blocked/deferred entry `depends_on` a target closed in an
//!      unsatisfying status such as `dropped` or `wontfix`)
//!   5. `active_conflict` (two live non-`proposed` entries linked by `conflicts_with`)
//!   6. `stale_supersession_cite` (live entry forward-relates via `rests_on` or `implements` to a
//!      target `Y` superseded by `X`, without relating to `X`)

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::ontology::{EdgeOrigin, RelationDirection};
use super::shapes::RelationShape;
use super::witness::FailureWitness;
use crate::librarian::lifecycle::schema::StatusClass;

// ---------------------------------------------------------------------------
// Polonius / `datafrog`-style Semi-Naive Datalog Engine
// ---------------------------------------------------------------------------

/// An immutable sorted, deduplicated relation of tuples `T`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation<T: Ord> {
    pub elements: Vec<T>,
}

impl<T: Ord> Default for Relation<T> {
    fn default() -> Self {
        Self {
            elements: Vec::new(),
        }
    }
}

impl<T: Ord> Relation<T> {
    pub fn from_vec(mut elements: Vec<T>) -> Self {
        elements.sort();
        elements.dedup();
        Self { elements }
    }

    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    pub fn contains(&self, item: &T) -> bool {
        self.elements.binary_search(item).is_ok()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.elements.iter()
    }
}

impl<T: Ord + Clone> Relation<T> {
    fn merge(a: Self, b: Self) -> Self {
        let mut out = Vec::with_capacity(a.len() + b.len());
        let mut ia = a.elements.into_iter().peekable();
        let mut ib = b.elements.into_iter().peekable();
        while let (Some(pa), Some(pb)) = (ia.peek(), ib.peek()) {
            match pa.cmp(pb) {
                std::cmp::Ordering::Less => out.push(ia.next().expect("peeked")),
                std::cmp::Ordering::Greater => out.push(ib.next().expect("peeked")),
                std::cmp::Ordering::Equal => {
                    out.push(ia.next().expect("peeked"));
                    let _ = ib.next();
                }
            }
        }
        out.extend(ia);
        out.extend(ib);
        Self { elements: out }
    }
}

impl<T: Ord> FromIterator<T> for Relation<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self::from_vec(iter.into_iter().collect())
    }
}

/// Semi-naive iterative Datalog variable tracking `stable` runs, the `recent` delta batch, and
/// `to_add` candidate batches for the next iteration.
#[derive(Debug, Default)]
pub struct Variable<T: Ord + Clone> {
    stable: Vec<Relation<T>>,
    pub recent: Relation<T>,
    to_add: Vec<Relation<T>>,
}

impl<T: Ord + Clone> Variable<T> {
    pub fn new() -> Self {
        Self {
            stable: Vec::new(),
            recent: Relation::default(),
            to_add: Vec::new(),
        }
    }

    pub fn from_relation(seed: Relation<T>) -> Self {
        let mut v = Self::new();
        if !seed.is_empty() {
            v.to_add.push(seed);
        }
        v
    }

    pub fn insert(&mut self, batch: Relation<T>) {
        if !batch.is_empty() {
            self.to_add.push(batch);
        }
    }

    fn in_stable(&self, item: &T) -> bool {
        self.stable.iter().any(|r| r.contains(item))
    }

    /// Advance one semi-naive step: fold `recent` into `stable`, deduplicate `to_add` against
    /// `stable`, and return `true` while `recent` is non-empty.
    pub fn step(&mut self) -> bool {
        if !self.recent.is_empty() {
            let mut run = std::mem::take(&mut self.recent);
            while self
                .stable
                .last()
                .is_some_and(|last| last.len() <= 2 * run.len())
            {
                let prev = self.stable.pop().expect("checked last");
                run = Relation::merge(prev, run);
            }
            self.stable.push(run);
        }

        if self.to_add.is_empty() {
            return false;
        }
        let mut batch = self.to_add.pop().expect("checked non-empty");
        while let Some(more) = self.to_add.pop() {
            batch = Relation::merge(batch, more);
        }
        batch.elements.retain(|item| !self.in_stable(item));
        self.recent = batch;
        !self.recent.is_empty()
    }

    /// Finish the fixpoint and return the unified sorted relation.
    pub fn complete(mut self) -> Relation<T> {
        while self.step() {}
        let mut acc = Relation::default();
        for run in self.stable {
            acc = Relation::merge(acc, run);
        }
        acc
    }
}

/// Linear sorted merge-join over two sorted `(Key, Val)` slices.
fn merge_join_slices<K, V1, V2, R>(
    left: &[(K, V1)],
    right: &[(K, V2)],
    mut logic: impl FnMut(&K, &V1, &V2) -> R,
    out: &mut Vec<R>,
) where
    K: Ord,
{
    let (mut i, mut j) = (0, 0);
    while i < left.len() && j < right.len() {
        match left[i].0.cmp(&right[j].0) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                let i_start = i;
                while i < left.len() && left[i].0 == left[i_start].0 {
                    i += 1;
                }
                let j_start = j;
                while j < right.len() && right[j].0 == right[j_start].0 {
                    j += 1;
                }
                for (k, v1) in &left[i_start..i] {
                    for (_, v2) in &right[j_start..j] {
                        out.push(logic(k, v1, v2));
                    }
                }
            }
        }
    }
}

/// Semi-naive join `delta(var) ⋈ static_rel`: joins only `var.recent` against `static_rel`.
pub fn join_with_relation<K, V1, V2, R>(
    var: &Variable<(K, V1)>,
    rel: &Relation<(K, V2)>,
    mut logic: impl FnMut(&K, &V1, &V2) -> R,
) -> Relation<R>
where
    K: Ord + Clone,
    V1: Ord + Clone,
    V2: Ord + Clone,
    R: Ord + Clone,
{
    let mut out = Vec::new();
    if !var.recent.is_empty() && !rel.is_empty() {
        merge_join_slices(&var.recent.elements, &rel.elements, &mut logic, &mut out);
    }
    Relation::from_vec(out)
}

/// Semi-naive join `var1 ⋈ var2`: `(recent1 ⋈ stable2) ∪ (stable1 ⋈ recent2) ∪ (recent1 ⋈ recent2)`.
pub fn join_variables<K, V1, V2, R>(
    var1: &Variable<(K, V1)>,
    var2: &Variable<(K, V2)>,
    mut logic: impl FnMut(&K, &V1, &V2) -> R,
) -> Relation<R>
where
    K: Ord + Clone,
    V1: Ord + Clone,
    V2: Ord + Clone,
    R: Ord + Clone,
{
    let mut out = Vec::new();
    if !var1.recent.is_empty() {
        for run2 in &var2.stable {
            merge_join_slices(&var1.recent.elements, &run2.elements, &mut logic, &mut out);
        }
        if !var2.recent.is_empty() {
            merge_join_slices(
                &var1.recent.elements,
                &var2.recent.elements,
                &mut logic,
                &mut out,
            );
        }
    }
    if !var2.recent.is_empty() {
        for run1 in &var1.stable {
            merge_join_slices(&run1.elements, &var2.recent.elements, &mut logic, &mut out);
        }
    }
    Relation::from_vec(out)
}

/// Compute transitive closure `TC(E)` of directed edges `(src, dst)` using the semi-naive
/// `Variable` delta fixpoint loop:
///   `tc(x, y) :- edge(x, y).`
///   `tc(x, z) :- tc(x, y), edge(y, z).`
pub fn transitive_closure(edges: &[(String, String)]) -> Relation<(String, String)> {
    if edges.is_empty() {
        return Relation::default();
    }
    // Intern unique node keys in sorted order (`id_a < id_b <=> str_a < str_b`) so the semi-naive
    // Datalog fixpoint loop runs over compact `Copy` `(u32, u32)` tuples with zero heap clones per
    // join iteration, materializing the exact sorted `(String, String)` relation once at fixpoint.
    let mut dict: Vec<&str> = Vec::with_capacity(edges.len() * 2);
    for (s, d) in edges {
        dict.push(s.as_str());
        dict.push(d.as_str());
    }
    dict.sort_unstable();
    dict.dedup();

    let id_of = |s: &str| -> u32 {
        dict.binary_search(&s)
            .expect("all edge endpoints interned in dict") as u32
    };

    let mut raw_by_src: Vec<(u32, u32)> = Vec::with_capacity(edges.len());
    let mut raw_by_dst: Vec<(u32, u32)> = Vec::with_capacity(edges.len());
    for (src, dst) in edges {
        let s = id_of(src);
        let d = id_of(dst);
        raw_by_src.push((s, d));
        raw_by_dst.push((d, s));
    }

    let edge_by_src: Relation<(u32, u32)> = Relation::from_vec(raw_by_src);
    let seed_by_dst: Relation<(u32, u32)> = Relation::from_vec(raw_by_dst);

    let mut tc_by_dst = Variable::from_relation(seed_by_dst);
    while tc_by_dst.step() {
        // Join `tc_by_dst(y, x)` with `edge_by_src(y, z)` -> new `tc_by_dst(z, x)`.
        let next = join_with_relation(&tc_by_dst, &edge_by_src, |_y, x, z| (*z, *x));
        tc_by_dst.insert(next);
    }

    let mut id_pairs: Vec<(u32, u32)> = tc_by_dst
        .complete()
        .elements
        .into_iter()
        .map(|(dst, src)| (src, dst))
        .collect();
    id_pairs.sort_unstable();
    id_pairs.dedup();

    let elements: Vec<(String, String)> = id_pairs
        .into_iter()
        .map(|(s, d)| (dict[s as usize].to_owned(), dict[d as usize].to_owned()))
        .collect();
    Relation { elements }
}

// ---------------------------------------------------------------------------
// Knowledge Graph EDB Facts & Stratified Evaluator
// ---------------------------------------------------------------------------

/// One document or box entry in the KG node universe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocFact {
    /// Canonical key of the document (or `rel_path` when `has_key == false`).
    pub key: String,
    pub has_key: bool,
    pub rel_path: String,
    pub title: String,
    /// Full collection address `<box>/<collection>` when placed in a box collection.
    pub collection: Option<String>,
    /// Collection leaf key (e.g. `composition` for `context-engineering/composition`).
    pub collection_leaf: Option<String>,
    /// Document kind (`entry`, `spec`, `plan`, `convention`, `collection`, ...).
    pub doc_kind: String,
    /// Entry kind when this document is a parsed box entry (`fragment`, `decision`, `bug`, ...).
    pub entry_kind: Option<String>,
    /// Owning core `TypeDef` name (`bug`, `decision`, `law`, `memory`, `task`) if typed.
    pub type_name: Option<String>,
    pub status: String,
    pub status_class: Option<StatusClass>,
    pub archived: bool,
    /// Live (`!archived`, non-terminal for box entries; non-ended for standalone documents).
    pub live: bool,
    /// True when this entry's kind is in its collection's `schema.judged()` set.
    pub is_judged: bool,
}

impl DocFact {
    /// Whether this document matches one of `allowed_types` in a `RelationShape::to_types` check.
    pub fn matches_type(&self, allowed_types: &[String]) -> bool {
        if let Some(ek) = &self.entry_kind {
            if allowed_types.iter().any(|t| t == ek) {
                return true;
            }
            if let Some(tn) = &self.type_name {
                if allowed_types.iter().any(|t| t == tn) {
                    return true;
                }
            }
            false
        } else {
            allowed_types.iter().any(|t| t == &self.doc_kind)
        }
    }

    pub fn display_type(&self) -> &str {
        self.entry_kind.as_deref().unwrap_or(&self.doc_kind)
    }

    /// Whether this document lives in one of `allowed_collections` (`<box>/<collection>` or leaf).
    pub fn matches_collection(&self, allowed_collections: &[String]) -> bool {
        let Some(coll) = &self.collection else {
            return false;
        };
        if allowed_collections.iter().any(|c| c == coll) {
            return true;
        }
        self.collection_leaf
            .as_ref()
            .is_some_and(|leaf| allowed_collections.iter().any(|c| c == leaf))
    }

    pub fn box_address(&self) -> &str {
        self.collection.as_deref().unwrap_or("<box>")
    }
}

/// One raw edge fact hydrated from `derived.db` or working-tree entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeFact {
    pub src_key: String,
    pub src_rel_path: String,
    pub line: u32,
    pub origin: EdgeOrigin,
    pub written_rel: Option<String>,
    pub canonical_rel: Option<String>,
    pub direction: Option<RelationDirection>,
    pub target_repo: Option<String>,
    pub target_key: Option<String>,
    pub target_token: Option<String>,
    /// Resolved unique destination key (`None` when unknown, ambiguous, malformed, or deleted).
    pub dst_key: Option<String>,
    pub resolution_kind: String,
    /// For `FrontmatterRef`, whether the declared `FieldType::Ref` has `many: true`.
    pub ref_many: bool,
    /// For `FrontmatterRef`, the declared target collection `to:` (if known).
    pub ref_to: Option<String>,
    /// For `FrontmatterRef`, the declared allowed target statuses (empty = any).
    pub ref_statuses: Vec<String>,
}

impl EdgeFact {
    /// Target citation token as written (preserving `:TOKEN` on entry citations such as
    /// `doc:F-99` or `repo/doc:F-99`).
    pub fn cited_target(&self) -> Option<String> {
        let key = self.target_key.as_deref()?;
        let with_repo = match self.target_repo.as_deref() {
            Some(r) => format!("{r}/{key}"),
            None => key.to_owned(),
        };
        Some(match self.target_token.as_deref() {
            Some(tok) => format!("{with_repo}:{tok}"),
            None => with_repo,
        })
    }
}

/// One anchor fact hydrated from `derived.db` or frontmatter `anchors:`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchorFact {
    pub src_key: String,
    pub src_rel_path: String,
    pub ord: u32,
    pub target_path: String,
    pub target_fragment: Option<String>,
    pub kind: String,
    pub anchor_scope: String,
}

/// One closed-world relation shape declared by a collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeFact {
    pub collection: String,
    pub rel: String,
    pub shape: RelationShape,
}

/// Full input to the stratified KG evaluator.
#[derive(Debug, Clone, Default)]
pub struct KgInput {
    pub docs: Vec<DocFact>,
    pub edges: Vec<EdgeFact>,
    pub anchors: Vec<AnchorFact>,
    pub shapes: Vec<ShapeFact>,
}

/// Materialized Stratum 1 positive relations and Stratum 2 closed-world violation witnesses.
#[derive(Debug, Clone, Default)]
pub struct KgDerived {
    /// Stratum 1: normalized `(canonical_rel, src_key, dst_key)` triples.
    pub norm_edges: Relation<(String, String, String)>,
    /// Stratum 1: transitive `depends_on(src, dst)`.
    pub trans_depends_on: Relation<(String, String)>,
    /// Stratum 1: transitive `rests_on(src, dst)`.
    pub trans_rests_on: Relation<(String, String)>,
    /// Stratum 1: transitive `part_of(src, dst)`.
    pub trans_part_of: Relation<(String, String)>,
    /// Stratum 1: transitive `supersedes(new, old)`.
    pub trans_supersedes: Relation<(String, String)>,
    /// Stratum 1: transitive `requires(src, dst)`.
    pub trans_requires: Relation<(String, String)>,
    /// Stratum 1: anchor fragment -> whole-file rollup `(src_key, target_path)`.
    pub doc_anchored_files: Relation<(String, String)>,
    /// Stratum 1: overlapping anchor pairs `(key_a, key_b, target_display)` (`key_a < key_b`).
    pub anchor_overlaps: Relation<(String, String, String)>,
    /// Stratum 2: closed-world violation witnesses, sorted deterministically.
    pub witnesses: Vec<FailureWitness>,
}

/// Acyclic canonical relations checked by `relation_cycle` (derived from `CORE_RELATIONS`
/// `acyclic: true` plus `"requires"`).
pub const ACYCLIC_RELATIONS: [&str; 5] = [
    "depends_on",
    "rests_on",
    "supersedes",
    "part_of",
    "requires",
];

/// Unsatisfying closed/terminal statuses for `dependency_abandoned`.
pub const UNSATISFYING_CLOSED_STATUSES: &[&str] = &[
    "dropped",
    "wontfix",
    "wont-fix",
    "wont_fix",
    "duplicate",
    "not-a-bug",
    "not_a_bug",
    "invalid",
    "abandoned",
    "cancelled",
    "canceled",
    "rejected",
    "superseded",
];

/// Satisfying statuses for `depends_on` targets.
pub const SATISFYING_STATUSES: &[&str] = &[
    "done",
    "fixed",
    "fixed-verified",
    "fixed_verified",
    "mitigated",
    "accepted",
    "adopted",
    "in-force",
    "in_force",
    "current",
    "shipped",
    "complete",
    "completed",
    "resolved",
    "promoted",
    "validated",
];

/// Whether a closed/non-live target status triggers `dependency_abandoned`.
pub fn is_abandoned_dependency_status(doc: &DocFact) -> bool {
    let lower = doc.status.to_ascii_lowercase();
    UNSATISFYING_CLOSED_STATUSES.contains(&lower.as_str())
}

/// Whether `doc` has reached a status that satisfies an incoming `depends_on` (or outgoing
/// `blocks`) dependency edge in the work execution DAG (§ 7).
///
/// Completed terminal entries (`done`, `fixed`, `mitigated`, custom non-abandoned `Terminal`
/// statuses) continue to satisfy downstream dependents even after archival; archived entries that
/// remained in an open/uncompleted status (`open`, `taken`, `blocked`, `proposed`) do not.
pub fn is_satisfying_dependency_status(doc: &DocFact) -> bool {
    if is_abandoned_dependency_status(doc) {
        return false;
    }
    if is_settled_normative_doc(doc) {
        return true;
    }
    let lower = doc.status.to_ascii_lowercase();
    if SATISFYING_STATUSES.contains(&lower.as_str()) {
        return true;
    }
    doc.status_class == Some(StatusClass::Terminal)
}

/// True when `doc` is an already-settled normative rule in force (`decision`, `law`, `gotcha`,
/// `memory`, `fragment`), rather than an actionable uncompleted work item.
pub fn is_settled_normative_doc(doc: &DocFact) -> bool {
    doc.is_judged && crate::librarian::lifecycle::timeline::is_in_force_status(&doc.status)
}

/// Work-DAG dependency and downstream fanout facts for one document/entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DagItemState {
    /// True when the entry has at least one `depends_on` (or incoming `blocks`) edge.
    pub has_dependencies: bool,
    /// True when the entry itself qualifies for the `list --ready` frontier.
    pub ready: bool,
    /// Direct `depends_on` target keys that exist and are neither satisfied nor abandoned.
    pub waiting_on: Vec<String>,
    /// Direct `depends_on` target keys closed in an unsatisfying (`is_abandoned_dependency_status`) status.
    pub dependency_abandoned: Vec<String>,
    /// Unresolved/missing/ambiguous `depends_on` citation targets written on this entry.
    pub broken_dependencies: Vec<String>,
    /// True when this entry participates in a `depends_on` cycle.
    pub in_cycle: bool,
    /// Count of distinct live non-archived downstream work items transitively waiting on this item.
    pub unblocks: usize,
}

impl DagItemState {
    /// True when zero unresolved, cyclic, abandoned, or open/unsatisfied dependencies block this item.
    pub fn dependencies_satisfied(&self) -> bool {
        self.waiting_on.is_empty()
            && self.dependency_abandoned.is_empty()
            && self.broken_dependencies.is_empty()
            && !self.in_cycle
    }
}

/// Repository-wide derived Work Execution DAG snapshot (§ 7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkDag {
    pub items: BTreeMap<String, DagItemState>,
    /// Maps every document's `rel_path` to its KG primary `key` (handling shared-stem entries
    /// whose `has_key == false` makes `doc.key == doc.rel_path`).
    pub key_by_rel_path: BTreeMap<String, String>,
}

impl WorkDag {
    pub fn get(&self, key: &str) -> Option<&DagItemState> {
        self.items.get(key)
    }

    pub fn get_for_path_or_key(&self, rel_path: &str, fallback_key: &str) -> Option<&DagItemState> {
        let k = self
            .key_by_rel_path
            .get(rel_path)
            .map_or(fallback_key, String::as_str);
        self.items.get(k)
    }

    pub fn unblocks_of(&self, key: &str) -> usize {
        self.items.get(key).map_or(0, |s| s.unblocks)
    }

    pub fn unblocks_for_path_or_key(&self, rel_path: &str, fallback_key: &str) -> usize {
        self.get_for_path_or_key(rel_path, fallback_key)
            .map_or(0, |s| s.unblocks)
    }

    pub fn is_ready(&self, key: &str) -> bool {
        self.items.get(key).is_some_and(|s| s.ready)
    }
}

/// Compute the Work Execution DAG (`list --ready` frontier, blocker classifications, and
/// transitive downstream `unblocks` fanout counts) from `input` and `derived` (§ 7).
pub fn evaluate_work_dag(input: &KgInput, derived: &KgDerived) -> WorkDag {
    let docs_by_key: BTreeMap<&str, &DocFact> =
        input.docs.iter().map(|d| (d.key.as_str(), d)).collect();
    let key_by_rel_path: BTreeMap<String, String> = input
        .docs
        .iter()
        .map(|d| (d.rel_path.clone(), d.key.clone()))
        .collect();

    let mut items: BTreeMap<String, DagItemState> = BTreeMap::new();
    for &key in docs_by_key.keys() {
        items.insert(key.to_owned(), DagItemState::default());
    }

    // 1. Direct normalized `depends_on` edges (includes inverse `blocks` across all boxes).
    for (rel, src_key, dst_key) in derived.norm_edges.iter() {
        if rel != "depends_on" {
            continue;
        }
        let state = items.entry(src_key.clone()).or_default();
        state.has_dependencies = true;
        match docs_by_key.get(dst_key.as_str()) {
            Some(dst_doc) => {
                if is_abandoned_dependency_status(dst_doc) {
                    if !state.dependency_abandoned.contains(dst_key) {
                        state.dependency_abandoned.push(dst_key.clone());
                    }
                } else if !is_satisfying_dependency_status(dst_doc)
                    && !state.waiting_on.contains(dst_key)
                {
                    state.waiting_on.push(dst_key.clone());
                }
            }
            None => {
                if !state.broken_dependencies.contains(dst_key) {
                    state.broken_dependencies.push(dst_key.clone());
                }
            }
        }
    }

    // 2. Broken / missing / ambiguous `depends_on` edges that could not resolve into `norm_edges`.
    for e in &input.edges {
        if !matches!(e.origin, EdgeOrigin::BodyRel | EdgeOrigin::FrontmatterRef) {
            continue;
        }
        if e.target_repo.is_some() || e.resolution_kind == "cross_repo" {
            continue;
        }
        if e.canonical_rel.as_deref() != Some("depends_on") {
            continue;
        }
        let resolved_ok = e
            .dst_key
            .as_deref()
            .is_some_and(|dst| docs_by_key.contains_key(dst));
        if resolved_ok {
            continue;
        }
        let cited = e.cited_target().unwrap_or_else(|| "<malformed>".to_owned());
        if e.direction == Some(RelationDirection::Inverse) {
            continue;
        }
        let state = items.entry(e.src_key.clone()).or_default();
        state.has_dependencies = true;
        if !state.broken_dependencies.contains(&cited) {
            state.broken_dependencies.push(cited);
        }
    }

    // 3. Cycles & transitive downstream `unblocks(U)` over live non-archived work items `D != U`.
    let mut unblocks_sets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (d_key, u_key) in derived.trans_depends_on.iter() {
        if d_key == u_key {
            if let Some(state) = items.get_mut(d_key.as_str()) {
                state.in_cycle = true;
            }
            continue;
        }
        let Some(d_doc) = docs_by_key.get(d_key.as_str()) else {
            continue;
        };
        if d_doc.entry_kind.is_some()
            && !d_doc.archived
            && d_doc.live
            && !is_settled_normative_doc(d_doc)
        {
            unblocks_sets
                .entry(u_key.as_str())
                .or_default()
                .insert(d_key.as_str());
        }
    }
    for (u_key, downstream) in unblocks_sets {
        if let Some(state) = items.get_mut(u_key) {
            state.unblocks = downstream.len();
        }
    }

    // 4. Finalize deterministic sorting and `ready` predicate per entry.
    for (key, state) in &mut items {
        state.waiting_on.sort();
        state.dependency_abandoned.sort();
        state.broken_dependencies.sort();
        if let Some(doc) = docs_by_key.get(key.as_str()) {
            let open_unclaimed = doc.entry_kind.is_some()
                && !doc.archived
                && doc.live
                && doc.status_class == Some(StatusClass::Open)
                && !matches!(doc.status.as_str(), "taken" | "blocked")
                && !is_settled_normative_doc(doc);
            state.ready = open_unclaimed && state.dependencies_satisfied();
        }
    }

    WorkDag {
        items,
        key_by_rel_path,
    }
}

/// Run Stratum 1 (positive semi-naive fixpoints) followed by Stratum 2 (closed-world negation &
/// violation witnesses).
pub fn evaluate_kg(input: &KgInput) -> KgDerived {
    let docs_by_key: BTreeMap<&str, &DocFact> =
        input.docs.iter().map(|d| (d.key.as_str(), d)).collect();

    // --- STRATUM 1: Normalized directed edges & provenance ---
    let mut norm_vec: Vec<(String, String, String)> = Vec::new();
    let mut prov_map: BTreeMap<(String, String, String), EdgeProvenance> = BTreeMap::new();
    for e in &input.edges {
        if !matches!(e.origin, EdgeOrigin::BodyRel | EdgeOrigin::FrontmatterRef) {
            continue;
        }
        if e.target_repo.is_some() || e.resolution_kind == "cross_repo" {
            continue;
        }
        let (Some(rel), Some(dst)) = (e.canonical_rel.as_ref(), e.dst_key.as_ref()) else {
            continue;
        };
        // Only materialize resolved targets that exist in `docs_by_key`.
        if !docs_by_key.contains_key(dst.as_str()) {
            continue;
        }
        let holder_doc = docs_by_key.get(e.src_key.as_str()).copied();
        let prov = EdgeProvenance {
            holder_key: e.src_key.clone(),
            holder_rel_path: holder_doc
                .map(|d| d.rel_path.clone())
                .unwrap_or_else(|| e.src_rel_path.clone()),
            holder_collection: holder_doc.and_then(|d| d.collection.clone()),
            origin: e.origin,
            written_rel: e.written_rel.clone().unwrap_or_else(|| rel.clone()),
            cited_target: e.cited_target().unwrap_or_else(|| dst.clone()),
            ref_many: e.ref_many,
            ref_to: e.ref_to.clone(),
            ref_statuses: e.ref_statuses.clone(),
        };
        match e.direction.unwrap_or(RelationDirection::Forward) {
            RelationDirection::Forward => {
                let triple = (rel.clone(), e.src_key.clone(), dst.clone());
                prov_map.entry(triple.clone()).or_insert(prov);
                norm_vec.push(triple);
            }
            RelationDirection::Inverse => {
                let triple = (rel.clone(), dst.clone(), e.src_key.clone());
                prov_map.entry(triple.clone()).or_insert(prov);
                norm_vec.push(triple);
            }
            RelationDirection::Symmetric => {
                let t1 = (rel.clone(), e.src_key.clone(), dst.clone());
                let t2 = (rel.clone(), dst.clone(), e.src_key.clone());
                prov_map.entry(t1.clone()).or_insert_with(|| prov.clone());
                prov_map.entry(t2.clone()).or_insert(prov);
                norm_vec.push(t1);
                norm_vec.push(t2);
            }
        }
    }
    let norm_edges = Relation::from_vec(norm_vec);

    let pairs_of = |wanted_rel: &str| -> Vec<(String, String)> {
        norm_edges
            .iter()
            .filter(|(rel, _, _)| rel == wanted_rel)
            .map(|(_, s, d)| (s.clone(), d.clone()))
            .collect()
    };

    // Semi-naive fixpoints for transitive relations.
    let trans_depends_on = transitive_closure(&pairs_of("depends_on"));
    let trans_rests_on = transitive_closure(&pairs_of("rests_on"));
    let trans_part_of = transitive_closure(&pairs_of("part_of"));
    let trans_supersedes = transitive_closure(&pairs_of("supersedes"));
    let trans_requires = transitive_closure(&pairs_of("requires"));
    let trans_implements = transitive_closure(&pairs_of("implements"));

    // Anchor fragment -> file rollups and overlaps.
    let doc_anchored_files: Relation<(String, String)> = input
        .anchors
        .iter()
        .map(|a| (a.src_key.clone(), a.target_path.clone()))
        .collect();

    let mut anchors_by_file: BTreeMap<&str, Vec<&AnchorFact>> = BTreeMap::new();
    for a in &input.anchors {
        anchors_by_file
            .entry(a.target_path.as_str())
            .or_default()
            .push(a);
    }
    let mut overlap_vec: Vec<(String, String, String)> = Vec::new();
    for (file_path, list) in &anchors_by_file {
        for i in 0..list.len() {
            for j in (i + 1)..list.len() {
                let (a, b) = (list[i], list[j]);
                if a.src_key == b.src_key {
                    continue;
                }
                let overlaps = match (&a.target_fragment, &b.target_fragment) {
                    (None, _) | (_, None) => true,
                    (Some(fa), Some(fb)) => fa == fb,
                };
                if overlaps {
                    let specific = match (&a.target_fragment, &b.target_fragment) {
                        (Some(frag), _) | (_, Some(frag)) => format!("{file_path}#{frag}"),
                        (None, None) => (*file_path).to_owned(),
                    };
                    let (k1, k2) = if a.src_key < b.src_key {
                        (a.src_key.clone(), b.src_key.clone())
                    } else {
                        (b.src_key.clone(), a.src_key.clone())
                    };
                    overlap_vec.push((k1, k2, specific));
                }
            }
        }
    }
    let anchor_overlaps = Relation::from_vec(overlap_vec);

    // Build adjacency map `(rel, src) -> Vec<dst>` over `norm_edges` for Stratum 2 checks.
    let mut adj: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for (rel, src, dst) in norm_edges.iter() {
        adj.entry((rel.as_str(), src.as_str()))
            .or_default()
            .push(dst.as_str());
    }

    // --- STRATUM 2: Closed-world negation & 6 violation predicates ---
    let mut witnesses: Vec<FailureWitness> = Vec::new();

    // 1. `shape_violation`
    check_shape_violations(input, &docs_by_key, &adj, &prov_map, &mut witnesses);

    // 2. `broken_relation_target`
    check_broken_relation_targets(input, &docs_by_key, &mut witnesses);

    // 3. `relation_cycle` (every acyclic core relation from `CORE_RELATIONS` + `"requires"`)
    debug_assert_eq!(
        super::ontology::acyclic_core_relations()
            .chain(std::iter::once("requires"))
            .collect::<Vec<_>>(),
        ACYCLIC_RELATIONS.to_vec()
    );
    for (rel, tc) in [
        ("depends_on", &trans_depends_on),
        ("rests_on", &trans_rests_on),
        ("supersedes", &trans_supersedes),
        ("part_of", &trans_part_of),
        ("requires", &trans_requires),
    ] {
        check_relation_cycles(
            rel,
            tc,
            &adj,
            &docs_by_key,
            &prov_map,
            input,
            &mut witnesses,
        );
    }

    // 4. `dependency_abandoned`
    check_dependency_abandoned(&norm_edges, &docs_by_key, &prov_map, input, &mut witnesses);

    // 5. `active_conflict`
    check_active_conflicts(&norm_edges, &docs_by_key, &prov_map, input, &mut witnesses);

    // 6. `stale_supersession_cite`
    check_stale_supersession_cites(
        &norm_edges,
        &trans_supersedes,
        &trans_rests_on,
        &trans_implements,
        &docs_by_key,
        &prov_map,
        input,
        &mut witnesses,
    );

    witnesses.sort();
    witnesses.dedup_by(|a, b| {
        a.rule == b.rule
            && a.subject == b.subject
            && a.witness_path == b.witness_path
            && a.expected == b.expected
    });

    KgDerived {
        norm_edges,
        trans_depends_on,
        trans_rests_on,
        trans_part_of,
        trans_supersedes,
        trans_requires,
        doc_anchored_files,
        anchor_overlaps,
        witnesses,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EdgeProvenance {
    holder_key: String,
    holder_rel_path: String,
    holder_collection: Option<String>,
    origin: EdgeOrigin,
    written_rel: String,
    cited_target: String,
    ref_many: bool,
    ref_to: Option<String>,
    ref_statuses: Vec<String>,
}

/// Format an actionable JSON `fields` edit remedy for a `FrontmatterRef` edge.
#[allow(clippy::too_many_arguments)]
fn format_frontmatter_ref_remedy(
    coll: &str,
    holder_key: &str,
    field: &str,
    ref_many: bool,
    remove_cited: Option<&str>,
    replace_with: Option<&str>,
    input: &KgInput,
    docs_by_key: &BTreeMap<&str, &DocFact>,
) -> String {
    let val = if ref_many {
        let mut items: Vec<String> = Vec::new();
        for e in &input.edges {
            if e.origin == EdgeOrigin::FrontmatterRef
                && e.src_key == holder_key
                && e.written_rel.as_deref() == Some(field)
            {
                let Some(t) = e.cited_target() else {
                    continue;
                };
                if remove_cited == Some(t.as_str()) {
                    if let Some(rep) = replace_with {
                        if !items.iter().any(|x| x == rep) {
                            items.push(rep.to_owned());
                        }
                    }
                    continue;
                }
                let valid = e
                    .dst_key
                    .as_deref()
                    .is_some_and(|dst| docs_by_key.contains_key(dst));
                if valid && !items.contains(&t) {
                    items.push(t);
                }
            }
        }
        if items.is_empty() {
            if let Some(rep) = replace_with {
                items.push(rep.to_owned());
            }
        }
        serde_json::Value::Array(items.into_iter().map(serde_json::Value::String).collect())
    } else {
        match replace_with {
            Some(rep) => serde_json::Value::String(rep.to_owned()),
            None => serde_json::Value::Null,
        }
    };
    let payload = serde_json::json!({ "fields": { field: val } }).to_string();
    format!("codescout box {coll} edit {holder_key} '{payload}'")
}

/// Find an existing live entry key in `to_coll` matching `allowed_statuses` (excluding `exclude_key`).
fn find_candidate_ref_target<'a>(
    to_coll: Option<&str>,
    allowed_statuses: &[String],
    exclude_key: &str,
    docs_by_key: &BTreeMap<&'a str, &'a DocFact>,
) -> Option<&'a str> {
    let target_coll = to_coll?;
    for (&k, doc) in docs_by_key {
        if k == exclude_key || !doc.live || doc.entry_kind.is_none() {
            continue;
        }
        if !doc.matches_collection(&[target_coll.to_owned()]) {
            continue;
        }
        if !allowed_statuses.is_empty() && !allowed_statuses.contains(&doc.status) {
            continue;
        }
        return Some(k);
    }
    None
}

/// Render an executable remedy that removes (or updates) a normalized edge via its actual holder.
fn remedy_for_normalized_edge(
    rel: &str,
    src_key: &str,
    dst_key: &str,
    replace_with: Option<&str>,
    prov_map: &BTreeMap<(String, String, String), EdgeProvenance>,
    input: &KgInput,
    docs_by_key: &BTreeMap<&str, &DocFact>,
) -> String {
    if let Some(prov) = prov_map.get(&(rel.to_owned(), src_key.to_owned(), dst_key.to_owned())) {
        let Some(coll) = prov.holder_collection.as_deref() else {
            return match replace_with {
                Some(new_k) => format!(
                    "edit {}: replace `[[{}]]` with `[[{new_k}]]` on `{}`",
                    prov.holder_rel_path, prov.cited_target, prov.written_rel
                ),
                None => format!(
                    "edit {}: remove `{}` target `[[{}]]`",
                    prov.holder_rel_path, prov.written_rel, prov.cited_target
                ),
            };
        };
        match prov.origin {
            EdgeOrigin::FrontmatterRef => format_frontmatter_ref_remedy(
                coll,
                &prov.holder_key,
                &prov.written_rel,
                prov.ref_many,
                Some(&prov.cited_target),
                replace_with,
                input,
                docs_by_key,
            ),
            EdgeOrigin::BodyRel | EdgeOrigin::ProseCite => match replace_with {
                Some(new_k) if prov.holder_key == src_key => format!(
                    "codescout box {coll} edit {} --unrel {}={} --rel {rel}={new_k}",
                    prov.holder_key, prov.written_rel, prov.cited_target
                ),
                Some(new_k) => {
                    if let Some(src_coll) = docs_by_key
                        .get(src_key)
                        .and_then(|d| d.collection.as_deref())
                    {
                        format!("codescout box {src_coll} edit {src_key} --rel {rel}={new_k}")
                    } else {
                        format!(
                            "codescout box {coll} edit {} --unrel {}={}",
                            prov.holder_key, prov.written_rel, prov.cited_target
                        )
                    }
                }
                None => format!(
                    "codescout box {coll} edit {} --unrel {}={}",
                    prov.holder_key, prov.written_rel, prov.cited_target
                ),
            },
        }
    } else if let Some(src_doc) = docs_by_key.get(src_key) {
        if let Some(coll) = src_doc.collection.as_deref() {
            match replace_with {
                Some(new_k) => {
                    format!(
                        "codescout box {coll} edit {src_key} --unrel {rel}={dst_key} --rel {rel}={new_k}"
                    )
                }
                None => format!("codescout box {coll} edit {src_key} --unrel {rel}={dst_key}"),
            }
        } else {
            format!(
                "edit {}: remove `{rel}` target `[[{dst_key}]]`",
                src_doc.rel_path
            )
        }
    } else {
        format!("remove `{rel}` relation from `{src_key}` to `{dst_key}`")
    }
}

fn check_shape_violations(
    input: &KgInput,
    docs_by_key: &BTreeMap<&str, &DocFact>,
    adj: &BTreeMap<(&str, &str), Vec<&str>>,
    prov_map: &BTreeMap<(String, String, String), EdgeProvenance>,
    witnesses: &mut Vec<FailureWitness>,
) {
    let mut shapes_by_coll: BTreeMap<&str, Vec<(&str, &RelationShape)>> = BTreeMap::new();
    for sf in &input.shapes {
        shapes_by_coll
            .entry(sf.collection.as_str())
            .or_default()
            .push((sf.rel.as_str(), &sf.shape));
    }

    let is_active_doc = |d: &DocFact| {
        d.live
            || (d.is_judged
                && !d.archived
                && crate::librarian::lifecycle::timeline::is_in_force_status(&d.status))
    };

    for doc in &input.docs {
        if !is_active_doc(doc) || doc.entry_kind.is_none() {
            continue;
        }
        let Some(coll) = doc.collection.as_deref() else {
            continue;
        };
        let Some(shapes) = shapes_by_coll.get(coll) else {
            continue;
        };
        for &(rel, shape) in shapes {
            if !shape.applies_to_status(&doc.status) {
                continue;
            }
            let targets = adj
                .get(&(rel, doc.key.as_str()))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let count = targets.len();

            if count < shape.min as usize {
                let candidate = docs_by_key
                    .iter()
                    .find(|(&k, cand)| {
                        k != doc.key
                            && is_active_doc(cand)
                            && (shape.to_types.is_empty() || cand.matches_type(&shape.to_types))
                            && (shape.to_collections.is_empty()
                                || cand.matches_collection(&shape.to_collections))
                            && (shape.to_status.is_empty()
                                || shape.to_status.contains(&cand.status))
                    })
                    .map(|(&k, _)| k)
                    .unwrap_or("<target-key>");
                witnesses.push(FailureWitness::new(
                    "shape.min_count",
                    doc.key.clone(),
                    vec![doc.key.clone()],
                    format!(
                        "at least {} `{rel}` relation(s) when status is `{}` (found {count})",
                        shape.min, doc.status
                    ),
                    format!(
                        "codescout box {coll} edit {} --rel {rel}={candidate}",
                        doc.key
                    ),
                ));
            }
            if let Some(max) = shape.max {
                if count > max as usize {
                    let remedy = match targets.last().copied() {
                        Some(extra_target) => remedy_for_normalized_edge(
                            rel,
                            &doc.key,
                            extra_target,
                            None,
                            prov_map,
                            input,
                            docs_by_key,
                        ),
                        None => {
                            format!(
                                "codescout box {coll} edit {} --unrel {rel}=<target-key>",
                                doc.key
                            )
                        }
                    };
                    let participants = std::iter::once(doc.key.clone())
                        .chain(targets.iter().map(|t| (*t).to_owned()));
                    witnesses.push(
                        FailureWitness::new(
                            "shape.max_count",
                            doc.key.clone(),
                            vec![doc.key.clone(), format!("{rel} ({count} targets)")],
                            format!("at most {max} `{rel}` relation(s) (found {count})"),
                            remedy,
                        )
                        .with_participants(participants),
                    );
                }
            }

            for &dst_key in targets {
                let Some(dst) = docs_by_key.get(dst_key) else {
                    continue;
                };
                if !shape.to_types.is_empty() && !dst.matches_type(&shape.to_types) {
                    let remedy = remedy_for_normalized_edge(
                        rel,
                        &doc.key,
                        dst_key,
                        None,
                        prov_map,
                        input,
                        docs_by_key,
                    );
                    witnesses.push(
                        FailureWitness::new(
                            "shape.target_type",
                            doc.key.clone(),
                            vec![doc.key.clone(), format!("{rel} -> {dst_key}")],
                            format!(
                                "`{rel}` target `{dst_key}` to have type in [{}] (found `{}`)",
                                shape.to_types.join(", "),
                                dst.display_type()
                            ),
                            remedy,
                        )
                        .with_participants([doc.key.clone(), dst_key.to_owned()]),
                    );
                }
                if !shape.to_collections.is_empty()
                    && !dst.matches_collection(&shape.to_collections)
                {
                    let remedy = remedy_for_normalized_edge(
                        rel,
                        &doc.key,
                        dst_key,
                        None,
                        prov_map,
                        input,
                        docs_by_key,
                    );
                    witnesses.push(
                        FailureWitness::new(
                            "shape.target_collection",
                            doc.key.clone(),
                            vec![doc.key.clone(), format!("{rel} -> {dst_key}")],
                            format!(
                                "`{rel}` target `{dst_key}` in collection [{}] (found `{}`)",
                                shape.to_collections.join(", "),
                                dst.collection.as_deref().unwrap_or("outside-boxes")
                            ),
                            remedy,
                        )
                        .with_participants([doc.key.clone(), dst_key.to_owned()]),
                    );
                }
                if !shape.to_status.is_empty() && !shape.to_status.contains(&dst.status) {
                    let remedy = remedy_for_normalized_edge(
                        rel,
                        &doc.key,
                        dst_key,
                        None,
                        prov_map,
                        input,
                        docs_by_key,
                    );
                    witnesses.push(
                        FailureWitness::new(
                            "shape.target_status",
                            doc.key.clone(),
                            vec![doc.key.clone(), format!("{rel} -> {dst_key}")],
                            format!(
                                "`{rel}` target `{dst_key}` in status [{}] (found `{}`)",
                                shape.to_status.join(", "),
                                dst.status
                            ),
                            remedy,
                        )
                        .with_participants([doc.key.clone(), dst_key.to_owned()]),
                    );
                }
            }
        }
    }
}

fn check_broken_relation_targets(
    input: &KgInput,
    docs_by_key: &BTreeMap<&str, &DocFact>,
    witnesses: &mut Vec<FailureWitness>,
) {
    let mut seen = BTreeSet::new();
    for e in &input.edges {
        if !matches!(e.origin, EdgeOrigin::BodyRel | EdgeOrigin::FrontmatterRef) {
            continue;
        }
        if e.target_repo.is_some() || e.resolution_kind == "cross_repo" {
            continue;
        }
        let Some(src_doc) = docs_by_key.get(e.src_key.as_str()) else {
            continue;
        };
        if !src_doc.live {
            continue;
        }
        let target_exists = e
            .dst_key
            .as_deref()
            .is_some_and(|dst| docs_by_key.contains_key(dst));
        if target_exists {
            continue;
        }
        let rel = e
            .written_rel
            .as_deref()
            .or(e.canonical_rel.as_deref())
            .unwrap_or("relation");
        let cited_owned = e.cited_target().unwrap_or_else(|| "<malformed>".to_owned());
        let cited = cited_owned.as_str();
        if !seen.insert((
            e.src_key.clone(),
            rel.to_owned(),
            cited_owned.clone(),
            e.origin,
        )) {
            continue;
        }
        let why = match e.resolution_kind.as_str() {
            "key_collision" | "ambiguous_token" => "ambiguous key shared by multiple documents",
            "undefined_token" => "undefined entry token on target document",
            "malformed" => "malformed target key",
            _ => "no document or entry in this repository has this key",
        };
        let remedy = match src_doc.collection.as_deref() {
            None => format!(
                "edit {}: remove `{rel}` target `[[{cited}]]`",
                src_doc.rel_path
            ),
            Some(coll) => match e.origin {
                EdgeOrigin::FrontmatterRef => {
                    let cand = find_candidate_ref_target(
                        e.ref_to.as_deref(),
                        &e.ref_statuses,
                        &src_doc.key,
                        docs_by_key,
                    );
                    let replace = if e.ref_many { None } else { cand };
                    format_frontmatter_ref_remedy(
                        coll,
                        &src_doc.key,
                        rel,
                        e.ref_many,
                        Some(cited),
                        replace,
                        input,
                        docs_by_key,
                    )
                }
                EdgeOrigin::BodyRel | EdgeOrigin::ProseCite => {
                    format!(
                        "codescout box {coll} edit {} --unrel {rel}={cited}",
                        src_doc.key
                    )
                }
            },
        };
        witnesses.push(FailureWitness::new(
            "graph.broken_relation_target",
            src_doc.key.clone(),
            vec![src_doc.key.clone(), format!("{rel} -> {cited}")],
            format!("existing unique target for `{rel}` (`{cited}`: {why})"),
            remedy,
        ));
    }
}

fn check_relation_cycles(
    rel: &str,
    tc: &Relation<(String, String)>,
    adj: &BTreeMap<(&str, &str), Vec<&str>>,
    docs_by_key: &BTreeMap<&str, &DocFact>,
    prov_map: &BTreeMap<(String, String, String), EdgeProvenance>,
    input: &KgInput,
    witnesses: &mut Vec<FailureWitness>,
) {
    // Nodes `u` where `tc(u, u)` holds.
    let cyclic_nodes: Vec<&str> = tc
        .iter()
        .filter(|(u, v)| u == v)
        .map(|(u, _)| u.as_str())
        .collect();

    for u in cyclic_nodes {
        // Skip archived history; at least one member of the cycle must be live.
        if docs_by_key.get(u).is_some_and(|d| d.archived) {
            continue;
        }
        // Shortest-path BFS from `u` back to `u` over `(node, seen_live)` restricted to
        // non-archived nodes `w >= u`, closing only when `seen_live` is true so an all-terminal
        // short cycle (`a -> b -> a`) never masks a live cycle (`a -> c -> d -> a`) sharing `u`!
        if let Some(cycle) = shortest_cycle_above(rel, u, adj, docs_by_key) {
            let next_hop = cycle.get(1).cloned().unwrap_or_else(|| u.to_owned());
            let remedy =
                remedy_for_normalized_edge(rel, u, &next_hop, None, prov_map, input, docs_by_key);
            let participants = cycle.clone();
            witnesses.push(
                FailureWitness::new(
                    "dag.relation_cycle",
                    u.to_owned(),
                    cycle,
                    format!("acyclic `{rel}` graph"),
                    remedy,
                )
                .with_participants(participants),
            );
        }
    }
}

fn shortest_cycle_above(
    rel: &str,
    start: &str,
    adj: &BTreeMap<(&str, &str), Vec<&str>>,
    docs_by_key: &BTreeMap<&str, &DocFact>,
) -> Option<Vec<String>> {
    let is_live = |k: &str| docs_by_key.get(k).is_some_and(|d| d.live);
    let is_archived = |k: &str| docs_by_key.get(k).is_some_and(|d| d.archived);
    let start_live = is_live(start);

    let neighbors = adj.get(&(rel, start))?;
    if start_live && neighbors.contains(&start) {
        return Some(vec![start.to_owned(), start.to_owned()]);
    }
    let mut parent: BTreeMap<(&str, bool), (&str, bool)> = BTreeMap::new();
    let mut queue: VecDeque<(&str, bool)> = VecDeque::new();
    for &n in neighbors {
        if n > start && !is_archived(n) {
            let state = (n, start_live || is_live(n));
            if !parent.contains_key(&state) && !(!state.1 && parent.contains_key(&(n, true))) {
                parent.insert(state, (start, start_live));
                queue.push_back(state);
            }
        }
    }
    while let Some((curr, seen_live)) = queue.pop_front() {
        let Some(nexts) = adj.get(&(rel, curr)) else {
            continue;
        };
        for &next in nexts {
            if next == start {
                if !seen_live {
                    continue;
                }
                let mut chain = vec![start.to_owned(), curr.to_owned()];
                let mut walk = (curr, seen_live);
                while let Some(&p) = parent.get(&walk) {
                    if p.0 == start {
                        break;
                    }
                    chain.push(p.0.to_owned());
                    walk = p;
                }
                chain.push(start.to_owned());
                chain.reverse();
                return Some(chain);
            }
            if next > start && !is_archived(next) {
                let next_state = (next, seen_live || is_live(next));
                if !parent.contains_key(&next_state)
                    && !(!next_state.1 && parent.contains_key(&(next, true)))
                {
                    parent.insert(next_state, (curr, seen_live));
                    queue.push_back(next_state);
                }
            }
        }
    }
    None
}

fn check_dependency_abandoned(
    norm_edges: &Relation<(String, String, String)>,
    docs_by_key: &BTreeMap<&str, &DocFact>,
    prov_map: &BTreeMap<(String, String, String), EdgeProvenance>,
    input: &KgInput,
    witnesses: &mut Vec<FailureWitness>,
) {
    for (rel, src_key, dst_key) in norm_edges.iter() {
        if rel != "depends_on" {
            continue;
        }
        let (Some(src), Some(dst)) = (
            docs_by_key.get(src_key.as_str()),
            docs_by_key.get(dst_key.as_str()),
        ) else {
            continue;
        };
        if !src.live || !is_abandoned_dependency_status(dst) {
            continue;
        }
        let remedy = remedy_for_normalized_edge(
            "depends_on",
            src_key,
            dst_key,
            None,
            prov_map,
            input,
            docs_by_key,
        );
        witnesses.push(
            FailureWitness::new(
                "dag.dependency_abandoned",
                src.key.clone(),
                vec![
                    src.key.clone(),
                    format!("depends_on -> {} ({})", dst.key, dst.status),
                ],
                format!(
                    "dependency `{}` to reach a satisfying status (done, fixed, mitigated, accepted, adopted, in-force), found `{}`",
                    dst.key, dst.status
                ),
                remedy,
            )
            .with_participants([src.key.clone(), dst.key.clone()]),
        );
    }
}

fn check_active_conflicts(
    norm_edges: &Relation<(String, String, String)>,
    docs_by_key: &BTreeMap<&str, &DocFact>,
    prov_map: &BTreeMap<(String, String, String), EdgeProvenance>,
    input: &KgInput,
    witnesses: &mut Vec<FailureWitness>,
) {
    for (rel, a_key, b_key) in norm_edges.iter() {
        if rel != "conflicts_with" || a_key > b_key {
            continue;
        }
        let (Some(a), Some(b)) = (
            docs_by_key.get(a_key.as_str()),
            docs_by_key.get(b_key.as_str()),
        ) else {
            continue;
        };
        let a_active = a.live
            || (a.is_judged
                && !a.archived
                && crate::librarian::lifecycle::timeline::is_in_force_status(&a.status));
        let b_active = b.live
            || (b.is_judged
                && !b.archived
                && crate::librarian::lifecycle::timeline::is_in_force_status(&b.status));
        if !a_active || !b_active {
            continue;
        }
        if matches!(a.status.as_str(), "proposed" | "draft")
            || matches!(b.status.as_str(), "proposed" | "draft")
        {
            continue;
        }
        let remedy = remedy_for_normalized_edge(
            "conflicts_with",
            a_key,
            b_key,
            None,
            prov_map,
            input,
            docs_by_key,
        );
        witnesses.push(
            FailureWitness::new(
                "conflict.active_conflict",
                a.key.clone(),
                vec![a.key.clone(), format!("conflicts_with <-> {}", b.key)],
                format!(
                    "at most one of conflicting live entries `{}` (`{}`) and `{}` (`{}`) to be in force",
                    a.key, a.status, b.key, b.status
                ),
                remedy,
            )
            .with_participants([a.key.clone(), b.key.clone()]),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn check_stale_supersession_cites(
    norm_edges: &Relation<(String, String, String)>,
    trans_supersedes: &Relation<(String, String)>,
    trans_rests_on: &Relation<(String, String)>,
    trans_implements: &Relation<(String, String)>,
    docs_by_key: &BTreeMap<&str, &DocFact>,
    prov_map: &BTreeMap<(String, String, String), EdgeProvenance>,
    input: &KgInput,
    witnesses: &mut Vec<FailureWitness>,
) {
    // `superseded_nodes`: only targets `y` that are ACTUALLY closed as `superseded` AND cited by
    // a `supersedes` edge. An open/in-force target (e.g., partial replacement or a `proposed`
    // successor draft) is NOT superseded and must never trigger `drift.stale_supersession_cite`.
    let mut superseded_nodes: BTreeSet<&str> = BTreeSet::new();
    for (rel, _new_x, old_y) in norm_edges.iter() {
        if rel == "supersedes"
            && docs_by_key
                .get(old_y.as_str())
                .is_some_and(|d| d.status.eq_ignore_ascii_case("superseded"))
        {
            superseded_nodes.insert(old_y.as_str());
        }
    }
    if superseded_nodes.is_empty() {
        return;
    }

    // Map each superseded `y` to its current live, in-force, un-superseded successor head(s) `x`.
    let mut heads_of: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (x, y) in trans_supersedes.iter() {
        if !superseded_nodes.contains(y.as_str()) || superseded_nodes.contains(x.as_str()) {
            continue;
        }
        let Some(x_doc) = docs_by_key.get(x.as_str()) else {
            continue;
        };
        if x_doc.live && crate::librarian::lifecycle::timeline::is_in_force_status(&x_doc.status) {
            heads_of.entry(y.as_str()).or_default().push(x.as_str());
        }
    }

    for (rel, z_key, y_key) in norm_edges.iter() {
        if !matches!(rel.as_str(), "rests_on" | "implements") {
            continue;
        }
        let Some(z) = docs_by_key.get(z_key.as_str()) else {
            continue;
        };
        if !z.live {
            continue;
        }
        let Some(successors) = heads_of.get(y_key.as_str()) else {
            continue;
        };
        for &x_key in successors {
            if x_key == z_key {
                continue;
            }
            let relates_to_x = trans_rests_on.contains(&(z_key.clone(), x_key.to_owned()))
                || trans_implements.contains(&(z_key.clone(), x_key.to_owned()))
                || norm_edges.contains(&(rel.clone(), z_key.clone(), x_key.to_owned()));
            if relates_to_x {
                continue;
            }
            let remedy = remedy_for_normalized_edge(
                rel,
                z_key,
                y_key,
                Some(x_key),
                prov_map,
                input,
                docs_by_key,
            );
            witnesses.push(FailureWitness::new(
                "drift.stale_supersession_cite",
                z.key.clone(),
                vec![
                    z.key.clone(),
                    format!("{rel} -> {y_key}"),
                    format!("superseded_by -> {x_key}"),
                ],
                format!(
                    "`{}` to relate to current successor `{x_key}` instead of superseded `{y_key}`",
                    z.key
                ),
                remedy,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_fact(
        key: &str,
        coll: &str,
        entry_kind: &str,
        status: &str,
        class: StatusClass,
    ) -> DocFact {
        let leaf = coll.rsplit('/').next().unwrap_or(coll).to_owned();
        DocFact {
            key: key.to_owned(),
            has_key: true,
            rel_path: format!("docs/boxes/{coll}/{key}.md"),
            title: key.to_owned(),
            collection: Some(coll.to_owned()),
            collection_leaf: Some(leaf),
            doc_kind: "entry".to_owned(),
            entry_kind: Some(entry_kind.to_owned()),
            type_name: None,
            status: status.to_owned(),
            status_class: Some(class),
            archived: false,
            live: class != StatusClass::Terminal,
            is_judged: matches!(
                entry_kind,
                "decision" | "law" | "gotcha" | "memory" | "fragment"
            ),
        }
    }

    fn body_edge(
        src: &str,
        written: &str,
        canonical: &str,
        dir: RelationDirection,
        dst: Option<&str>,
        res_kind: &str,
    ) -> EdgeFact {
        EdgeFact {
            src_key: src.to_owned(),
            src_rel_path: format!("docs/boxes/b/c/{src}.md"),
            line: 5,
            origin: EdgeOrigin::BodyRel,
            written_rel: Some(written.to_owned()),
            canonical_rel: Some(canonical.to_owned()),
            direction: Some(dir),
            target_repo: None,
            target_key: Some(dst.unwrap_or("missing-target").to_owned()),
            target_token: None,
            dst_key: dst.map(str::to_owned),
            resolution_kind: res_kind.to_owned(),
            ref_many: false,
            ref_to: None,
            ref_statuses: Vec::new(),
        }
    }

    #[test]
    fn stratum_1_normalizes_inverses_symmetrics_and_computes_transitive_closures() {
        let input = KgInput {
            docs: vec![
                doc_fact("a", "b/c", "task", "open", StatusClass::Open),
                doc_fact("b", "b/c", "task", "open", StatusClass::Open),
                doc_fact("c", "b/c", "task", "open", StatusClass::Open),
            ],
            // `c --blocks--> b` means `b --depends_on--> c`; `a --depends_on--> b` gives transitive `a -> c`.
            edges: vec![
                body_edge(
                    "a",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("b"),
                    "file",
                ),
                body_edge(
                    "c",
                    "blocks",
                    "depends_on",
                    RelationDirection::Inverse,
                    Some("b"),
                    "file",
                ),
                body_edge(
                    "a",
                    "relates_to",
                    "relates_to",
                    RelationDirection::Symmetric,
                    Some("c"),
                    "file",
                ),
            ],
            anchors: vec![
                AnchorFact {
                    src_key: "a".into(),
                    src_rel_path: "docs/boxes/b/c/a.md".into(),
                    ord: 0,
                    target_path: "src/lib.rs".into(),
                    target_fragment: Some("init".into()),
                    kind: "symbol".into(),
                    anchor_scope: "signature".into(),
                },
                AnchorFact {
                    src_key: "b".into(),
                    src_rel_path: "docs/boxes/b/c/b.md".into(),
                    ord: 0,
                    target_path: "src/lib.rs".into(),
                    target_fragment: None,
                    kind: "file".into(),
                    anchor_scope: "full".into(),
                },
                AnchorFact {
                    src_key: "c".into(),
                    src_rel_path: "docs/boxes/b/c/c.md".into(),
                    ord: 0,
                    target_path: "src/lib.rs".into(),
                    target_fragment: Some("other".into()),
                    kind: "symbol".into(),
                    anchor_scope: "full".into(),
                },
            ],
            shapes: Vec::new(),
        };

        let out = evaluate_kg(&input);
        assert!(out.witnesses.is_empty(), "{:?}", out.witnesses);
        assert_eq!(
            out.trans_depends_on.elements,
            vec![
                ("a".to_owned(), "b".to_owned()),
                ("a".to_owned(), "c".to_owned()),
                ("b".to_owned(), "c".to_owned()),
            ]
        );
        // Symmetric `relates_to` materialized in both directions.
        assert!(out
            .norm_edges
            .contains(&("relates_to".into(), "a".into(), "c".into())));
        assert!(out
            .norm_edges
            .contains(&("relates_to".into(), "c".into(), "a".into())));
        // Anchor rollup: `a` (`src/lib.rs#init`) and `c` (`src/lib.rs#other`) both overlap whole-file `b` (`src/lib.rs`),
        // while `a` and `c` do NOT overlap each other!
        assert_eq!(
            out.anchor_overlaps.elements,
            vec![
                ("a".into(), "b".into(), "src/lib.rs#init".into()),
                ("b".into(), "c".into(), "src/lib.rs#other".into()),
            ]
        );
    }

    #[test]
    fn shape_violations_check_each_bound_independently_and_respect_when_status() {
        let shape = ShapeFact {
            collection: "ctx/comp".into(),
            rel: "provides".into(),
            shape: RelationShape {
                to_types: vec!["feature".into()],
                to_collections: vec!["ctx/features".into()],
                to_status: vec!["current".into()],
                min: 1,
                max: Some(1),
                when_status: vec!["current".into()],
            },
        };
        let valid_feature = doc_fact(
            "feat-ok",
            "ctx/features",
            "feature",
            "current",
            StatusClass::Open,
        );

        // Control: draft entry with 0 edges is exempt because `when_status` is `[current]`;
        // current entry pointing to `feat-ok` satisfies every guard.
        let clean = evaluate_kg(&KgInput {
            docs: vec![
                doc_fact(
                    "frag-draft",
                    "ctx/comp",
                    "fragment",
                    "draft",
                    StatusClass::Open,
                ),
                doc_fact(
                    "frag-ok",
                    "ctx/comp",
                    "fragment",
                    "current",
                    StatusClass::Open,
                ),
                valid_feature.clone(),
            ],
            edges: vec![body_edge(
                "frag-ok",
                "provides",
                "provides",
                RelationDirection::Forward,
                Some("feat-ok"),
                "file",
            )],
            anchors: Vec::new(),
            shapes: vec![shape.clone()],
        });
        assert!(clean.witnesses.is_empty(), "{:?}", clean.witnesses);

        // Guard A (`shape.min_count` alone): current entry with 0 edges.
        let min_out = evaluate_kg(&KgInput {
            docs: vec![doc_fact(
                "frag-min",
                "ctx/comp",
                "fragment",
                "current",
                StatusClass::Open,
            )],
            edges: Vec::new(),
            anchors: Vec::new(),
            shapes: vec![shape.clone()],
        });
        assert_eq!(min_out.witnesses.len(), 1);
        assert_eq!(min_out.witnesses[0].rule, "shape.min_count");

        // Guard B (`shape.max_count` alone): 2 valid targets -> every target guard passes, only `max` fires.
        let feat2 = doc_fact(
            "feat-ok-2",
            "ctx/features",
            "feature",
            "current",
            StatusClass::Open,
        );
        let max_out = evaluate_kg(&KgInput {
            docs: vec![
                doc_fact(
                    "frag-max",
                    "ctx/comp",
                    "fragment",
                    "current",
                    StatusClass::Open,
                ),
                valid_feature.clone(),
                feat2,
            ],
            edges: vec![
                body_edge(
                    "frag-max",
                    "provides",
                    "provides",
                    RelationDirection::Forward,
                    Some("feat-ok"),
                    "file",
                ),
                body_edge(
                    "frag-max",
                    "provides",
                    "provides",
                    RelationDirection::Forward,
                    Some("feat-ok-2"),
                    "file",
                ),
            ],
            anchors: Vec::new(),
            shapes: vec![shape.clone()],
        });
        assert_eq!(max_out.witnesses.len(), 1);
        assert_eq!(max_out.witnesses[0].rule, "shape.max_count");

        // Guard C (`shape.target_type` alone): 1 target in `ctx/features` with status `current`, wrong kind `fragment`.
        let wrong_type = doc_fact(
            "not-feat",
            "ctx/features",
            "fragment",
            "current",
            StatusClass::Open,
        );
        let type_out = evaluate_kg(&KgInput {
            docs: vec![
                doc_fact(
                    "frag-t",
                    "ctx/comp",
                    "fragment",
                    "current",
                    StatusClass::Open,
                ),
                wrong_type,
            ],
            edges: vec![body_edge(
                "frag-t",
                "provides",
                "provides",
                RelationDirection::Forward,
                Some("not-feat"),
                "file",
            )],
            anchors: Vec::new(),
            shapes: vec![shape.clone()],
        });
        assert_eq!(type_out.witnesses.len(), 1);
        assert_eq!(type_out.witnesses[0].rule, "shape.target_type");

        // Guard D (`shape.target_collection` alone): 1 `feature` in `current`, wrong collection `ctx/other`.
        let wrong_coll = doc_fact(
            "feat-else",
            "ctx/other",
            "feature",
            "current",
            StatusClass::Open,
        );
        let coll_out = evaluate_kg(&KgInput {
            docs: vec![
                doc_fact(
                    "frag-c",
                    "ctx/comp",
                    "fragment",
                    "current",
                    StatusClass::Open,
                ),
                wrong_coll,
            ],
            edges: vec![body_edge(
                "frag-c",
                "provides",
                "provides",
                RelationDirection::Forward,
                Some("feat-else"),
                "file",
            )],
            anchors: Vec::new(),
            shapes: vec![shape.clone()],
        });
        assert_eq!(coll_out.witnesses.len(), 1);
        assert_eq!(coll_out.witnesses[0].rule, "shape.target_collection");

        // Guard E (`shape.target_status` alone): 1 `feature` in `ctx/features`, terminal status `dropped`.
        let wrong_status = doc_fact(
            "feat-dead",
            "ctx/features",
            "feature",
            "dropped",
            StatusClass::Terminal,
        );
        let status_out = evaluate_kg(&KgInput {
            docs: vec![
                doc_fact(
                    "frag-s",
                    "ctx/comp",
                    "fragment",
                    "current",
                    StatusClass::Open,
                ),
                wrong_status,
            ],
            edges: vec![body_edge(
                "frag-s",
                "provides",
                "provides",
                RelationDirection::Forward,
                Some("feat-dead"),
                "file",
            )],
            anchors: Vec::new(),
            shapes: vec![shape],
        });
        assert_eq!(status_out.witnesses.len(), 1);
        assert_eq!(status_out.witnesses[0].rule, "shape.target_status");
    }

    #[test]
    fn broken_relation_target_flags_typed_edges_and_ignores_prose_cites_and_closed_sources() {
        let live_src = doc_fact("live-a", "b/c", "decision", "accepted", StatusClass::Open);
        let closed_src = doc_fact(
            "closed-b",
            "b/c",
            "decision",
            "dropped",
            StatusClass::Terminal,
        );

        let prose_dangling = EdgeFact {
            origin: EdgeOrigin::ProseCite,
            written_rel: None,
            canonical_rel: None,
            direction: None,
            ..body_edge(
                "live-a",
                "",
                "",
                RelationDirection::Forward,
                None,
                "unknown_key",
            )
        };
        let fm_dangling = EdgeFact {
            origin: EdgeOrigin::FrontmatterRef,
            line: 0,
            ..body_edge(
                "live-a",
                "case_set",
                "case_set",
                RelationDirection::Forward,
                None,
                "unknown_key",
            )
        };
        let out = evaluate_kg(&KgInput {
            docs: vec![live_src, closed_src],
            edges: vec![
                prose_dangling,
                body_edge(
                    "live-a",
                    "rests_on",
                    "rests_on",
                    RelationDirection::Forward,
                    None,
                    "unknown_key",
                ),
                fm_dangling,
                body_edge(
                    "closed-b",
                    "rests_on",
                    "rests_on",
                    RelationDirection::Forward,
                    None,
                    "unknown_key",
                ),
            ],
            anchors: Vec::new(),
            shapes: Vec::new(),
        });
        let rules: Vec<(&str, &str, &[String])> = out
            .witnesses
            .iter()
            .map(|w| {
                (
                    w.rule.as_str(),
                    w.subject.as_str(),
                    w.witness_path.as_slice(),
                )
            })
            .collect();
        assert_eq!(rules.len(), 2, "{:?}", out.witnesses);
        assert!(rules
            .iter()
            .all(|(r, s, _)| *r == "graph.broken_relation_target" && *s == "live-a"));
    }

    #[test]
    fn relation_cycle_reports_once_at_lowest_key_across_all_four_acyclic_relations() {
        for rel in ACYCLIC_RELATIONS {
            let out = evaluate_kg(&KgInput {
                docs: vec![
                    doc_fact("z-node", "b/c", "task", "open", StatusClass::Open),
                    doc_fact("a-node", "b/c", "task", "open", StatusClass::Open),
                    doc_fact("m-node", "b/c", "task", "open", StatusClass::Open),
                ],
                // Cycle z -> a -> m -> z: lowest key is `a-node`.
                edges: vec![
                    body_edge(
                        "z-node",
                        rel,
                        rel,
                        RelationDirection::Forward,
                        Some("a-node"),
                        "file",
                    ),
                    body_edge(
                        "a-node",
                        rel,
                        rel,
                        RelationDirection::Forward,
                        Some("m-node"),
                        "file",
                    ),
                    body_edge(
                        "m-node",
                        rel,
                        rel,
                        RelationDirection::Forward,
                        Some("z-node"),
                        "file",
                    ),
                ],
                anchors: Vec::new(),
                shapes: Vec::new(),
            });
            assert_eq!(out.witnesses.len(), 1, "{rel}: {:?}", out.witnesses);
            assert_eq!(out.witnesses[0].rule, "dag.relation_cycle");
            assert_eq!(out.witnesses[0].subject, "a-node");
            assert_eq!(
                out.witnesses[0].witness_path,
                vec!["a-node", "m-node", "z-node", "a-node"]
            );
        }
    }

    #[test]
    fn dependency_abandoned_fires_on_dropped_and_wontfix_not_on_done_fixed_or_open() {
        let out = evaluate_kg(&KgInput {
            docs: vec![
                doc_fact("t-wait-drop", "b/c", "task", "open", StatusClass::Open),
                doc_fact(
                    "t-wait-wont",
                    "b/c",
                    "task",
                    "blocked",
                    StatusClass::Blocked,
                ),
                doc_fact("t-wait-done", "b/c", "task", "open", StatusClass::Open),
                doc_fact("t-wait-open", "b/c", "task", "open", StatusClass::Open),
                doc_fact(
                    "dep-dropped",
                    "b/c",
                    "task",
                    "dropped",
                    StatusClass::Terminal,
                ),
                doc_fact(
                    "dep-wontfix",
                    "b/c",
                    "bug",
                    "wontfix",
                    StatusClass::Terminal,
                ),
                doc_fact("dep-done", "b/c", "task", "done", StatusClass::Terminal),
                doc_fact("dep-open", "b/c", "task", "open", StatusClass::Open),
            ],
            edges: vec![
                body_edge(
                    "t-wait-drop",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("dep-dropped"),
                    "file",
                ),
                // Via inverse `blocks`!
                body_edge(
                    "dep-wontfix",
                    "blocks",
                    "depends_on",
                    RelationDirection::Inverse,
                    Some("t-wait-wont"),
                    "file",
                ),
                body_edge(
                    "t-wait-done",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("dep-done"),
                    "file",
                ),
                body_edge(
                    "t-wait-open",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("dep-open"),
                    "file",
                ),
            ],
            anchors: Vec::new(),
            shapes: Vec::new(),
        });
        let subjects: Vec<&str> = out
            .witnesses
            .iter()
            .filter(|w| w.rule == "dag.dependency_abandoned")
            .map(|w| w.subject.as_str())
            .collect();
        assert_eq!(subjects, ["t-wait-drop", "t-wait-wont"]);
    }

    #[test]
    fn active_conflict_fires_only_when_both_sides_are_live_and_non_proposed() {
        let out = evaluate_kg(&KgInput {
            docs: vec![
                doc_fact("adr-1", "k/adr", "decision", "accepted", StatusClass::Open),
                doc_fact("adr-2", "k/adr", "decision", "accepted", StatusClass::Open),
                doc_fact(
                    "adr-prop",
                    "k/adr",
                    "decision",
                    "proposed",
                    StatusClass::Deferred,
                ),
                doc_fact(
                    "adr-dead",
                    "k/adr",
                    "decision",
                    "dropped",
                    StatusClass::Terminal,
                ),
            ],
            edges: vec![
                body_edge(
                    "adr-2",
                    "conflicts_with",
                    "conflicts_with",
                    RelationDirection::Symmetric,
                    Some("adr-1"),
                    "file",
                ),
                body_edge(
                    "adr-prop",
                    "conflicts_with",
                    "conflicts_with",
                    RelationDirection::Symmetric,
                    Some("adr-1"),
                    "file",
                ),
                body_edge(
                    "adr-dead",
                    "conflicts_with",
                    "conflicts_with",
                    RelationDirection::Symmetric,
                    Some("adr-1"),
                    "file",
                ),
            ],
            anchors: Vec::new(),
            shapes: Vec::new(),
        });
        assert_eq!(out.witnesses.len(), 1, "{:?}", out.witnesses);
        assert_eq!(out.witnesses[0].rule, "conflict.active_conflict");
        assert_eq!(out.witnesses[0].subject, "adr-1");
    }

    #[test]
    fn stale_supersession_cite_follows_transitive_supersedes_and_clears_when_updated() {
        let docs = vec![
            doc_fact(
                "adr-v1",
                "k/adr",
                "decision",
                "superseded",
                StatusClass::Terminal,
            ),
            doc_fact(
                "adr-v2",
                "k/adr",
                "decision",
                "superseded",
                StatusClass::Terminal,
            ),
            doc_fact("adr-v3", "k/adr", "decision", "accepted", StatusClass::Open),
            doc_fact("task-stale", "w/t", "task", "open", StatusClass::Open),
            doc_fact("task-fresh", "w/t", "task", "open", StatusClass::Open),
        ];
        let out = evaluate_kg(&KgInput {
            docs,
            edges: vec![
                // v1 superseded_by v2 (inverse), v3 supersedes v2 (forward) -> head is `adr-v3`.
                body_edge(
                    "adr-v1",
                    "superseded_by",
                    "supersedes",
                    RelationDirection::Inverse,
                    Some("adr-v2"),
                    "file",
                ),
                body_edge(
                    "adr-v3",
                    "supersedes",
                    "supersedes",
                    RelationDirection::Forward,
                    Some("adr-v2"),
                    "file",
                ),
                // `task-stale` implements `adr-v1` and does NOT relate to `adr-v3`.
                body_edge(
                    "task-stale",
                    "implements",
                    "implements",
                    RelationDirection::Forward,
                    Some("adr-v1"),
                    "file",
                ),
                // `task-fresh` cites `adr-v1` AND already implements `adr-v3` -> discharged!
                body_edge(
                    "task-fresh",
                    "implements",
                    "implements",
                    RelationDirection::Forward,
                    Some("adr-v1"),
                    "file",
                ),
                body_edge(
                    "task-fresh",
                    "implements",
                    "implements",
                    RelationDirection::Forward,
                    Some("adr-v3"),
                    "file",
                ),
            ],
            anchors: Vec::new(),
            shapes: Vec::new(),
        });
        assert_eq!(out.witnesses.len(), 1, "{:?}", out.witnesses);
        assert_eq!(out.witnesses[0].rule, "drift.stale_supersession_cite");
        assert_eq!(out.witnesses[0].subject, "task-stale");
        assert!(
            out.witnesses[0]
                .remedy
                .contains("--unrel implements=adr-v1 --rel implements=adr-v3"),
            "{}",
            out.witnesses[0].remedy
        );
    }

    #[test]
    fn stale_supersession_cite_ignores_open_target_and_proposed_successor() {
        // Case 1: `big-design` is still open (e.g., partial replacement) -> `reader` must NOT
        // be told to drop `rests_on=big-design`.
        // Case 2: `old-design` is superseded, but its only successor `draft-design` is still
        // `proposed` -> must NOT redirect `reader2` onto an unaccepted draft.
        let out = evaluate_kg(&KgInput {
            docs: vec![
                doc_fact("big-design", "k/d", "design", "open", StatusClass::Open),
                doc_fact("new-design", "k/d", "design", "open", StatusClass::Open),
                doc_fact("reader", "k/d", "decision", "accepted", StatusClass::Open),
                doc_fact(
                    "old-design",
                    "k/d",
                    "design",
                    "superseded",
                    StatusClass::Terminal,
                ),
                doc_fact(
                    "draft-design",
                    "k/d",
                    "design",
                    "proposed",
                    StatusClass::Deferred,
                ),
                doc_fact("reader2", "k/d", "decision", "accepted", StatusClass::Open),
            ],
            edges: vec![
                body_edge(
                    "new-design",
                    "supersedes",
                    "supersedes",
                    RelationDirection::Forward,
                    Some("big-design"),
                    "file",
                ),
                body_edge(
                    "reader",
                    "rests_on",
                    "rests_on",
                    RelationDirection::Forward,
                    Some("big-design"),
                    "file",
                ),
                body_edge(
                    "draft-design",
                    "supersedes",
                    "supersedes",
                    RelationDirection::Forward,
                    Some("old-design"),
                    "file",
                ),
                body_edge(
                    "reader2",
                    "rests_on",
                    "rests_on",
                    RelationDirection::Forward,
                    Some("old-design"),
                    "file",
                ),
            ],
            anchors: Vec::new(),
            shapes: Vec::new(),
        });
        assert!(
            out.witnesses
                .iter()
                .all(|w| w.rule != "drift.stale_supersession_cite"),
            "unexpected stale_supersession_cite witnesses: {:?}",
            out.witnesses
        );
    }

    #[test]
    fn terminal_two_cycle_never_masks_live_three_cycle_sharing_lowest_key() {
        // `a` (done) -> `b` (done) -> `a` is an all-terminal 2-cycle (must NOT report),
        // while `a` (done) -> `c` (open, LIVE!) -> `d` (done) -> `a` shares lowest key `a` and IS live!
        let out = evaluate_kg(&KgInput {
            docs: vec![
                doc_fact("a", "b/c", "task", "done", StatusClass::Terminal),
                doc_fact("b", "b/c", "task", "done", StatusClass::Terminal),
                doc_fact("c", "b/c", "task", "open", StatusClass::Open),
                doc_fact("d", "b/c", "task", "done", StatusClass::Terminal),
            ],
            edges: vec![
                body_edge(
                    "a",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("b"),
                    "file",
                ),
                body_edge(
                    "b",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("a"),
                    "file",
                ),
                body_edge(
                    "a",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("c"),
                    "file",
                ),
                body_edge(
                    "c",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("d"),
                    "file",
                ),
                body_edge(
                    "d",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("a"),
                    "file",
                ),
            ],
            anchors: Vec::new(),
            shapes: Vec::new(),
        });
        assert_eq!(out.witnesses.len(), 1, "{:?}", out.witnesses);
        assert_eq!(out.witnesses[0].rule, "dag.relation_cycle");
        assert_eq!(out.witnesses[0].subject, "a");
        assert_eq!(
            out.witnesses[0].witness_path,
            vec!["a", "c", "d", "a"],
            "terminal 2-cycle a->b->a must not mask live 3-cycle a->c->d->a"
        );
    }

    #[test]
    fn remedies_target_inverse_holder_preserve_entry_tokens_emit_json_fields_and_handle_standalone_docs(
    ) {
        let mut standalone_spec = doc_fact("spec-1", "b/c", "task", "draft", StatusClass::Open);
        standalone_spec.collection = None;
        standalone_spec.collection_leaf = None;
        standalone_spec.entry_kind = None;
        standalone_spec.doc_kind = "spec".to_owned();
        standalone_spec.rel_path = "docs/superpowers/specs/spec-1.md".to_owned();

        let holder_a = doc_fact("holder-a", "box-a/items", "bug", "open", StatusClass::Open);
        let target_b = doc_fact("target-b", "box-b/tasks", "task", "open", StatusClass::Open);
        let valid_case = doc_fact("case-ok", "box-c/cases", "case", "open", StatusClass::Open);

        // 1. Inverse `holder-a` writes `**Blocks:** [[target-b]]`, causing `shape.target_type` on `target-b`
        //    (which requires `depends_on` targets to have type `task`, whereas `holder-a` is `bug`).
        let inv_edge = body_edge(
            "holder-a",
            "blocks",
            "depends_on",
            RelationDirection::Inverse,
            Some("target-b"),
            "file",
        );
        // 2. Broken `[[doc:F-99]]` entry token on `target-b`.
        let mut bad_tok_edge = body_edge(
            "target-b",
            "rests_on",
            "rests_on",
            RelationDirection::Forward,
            None,
            "undefined_token",
        );
        bad_tok_edge.target_key = Some("doc".to_owned());
        bad_tok_edge.target_token = Some("F-99".to_owned());

        // 3. Broken `FrontmatterRef` scalar (`case_ref`) and list (`case_list`) on `target-b`.
        let fm_scalar = EdgeFact {
            origin: EdgeOrigin::FrontmatterRef,
            line: 0,
            ref_many: false,
            ref_to: Some("box-c/cases".to_owned()),
            ..body_edge(
                "target-b",
                "case_ref",
                "case_ref",
                RelationDirection::Forward,
                None,
                "unknown_key",
            )
        };
        let fm_list_ok = EdgeFact {
            origin: EdgeOrigin::FrontmatterRef,
            line: 0,
            ref_many: true,
            ref_to: Some("box-c/cases".to_owned()),
            ..body_edge(
                "target-b",
                "case_list",
                "case_list",
                RelationDirection::Forward,
                Some("case-ok"),
                "file",
            )
        };
        let fm_list_bad = EdgeFact {
            origin: EdgeOrigin::FrontmatterRef,
            line: 0,
            ref_many: true,
            ref_to: Some("box-c/cases".to_owned()),
            ..body_edge(
                "target-b",
                "case_list",
                "case_list",
                RelationDirection::Forward,
                None,
                "unknown_key",
            )
        };
        // 4. `active_conflict` written on `target-b` (`**Contradicts:** [[holder-a]]`).
        let conflict_edge = body_edge(
            "target-b",
            "contradicts",
            "conflicts_with",
            RelationDirection::Symmetric,
            Some("holder-a"),
            "file",
        );
        // 5. Standalone spec (`collection: None`) broken target.
        let spec_broken = EdgeFact {
            src_rel_path: "docs/superpowers/specs/spec-1.md".to_owned(),
            ..body_edge(
                "spec-1",
                "rests_on",
                "rests_on",
                RelationDirection::Forward,
                None,
                "unknown_key",
            )
        };

        let out = evaluate_kg(&KgInput {
            docs: vec![standalone_spec, holder_a, target_b, valid_case],
            edges: vec![
                inv_edge,
                bad_tok_edge,
                fm_scalar,
                fm_list_ok,
                fm_list_bad,
                conflict_edge,
                spec_broken,
            ],
            anchors: Vec::new(),
            shapes: vec![ShapeFact {
                collection: "box-b/tasks".to_owned(),
                rel: "depends_on".to_owned(),
                shape: RelationShape {
                    to_types: vec!["task".to_owned()],
                    ..RelationShape::default()
                },
            }],
        });

        let find = |rule: &str, needle: &str| {
            out.witnesses
                .iter()
                .find(|w| w.rule == rule && w.expected.contains(needle))
                .unwrap_or_else(|| panic!("missing ({rule}, {needle}) in {:?}", out.witnesses))
        };

        // (a) Inverse `blocks` violation targets `holder-a` in `box-a/items`, AND includes `holder-a` in participants!
        let w_inv = find("shape.target_type", "holder-a");
        assert_eq!(
            w_inv.remedy,
            "codescout box box-a/items edit holder-a --unrel blocks=target-b"
        );
        assert!(w_inv.involves_any(&BTreeSet::from(["holder-a".to_owned()])));

        // (b) Broken `[[doc:F-99]]` preserves `:F-99`!
        let w_tok = find("graph.broken_relation_target", "doc:F-99");
        assert_eq!(
            w_tok.remedy,
            "codescout box box-b/tasks edit target-b --unrel rests_on=doc:F-99"
        );

        // (c) `FrontmatterRef` scalar & list emit valid JSON `'{"fields":{...}}'`, never `--<field>`!
        let w_fm_scalar = find("graph.broken_relation_target", "for `case_ref`");
        assert_eq!(
            w_fm_scalar.remedy,
            "codescout box box-b/tasks edit target-b '{\"fields\":{\"case_ref\":\"case-ok\"}}'"
        );
        let w_fm_list = find("graph.broken_relation_target", "for `case_list`");
        assert_eq!(
            w_fm_list.remedy,
            "codescout box box-b/tasks edit target-b '{\"fields\":{\"case_list\":[\"case-ok\"]}}'"
        );

        // (d) `active_conflict` targets the actual edge holder (`target-b` `--unrel contradicts=holder-a`), not `supersede`!
        let w_conf = find("conflict.active_conflict", "conflicting live entries");
        assert_eq!(
            w_conf.remedy,
            "codescout box box-b/tasks edit target-b --unrel contradicts=holder-a"
        );

        // (e) Standalone doc (`collection: None`) cites the repo-relative path edit, never `codescout box <box>`.
        let w_spec = out
            .witnesses
            .iter()
            .find(|w| w.subject == "spec-1")
            .unwrap();
        assert_eq!(
            w_spec.remedy,
            "edit docs/superpowers/specs/spec-1.md: remove `rests_on` target `[[missing-target]]`"
        );
    }

    #[test]
    fn work_dag_evaluates_ready_frontier_satisfying_vs_abandoned_and_transitive_unblocks() {
        let mut archived_done = doc_fact(
            "dep-arch-done",
            "w/t",
            "task",
            "done",
            StatusClass::Terminal,
        );
        archived_done.archived = true;
        archived_done.live = false;

        let mut archived_open = doc_fact("dep-arch-open", "w/t", "task", "open", StatusClass::Open);
        archived_open.archived = true;
        archived_open.live = false;

        let input = KgInput {
            docs: vec![
                // Ready root task that transitively unblocks `t-mid` and `t-top` (2 live work items),
                // NOT counting `t-closed-down` (already done) or `adr-settled` (judged in-force rule).
                doc_fact("t-root", "w/t", "task", "open", StatusClass::Open),
                doc_fact("t-mid", "w/t", "task", "open", StatusClass::Open),
                doc_fact("t-top", "w/t", "task", "open", StatusClass::Open),
                doc_fact(
                    "t-closed-down",
                    "w/t",
                    "task",
                    "done",
                    StatusClass::Terminal,
                ),
                // Ready task whose dependencies are an accepted ADR and an archived `done` task.
                doc_fact("t-ready-after", "w/t", "task", "open", StatusClass::Open),
                doc_fact(
                    "adr-settled",
                    "k/adr",
                    "decision",
                    "accepted",
                    StatusClass::Open,
                ),
                archived_done,
                // Excluded items: taken, manually blocked, archived-open dependency, abandoned dependency, broken dependency.
                doc_fact("t-taken", "w/t", "task", "taken", StatusClass::Open),
                doc_fact("t-blocked", "w/t", "task", "blocked", StatusClass::Blocked),
                doc_fact("t-wait-arch-open", "w/t", "task", "open", StatusClass::Open),
                archived_open,
                doc_fact(
                    "t-wait-superseded",
                    "w/t",
                    "task",
                    "open",
                    StatusClass::Open,
                ),
                doc_fact(
                    "dep-superseded",
                    "w/t",
                    "task",
                    "superseded",
                    StatusClass::Terminal,
                ),
                doc_fact("t-broken-dep", "w/t", "task", "open", StatusClass::Open),
            ],
            edges: vec![
                // t-root --blocks--> t-mid (inverse -> t-mid depends_on t-root)
                body_edge(
                    "t-root",
                    "blocks",
                    "depends_on",
                    RelationDirection::Inverse,
                    Some("t-mid"),
                    "file",
                ),
                // t-top depends_on t-mid
                body_edge(
                    "t-top",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("t-mid"),
                    "file",
                ),
                // t-closed-down depends_on t-root (closed -> does not inflate unblocks)
                body_edge(
                    "t-closed-down",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("t-root"),
                    "file",
                ),
                // t-ready-after depends_on adr-settled + dep-arch-done (both satisfied!)
                body_edge(
                    "t-ready-after",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("adr-settled"),
                    "file",
                ),
                body_edge(
                    "t-ready-after",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("dep-arch-done"),
                    "file",
                ),
                // t-wait-arch-open depends_on archived open entry (NOT satisfied!)
                body_edge(
                    "t-wait-arch-open",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("dep-arch-open"),
                    "file",
                ),
                // t-wait-superseded depends_on superseded entry (abandoned!)
                body_edge(
                    "t-wait-superseded",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("dep-superseded"),
                    "file",
                ),
                // t-broken-dep depends_on missing target
                body_edge(
                    "t-broken-dep",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    None,
                    "unknown_key",
                ),
            ],
            anchors: Vec::new(),
            shapes: Vec::new(),
        };

        let derived = evaluate_kg(&input);
        let dag = evaluate_work_dag(&input, &derived);

        let ready_keys: Vec<&str> = dag
            .items
            .iter()
            .filter(|(_, s)| s.ready)
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(ready_keys, ["t-ready-after", "t-root"]);
        assert_eq!(dag.unblocks_of("t-root"), 2);
        assert_eq!(dag.unblocks_of("t-mid"), 1);
        assert_eq!(dag.unblocks_of("t-top"), 0);
        assert!(
            !dag.is_ready("adr-settled"),
            "in-force ADR is not a work item"
        );
        assert!(!dag.is_ready("t-taken"));
        assert!(!dag.is_ready("t-blocked"));
        assert_eq!(
            dag.get("t-wait-arch-open").unwrap().waiting_on,
            vec!["dep-arch-open"]
        );
        assert_eq!(
            dag.get("t-wait-superseded").unwrap().dependency_abandoned,
            vec!["dep-superseded"]
        );
        assert_eq!(
            dag.get("t-broken-dep").unwrap().broken_dependencies,
            vec!["missing-target"]
        );
    }

    #[test]
    fn work_dag_satisfies_in_force_new_and_open_judged_rules_and_tracks_shared_stem_entries() {
        // 1. Law in `new` (`StatusClass::Open`, `is_judged: true`, in force) and ADR in `open`
        //    (`is_judged: true`, in force) satisfy dependent tasks, while `proposed` ADR does not!
        // 2. Shared-stem task (`has_key: false`, `key == rel_path`) blocked on `t-prereq` is NOT
        //    ready and resolves cleanly via `get_for_path_or_key`!
        let mut shared_task = doc_fact(
            "docs/boxes/b/c/shared-plan.md",
            "b/c",
            "task",
            "open",
            StatusClass::Open,
        );
        shared_task.rel_path = "docs/boxes/b/c/shared-plan.md".into();
        shared_task.has_key = false;

        let input = KgInput {
            docs: vec![
                doc_fact("law-new", "knowledge/laws", "law", "new", StatusClass::Open),
                doc_fact(
                    "adr-open",
                    "knowledge/adr",
                    "decision",
                    "open",
                    StatusClass::Open,
                ),
                doc_fact(
                    "adr-prop",
                    "knowledge/adr",
                    "decision",
                    "proposed",
                    StatusClass::Deferred,
                ),
                doc_fact("t-on-judged", "b/c", "task", "open", StatusClass::Open),
                doc_fact("t-on-proposed", "b/c", "task", "open", StatusClass::Open),
                doc_fact("t-prereq", "b/c", "task", "open", StatusClass::Open),
                shared_task,
            ],
            edges: vec![
                body_edge(
                    "t-on-judged",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("law-new"),
                    "file",
                ),
                body_edge(
                    "t-on-judged",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("adr-open"),
                    "file",
                ),
                body_edge(
                    "t-on-proposed",
                    "depends_on",
                    "depends_on",
                    RelationDirection::Forward,
                    Some("adr-prop"),
                    "file",
                ),
                EdgeFact {
                    src_key: "docs/boxes/b/c/shared-plan.md".into(),
                    src_rel_path: "docs/boxes/b/c/shared-plan.md".into(),
                    line: 6,
                    origin: EdgeOrigin::BodyRel,
                    written_rel: Some("depends_on".into()),
                    canonical_rel: Some("depends_on".into()),
                    direction: Some(RelationDirection::Forward),
                    target_repo: None,
                    target_key: Some("t-prereq".into()),
                    target_token: None,
                    dst_key: Some("t-prereq".into()),
                    resolution_kind: "file".into(),
                    ref_many: false,
                    ref_to: None,
                    ref_statuses: Vec::new(),
                },
            ],
            anchors: Vec::new(),
            shapes: Vec::new(),
        };

        let derived = evaluate_kg(&input);
        let dag = evaluate_work_dag(&input, &derived);

        assert!(
            dag.is_ready("t-on-judged"),
            "open task depending on in-force `new` law and `open` ADR must be ready"
        );
        assert!(
            !dag.is_ready("t-on-proposed"),
            "open task depending on `proposed` ADR must wait"
        );
        let shared_state = dag
            .get_for_path_or_key("docs/boxes/b/c/shared-plan.md", "shared-plan")
            .expect("shared-stem entry tracked in WorkDag");
        assert!(
            !shared_state.ready,
            "shared-stem blocked task must not be ready"
        );
        assert_eq!(shared_state.waiting_on, vec!["t-prereq"]);
        assert_eq!(
            dag.unblocks_for_path_or_key("docs/boxes/b/c/t-prereq.md", "t-prereq"),
            1,
            "t-prereq unblocks the shared-stem downstream task"
        );
    }
}
