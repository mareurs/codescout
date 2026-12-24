//! Hybrid Lexical + `sqlite-vec` + Normative Standing + 1-Hop KG Citation Authority Reranker
//! for `codescout box [<key>] find` and `find --meaning` (§ 8.1.2, § 10 Slice 3).
//!
//! Solves the root `box find` ADR-hiding defect (`CLAUDE.md` § *Decision Conflicts*): previously,
//! `find_over` iterated collections in alphabetical box order (`codescout/*` telemetry and staging
//! logs before `knowledge/adr` and `knowledge/laws`) with zero relevance or authority ranking.
//!
//! Combines four strictly local, deterministic signals (zero external LLM or network calls):
//! 1. **Lexical & Structural Relevance:** exact/compound phrase in title > all query tokens in
//!    title > exact/all-tokens match on one Markdown heading or body line + length-normalized BM25.
//! 2. **Local `sqlite-vec` Coherence Signal:** when `.codescout/derived.db.vectors` exists on disk,
//!    reads `chunk_vec` embeddings strictly read-only (`SQLITE_OPEN_READ_ONLY`) and scores cosine
//!    coherence against the top lexical title/seed centroid; degrades in 0 µs when `.vectors` is
//!    absent.
//! 3. **Normative Type & Standing Authority Boost:** `in_force` judged entries (`decision`, `law`,
//!    `gotcha`, `memory`, `fragment` — highest for canonical `knowledge/adr` and `knowledge/laws`
//!    ledgers) outrank derivative telemetry/session-log mentions (`codescout/*`, `knowledge-log/*`),
//!    and live actionable tasks/bugs outrank terminal/superseded/archived entries under `--all`,
//!    while specific bug/task/memory exact-title queries still surface their target at Rank 1.
//! 4. **1-Hop KG Citation Authority Boost:** `0.35 * ln(1 + incoming_citations)` from live citing
//!    entries across the KG (`rests_on`, `implements`, `part_of`, `depends_on`, `verified_by`,
//!    `relates_to`, and prose `cites`), excluding backward `supersedes`/`conflicts_with`/`duplicates`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use super::datalog::{evaluate_kg, DocFact, KgDerived, KgInput};
use super::hydrate::{first_chunk_id_of_body, load_kg_input_readonly};
use crate::librarian::derived::reader::open_sqlite_readonly_no_sidefiles;
use crate::librarian::derived::vectors::vectors_in;
use crate::librarian::lifecycle::timeline::is_in_force_status;

/// Common stopwords excluded from BM25 IDF calculation when meaningful query tokens exist.
const STOP_WORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "from", "are", "not", "but", "its", "has", "have",
    "was", "were", "into", "when", "than", "then", "them", "can", "may", "all", "any", "will",
    "must", "only", "also",
];

/// Build compound phrase variants for a multi-word purely-alphanumeric query (for example,
/// `"sqlite vec"` -> `["sqlite vec", "sqlite-vec", "sqlite_vec"]`), so hyphen/underscore
/// differences between query and corpus match as contiguous phrases without matching scattered or
/// reordered words (`"wait lock"` or `"lock held then wait"`).
pub fn phrase_variants(needle_lower: &str) -> Vec<String> {
    if needle_lower.is_empty() {
        return Vec::new();
    }
    let mut out = vec![needle_lower.to_owned()];
    let parts: Vec<&str> = needle_lower.split_whitespace().collect();
    if parts.len() >= 2
        && needle_lower == parts.join(" ")
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(char::is_alphanumeric))
    {
        let hyph = parts.join("-");
        if !out.contains(&hyph) {
            out.push(hyph);
        }
        let under = parts.join("_");
        if !out.contains(&under) {
            out.push(under);
        }
    }
    out
}

/// True when `haystack_lower` holds `needle_lower` or one of its contiguous `-`/`_` compound
/// phrase variants.
pub fn contains_phrase_or_compound(haystack_lower: &str, variants: &[String]) -> bool {
    variants.iter().any(|v| haystack_lower.contains(v.as_str()))
}

fn tokenize_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Precomputed repository KG authority & optional `sqlite-vec` lookup for a `find` pass.
pub struct FindAuthorityIndex {
    docs_by_rel_path: BTreeMap<String, DocFact>,
    docs_by_key: BTreeMap<String, DocFact>,
    incoming_citations: BTreeMap<String, usize>,
}

impl FindAuthorityIndex {
    pub fn load(root: &Path) -> Self {
        let kg = load_kg_input_readonly(root);
        let derived = evaluate_kg(&kg);
        Self::from_kg(&kg, &derived)
    }

    pub fn from_kg(kg: &KgInput, derived: &KgDerived) -> Self {
        let mut docs_by_rel_path = BTreeMap::new();
        let mut docs_by_key = BTreeMap::new();
        let mut live_keys: BTreeSet<String> = BTreeSet::new();

        for doc in &kg.docs {
            docs_by_rel_path.insert(doc.rel_path.clone(), doc.clone());
            if doc.has_key {
                if !doc.archived && (doc.live || (doc.is_judged && is_in_force_status(&doc.status)))
                {
                    live_keys.insert(doc.key.clone());
                }
                docs_by_key.insert(doc.key.clone(), doc.clone());
            }
        }

        // Count distinct live incoming citers per destination key across positive typed edges and
        // untyped prose citations (`cites`). Exclude `supersedes`, `conflicts_with`, `duplicates`
        // so superseded/conflicting entries are not boosted by their replacements.
        let mut citers_of: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (rel, src, dst) in derived.norm_edges.iter() {
            if src == dst || matches!(rel.as_str(), "supersedes" | "conflicts_with" | "duplicates")
            {
                continue;
            }
            if live_keys.contains(src) {
                citers_of
                    .entry(dst.clone())
                    .or_default()
                    .insert(src.clone());
            }
        }
        for e in &kg.edges {
            if let Some(dst) = &e.dst_key {
                if dst != &e.src_key && live_keys.contains(&e.src_key) {
                    citers_of
                        .entry(dst.clone())
                        .or_default()
                        .insert(e.src_key.clone());
                }
            }
        }

        let incoming_citations = citers_of
            .into_iter()
            .map(|(k, set)| (k, set.len()))
            .collect();

        Self {
            docs_by_rel_path,
            docs_by_key,
            incoming_citations,
        }
    }

    fn doc_for(&self, rel_path: &str, key: &str) -> Option<&DocFact> {
        self.docs_by_rel_path
            .get(rel_path)
            .or_else(|| self.docs_by_key.get(key))
    }

    pub fn incoming_count(&self, key: &str) -> usize {
        self.incoming_citations.get(key).copied().unwrap_or(0)
    }

    /// Calibrated normative standing & collection role weight for `doc` (or fallback metadata).
    pub fn standing_boost(
        &self,
        rel_path: &str,
        key: &str,
        fallback_kind: &str,
        fallback_status: &str,
        fallback_live: Option<bool>,
    ) -> f64 {
        let doc = self.doc_for(rel_path, key);
        let archived = doc.is_some_and(|d| d.archived);
        if archived {
            return -0.75;
        }
        let status = doc.map_or(fallback_status, |d| d.status.as_str());
        let is_judged = doc.map_or(
            matches!(fallback_kind, "decision" | "law" | "gotcha" | "memory"),
            |d| d.is_judged,
        );
        let in_force_judged = is_judged && is_in_force_status(status);
        let is_live = doc.map(|d| d.live).or(fallback_live).unwrap_or(!matches!(
            status,
            "done"
                | "fixed"
                | "mitigated"
                | "wontfix"
                | "dropped"
                | "superseded"
                | "promoted"
                | "retired"
        ));

        let coll = doc
            .and_then(|d| d.collection.as_deref())
            .or_else(|| {
                rel_path
                    .strip_prefix("docs/boxes/")
                    .and_then(|rest| rest.rsplit_once('/').map(|(c, _)| c))
            })
            .unwrap_or("");

        if in_force_judged {
            return if matches!(coll, "knowledge/adr" | "knowledge/laws") {
                1.45
            } else if coll.starts_with("memories/") || coll.starts_with("knowledge/") {
                1.15
            } else {
                0.85
            };
        }

        if !is_live {
            return -0.65;
        }

        let kind = doc
            .and_then(|d| d.entry_kind.as_deref())
            .unwrap_or(fallback_kind);

        // Raw telemetry / session-log boxes hold high-volume derivative mentions of ADRs and bugs.
        if coll.starts_with("codescout/") || coll.starts_with("knowledge-log/") {
            return -0.35;
        }

        if matches!(kind, "task" | "bug" | "residual" | "todo" | "probe")
            || coll.starts_with("runtime/")
            || coll == "quality/bugs"
        {
            return 0.20;
        }

        0.0
    }

    pub fn citation_boost(&self, key: &str) -> f64 {
        let cites = self.incoming_count(key);
        if cites == 0 {
            0.0
        } else {
            0.35 * (1.0 + cites as f64).ln()
        }
    }
}

/// Input hit record for [`score_and_order_lexical_hits`].
pub struct LexicalHitInput<'a> {
    pub key: &'a str,
    pub rel_path: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub matched_line: Option<&'a str>,
    pub kind: &'a str,
    pub status: &'a str,
    pub is_live: Option<bool>,
}

/// Read-only `sqlite-vec` query-centroid coherence scores `[0.0, 0.35]` for `hits` when
/// `.codescout/derived.db.vectors` exists on disk. Computes each candidate's `chunk_ix = 0`
/// `chunk_id` directly in memory (`O(hits)`, zero `derived.db` open or table scan) and opens
/// `.vectors` without creating `-shm` side files.
fn vector_coherence_boosts(
    root: &Path,
    hits: &[LexicalHitInput<'_>],
    seed_indices: &[usize],
) -> Vec<f64> {
    let mut boosts = vec![0.0_f64; hits.len()];
    if hits.len() <= 1 || seed_indices.is_empty() {
        return boosts;
    }
    let vec_path = vectors_in(root);
    if !std::fs::symlink_metadata(&vec_path).is_ok_and(|m| m.is_file()) {
        return boosts;
    }
    crate::sqlite_vec_ext::register();
    let Some(vconn) = open_sqlite_readonly_no_sidefiles(&vec_path) else {
        return boosts;
    };
    let has_table: i64 = vconn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'chunk_vec'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if has_table == 0 {
        return boosts;
    }

    let decode_f32_vec = |blob: &[u8]| -> Option<Vec<f32>> {
        if blob.is_empty() || !blob.len().is_multiple_of(4) {
            return None;
        }
        Some(
            blob.as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(f32::from_le_bytes)
                .collect(),
        )
    };

    let mut hit_vecs: Vec<Option<Vec<f32>>> = vec![None; hits.len()];
    let mut dim: Option<usize> = None;
    for (idx, h) in hits.iter().enumerate() {
        let Some(cid) = first_chunk_id_of_body(h.rel_path, h.body) else {
            continue;
        };
        let Ok(blob) = vconn.query_row(
            "SELECT embedding FROM chunk_vec WHERE chunk_id = ?1",
            [&cid],
            |r| r.get::<_, Vec<u8>>(0),
        ) else {
            continue;
        };
        if let Some(v) = decode_f32_vec(&blob) {
            if dim.is_none() || dim == Some(v.len()) {
                dim = Some(v.len());
                hit_vecs[idx] = Some(v);
            }
        }
    }
    let Some(d) = dim else {
        return boosts;
    };

    // Build normalized centroid over `seed_indices` that have embeddings.
    let mut centroid = vec![0.0_f64; d];
    let mut seed_count = 0usize;
    for &si in seed_indices {
        if let Some(v) = &hit_vecs[si] {
            for (c, &x) in centroid.iter_mut().zip(v.iter()) {
                *c += f64::from(x);
            }
            seed_count += 1;
        }
    }
    if seed_count == 0 {
        return boosts;
    }
    let norm = centroid.iter().map(|x| x * x).sum::<f64>().sqrt();
    if norm <= 1e-9 {
        return boosts;
    }
    for c in &mut centroid {
        *c /= norm;
    }

    for (idx, v_opt) in hit_vecs.iter().enumerate() {
        let Some(v) = v_opt else {
            continue;
        };
        let v_norm = v
            .iter()
            .map(|&x| f64::from(x) * f64::from(x))
            .sum::<f64>()
            .sqrt();
        if v_norm <= 1e-9 {
            continue;
        }
        let dot: f64 = v
            .iter()
            .zip(centroid.iter())
            .map(|(&x, &c)| (f64::from(x) / v_norm) * c)
            .sum();
        if dot > 0.50 {
            boosts[idx] = 0.35 * ((dot - 0.50) / 0.50).clamp(0.0, 1.0);
        }
    }
    boosts
}

/// Return permutation indices `0..hits.len()` sorted from best to worst by hybrid lexical +
/// `sqlite-vec` + normative standing + 1-hop KG citation authority, preserving `original_order`
/// on exact ties.
pub fn rank_lexical_hits(
    root: &Path,
    authority: &FindAuthorityIndex,
    query: &str,
    hits: &[LexicalHitInput<'_>],
) -> Vec<usize> {
    let n = hits.len();
    if n <= 1 {
        return (0..n).collect();
    }

    let q_trimmed = query.trim().to_lowercase();
    let variants = phrase_variants(&q_trimmed);
    let raw_q_tokens = tokenize_words(&q_trimmed);
    let non_stop: Vec<String> = raw_q_tokens
        .iter()
        .filter(|t| !STOP_WORDS.contains(&t.as_str()))
        .cloned()
        .collect();
    let q_tokens: Vec<String> = if non_stop.is_empty() {
        raw_q_tokens.clone()
    } else {
        non_stop
    };
    let mut q_unique = q_tokens.clone();
    q_unique.sort();
    q_unique.dedup();

    let mut lexical_scores = vec![0.0_f64; n];

    if !q_unique.is_empty() {
        let mut doc_tfs: Vec<BTreeMap<String, usize>> = Vec::with_capacity(n);
        let mut doc_lens: Vec<usize> = Vec::with_capacity(n);
        let mut df: BTreeMap<String, usize> = BTreeMap::new();

        for hit in hits {
            let title_toks = tokenize_words(hit.title);
            let body_toks = tokenize_words(hit.body);
            let dl = (title_toks.len() * 2 + body_toks.len()).max(1);
            doc_lens.push(dl);

            let mut tf: BTreeMap<String, usize> = BTreeMap::new();
            for t in &title_toks {
                *tf.entry(t.clone()).or_default() += 2;
            }
            for t in &body_toks {
                *tf.entry(t.clone()).or_default() += 1;
            }
            for qt in &q_unique {
                if tf.contains_key(qt) {
                    *df.entry(qt.clone()).or_default() += 1;
                }
            }
            doc_tfs.push(tf);
        }

        let corpus_n = (authority.docs_by_rel_path.len().max(n) + 2).max(12) as f64;
        let avgdl = (doc_lens.iter().sum::<usize>() as f64 / n as f64).max(1.0);
        let (k1, b) = (1.2_f64, 0.75_f64);

        for (idx, hit) in hits.iter().enumerate() {
            let title_lower = hit.title.to_lowercase();
            let title_toks = tokenize_words(hit.title);
            let title_tok_set: BTreeSet<&str> = title_toks.iter().map(String::as_str).collect();

            let matched_in_title = q_unique
                .iter()
                .filter(|qt| {
                    title_tok_set.contains(qt.as_str()) || title_lower.contains(qt.as_str())
                })
                .count();
            let concentration =
                (raw_q_tokens.len() as f64 / title_toks.len().max(1) as f64).clamp(0.0, 1.0);

            let structural = if !variants.is_empty()
                && variants.iter().any(|v| title_lower.trim() == v.as_str())
            {
                4.50
            } else if !variants.is_empty() && contains_phrase_or_compound(&title_lower, &variants) {
                3.20 + 0.60 * concentration
            } else if matched_in_title == q_unique.len() {
                2.40 + 0.40 * concentration
            } else {
                // Check matched line / body headings for contiguous phrase or all-tokens-on-one-line.
                let line_lower = hit.matched_line.unwrap_or("").to_lowercase();
                let is_heading = line_lower.trim_start().starts_with('#');
                let phrase_on_line =
                    !variants.is_empty() && contains_phrase_or_compound(&line_lower, &variants);
                let all_on_line = !line_lower.is_empty()
                    && q_unique.iter().all(|qt| line_lower.contains(qt.as_str()));

                let line_bonus: f64 = if phrase_on_line && is_heading {
                    1.90
                } else if phrase_on_line || (all_on_line && is_heading) {
                    1.60
                } else if all_on_line {
                    1.40
                } else {
                    0.0
                };
                let partial_title = if matched_in_title > 0 {
                    0.40 * (matched_in_title as f64 / q_unique.len() as f64)
                } else {
                    0.0
                };
                line_bonus.max(partial_title)
            };

            let tf = &doc_tfs[idx];
            let dl = doc_lens[idx] as f64;
            let mut raw_bm25 = 0.0_f64;
            for qt in &q_unique {
                if let Some(&freq) = tf.get(qt) {
                    let doc_freq = df.get(qt).copied().unwrap_or(0) as f64;
                    let idf = ((corpus_n - doc_freq + 0.5) / (doc_freq + 0.5) + 1.0).ln();
                    let f = freq as f64;
                    let tf_norm = (f * (k1 + 1.0)) / (f + k1 * (1.0 - b + b * (dl / avgdl)));
                    raw_bm25 += idf * tf_norm;
                }
            }
            let bm25_bounded = 1.10 * (1.0 - (-raw_bm25 / 4.0).exp()).clamp(0.0, 1.0);
            lexical_scores[idx] = structural + bm25_bounded;
        }
    }

    // Top-5 lexical hits act as pseudo-relevance seeds when `.codescout/derived.db.vectors` exists.
    let mut seed_order: Vec<usize> = (0..n).collect();
    seed_order.sort_by(|&a, &b| {
        lexical_scores[b]
            .total_cmp(&lexical_scores[a])
            .then_with(|| a.cmp(&b))
    });
    let seeds: Vec<usize> = seed_order.into_iter().take(5).collect();
    let vec_boosts = vector_coherence_boosts(root, hits, &seeds);

    let mut total_scores: Vec<f64> = Vec::with_capacity(n);
    for (idx, hit) in hits.iter().enumerate() {
        // Filter-only queries (`find --kind decision --tag T` with empty text) keep their box/date
        // order unless text was actually searched, OR rank by authority when text was searched.
        let score = if q_trimmed.is_empty() {
            0.0
        } else {
            let standing =
                authority.standing_boost(hit.rel_path, hit.key, hit.kind, hit.status, hit.is_live);
            let kg_key = authority
                .doc_for(hit.rel_path, hit.key)
                .map_or(hit.key, |d| d.key.as_str());
            let citation = authority.citation_boost(kg_key);
            lexical_scores[idx] + vec_boosts[idx] + standing + citation
        };
        // Quantize to 1e-9 so floating-point Associativity noise never perturbs deterministic ties.
        let quantized = (score * 1_000_000_000.0).round() / 1_000_000_000.0;
        total_scores.push(quantized);
    }

    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        total_scores[b]
            .total_cmp(&total_scores[a])
            .then_with(|| a.cmp(&b))
    });
    order
}

/// Rerank semantic `find --meaning` JSON hits by combining semantic rank position with `in_force`
/// normative standing + 1-hop KG citation authority.
///
/// Plain non-judged entries with zero KG citations keep their exact semantic index order (`0, 1, 2, ...`).
pub fn rerank_meaning_hits(root: &Path, hits: &mut [Value]) {
    if hits.len() <= 1 {
        return;
    }
    let authority = FindAuthorityIndex::load(root);
    rerank_meaning_hits_with(&authority, hits);
}

pub fn rerank_meaning_hits_with(authority: &FindAuthorityIndex, hits: &mut [Value]) {
    let n = hits.len();
    if n <= 1 {
        return;
    }
    let mut scored: Vec<(f64, usize, Value)> = hits
        .iter()
        .cloned()
        .enumerate()
        .map(|(rank, hit)| {
            let key = hit["key"].as_str().unwrap_or_default();
            let path = hit["path"].as_str().unwrap_or_default();
            let status = hit["status"].as_str().unwrap_or_default();
            let doc = authority.doc_for(path, key);
            // Only `in_force` judged normative entries receive a semantic authority boost so
            // closed vs open plain entries keep `doc(find)`'s exact semantic rank order.
            let normative_boost = match doc {
                Some(d) if !d.archived && d.is_judged && is_in_force_status(&d.status) => {
                    match d.collection.as_deref().unwrap_or("") {
                        "knowledge/adr" | "knowledge/laws" => 0.35,
                        c if c.starts_with("memories/") || c.starts_with("knowledge/") => 0.25,
                        _ => 0.18,
                    }
                }
                _ if path.starts_with("docs/boxes/knowledge/adr/")
                    && is_in_force_status(status) =>
                {
                    0.35
                }
                _ => 0.0,
            };
            let kg_key = doc.map_or(key, |d| d.key.as_str());
            let citation_boost = 0.12 * (1.0 + authority.incoming_count(kg_key) as f64).ln();
            let semantic_base = 1.0 - (rank as f64) * 0.08;
            let total = ((semantic_base + normative_boost + citation_boost) * 1_000_000_000.0)
                .round()
                / 1_000_000_000.0;
            (total, rank, hit)
        })
        .collect();

    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (slot, (_, _, val)) in hits.iter_mut().zip(scored) {
        *slot = val;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::boxes::read::find_all;
    use crate::librarian::derived::testkit::opted_in as opted_in_repo;

    #[test]
    fn offline_fixture_replay_surfaces_adrs_and_laws_above_noisy_logs_without_regressing_bugs_or_tasks(
    ) {
        let adr_readme = "---\ntitle: ADR\nlifetime: ledger\ntype: decision\n---\nADR.\n";
        let laws_readme = "---\ntitle: Laws\nlifetime: ledger\ntype: law\n---\nLaws.\n";
        let mem_readme = "---\ntitle: Core\nlifetime: ledger\ntype: memory\n---\nMemories.\n";
        let bugs_readme = "---\ntitle: Bugs\nlifetime: ledger\ntype: bug\n---\nBugs.\n";
        let tasks_readme = "---\ntitle: Tasks\nlifetime: ledger\ntype: task\n---\nTasks.\n";
        let recon_readme = "---\ntitle: Recon\nlifetime: ledger\nentry_kinds: [recon]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nRecon.\n";
        let log_readme = "---\ntitle: Log\nlifetime: ledger\nentry_kinds: [log]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nLog.\n";

        let (_tmp, root) = opted_in_repo(&[
            ("docs/boxes/codescout/recon/readme.md", recon_readme),
            ("docs/boxes/knowledge-log/session-a/readme.md", log_readme),
            ("docs/boxes/knowledge/adr/readme.md", adr_readme),
            ("docs/boxes/knowledge/laws/readme.md", laws_readme),
            ("docs/boxes/memories/core/readme.md", mem_readme),
            ("docs/boxes/quality/bugs/readme.md", bugs_readme),
            ("docs/boxes/runtime/tasks/readme.md", tasks_readme),
            // Alphabetically earlier noisy `codescout/recon` and `knowledge-log` entries mentioning ADR topics!
            (
                "docs/boxes/codescout/recon/2026-12-20-recon-read-contract.md",
                "---\nentry_kind: recon\ntitle: Recon notes while reading versioned read contract\n\
                 status: open\nstatus_since: 2026-12-20\ncreated: 2026-12-20\n---\n\
                 Checked versioned read contract and sqlite-vec notes and negative result logs.\n",
            ),
            (
                "docs/boxes/knowledge-log/session-a/2026-12-19-log-sqlite-vec.md",
                "---\nentry_kind: log\ntitle: Session log on sqlite-vec and core set of entry types\n\
                 status: open\nstatus_since: 2026-12-19\ncreated: 2026-12-19\n---\n\
                 Touched box boundary and read door bypasses during session.\n",
            ),
            // Canonical ADRs & Laws (alphabetically AFTER `codescout/*`!)
            (
                "docs/boxes/knowledge/adr/2026-12-07-versioned-read-contract.md",
                "---\nentry_kind: decision\ntitle: Codescout publishes a versioned read contract for box JSON\n\
                 status: accepted\nstatus_since: 2026-12-07\ncreated: 2026-12-07\n---\n\
                 Every versioned JSON read carries schema_version.\n",
            ),
            (
                "docs/boxes/knowledge/adr/2026-11-18-sqlite-vec-backend.md",
                "---\nentry_kind: decision\ntitle: Use sqlite-vec as the local derived vector store\n\
                 status: accepted\nstatus_since: 2026-11-18\ncreated: 2026-11-18\n---\n\
                 Local vector index uses sqlite-vec sidecars.\n",
            ),
            (
                "docs/boxes/knowledge/adr/2026-11-23-negative-result-scope.md",
                "---\nentry_kind: decision\ntitle: A negative result names the scope it examined\n\
                 status: accepted\nstatus_since: 2026-11-23\ncreated: 2026-11-23\n---\n\
                 Every zero-hit read names the scope and filters it searched.\n",
            ),
            (
                "docs/boxes/knowledge/adr/2026-11-25-core-entry-types.md",
                "---\nentry_kind: decision\ntitle: Ship a core set of entry types in the binary\n\
                 status: accepted\nstatus_since: 2026-11-25\ncreated: 2026-11-25\n---\n\
                 Collections declare bug, decision, law, memory or task.\n",
            ),
            (
                "docs/boxes/knowledge/laws/read-door-law.md",
                "---\nentry_kind: law\ntitle: Production librarian reads go through ReadDoor\n\
                 status: in-force\nstatus_since: 2026-11-14\ncreated: 2026-11-14\n---\n\
                 Never bypass ReadDoor in production librarian code; respect the box boundary.\n",
            ),
            // Downstream task citing the ADR (giving 1-hop KG citation authority!) + specific task/bug/memory targets
            (
                "docs/boxes/runtime/tasks/2026-12-18-anchor-heading-eof.md",
                "---\nentry_kind: task\ntitle: Add end-of-body anchor to anchor_heading\n\
                 status: open\nstatus_since: 2026-12-18\ncreated: 2026-12-18\n---\n\
                 ## Relations\n\n**Implements:** [[2026-12-07-versioned-read-contract]]\n",
            ),
            (
                "docs/boxes/quality/bugs/2026-12-15-wal-busy-lock-timeout.md",
                "---\nentry_kind: bug\ntitle: Catalog open fails on transient WAL lock timeout\n\
                 status: open\nstatus_since: 2026-12-15\ncreated: 2026-12-15\nseverity: high\n---\n\
                 ## Relations\n\n**Rests on:** [[2026-11-18-sqlite-vec-backend]]\n",
            ),
            (
                "docs/boxes/memories/core/development-commands.md",
                "---\nentry_kind: memory\ntitle: Development gate and slot build commands\n\
                 status: in-force\nstatus_since: 2026-12-01\ncreated: 2026-12-01\n---\n\
                 Run scripts/with-slot.sh before cargo clippy and nextest.\n",
            ),
        ]);

        let top_hit = |q: &str| -> (String, String) {
            let out = find_all(&root, &[q.to_owned()], true).unwrap();
            assert_eq!(out.code, 0);
            let v: Value = serde_json::from_str(&out.stdout).unwrap();
            let h = &v["hits"][0];
            (
                h["box"].as_str().unwrap().to_owned(),
                h["key"].as_str().unwrap().to_owned(),
            )
        };

        // 5 architectural / normative queries (including space-separated `"sqlite vec"` matching `"sqlite-vec"`!):
        assert_eq!(
            top_hit("versioned read contract"),
            ("adr".into(), "2026-12-07-versioned-read-contract".into())
        );
        assert_eq!(
            top_hit("sqlite vec"),
            ("adr".into(), "2026-11-18-sqlite-vec-backend".into())
        );
        assert_eq!(
            top_hit("negative result"),
            ("adr".into(), "2026-11-23-negative-result-scope".into())
        );
        assert_eq!(
            top_hit("core set of entry types"),
            ("adr".into(), "2026-11-25-core-entry-types".into())
        );
        assert_eq!(top_hit("ReadDoor"), ("laws".into(), "read-door-law".into()));

        // 3 non-ADR task / bug / memory queries (zero regression!):
        assert_eq!(
            top_hit("end-of-body anchor"),
            ("tasks".into(), "2026-12-18-anchor-heading-eof".into())
        );
        assert_eq!(
            top_hit("transient WAL lock timeout"),
            ("bugs".into(), "2026-12-15-wal-busy-lock-timeout".into())
        );
        assert_eq!(
            top_hit("slot build commands"),
            ("core".into(), "development-commands".into())
        );
    }

    #[test]
    fn real_corpus_offline_replay_surfaces_adrs_and_laws_in_top_3_without_regressing_work_or_memories(
    ) {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
        if !repo_root.join("docs/boxes/knowledge/adr").is_dir() {
            return;
        }

        let run_query = |q: &str, include_all: bool| -> Vec<(String, String)> {
            let mut args = vec![q.to_owned()];
            if include_all {
                args.push("--all".to_owned());
            }
            let out = find_all(repo_root, &args, true).unwrap();
            assert_eq!(out.code, 0, "query {q:?} failed");
            let v: Value = serde_json::from_str(&out.stdout).unwrap();
            v["hits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|h| {
                    (
                        h["box"].as_str().unwrap_or_default().to_owned(),
                        h["key"].as_str().unwrap_or_default().to_owned(),
                    )
                })
                .collect()
        };

        // 6 Architectural ADR / Law queries against the real 50-collection corpus:
        let mut rank1_count = 0usize;
        for q in [
            "versioned read contract",
            "sqlite vec",
            "core set of entry types",
            "negative result",
            "derived index alone",
            "cross-repo commit references",
        ] {
            let hits = run_query(q, false);
            assert!(!hits.is_empty(), "expected real-corpus hits for {q:?}");
            let top3 = &hits[..hits.len().min(3)];
            let is_adr_or_law = |(b, _): &(String, String)| {
                matches!(
                    b.as_str(),
                    "knowledge/adr" | "knowledge/laws" | "adr" | "laws"
                )
            };
            if is_adr_or_law(&top3[0]) {
                rank1_count += 1;
            }
            assert!(
                top3.iter().any(is_adr_or_law),
                "query {q:?} failed to surface knowledge/adr or knowledge/laws in Top-3; got: {top3:?}"
            );
        }
        assert!(
            rank1_count >= 5,
            "expected >= 5/6 Rank-1 ADR/Law hits, got {rank1_count}"
        );

        // 4 Non-ADR queries against the real corpus (using `--all` so closing an open backlog issue
        // on `experiments` never introduces test fragility!):
        for (q, expected_key_substr) in [
            (
                "anchor_heading can only insert before a heading",
                "bl-78-anchor-heading",
            ),
            (
                "measure where trackers apply spends",
                "bl-80-measure-where-trackers-apply",
            ),
            ("nested door row has no parent marker", "nested-door-row"),
            ("./scripts/rb.sh", "development-commands"),
        ] {
            let hits = run_query(q, true);
            assert!(!hits.is_empty(), "expected real-corpus hits for {q:?}");
            let top3 = &hits[..hits.len().min(3)];
            assert!(
                top3.iter().any(|(_, k)| k.contains(expected_key_substr)),
                "non-ADR query {q:?} regressed; expected {expected_key_substr:?} in Top-3, got: {top3:?}"
            );
        }
    }

    #[test]
    fn rerank_meaning_hits_boosts_cited_in_force_adr_above_log_while_preserving_plain_entry_order()
    {
        let kg = KgInput {
            docs: vec![
                DocFact {
                    key: "2026-11-03-done".into(),
                    has_key: true,
                    rel_path: "docs/boxes/k/k/2026-11-03-done.md".into(),
                    title: "Done one".into(),
                    collection: Some("k/k".into()),
                    collection_leaf: Some("k".into()),
                    doc_kind: "entry".into(),
                    entry_kind: Some("f".into()),
                    type_name: None,
                    status: "fixed".into(),
                    status_class: None,
                    archived: false,
                    live: false,
                    is_judged: false,
                },
                DocFact {
                    key: "2026-11-05-new".into(),
                    has_key: true,
                    rel_path: "docs/boxes/k/k/2026-11-05-new.md".into(),
                    title: "New one".into(),
                    collection: Some("k/k".into()),
                    collection_leaf: Some("k".into()),
                    doc_kind: "entry".into(),
                    entry_kind: Some("f".into()),
                    type_name: None,
                    status: "open".into(),
                    status_class: None,
                    archived: false,
                    live: true,
                    is_judged: false,
                },
                DocFact {
                    key: "2026-12-01-canon-adr".into(),
                    has_key: true,
                    rel_path: "docs/boxes/knowledge/adr/2026-12-01-canon-adr.md".into(),
                    title: "Canonical ADR".into(),
                    collection: Some("knowledge/adr".into()),
                    collection_leaf: Some("adr".into()),
                    doc_kind: "entry".into(),
                    entry_kind: Some("decision".into()),
                    type_name: Some("decision".into()),
                    status: "accepted".into(),
                    status_class: None,
                    archived: false,
                    live: true,
                    is_judged: true,
                },
            ],
            edges: Vec::new(),
            anchors: Vec::new(),
            shapes: Vec::new(),
        };
        let derived = evaluate_kg(&kg);
        let auth = FindAuthorityIndex::from_kg(&kg, &derived);

        // 1. Plain non-judged entries keep their exact semantic rank (`fixed` before `open`).
        let mut plain = vec![
            serde_json::json!({"key": "2026-11-03-done", "status": "fixed", "path": "docs/boxes/k/k/2026-11-03-done.md"}),
            serde_json::json!({"key": "2026-11-05-new", "status": "open", "path": "docs/boxes/k/k/2026-11-05-new.md"}),
        ];
        rerank_meaning_hits_with(&auth, &mut plain);
        assert_eq!(plain[0]["key"], "2026-11-03-done");
        assert_eq!(plain[1]["key"], "2026-11-05-new");

        // 2. An `in_force` ADR at semantic rank 2 outranks a derivative note at rank 0.
        let mut mixed = vec![
            serde_json::json!({"key": "2026-11-05-new", "status": "open", "path": "docs/boxes/k/k/2026-11-05-new.md"}),
            serde_json::json!({"key": "2026-11-03-done", "status": "fixed", "path": "docs/boxes/k/k/2026-11-03-done.md"}),
            serde_json::json!({"key": "2026-12-01-canon-adr", "status": "accepted", "path": "docs/boxes/knowledge/adr/2026-12-01-canon-adr.md"}),
        ];
        rerank_meaning_hits_with(&auth, &mut mixed);
        assert_eq!(mixed[0]["key"], "2026-12-01-canon-adr");
    }

    #[test]
    fn vector_coherence_boosts_uses_first_chunk_id_without_derived_db_or_shm_sidefile() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let vec_path = vectors_in(root);

        let seed_rel = "docs/boxes/k/k/2026-12-01-seed.md";
        let seed_body = "Seed architecture document body.\n";
        let near_rel = "docs/boxes/k/k/2026-12-01-near.md";
        let near_body = " semantically aligned body mentioning token.\n";
        let far_rel = "docs/boxes/k/k/2026-12-02-far.md";
        let far_body = " orthogonal body mentioning token.\n";

        // Populate `.codescout/derived.db.vectors` WITHOUT creating `.codescout/derived.db`!
        {
            let conn = rusqlite::Connection::open(&vec_path).unwrap();
            conn.execute_batch(
                "PRAGMA journal_mode = WAL;
                 CREATE TABLE chunk_vec (chunk_id TEXT PRIMARY KEY, embedding BLOB NOT NULL);",
            )
            .unwrap();
            let encode =
                |vals: &[f32]| -> Vec<u8> { vals.iter().flat_map(|f| f.to_le_bytes()).collect() };
            conn.execute(
                "INSERT INTO chunk_vec (chunk_id, embedding) VALUES (?1, ?2)",
                rusqlite::params![
                    first_chunk_id_of_body(seed_rel, seed_body).unwrap(),
                    encode(&[1.0, 0.0, 0.0, 0.0])
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO chunk_vec (chunk_id, embedding) VALUES (?1, ?2)",
                rusqlite::params![
                    first_chunk_id_of_body(near_rel, near_body).unwrap(),
                    encode(&[0.98, 0.10, 0.0, 0.0])
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO chunk_vec (chunk_id, embedding) VALUES (?1, ?2)",
                rusqlite::params![
                    first_chunk_id_of_body(far_rel, far_body).unwrap(),
                    encode(&[0.0, 0.0, 1.0, 0.0])
                ],
            )
            .unwrap();
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .unwrap();
        }
        // Remove `-wal` / `-shm` left by the writer so we can verify read-only open creates neither!
        let _ = std::fs::remove_file(root.join(".codescout/derived.db.vectors-wal"));
        let _ = std::fs::remove_file(root.join(".codescout/derived.db.vectors-shm"));
        assert!(!root.join(".codescout/derived.db").exists());

        let hits = [
            LexicalHitInput {
                key: "2026-12-01-seed",
                rel_path: seed_rel,
                title: "Token",
                body: seed_body,
                matched_line: None,
                kind: "f",
                status: "open",
                is_live: Some(true),
            },
            LexicalHitInput {
                key: "2026-12-02-far",
                rel_path: far_rel,
                title: "Other",
                body: far_body,
                matched_line: Some("orthogonal body mentioning token."),
                kind: "f",
                status: "open",
                is_live: Some(true),
            },
            LexicalHitInput {
                key: "2026-12-01-near",
                rel_path: near_rel,
                title: "Other",
                body: near_body,
                matched_line: Some("semantically aligned body mentioning token."),
                kind: "f",
                status: "open",
                is_live: Some(true),
            },
        ];

        let boosts = vector_coherence_boosts(root, &hits, &[0]);
        assert!(
            boosts[2] > 0.25,
            "near vector must receive coherence boost: {boosts:?}"
        );
        assert_eq!(
            boosts[1], 0.0,
            "orthogonal vector must receive 0 boost: {boosts:?}"
        );
        assert!(!root.join(".codescout/derived.db").exists());
        assert!(
            !root.join(".codescout/derived.db.vectors-shm").exists(),
            "read-only vector lookup must not create .vectors-shm"
        );
    }
}
