//! Zero-API-cost write-time conflict & candidate-link shortlist (§ 6.2.2, § 8.2).
//!
//! Combines three strictly local signals with zero external LLM or network calls:
//! 1. Cross-box BM25 (`k1 = 1.2`, `b = 0.75`) over live entry title (2x) + body text (hydrated
//!    directly from `derived.db`'s `chunk` table when fresh, or `read_door` otherwise).
//! 2. Local `sqlite-vec` cosine/L2 similarity when `.codescout/derived.db.vectors` exists on disk
//!    (opened strictly read-only, taking zero write locks and skipped in 0 µs when absent).
//! 3. Same-file anchor proximity (`src/foo.rs#a` vs `src/foo.rs#b`) and 1-hop shared KG neighbors.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::datalog::{evaluate_kg, DocFact, KgDerived, KgInput};
use super::hydrate::load_kg_input;
use super::overlay::{
    query_peer_activity_readonly, OverlayContext, PeerActivityItem, PeerActivityQuery,
};
use crate::librarian::derived::guard::opted_in;
use crate::librarian::derived::reader::open_fresh;
use crate::librarian::derived::vectors::vectors_in;
use crate::librarian::lifecycle::anchor::parse_target;
use crate::librarian::lifecycle::timeline::is_in_force_status;
use crate::librarian::read_door;

/// Maximum total shortlist candidates returned across `possible_conflicts` and `candidate_links`.
// cap-class: NOT_A_CAP — bounds the optional write-time advisory shortlist printed beside add/edit/reaffirm; the primary write outcome reaches the caller whole
const MAX_SHORTLIST: usize = 5;

/// Relevance score threshold (`[0.0, 1.0+]`) below which candidates stay silent (IRON LAW D).
// cap-class: NOT_A_CAP — relevance floor gating optional write-time advisory shortlist hints beside add/edit/reaffirm; the primary write outcome reaches the caller whole
const SCORE_THRESHOLD: f64 = 0.44;

/// Common English & Markdown boilerplate words excluded from BM25 token matching.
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
];

/// One high-scoring cross-box candidate surfaced on `box add` or `box edit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortlistCandidate {
    pub key: String,
    pub collection: String,
    pub title: String,
    pub why: String,
}

/// Partitioned write-time shortlist: normative `possible_conflicts` and associative `candidate_links`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriteShortlist {
    pub possible_conflicts: Vec<ShortlistCandidate>,
    pub peer_activity: Vec<PeerActivityItem>,
    pub candidate_links: Vec<ShortlistCandidate>,
}

impl WriteShortlist {
    pub fn is_empty(&self) -> bool {
        self.possible_conflicts.is_empty()
            && self.peer_activity.is_empty()
            && self.candidate_links.is_empty()
    }

    /// Attach non-empty `"possible_conflicts"`, `"peer_activity"`, and/or `"candidate_links"` keys onto `target`.
    pub fn attach_json(&self, target: &mut Value) {
        if !self.possible_conflicts.is_empty() {
            target["possible_conflicts"] = json!(self.possible_conflicts);
        }
        if !self.peer_activity.is_empty() {
            target["peer_activity"] = json!(self.peer_activity);
        }
        if !self.candidate_links.is_empty() {
            target["candidate_links"] = json!(self.candidate_links);
        }
    }

    /// Render concise human lines (empty string when no candidate crosses the threshold).
    pub fn render_text_lines(&self) -> String {
        let mut out = String::new();
        if !self.possible_conflicts.is_empty() {
            let items: Vec<String> = self
                .possible_conflicts
                .iter()
                .map(|c| format!("[[{}/{}]] ({:?}, {})", c.collection, c.key, c.title, c.why))
                .collect();
            out.push_str(&format!("possible_conflicts: {}\n", items.join(", ")));
        }
        if !self.peer_activity.is_empty() {
            let items: Vec<String> = self
                .peer_activity
                .iter()
                .map(PeerActivityItem::render_compact)
                .collect();
            out.push_str(&format!("peer_activity: {}\n", items.join(", ")));
        }
        if !self.candidate_links.is_empty() {
            let items: Vec<String> = self
                .candidate_links
                .iter()
                .map(|c| format!("[[{}/{}]] ({:?}, {})", c.collection, c.key, c.title, c.why))
                .collect();
            out.push_str(&format!("candidate_links: {}\n", items.join(", ")));
        }
        out
    }
}

/// Input describing the entry just written or edited.
pub struct ShortlistQuery<'a> {
    pub self_collection: &'a str,
    pub self_key: &'a str,
    pub self_rel_path: Option<&'a str>,
    pub self_is_judged: bool,
    pub title: &'a str,
    pub body: &'a str,
    pub anchors: &'a [String],
    /// Keys already linked or already surfaced in same-box `related:`.
    pub exclude_keys: &'a BTreeSet<String>,
}

/// Compute the zero-API-cost write-time shortlist across all boxes in `root`.
pub fn compute_write_shortlist(root: &Path, query: &ShortlistQuery<'_>) -> WriteShortlist {
    compute_write_shortlist_with_overlay(root, query, None)
}

/// [`compute_write_shortlist`] with an optional explicit [`OverlayContext`] for `overlay.db`
/// peer-activity matching.
pub fn compute_write_shortlist_with_overlay(
    root: &Path,
    query: &ShortlistQuery<'_>,
    overlay_ctx: Option<&OverlayContext>,
) -> WriteShortlist {
    let kg = load_kg_input(root);
    let derived = evaluate_kg(&kg);
    compute_with_kg(root, &kg, &derived, query, overlay_ctx)
}

fn tokenize(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::to_ascii_lowercase)
        .filter(|w| {
            let len = w.chars().count();
            len >= 3 && !w.chars().all(|c| c.is_ascii_digit()) && !STOP_WORDS.contains(&w.as_str())
        })
        .collect()
}

fn anchor_file_of(raw: &str) -> String {
    if let Ok(t) = parse_target(raw) {
        t.path().to_owned()
    } else {
        raw.split_once('#')
            .map_or_else(|| raw.to_owned(), |(p, _)| p.to_owned())
    }
}

fn doc_is_live_candidate(doc: &DocFact) -> bool {
    if !doc.has_key || doc.archived || doc.entry_kind.is_none() || doc.collection.is_none() {
        return false;
    }
    doc.live || (doc.is_judged && is_in_force_status(&doc.status))
}

/// Load body texts per `rel_path` from `derived.db`'s `chunk` table when fresh, falling back to
/// `read_door` for any path not in `chunk`.
fn load_candidate_texts(root: &Path, candidates: &[&DocFact]) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    if candidates.is_empty() {
        return out;
    }
    let wanted: BTreeSet<&str> = candidates.iter().map(|d| d.rel_path.as_str()).collect();
    if opted_in(root).unwrap_or(false) {
        if let Ok(fresh) = open_fresh(root) {
            if let Ok(mut stmt) = fresh
                .conn
                .prepare_cached("SELECT rel_path, content FROM chunk ORDER BY rel_path, chunk_ix")
            {
                if let Ok(rows) =
                    stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                {
                    for (rel_path, content) in rows.flatten() {
                        if wanted.contains(rel_path.as_str()) {
                            let slot = out.entry(rel_path).or_default();
                            if !slot.is_empty() {
                                slot.push('\n');
                            }
                            slot.push_str(&content);
                        }
                    }
                }
            }
        }
    }
    let door = read_door::for_project(root);
    for doc in candidates {
        if !out.contains_key(&doc.rel_path) {
            if let Ok(raw) = door.text(&root.join(&doc.rel_path)) {
                let body = crate::markdown::frontmatter::parse(&raw)
                    .map(|(_, b)| b.to_owned())
                    .unwrap_or(raw);
                out.insert(doc.rel_path.clone(), body);
            }
        }
    }
    out
}

/// Read-only `sqlite-vec` similarity lookup against `.codescout/derived.db.vectors` when present
/// on disk and already holding embeddings for `self_rel_path` (or matching chunk hashes).
/// Never creates files, directories, or tables; returns an empty map when `.vectors` is absent.
fn read_only_vector_similarities(
    root: &Path,
    self_rel_path: Option<&str>,
    key_by_rel_path: &BTreeMap<&str, &str>,
) -> BTreeMap<String, f64> {
    let mut scores = BTreeMap::new();
    let Some(self_rel) = self_rel_path else {
        return scores;
    };
    let vec_path = vectors_in(root);
    let Ok(meta) = std::fs::symlink_metadata(&vec_path) else {
        return scores;
    };
    if !meta.is_file() || !opted_in(root).unwrap_or(false) {
        return scores;
    }
    let Ok(fresh) = open_fresh(root) else {
        return scores;
    };
    crate::sqlite_vec_ext::register();
    let Ok(vconn) = Connection::open_with_flags(
        &vec_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return scores;
    };
    let _ = vconn.busy_timeout(std::time::Duration::from_millis(250));
    let has_vec_table: i64 = vconn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'chunk_vec'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if has_vec_table == 0 {
        return scores;
    }

    // Map `chunk_id <-> rel_path` from `derived.db`.
    let Ok(mut cstmt) = fresh
        .conn
        .prepare_cached("SELECT chunk_id, rel_path FROM chunk")
    else {
        return scores;
    };
    let Ok(crows) = cstmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
    else {
        return scores;
    };
    let mut rel_of_chunk: BTreeMap<String, String> = BTreeMap::new();
    let mut self_chunks: Vec<String> = Vec::new();
    for (cid, rel) in crows.flatten() {
        if rel == self_rel {
            self_chunks.push(cid.clone());
        }
        rel_of_chunk.insert(cid, rel);
    }
    if self_chunks.is_empty() {
        return scores;
    }

    for cid in self_chunks.into_iter().take(3) {
        let Ok(emb_blob) = vconn.query_row(
            "SELECT embedding FROM chunk_vec WHERE chunk_id = ?1",
            [&cid],
            |r| r.get::<_, Vec<u8>>(0),
        ) else {
            continue;
        };
        let Ok(mut kstmt) = vconn.prepare(
            "SELECT chunk_id, distance FROM chunk_vec WHERE embedding MATCH ?1 \
             ORDER BY distance LIMIT 24",
        ) else {
            continue;
        };
        let Ok(hits) = kstmt.query_map([&emb_blob], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))
        }) else {
            continue;
        };
        for (hit_cid, dist) in hits.flatten() {
            let Some(hit_rel) = rel_of_chunk.get(&hit_cid) else {
                continue;
            };
            if hit_rel == self_rel {
                continue;
            }
            let Some(&cand_key) = key_by_rel_path.get(hit_rel.as_str()) else {
                continue;
            };
            // Convert L2 distance on normalized embeddings `d^2 = 2(1 - cos)` into cosine `[0, 1]`.
            let cos_sim = (1.0 - (dist * dist) / 2.0).clamp(0.0, 1.0);
            if cos_sim >= 0.65 {
                let entry = scores.entry(cand_key.to_owned()).or_insert(0.0_f64);
                if cos_sim > *entry {
                    *entry = cos_sim;
                }
            }
        }
    }
    scores
}

fn compute_with_kg(
    root: &Path,
    kg: &KgInput,
    derived: &KgDerived,
    query: &ShortlistQuery<'_>,
    overlay_ctx: Option<&OverlayContext>,
) -> WriteShortlist {
    // Collect direct graph neighbors of `self_key` (both already-linked exclusions and 1-hop sets).
    let mut linked_to_self: BTreeSet<String> = query.exclude_keys.clone();
    linked_to_self.insert(query.self_key.to_owned());
    let mut neighbors_of: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (_rel, src, dst) in derived.norm_edges.iter() {
        neighbors_of
            .entry(src.as_str())
            .or_default()
            .insert(dst.as_str());
        neighbors_of
            .entry(dst.as_str())
            .or_default()
            .insert(src.as_str());
        if src == query.self_key {
            linked_to_self.insert(dst.clone());
        } else if dst == query.self_key {
            linked_to_self.insert(src.clone());
        }
    }
    // Also treat direct untyped prose citations from/to `self_key` (and citations already in
    // `query.body` before `derived.db` refreshes) as already linked and 1-hop neighbors.
    for e in &kg.edges {
        if e.src_key == query.self_key {
            if let Some(dst) = &e.dst_key {
                linked_to_self.insert(dst.clone());
            }
        } else if e.dst_key.as_deref() == Some(query.self_key) {
            linked_to_self.insert(e.src_key.clone());
        }
    }
    let mut body_cited: BTreeSet<String> = BTreeSet::new();
    let full_self_doc = format!("---\ntitle: t\n---\n\n{}", query.body);
    let parsed_self =
        crate::librarian::derived::build::parse_document("docs/t.md", &full_self_doc, &[]);
    for cite in parsed_self.citations {
        if let crate::librarian::identity::grammar::Reference::File { repo: None, key }
        | crate::librarian::identity::grammar::Reference::Entry {
            repo: None, key, ..
        } = cite.reference
        {
            linked_to_self.insert(key.as_str().to_owned());
            body_cited.insert(key.as_str().to_owned());
        }
    }

    // Compute live `overlay.db` peer activity BEFORE filtering cross-collection BM25 candidates,
    // so peer plans, claims, sibling-worktree decisions, and observed edits surface even in a
    // single-collection repository!
    let mut self_rel_targets: BTreeSet<String> = BTreeSet::new();
    for (_rel, src, dst) in derived.norm_edges.iter() {
        if src == query.self_key {
            self_rel_targets.insert(dst.clone());
        } else if dst == query.self_key {
            self_rel_targets.insert(src.clone());
        }
    }
    for r in crate::librarian::lifecycle::relations::relations_outside_events(&full_self_doc) {
        if let crate::librarian::identity::grammar::Reference::File { repo: None, key }
        | crate::librarian::identity::grammar::Reference::Entry {
            repo: None, key, ..
        } = r.reference
        {
            self_rel_targets.insert(key.as_str().to_owned());
        }
    }
    let mut effective_anchors: Vec<String> = query.anchors.to_vec();
    for a in kg.anchors.iter().filter(|a| a.src_key == query.self_key) {
        let rendered = match &a.target_fragment {
            Some(frag) => format!("{}#{frag}", a.target_path),
            None => a.target_path.clone(),
        };
        if !effective_anchors.contains(&rendered) {
            effective_anchors.push(rendered);
        }
    }
    let default_overlay;
    let eff_overlay = match overlay_ctx {
        Some(ctx) => ctx,
        None => {
            default_overlay = OverlayContext::from_env();
            &default_overlay
        }
    };
    let peer_activity = query_peer_activity_readonly(
        root,
        &PeerActivityQuery {
            self_key: query.self_key,
            anchors: &effective_anchors,
            rel_targets: &self_rel_targets,
        },
        eff_overlay,
    );

    // Focus shortlist across other collections (same-box `related:` already covers the target box).
    let candidates: Vec<&DocFact> = kg
        .docs
        .iter()
        .filter(|d| {
            doc_is_live_candidate(d)
                && d.collection.as_deref() != Some(query.self_collection)
                && !linked_to_self.contains(&d.key)
        })
        .collect();
    if candidates.is_empty() {
        return WriteShortlist {
            peer_activity,
            ..WriteShortlist::default()
        };
    }

    let self_files: BTreeSet<String> = query
        .anchors
        .iter()
        .map(|a| anchor_file_of(a))
        .chain(
            kg.anchors
                .iter()
                .filter(|a| a.src_key == query.self_key)
                .map(|a| a.target_path.clone()),
        )
        .collect();

    let mut files_by_key: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (k, file_path) in derived.doc_anchored_files.iter() {
        files_by_key
            .entry(k.as_str())
            .or_default()
            .insert(file_path.as_str());
    }

    // Build BM25 corpus over candidates + query terms (title weighted 2x).
    let texts = load_candidate_texts(root, &candidates);
    let mut query_tokens = tokenize(query.title);
    query_tokens.extend(tokenize(query.title));
    query_tokens.extend(tokenize(query.body));
    let query_unique: BTreeSet<String> = query_tokens.into_iter().collect();

    let mut doc_tf: Vec<BTreeMap<String, usize>> = Vec::with_capacity(candidates.len());
    let mut doc_len: Vec<usize> = Vec::with_capacity(candidates.len());
    let mut df: BTreeMap<String, usize> = BTreeMap::new();

    for cand in &candidates {
        let mut toks = tokenize(&cand.title);
        toks.extend(tokenize(&cand.title));
        if let Some(body) = texts.get(&cand.rel_path) {
            toks.extend(tokenize(body));
        }
        doc_len.push(toks.len().max(1));
        let mut tf: BTreeMap<String, usize> = BTreeMap::new();
        for tok in toks {
            *tf.entry(tok).or_default() += 1;
        }
        for term in tf.keys() {
            if query_unique.contains(term) {
                *df.entry(term.clone()).or_default() += 1;
            }
        }
        doc_tf.push(tf);
    }

    // Smooth small-repository IDF with a floor of 12 documents so 2 matching entries in a tiny
    // repository do not collapse `df / N -> 1.0`.
    let n_docs = (kg.docs.len() + 2).max(12) as f64;
    let avgdl = (doc_len.iter().sum::<usize>() as f64 / candidates.len().max(1) as f64).max(1.0);
    let (k1, b) = (1.2_f64, 0.75_f64);

    let key_by_rel: BTreeMap<&str, &str> = candidates
        .iter()
        .map(|d| (d.rel_path.as_str(), d.key.as_str()))
        .collect();
    let vec_scores = read_only_vector_similarities(root, query.self_rel_path, &key_by_rel);
    let mut combined_self_neighbors: BTreeSet<&str> = neighbors_of
        .get(query.self_key)
        .cloned()
        .unwrap_or_default();
    for bk in &body_cited {
        combined_self_neighbors.insert(bk.as_str());
    }

    struct Scored<'a> {
        doc: &'a DocFact,
        score: f64,
        same_file: Option<String>,
        why: String,
    }

    let mut scored: Vec<Scored<'_>> = Vec::new();
    for (idx, cand) in candidates.iter().enumerate() {
        let tf = &doc_tf[idx];
        let dl = doc_len[idx] as f64;
        let mut shared_terms = 0usize;
        let mut raw_bm25 = 0.0_f64;
        for term in &query_unique {
            if let Some(&freq) = tf.get(term) {
                shared_terms += 1;
                let doc_freq = df.get(term).copied().unwrap_or(0) as f64;
                let idf = ((n_docs - doc_freq + 0.5) / (doc_freq + 0.5) + 1.0).ln();
                let f = freq as f64;
                let tf_norm = (f * (k1 + 1.0)) / (f + k1 * (1.0 - b + b * (dl / avgdl)));
                raw_bm25 += idf * tf_norm;
            }
        }
        // Require >= 2 shared meaningful terms before counting pure lexical similarity, preventing
        // single-word incidental collisions on short notes, and map raw BM25 onto `[0, 1)` via a
        // saturating curve (`1 - exp(-bm25 / 4.5)`): 2 terms alone (~0.34) stay below `0.44` unless
        // reinforced by anchor/neighbor/vector proximity, while 3+ domain terms (>= 0.45) surface.
        let bm25_norm = if shared_terms >= 2 {
            (1.0 - (-raw_bm25 / 4.5).exp()).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let same_file = files_by_key.get(cand.key.as_str()).and_then(|cfiles| {
            self_files
                .iter()
                .find(|sf| cfiles.contains(sf.as_str()))
                .cloned()
        });

        let shared_neighbors = match neighbors_of.get(cand.key.as_str()) {
            Some(cn) if !combined_self_neighbors.is_empty() => {
                combined_self_neighbors.intersection(cn).count()
            }
            _ => 0,
        };

        let vec_cos = vec_scores.get(&cand.key).copied().unwrap_or(0.0);
        let vec_term = if vec_cos >= 0.70 {
            ((vec_cos - 0.50) / 0.50).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let file_boost = if same_file.is_some() { 0.45 } else { 0.0 };
        let neighbor_boost = match shared_neighbors {
            0 => 0.0,
            1 => 0.25,
            _ => 0.45,
        };

        let total = 0.65 * bm25_norm.max(vec_term)
            + 0.20 * bm25_norm.min(vec_term)
            + file_boost
            + neighbor_boost;
        if total < SCORE_THRESHOLD {
            continue;
        }

        let mut reasons = Vec::new();
        if let Some(ref f) = same_file {
            reasons.push(format!("same-file anchor {f}"));
        }
        if vec_term > 0.0 {
            reasons.push("vector".to_owned());
        }
        if bm25_norm >= 0.30 {
            reasons.push("lexical".to_owned());
        }
        if shared_neighbors > 0 {
            reasons.push("shared neighbor".to_owned());
        }
        if reasons.is_empty() {
            reasons.push("lexical".to_owned());
        }

        scored.push(Scored {
            doc: cand,
            score: total,
            same_file,
            why: reasons.join(" + "),
        });
    }

    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.doc.key.cmp(&b.doc.key))
    });

    let mut out = WriteShortlist {
        peer_activity,
        ..WriteShortlist::default()
    };
    for hit in scored.into_iter().take(MAX_SHORTLIST) {
        let cand_in_force_judged = hit.doc.is_judged && is_in_force_status(&hit.doc.status);
        let item = ShortlistCandidate {
            key: hit.doc.key.clone(),
            collection: hit.doc.collection.clone().unwrap_or_default(),
            title: hit.doc.title.clone(),
            why: hit.why,
        };
        if cand_in_force_judged && (query.self_is_judged || hit.same_file.is_some()) {
            out.possible_conflicts.push(item);
        } else {
            out.candidate_links.push(item);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::testkit::opted_in as opted_in_repo;
    use crate::librarian::lifecycle::anchor::hash_text;

    #[test]
    fn shortlist_surfaces_cross_box_bm25_and_same_file_anchor_and_stays_quiet_on_unrelated() {
        let h = hash_text("pub fn alpha() {}\npub fn beta() {}\n");
        let adr_readme = "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n";
        let laws_readme = "---\ntitle: Laws\nlifetime: ledger\ntype: law\n---\nLaws.\n";
        let tasks_readme = "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n";
        let adr_entry = format!(
            "---\nentry_kind: decision\ntitle: Enforce strict sqlite WAL busy timeout on catalog opens\n\
             status: accepted\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n\
             anchors:\n- src/db.rs#alpha sha256:{h}\n---\n\
             Every SQLite catalog connection sets WAL mode and a five-second busy timeout.\n"
        );
        let task_entry =
            "---\nentry_kind: task\ntitle: Benchmark sqlite WAL busy timeout contention\n\
            status: open\nstatus_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
            Measure parallel processes opening the SQLite catalog under WAL busy timeout.\n";
        let unrelated = "---\nentry_kind: law\ntitle: Render mermaid diagrams without HTML tags\n\
            status: in-force\nstatus_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
            Quote node labels with parentheses in mermaid flowcharts.\n";

        let (_tmp, root) = opted_in_repo(&[
            ("src/db.rs", "pub fn alpha() {}\npub fn beta() {}\n"),
            ("docs/boxes/knowledge/adr/readme.md", adr_readme),
            (
                "docs/boxes/knowledge/adr/2026-12-01-wal-timeout.md",
                &adr_entry,
            ),
            ("docs/boxes/knowledge/laws/readme.md", laws_readme),
            ("docs/boxes/knowledge/laws/2026-12-02-mermaid.md", unrelated),
            ("docs/boxes/runtime/tasks/readme.md", tasks_readme),
            (
                "docs/boxes/runtime/tasks/2026-12-02-bench-wal.md",
                task_entry,
            ),
        ]);
        let _ = open_fresh(&root).unwrap();

        // 1. Writing a new law on `src/db.rs#beta` (same file, different symbol) about WAL timeout
        //    surfaces the ADR in `possible_conflicts` and the task in `candidate_links`.
        let empty = BTreeSet::new();
        let res = compute_write_shortlist(
            &root,
            &ShortlistQuery {
                self_collection: "knowledge/laws",
                self_key: "2026-12-24-new-law",
                self_rel_path: None,
                self_is_judged: true,
                title: "Never disable sqlite WAL busy timeout on beta",
                body: "Keep the SQLite catalog connection on WAL busy timeout.",
                anchors: &["src/db.rs#beta".to_owned()],
                exclude_keys: &empty,
            },
        );
        assert_eq!(res.possible_conflicts.len(), 1, "{res:?}");
        assert_eq!(res.possible_conflicts[0].key, "2026-12-01-wal-timeout");
        assert!(
            res.possible_conflicts[0]
                .why
                .contains("same-file anchor src/db.rs"),
            "{res:?}"
        );
        assert_eq!(res.candidate_links.len(), 1, "{res:?}");
        assert_eq!(res.candidate_links[0].key, "2026-12-02-bench-wal");

        // 2. Unrelated short note stays completely quiet (zero output noise).
        let quiet = compute_write_shortlist(
            &root,
            &ShortlistQuery {
                self_collection: "runtime/tasks",
                self_key: "2026-12-24-other",
                self_rel_path: None,
                self_is_judged: false,
                title: "Update CLI release changelog",
                body: "Prepare release tag.",
                anchors: &[],
                exclude_keys: &empty,
            },
        );
        assert!(
            quiet.is_empty(),
            "unrelated entry must stay quiet: {quiet:?}"
        );
    }

    #[test]
    fn shortlist_uses_read_only_sqlite_vec_sidecar_when_present_without_lexical_overlap() {
        let adr_readme = "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n";
        let laws_readme = "---\ntitle: Laws\nlifetime: ledger\ntype: law\n---\nLaws.\n";
        // Zero shared domain words between the ADR and the law!
        let adr_entry = "---\nentry_kind: decision\ntitle: Disallow external network sockets\n\
            status: accepted\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n---\n\
            Outbound TCP traffic is forbidden.\n";
        let law_entry = "---\nentry_kind: law\ntitle: Airgap execution boundary\n\
            status: in-force\nstatus_since: 2026-12-02\ncreated: 2026-12-02\n---\n\
            Offline hermetic isolation invariant.\n";

        let (_tmp, root) = opted_in_repo(&[
            ("docs/boxes/knowledge/adr/readme.md", adr_readme),
            (
                "docs/boxes/knowledge/adr/2026-12-01-no-sockets.md",
                adr_entry,
            ),
            ("docs/boxes/knowledge/laws/readme.md", laws_readme),
            ("docs/boxes/knowledge/laws/2026-12-02-airgap.md", law_entry),
        ]);
        let empty = BTreeSet::new();
        let q = ShortlistQuery {
            self_collection: "knowledge/laws",
            self_key: "2026-12-02-airgap",
            self_rel_path: Some("docs/boxes/knowledge/laws/2026-12-02-airgap.md"),
            self_is_judged: true,
            title: "Airgap execution boundary",
            body: "Offline hermetic isolation invariant.",
            anchors: &[],
            exclude_keys: &empty,
        };

        // Control before `.vectors` exists: zero lexical overlap -> empty shortlist, and `.vectors`
        // is NOT created by the read!
        let before = compute_write_shortlist(&root, &q);
        assert!(
            before.is_empty(),
            "control without vectors must be empty: {before:?}"
        );
        assert!(!vectors_in(&root).exists());

        // Populate `.codescout/derived.db.vectors` with aligned unit vectors in `chunk_vec`.
        let fresh = open_fresh(&root).unwrap();
        let adr_cid: String = fresh
            .conn
            .query_row(
                "SELECT chunk_id FROM chunk WHERE rel_path = 'docs/boxes/knowledge/adr/2026-12-01-no-sockets.md' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let law_cid: String = fresh
            .conn
            .query_row(
                "SELECT chunk_id FROM chunk WHERE rel_path = 'docs/boxes/knowledge/laws/2026-12-02-airgap.md' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        drop(fresh);

        let vconn = crate::librarian::derived::vectors::open_in(&root).unwrap();
        vconn
            .execute_batch(
                "CREATE VIRTUAL TABLE chunk_vec USING vec0(chunk_id TEXT PRIMARY KEY, embedding FLOAT[4])",
            )
            .unwrap();
        let to_blob = |v: [f32; 4]| -> Vec<u8> { v.iter().flat_map(|f| f.to_le_bytes()).collect() };
        vconn
            .execute(
                "INSERT INTO chunk_vec (chunk_id, embedding) VALUES (?1, ?2)",
                rusqlite::params![adr_cid, to_blob([1.0, 0.0, 0.0, 0.0])],
            )
            .unwrap();
        vconn
            .execute(
                "INSERT INTO chunk_vec (chunk_id, embedding) VALUES (?1, ?2)",
                rusqlite::params![law_cid, to_blob([0.98, 0.198997, 0.0, 0.0])],
            )
            .unwrap();
        drop(vconn);

        let after = compute_write_shortlist(&root, &q);
        assert_eq!(after.possible_conflicts.len(), 1, "{after:?}");
        assert_eq!(after.possible_conflicts[0].key, "2026-12-01-no-sockets");
        assert!(
            after.possible_conflicts[0].why.contains("vector"),
            "{after:?}"
        );
    }

    #[test]
    fn shortlist_excludes_ended_judged_entries_and_degrades_cleanly_on_mismatched_vectors_schema() {
        let h = hash_text("pub fn alpha() {}\npub fn beta() {}\n");
        let adr_readme = "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n";
        let laws_readme = "---\ntitle: Laws\nlifetime: ledger\ntype: law\n---\nLaws.\n";
        let superseded_adr = format!(
            "---\nentry_kind: decision\ntitle: Enforce strict sqlite WAL busy timeout on catalog opens\n\
             status: superseded\nclosed: 2026-12-05\nstatus_since: 2026-12-05\ncreated: 2026-12-01\n\
             anchors:\n- src/db.rs#alpha sha256:{h}\n---\n\
             Every SQLite catalog connection sets WAL mode and a five-second busy timeout.\n"
        );
        let dropped_adr = format!(
            "---\nentry_kind: decision\ntitle: Disable sqlite WAL busy timeout during migrations\n\
             status: dropped\nclosed: 2026-12-06\nstatus_since: 2026-12-06\ncreated: 2026-12-02\n\
             anchors:\n- src/db.rs#alpha sha256:{h}\n---\n\
             Dropped SQLite catalog WAL busy timeout experiment.\n"
        );
        let live_adr = format!(
            "---\nentry_kind: decision\ntitle: Keep sqlite WAL busy timeout at five seconds\n\
             status: accepted\nstatus_since: 2026-12-07\ncreated: 2026-12-07\n\
             anchors:\n- src/db.rs#alpha sha256:{h}\n---\n\
             Active SQLite catalog WAL busy timeout rule.\n"
        );
        let self_law = "---\nentry_kind: law\ntitle: Enforce sqlite WAL busy timeout on beta\n\
            status: in-force\nstatus_since: 2026-12-08\ncreated: 2026-12-08\n---\n\
            Keep SQLite catalog WAL busy timeout invariant.\n";

        let (_tmp, root) = opted_in_repo(&[
            ("src/db.rs", "pub fn alpha() {}\npub fn beta() {}\n"),
            ("docs/boxes/knowledge/adr/readme.md", adr_readme),
            (
                "docs/boxes/knowledge/adr/2026-12-01-superseded-wal.md",
                &superseded_adr,
            ),
            (
                "docs/boxes/knowledge/adr/2026-12-02-dropped-wal.md",
                &dropped_adr,
            ),
            ("docs/boxes/knowledge/adr/2026-12-07-live-wal.md", &live_adr),
            ("docs/boxes/knowledge/laws/readme.md", laws_readme),
            ("docs/boxes/knowledge/laws/2026-12-08-beta-wal.md", self_law),
        ]);
        let _ = open_fresh(&root).unwrap();

        // Create a schema-mismatched `.codescout/derived.db.vectors` (`CREATE TABLE chunk_vec (wrong INT)`).
        let vconn = Connection::open(vectors_in(&root)).unwrap();
        vconn
            .execute_batch("CREATE TABLE chunk_vec (wrong INT); INSERT INTO chunk_vec VALUES (1);")
            .unwrap();
        drop(vconn);

        let empty = BTreeSet::new();
        let res = compute_write_shortlist(
            &root,
            &ShortlistQuery {
                self_collection: "knowledge/laws",
                self_key: "2026-12-08-beta-wal",
                self_rel_path: Some("docs/boxes/knowledge/laws/2026-12-08-beta-wal.md"),
                self_is_judged: true,
                title: "Enforce sqlite WAL busy timeout on beta",
                body: "Keep SQLite catalog WAL busy timeout invariant.",
                anchors: &["src/db.rs#beta".to_owned()],
                exclude_keys: &empty,
            },
        );
        // Only the live `accepted` ADR is returned; `superseded` and `dropped` ADRs are excluded,
        // and the malformed `chunk_vec` table degrades gracefully to BM25 + same-file anchor scoring!
        assert_eq!(res.possible_conflicts.len(), 1, "{res:?}");
        assert_eq!(res.possible_conflicts[0].key, "2026-12-07-live-wal");
        assert!(res.candidate_links.is_empty(), "{res:?}");
    }
}
