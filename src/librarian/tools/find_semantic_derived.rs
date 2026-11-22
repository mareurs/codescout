//! The page of a semantic `doc(find)` over the checkout's derived index (E5a-R6).
//!
//! At scope `project` and `repo`, a `find` with `semantic` whose context reads the checkout's
//! derived index ([`super::derived_checkout`]) and has a derived vector store and an embedding
//! service is answered here: the KNN of the checkout's own store, hydrated from its index, filtered
//! by the derived structured page's evaluation, and named as the derived structured page names its
//! items. Scopes `umbrella` and `all`, and every context without all three, stay on the old
//! catalog's semantic path. A checkout whose store holds vectors for some of its chunks or none
//! answers with what it has; `find` puts the store's coverage beside the page.

use std::collections::{HashMap, HashSet};

use anyhow::Result;

use super::doc_ref::old_ids;
use super::find::PageItem;
use super::find_derived::{key_holders, match_checkout, page_item, subdirectory_prefix};
use super::get_derived::read_fresh;
use super::scope::Scope;
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::find::{ChunkHit, K_CAP};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query::{self, DocumentRow};
use crate::librarian::derived::reader::Fresh;
use crate::librarian::derived::vectors;
use crate::librarian::filter::{self, FilterNode};

/// One page of a semantic `find` over the derived index, with what the KNN behind it did and how
/// much of the checkout its store covers.
pub(super) struct DerivedSemanticPage {
    /// The page, closest first: each item a matched document with its distance and the chunk that
    /// matched, at most `max_per_doc` items per document.
    pub items: Vec<PageItem>,
    /// How many times the KNN was widened to fill the page (`semantic_starved`).
    pub widenings: u32,
    /// The page is short: the store, or the KNN's budget, ran out (`semantic_exhausted`).
    pub exhausted: bool,
    /// The KNN reached its budget with a short page; farther candidates may exist. Kept beside
    /// `exhausted` as the old path's `SemanticPage` keeps it; `context` reads it, and `find` passes
    /// it to `exhausted_hint` as it does the old page's (bug
    /// 2026-11-22-doc-find-with-semantic-tells-the-caller-that-a-short-page-is).
    pub candidates_capped: bool,
    /// Chunks of matched documents dropped by `max_per_doc` (`cap_suppressed`).
    pub cap_suppressed: usize,
    /// Candidates whose chunk id has no `chunk` row (a stale vector): never shown (`unresolved`).
    pub unresolved: usize,
    /// The chunks with text to embed that have a marker of this store under the service's model.
    pub embedded: usize,
    /// The chunks of the checkout with text to embed: what a derived `reindex` embeds.
    pub chunks: usize,
    /// The store's KNN returned no candidate at all: the store holds no vector, whatever the
    /// markers say.
    pub store_empty: bool,
}

/// What the first read of the index gives the loop: the documents, the coverage counts.
struct FirstRead {
    documents: Vec<DocumentRow>,
    embedded: usize,
    chunks: usize,
}

/// The documents the filter matched, by path, with what naming their items needs.
struct Matched {
    by_path: HashMap<String, (DocumentRow, String)>,
    holders: HashMap<String, usize>,
    embedded: usize,
    chunks: usize,
}

/// A semantic page of `project`'s checkout in `scope` ([`Scope::Project`] or [`Scope::Repo`],
/// E5a-R6): the KNN of the checkout's [`DerivedVectorStore`] for `query`, hydrated from its derived
/// index and filtered as the structured derived page filters ([`match_checkout`] over `filter`,
/// `find`'s `base`, refused as [`filter::check_allowed`] refuses it with `key` accepted).
///
/// The loop is [`semantic_find`]'s: `k` starts at `max((limit + offset) · 5 · max_per_doc, 200)`,
/// clamped by the store's `max_knn_k`, and doubles per widening up to [`K_CAP`] (or the store's
/// clamp) until the page holds `limit + offset` hits, the store returns fewer than `k`, `k` is at
/// the clamp, or the filter matches no document of the scope (then the first pass ends it, with the
/// page exhausted). A store that returns no candidate at all ends it at once, with `store_empty`.
/// KNN order is the ranking. A candidate whose chunk id has no `chunk` row is counted in
/// `unresolved` and never shown; a chunk of a document the filter or the scope leaves out is
/// skipped; of the rest each document keeps its `max_per_doc` closest chunks and the others are
/// counted in `cap_suppressed`. The filter is applied before the cap, so `cap_suppressed` counts
/// chunks of matching documents only.
///
/// The coverage is counted over the whole checkout, which one `reindex` embeds: `chunks` the chunks
/// with text to embed, `embedded` those of them with a marker of this store under the embedding
/// service's model key (a service without a vector cache keys its markers by the empty key, as the
/// derived `reindex` does). The coverage read opens the sidecar only when it exists; with the
/// sqlite-vec store the KNN has opened, and so created, it before.
///
/// The store is the factory's for the checkout's canonical root, the root the derived `reindex`
/// writes it under. Every index read, sidecar read and store call runs with no catalog lock held:
/// the index and the sidecar on a blocking thread ([`read_fresh`]), the old ids after the first
/// read, under a lock that ends with [`old_ids`].
///
/// [`DerivedVectorStore`]: crate::librarian::derived_vectors::DerivedVectorStore
/// [`semantic_find`]: crate::librarian::catalog::find::semantic_find
#[allow(clippy::too_many_arguments)]
pub(super) async fn semantic_page(
    ctx: &ToolContext,
    project: &CurrentProject,
    scope: Scope,
    query: &[f32],
    filter: Option<&FilterNode>,
    max_per_doc: usize,
    limit: usize,
    offset: usize,
) -> Result<DerivedSemanticPage> {
    if let Some(f) = filter {
        filter::check_allowed(f, &["key"])?;
    }
    let under = match scope {
        Scope::Project => subdirectory_prefix(project)?,
        Scope::Repo => None,
        Scope::Umbrella | Scope::All => {
            anyhow::bail!(
                "internal: the derived semantic page reads one checkout, at scope project or repo"
            )
        }
    };
    let factory = ctx
        .derived_vectors
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("internal: no derived vector store is configured"))?;
    let model_key = ctx
        .embedding
        .as_ref()
        .and_then(|svc| svc.model_key())
        .map_or(String::new(), |k| k.as_str().to_owned());
    let root = std::fs::canonicalize(&project.git_root)
        .map_err(|_| anyhow::anyhow!("the checkout root cannot be resolved"))?;
    let store = factory.for_checkout(&root)?;
    let store_id = store.store_id();

    let target = limit + offset;
    let mut k = (target * 5 * max_per_doc.max(1)).max(200);
    let k_cap = K_CAP.min(store.max_knn_k());
    k = k.min(store.max_knn_k());
    let mut widenings = 0u32;
    let mut matched: Option<Matched> = None;

    loop {
        let candidates = store
            .knn(query, k)
            .await
            .map_err(|e| dimension_refusal(e, scope, &store_id))?;
        let ids: Vec<String> = candidates.iter().map(|(id, _)| id.clone()).collect();
        let first = matched.is_none();
        let (store_id, model_key) = (store_id.clone(), model_key.clone());
        let (read, chunks) = read_fresh(project, move |fresh| {
            let chunks = query::chunks_by_ids(&fresh.conn, &ids)?;
            let read = if first {
                Some(first_read(&fresh, &store_id, &model_key)?)
            } else {
                None
            };
            Ok((read, chunks))
        })
        .await?;
        if let Some(read) = read {
            let ids = old_ids(ctx, project)?;
            let holders = key_holders(&read.documents);
            let found = match_checkout(
                read.documents,
                &project.git_root,
                &ids,
                |rel_path| {
                    under
                        .as_deref()
                        .is_none_or(|prefix| rel_path.starts_with(prefix))
                },
                filter,
                None,
            )?;
            matched = Some(Matched {
                by_path: found
                    .matched
                    .into_iter()
                    .map(|(document, id)| (document.rel_path.clone(), (document, id)))
                    .collect(),
                holders,
                embedded: read.embedded,
                chunks: read.chunks,
            });
        }
        let Some(m) = matched.as_ref() else {
            anyhow::bail!("internal: the first read of the derived index gave no documents");
        };
        let page =
            |items, exhausted, candidates_capped, cap_suppressed, unresolved| DerivedSemanticPage {
                items,
                widenings,
                exhausted,
                candidates_capped,
                cap_suppressed,
                unresolved,
                embedded: m.embedded,
                chunks: m.chunks,
                store_empty: false,
            };
        // An empty store says nothing about the corpus, as the old path's empty KNN does not: the
        // coverage beside the page says why it is empty.
        if candidates.is_empty() {
            return Ok(DerivedSemanticPage {
                store_empty: true,
                ..page(Vec::new(), false, false, 0, 0)
            });
        }

        let mut by_id: HashMap<String, (String, ChunkHit)> = chunks
            .into_iter()
            .map(|(rel_path, hit)| (hit.chunk_id.clone(), (rel_path, hit)))
            .collect();
        let mut per_doc: HashMap<String, usize> = HashMap::new();
        let mut hits: Vec<(String, ChunkHit, f32)> = Vec::new();
        let mut cap_suppressed = 0usize;
        let mut unresolved = 0usize;
        for (chunk_id, distance) in &candidates {
            let Some((rel_path, hit)) = by_id.remove(chunk_id) else {
                unresolved += 1;
                continue;
            };
            if !m.by_path.contains_key(&rel_path) {
                continue;
            }
            let n = per_doc.entry(rel_path.clone()).or_insert(0);
            if *n >= max_per_doc {
                cap_suppressed += 1;
                continue;
            }
            *n += 1;
            hits.push((rel_path, hit, *distance));
        }

        let enough = hits.len() >= target;
        let store_exhausted = candidates.len() < k;
        let capped = k >= k_cap;
        // The filter was evaluated over every document of the index in the first read: when it
        // matched none, no wider KNN can fill the page.
        let none_match = m.by_path.is_empty();
        if enough || store_exhausted || capped || none_match {
            let items = hits
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|(rel_path, hit, distance)| {
                    let (document, id) = m.by_path[&rel_path].clone();
                    // The session's own checkout: never foreign (E4c2-R3 (c)).
                    let mut item =
                        page_item(&project.git_root, document, id, None, &m.holders, false);
                    item.distance = Some(distance);
                    item.chunk = Some(hit);
                    item
                })
                .collect();
            return Ok(page(
                items,
                !enough,
                !enough && capped && !store_exhausted && !none_match,
                cap_suppressed,
                unresolved,
            ));
        }
        k = (k * 2).min(k_cap);
        widenings += 1;
    }
}

/// The documents of the index and the coverage of the store `store_id` under `model_key`.
fn first_read(fresh: &Fresh, store_id: &str, model_key: &str) -> Result<FirstRead> {
    let documents = query::documents(&fresh.conn)?;
    let live = query::embeddable_chunk_ids(&fresh.conn)?;
    // `first_read` itself never creates the sidecar: one that does not exist holds no marker. It
    // may exist by now all the same: with the sqlite-vec store the KNN before this read opened it
    // through `open_in`, which creates the file, sets WAL and takes an IMMEDIATE transaction. A
    // link at its path exists, and `open_in` refuses it.
    let markers = if vectors::vectors_in(&fresh.root).symlink_metadata().is_ok() {
        let conn = vectors::open_in(&fresh.root)?;
        vectors::markers(&conn, store_id, model_key)?
    } else {
        HashMap::new()
    };
    let marked: HashSet<&str> = markers.keys().map(String::as_str).collect();
    let embedded = live
        .iter()
        .filter(|id| marked.contains(id.as_str()))
        .count();
    Ok(FirstRead {
        documents,
        embedded,
        chunks: live.len(),
    })
}

/// sqlite-vec's own wording when a query vector's width differs from its table's. It comes from
/// the C library, so `a_store_of_another_dimension_is_a_recoverable_refusal_naming_reindex`
/// produces the real error and fails if a library upgrade rewords it.
const SQLITE_VEC_DIM_MISMATCH: &str = "Dimension mismatch for query vector";

/// `e`, a refusal of the store `store_id` to answer a query of another dimension than its vectors
/// (the embedding model changed since the checkout was embedded), as a recoverable refusal that
/// names the scope and the remedy, so it does not abort the caller's sibling calls. Any other
/// error passes unchanged.
///
/// The remedy differs by backend. sqlite-vec: a derived `reindex` re-embeds every chunk under the
/// current model, and its first write at the new dimension replaces the table. With a vector cache
/// the markers are keyed by the model, so a plain `reindex` finds none under the new key; without
/// one they are keyed by the empty key, which a model change leaves equal, so only `reembed=true`
/// re-embeds. Qdrant (its "Vector dimension error: expected dim" wording): the store creates its
/// collection once and never changes its dimension, so the collection is deleted first.
fn dimension_refusal(e: anyhow::Error, scope: Scope, store_id: &str) -> anyhow::Error {
    let text = format!("{e:#}");
    let scope = match scope {
        Scope::Project => "project",
        Scope::Repo => "repo",
        Scope::Umbrella => "umbrella",
        Scope::All => "all",
    };
    let message = format!(
        "this semantic search (scope `{scope}`) cannot be answered: the vectors in this \
         checkout's derived vector store have another dimension than the embedding model now in \
         use produces"
    );
    if text.contains(SQLITE_VEC_DIM_MISMATCH) {
        LibrarianRecoverableError::with_hint(
            message,
            "run librarian(action=\"reindex\", scope=\"project\"): it re-embeds every chunk \
             under the current model and replaces the vectors of the old dimension; add \
             reembed=true only when no embedding cache is configured (the markers then carry no \
             model, so a plain reindex counts every chunk as up to date). Then retry.",
        )
    } else if text.contains("Vector dimension") || text.contains("expected dim") {
        LibrarianRecoverableError::with_hint(
            message,
            format!(
                "a reindex cannot change the dimension of an existing Qdrant collection: delete \
                 the collection `{store_id}`, then run librarian(action=\"reindex\", \
                 scope=\"project\", reembed=true) to re-embed every chunk under the current \
                 model. Then retry."
            ),
        )
    } else {
        e
    }
}

#[cfg(test)]
mod tests {
    //! `doc(find, semantic=…)` at scope `project` and `repo` over an opted-in checkout with a derived
    //! vector store: the KNN of the checkout's store, hydrated from its derived index, filtered as
    //! the derived structured page filters, named by `key` and `rel_path`, and with the coverage of
    //! the store beside the page. Every test builds a temp project that is its own opted-in git
    //! repository and stages vectors straight into an [`InMemoryDerivedStore`], so the distances are
    //! the test's own.

    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use serde_json::{json, Value};

    use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::derived::reader::open_fresh;
    use crate::librarian::derived::testkit::{committed_checkout, opted_in};
    use crate::librarian::derived::vectors;
    use crate::librarian::derived_vectors::test_support::{
        InMemoryDerivedFactory, InMemoryDerivedStore,
    };
    use crate::librarian::derived_vectors::{DerivedVector, DerivedVectorStore};
    use crate::librarian::embedding::EmbeddingService;
    use crate::librarian::tools::find_derived::find_derived_tests::{
        base_of, in_umbrella, md, member,
    };
    use crate::librarian::tools::testfixture::{id_at, plain};
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use crate::librarian::workspace::{Root, Umbrella};

    /// The dimension of [`AxisEmbedder`]: the old catalog's sqlite-vec table takes 768.
    const DIM: usize = 768;

    /// The store id of [`InMemoryDerivedStore`], which keys its markers in the sidecar.
    const IN_MEMORY: &str = "in-memory";

    /// The model key of a service without a vector cache: its markers are kept under the empty key.
    const NO_MODEL: &str = "";

    /// Puts a text that mentions "alpha" on axis 0 and every other text on axis 1, so the query
    /// "alpha" is the unit vector of axis 0 and [`near`] places a chunk at a chosen distance.
    struct AxisEmbedder;

    #[async_trait::async_trait]
    impl codescout_embed::Embedder for AxisEmbedder {
        fn dimensions(&self) -> usize {
            DIM
        }
        async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<codescout_embed::Embedding>> {
            Ok(texts
                .iter()
                .map(|t| {
                    let mut v = vec![0.0f32; DIM];
                    v[if t.contains("alpha") { 0 } else { 1 }] = 1.0;
                    v
                })
                .collect())
        }
    }

    /// A vector at L2 distance `d` (0 to 1) from the query "alpha".
    fn near(d: f32) -> Vec<f32> {
        let mut v = vec![0.0f32; DIM];
        v[0] = 1.0 - d;
        v
    }

    /// A vector far from the query "alpha" (distance √2).
    fn far() -> Vec<f32> {
        let mut v = vec![0.0f32; DIM];
        v[1] = 1.0;
        v
    }

    /// A ledger of kind `plan` with a preamble and the entries `W-1` and `W-2`, each its own chunk.
    const LEDGER: &str = "---\nkind: plan\nstatus: active\ntitle: Ledger A\n---\n# Ledger A\n\n\
                          intro\n\n## W-1 — first\n\nalpha one\n\n## W-2 — second\n\nalpha two\n";

    /// One `chunk` row of the derived index, read with SQL straight from `derived.db`: the oracle.
    #[derive(Debug, Clone)]
    struct ChunkRow {
        id: String,
        rel_path: String,
        start_line: i64,
        end_line: i64,
        entry_token: Option<String>,
        content: String,
    }

    fn chunks_of(root: &Path) -> Vec<ChunkRow> {
        let fresh = open_fresh(root).unwrap();
        let mut stmt = fresh
            .conn
            .prepare(
                "SELECT chunk_id, rel_path, start_line, end_line, entry_token, content FROM chunk \
                 ORDER BY rel_path, chunk_ix",
            )
            .unwrap();
        let rows = stmt
            .query_map([], |r| {
                Ok(ChunkRow {
                    id: r.get(0)?,
                    rel_path: r.get(1)?,
                    start_line: r.get(2)?,
                    end_line: r.get(3)?,
                    entry_token: r.get(4)?,
                    content: r.get(5)?,
                })
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        rows
    }

    /// The chunks of `rel`, in document order.
    fn chunks_in(root: &Path, rel: &str) -> Vec<ChunkRow> {
        chunks_of(root)
            .into_iter()
            .filter(|c| c.rel_path == rel)
            .collect()
    }

    /// How many chunks of the index have text to embed: what `reindex` embeds.
    fn embeddable(root: &Path) -> usize {
        chunks_of(root)
            .iter()
            .filter(|c| !c.content.trim().is_empty())
            .count()
    }

    /// A context that reads `project`'s derived index, with the axis embedder and, when given, the
    /// derived store. No old artifact store: a call that fell to the old semantic path would be
    /// refused for the missing backend, so an answer is the derived path's.
    fn derived_ctx(
        project: CurrentProject,
        store: Option<Arc<InMemoryDerivedStore>>,
    ) -> ToolContext {
        derived_ctx_with(project, store.map(|s| s as Arc<dyn DerivedVectorStore>))
    }

    /// [`derived_ctx`] with any derived store.
    fn derived_ctx_with(
        project: CurrentProject,
        store: Option<Arc<dyn DerivedVectorStore>>,
    ) -> ToolContext {
        let mut b = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: project.git_root.clone(),
            })
            .with_current_project(Arc::new(project))
            .with_derived_reads()
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(AxisEmbedder))));
        if let Some(store) = store {
            b = b.with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)));
        }
        b.build()
    }

    struct Fx {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        store: Arc<InMemoryDerivedStore>,
        ctx: ToolContext,
    }

    fn fx(files: &[(&str, &str)]) -> Fx {
        let (tmp, root) = opted_in(files);
        let store = Arc::new(InMemoryDerivedStore::new());
        let ctx = derived_ctx(plain(&root), Some(store.clone()));
        Fx {
            _tmp: tmp,
            root,
            store,
            ctx,
        }
    }

    impl Fx {
        /// Put `vectors` (chunk, vector) into the store and, when `marked`, record their markers in
        /// the sidecar under this store and the service's model key, as a derived `reindex` does.
        async fn stage(&self, vectors: &[(&ChunkRow, Vec<f32>)], marked: bool) {
            let items: Vec<DerivedVector<'_>> = vectors
                .iter()
                .map(|(c, v)| DerivedVector {
                    chunk_id: &c.id,
                    rel_path: &c.rel_path,
                    vector: v,
                })
                .collect();
            self.store.upsert(&items).await.unwrap();
            if marked {
                let rows: Vec<(String, String)> = vectors
                    .iter()
                    .map(|(c, _)| (c.id.clone(), "hash".to_string()))
                    .collect();
                let mut conn = vectors::open_in(&self.root).unwrap();
                vectors::record(&mut conn, IN_MEMORY, NO_MODEL, &rows).unwrap();
            }
        }
    }

    /// `doc(find, semantic="alpha")` with `extra` merged into the arguments.
    async fn semantic(ctx: &ToolContext, extra: Value) -> Value {
        let mut args = json!({"semantic": "alpha"});
        for (k, v) in extra.as_object().unwrap() {
            args[k] = v.clone();
        }
        super::super::find::call(ctx, args.clone())
            .await
            .unwrap_or_else(|e| panic!("find {args}: {e:#}"))
    }

    fn items(v: &Value) -> &Vec<Value> {
        v["items"]
            .as_array()
            .unwrap_or_else(|| panic!("no items: {v}"))
    }

    fn rel_paths(v: &Value) -> Vec<String> {
        items(v)
            .iter()
            .map(|i| {
                i["rel_path"]
                    .as_str()
                    .unwrap_or_else(|| panic!("an item without rel_path: {i}"))
                    .to_string()
            })
            .collect()
    }

    fn distance(i: &Value) -> f64 {
        i["distance"]
            .as_f64()
            .unwrap_or_else(|| panic!("an item without distance: {i}"))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    /// The nearest document leads the page, with the chunk that matched: its entry, its lines, its
    /// text, its distance at 3 dp, and a `retrieve` call that names the document by its key.
    // mutation: rank by the derived page's recency order instead of KNN order; drop the matched
    // chunk (`chunk: None`); render `retrieve` from `id` alone (an empty `id=""` on a keyed item).
    #[tokio::test]
    async fn the_nearest_document_comes_first_with_its_matched_chunk() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let a = chunks_in(&fx.root, "docs/a.md");
        let bc = chunks_in(&fx.root, "docs/b.md");
        assert!(
            a.len() >= 3,
            "precondition: preamble and two entries: {a:?}"
        );
        let w2 = a
            .iter()
            .find(|c| c.entry_token.as_deref() == Some("W-2"))
            .expect("precondition: a chunk of entry W-2")
            .clone();
        let mut staged: Vec<(&ChunkRow, Vec<f32>)> = a
            .iter()
            .map(|c| (c, if c.id == w2.id { near(0.1) } else { far() }))
            .collect();
        staged.push((&bc[0], near(0.3)));
        fx.stage(&staged, true).await;

        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        let first = &items(&v)[0];
        assert_eq!(first["rel_path"], "docs/a.md", "{v}");
        assert!(close(distance(first), 0.1), "{v}");
        let m = &first["matched"];
        assert_eq!(m["entry_token"], "W-2", "the entry that matched: {v}");
        assert_eq!(
            (m["start_line"].as_i64(), m["end_line"].as_i64()),
            (Some(w2.start_line), Some(w2.end_line)),
            "the matched chunk's lines: {v}"
        );
        assert_eq!(m["snippet"], json!(w2.content), "the chunk's own text: {v}");
        let key = first["key"]
            .as_str()
            .unwrap_or_else(|| panic!("a keyed document: {first}"));
        assert_eq!(
            m["retrieve"],
            json!(format!(
                "doc(action=\"get\", id=\"{key}\", heading=\"W-2\")"
            )),
            "{v}"
        );
        let second = &items(&v)[1];
        assert_eq!(second["rel_path"], "docs/b.md", "{v}");
        assert!(close(distance(second), 0.3), "{v}");
        let total = embeddable(&fx.root);
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": total, "chunks": total}),
            "{v}"
        );
        assert!(
            v["hints"].get("semantic_coverage_hint").is_none(),
            "a fully embedded checkout says nothing: {v}"
        );
    }

    /// At most two chunks of one document reach the page (the cap of the old semantic path), each
    /// with its own distance; the third is counted in `cap_suppressed`, and the next document fills
    /// its place.
    // mutation: cap at 1; no cap; count the suppressed chunk nowhere.
    #[tokio::test]
    async fn two_chunks_of_one_document_count_once_per_cap() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let a = chunks_in(&fx.root, "docs/a.md");
        let bc = chunks_in(&fx.root, "docs/b.md");
        assert_eq!(a.len(), 3, "precondition: three chunks in docs/a.md: {a:?}");
        assert_eq!(bc.len(), 1, "precondition: one chunk in docs/b.md: {bc:?}");
        let staged = vec![
            (&a[0], near(0.1)),
            (&a[1], near(0.15)),
            (&a[2], near(0.2)),
            (&bc[0], near(0.5)),
        ];
        fx.stage(&staged, true).await;

        let v = semantic(&fx.ctx, json!({"scope": "project", "limit": 10})).await;
        assert_eq!(
            rel_paths(&v),
            ["docs/a.md", "docs/a.md", "docs/b.md"],
            "{v}"
        );
        let d: Vec<f64> = items(&v).iter().map(distance).collect();
        assert!(
            close(d[0], 0.1) && close(d[1], 0.15) && close(d[2], 0.5),
            "{d:?}: {v}"
        );
        assert_eq!(v["hints"]["cap_suppressed"], 1, "{v}");
    }
    /// A derived page that came back short because the KNN reached its budget does not claim to be
    /// every match: `find` passes the derived page's `candidates_capped` to `exhausted_hint` as it
    /// does the old page's (bug 2026-11-22-doc-find-with-semantic-tells-the-caller-that-a-short-page-is).
    // mutation: pass `false` for the derived page's `capped` in `find::call`.
    #[tokio::test]
    async fn a_derived_page_short_at_the_knn_budget_does_not_claim_to_be_complete() {
        let a = md("plan", "active", "A", "");
        let b = md("spec", "active", "B", "");
        let (tmp, root) = opted_in(&[("docs/a.md", &a), ("docs/b.md", &b)]);
        // The KNN can ask for one candidate only: the page is short because of the budget.
        let store = Arc::new(InMemoryDerivedStore::new().with_max_knn_k(1));
        let ctx = derived_ctx(plain(&root), Some(store.clone()));
        let fx = Fx {
            _tmp: tmp,
            root,
            store,
            ctx,
        };
        let ac = chunks_in(&fx.root, "docs/a.md");
        let bc = chunks_in(&fx.root, "docs/b.md");
        fx.stage(&[(&ac[0], near(0.1)), (&bc[0], near(0.2))], true)
            .await;

        let v = semantic(&fx.ctx, json!({"scope": "project", "limit": 10})).await;
        assert_eq!(rel_paths(&v), ["docs/a.md"], "{v}");
        assert_eq!(v["hints"]["semantic_candidates_capped"], json!(true), "{v}");
        let text = v["hints"]["semantic_exhausted_hint"]
            .as_str()
            .unwrap_or_else(|| panic!("no semantic_exhausted_hint: {v}"));
        assert!(text.contains("farther matches may exist"), "{text}");
        assert!(!text.contains("every matching"), "{text}");
    }

    /// A filter on `kind` that excludes the nearest chunks widens the KNN until the page is full,
    /// and says it widened.
    // mutation: no widening (one KNN pass); `k` not doubled; the filter not applied.
    #[tokio::test]
    async fn a_filter_on_kind_widens_until_the_page_is_full() {
        let mut spec = String::from("---\nkind: spec\nstatus: active\ntitle: S\n---\n# S\n\n");
        for n in 1..=250 {
            spec.push_str(&format!("## S-{n} — section {n}\n\nalpha {n}\n\n"));
        }
        let p = md("plan", "active", "P", "");
        let fx = fx(&[("docs/s.md", &spec), ("docs/p.md", &p)]);
        let s = chunks_in(&fx.root, "docs/s.md");
        let pc = chunks_in(&fx.root, "docs/p.md");
        assert!(
            s.len() > 200,
            "precondition: more spec chunks than the first KNN asks for: {}",
            s.len()
        );
        let mut staged: Vec<(&ChunkRow, Vec<f32>)> = s
            .iter()
            .enumerate()
            .map(|(i, c)| (c, near(0.1 + i as f32 * 0.001)))
            .collect();
        staged.push((&pc[0], near(0.6)));
        fx.stage(&staged, true).await;

        let v = semantic(
            &fx.ctx,
            json!({"scope": "project", "kind": "plan", "limit": 1}),
        )
        .await;
        assert_eq!(rel_paths(&v), ["docs/p.md"], "{v}");
        assert!(close(distance(&items(&v)[0]), 0.6), "{v}");
        assert_eq!(v["hints"]["semantic_starved"], 1, "{v}");
        assert!(v["hints"].get("semantic_exhausted").is_none(), "{v}");
        assert_eq!(fx.store.knn_ks(), [200, 400], "one widening, k doubled");
    }

    /// A vector whose chunk is no longer in the index (its document was edited) never surfaces; it
    /// is counted in `unresolved`, and the coverage counts the live chunks only.
    // mutation: skip a stale vector without counting it; count markers that are not live chunks;
    // render the old catalog's `unresolved_hint` ("No reindex clears this") on the derived path.
    #[tokio::test]
    async fn a_vector_whose_chunk_is_gone_is_counted_unresolved_and_not_shown() {
        let a = md("plan", "active", "A", "");
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", &a), ("docs/b.md", &b)]);
        let ac = chunks_in(&fx.root, "docs/a.md");
        let old_b = chunks_in(&fx.root, "docs/b.md");
        assert_eq!(
            (ac.len(), old_b.len()),
            (1, 1),
            "precondition: one chunk each"
        );
        fx.stage(&[(&ac[0], near(0.3)), (&old_b[0], near(0.05))], true)
            .await;
        // The edit gives docs/b.md a new chunk; its old chunk id is gone from the index.
        std::fs::write(
            fx.root.join("docs/b.md"),
            b.replace("body", "rewritten body"),
        )
        .unwrap();
        let new_b = chunks_in(&fx.root, "docs/b.md");
        assert_ne!(
            new_b[0].id, old_b[0].id,
            "precondition: the chunk id changed"
        );

        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert_eq!(rel_paths(&v), ["docs/a.md"], "{v}");
        assert_eq!(v["hints"]["unresolved"], 1, "{v}");
        let hint = v["hints"]["unresolved_hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("reindex") && !hint.contains("No reindex clears this"),
            "a derived reindex removes the vectors of gone chunks, and the hint says so: {hint}"
        );
        let total = embeddable(&fx.root);
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": total - 1, "chunks": total}),
            "the edited document's new chunk has no vector: {v}"
        );
    }

    /// A checkout with a derived index and no vectors answers from the derived path: an empty page,
    /// the coverage of its store, and a hint that names `reindex` and both counts. It never falls
    /// back to the old semantic path, which this context would refuse for its missing backend.
    // mutation: fall back to the old path when the store is empty; omit the coverage on an empty
    // page; fire the hint with the wrong counts.
    #[tokio::test]
    async fn a_checkout_with_no_vectors_returns_an_empty_page_with_coverage_and_the_reindex_hint() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let total = embeddable(&fx.root);
        assert!(total >= 4, "precondition: several chunks: {total}");

        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert_eq!(v["count"], 0, "{v}");
        assert!(items(&v).is_empty(), "{v}");
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": 0, "chunks": total}),
            "{v}"
        );
        let hint = v["hints"]["semantic_coverage_hint"]
            .as_str()
            .unwrap_or_else(|| panic!("no coverage hint: {v}"));
        assert!(hint.contains("reindex"), "{hint}");
        assert!(
            hint.contains(&format!("0 of the {total} chunks")),
            "both counts: {hint}"
        );
        // After a model change of the same dimension the store still ranks the earlier model's
        // vectors: the hint must not say the chunks cannot appear.
        assert!(
            !hint.contains("cannot appear") && hint.contains("earlier embedding model"),
            "says what is true of a chunk without a current vector: {hint}"
        );
        assert!(
            v["hints"].get("semantic_exhausted").is_none(),
            "an empty store is not an exhausted corpus: {v}"
        );
        assert!(
            !fx.store.knn_ks().is_empty(),
            "the checkout's store was asked"
        );
    }

    /// Items name a document by `key` and `rel_path`, never `abs_path`, and keep `id` only where
    /// the key cannot address the document (here: a file whose name gives no key), at scope
    /// `project` and at scope `repo`; `retrieve` uses the name the item carries.
    // mutation: keep `abs_path` on derived semantic items; drop `id` from the keyless item; route
    // scope `repo` to the old path.
    #[tokio::test]
    async fn items_name_key_and_rel_path_and_no_abs_path() {
        let bad = "# Bad\n\n## W-9 — nine\n\nalpha nine\n";
        let fx = fx(&[("docs/plan.md", LEDGER), ("docs/Bad_Name.md", bad)]);
        let all = chunks_of(&fx.root);
        let staged: Vec<(&ChunkRow, Vec<f32>)> = all.iter().map(|c| (c, near(0.2))).collect();
        fx.stage(&staged, true).await;

        for scope in ["project", "repo"] {
            let v = semantic(&fx.ctx, json!({"scope": scope, "limit": 10})).await;
            let listed = rel_paths(&v);
            assert!(
                listed.contains(&"docs/plan.md".to_owned())
                    && listed.contains(&"docs/Bad_Name.md".to_owned()),
                "{scope}: {v}"
            );
            for i in items(&v) {
                let rel = i["rel_path"].as_str().unwrap();
                assert!(i.get("abs_path").is_none(), "{scope}: no abs_path: {i}");
                assert!(i.as_object().unwrap().contains_key("key"), "{scope}: {i}");
                let token = i["matched"]["entry_token"].as_str();
                if rel == "docs/Bad_Name.md" {
                    let id = id_at(&fx.root, rel);
                    assert_eq!(i["id"], json!(id), "{scope}: the keyless keeps its id: {i}");
                    assert_eq!(i["key"], Value::Null, "{scope}: {i}");
                    if let Some(tok) = token {
                        assert_eq!(
                            i["matched"]["retrieve"],
                            json!(format!(
                                "doc(action=\"get\", id=\"{id}\", heading=\"{tok}\")"
                            )),
                            "{scope}: {i}"
                        );
                    }
                } else {
                    assert_eq!(rel, "docs/plan.md");
                    assert!(i.get("id").is_none(), "{scope}: a unique key drops id: {i}");
                    assert_eq!(i["key"], "plan", "{scope}: {i}");
                    if let Some(tok) = token {
                        assert_eq!(
                            i["matched"]["retrieve"],
                            json!(format!(
                                "doc(action=\"get\", id=\"plan\", heading=\"{tok}\")"
                            )),
                            "{scope}: {i}"
                        );
                    }
                }
            }
        }
    }

    /// At scope `project` a project that is a subdirectory of its git root keeps the documents under
    /// that subdirectory only, though a document outside it holds the nearest chunk; at scope `repo`
    /// every document of the checkout is in scope, nearest first.
    // mutation: `Scope::Project => None` (no subdirectory prefix at scope `project`).
    #[tokio::test]
    async fn scope_project_keeps_the_projects_subdirectory_and_scope_repo_the_whole_checkout() {
        let a = md("plan", "active", "A", "");
        let n = md("spec", "active", "N", "");
        let (tmp, root) = opted_in(&[("docs/a.md", &a), ("notes/n.md", &n)]);
        let store = Arc::new(InMemoryDerivedStore::new());
        let project = CurrentProject {
            abs_path: root.join("docs"),
            git_root: root.clone(),
            main_root: None,
            umbrella: None,
        };
        let ctx = derived_ctx(project, Some(store.clone()));
        let fx = Fx {
            _tmp: tmp,
            root,
            store,
            ctx,
        };
        let ac = chunks_in(&fx.root, "docs/a.md");
        let nc = chunks_in(&fx.root, "notes/n.md");
        fx.stage(&[(&ac[0], near(0.4)), (&nc[0], near(0.1))], true)
            .await;

        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert_eq!(rel_paths(&v), ["docs/a.md"], "{v}");
        let v = semantic(&fx.ctx, json!({"scope": "repo"})).await;
        assert_eq!(rel_paths(&v), ["notes/n.md", "docs/a.md"], "{v}");
    }

    /// A store whose vectors have another dimension than the query (the embedding model changed) is
    /// a recoverable refusal that names the scope and the reindex that re-embeds under the current
    /// model, not a raw store error that would abort sibling calls. sqlite-vec's own refusal is the
    /// one produced here.
    // mutation: pass the store's error through unmapped.
    #[tokio::test]
    async fn a_store_of_another_dimension_is_a_recoverable_refusal_naming_reindex() {
        let a = md("plan", "active", "A", "");
        let (_tmp, root) = opted_in(&[("docs/a.md", &a)]);
        let sqlite = Arc::new(crate::librarian::derived_vectors::SqliteVecDerivedStore::new(&root));
        let c = chunks_of(&root);
        sqlite
            .upsert(&[DerivedVector {
                chunk_id: &c[0].id,
                rel_path: &c[0].rel_path,
                vector: &[1.0, 0.0, 0.0, 0.0],
            }])
            .await
            .unwrap();
        let ctx = derived_ctx_with(plain(&root), Some(sqlite));

        let err = super::super::find::call(&ctx, json!({"semantic": "alpha", "scope": "project"}))
            .await
            .expect_err("a query of another dimension cannot be answered");
        let refusal = err
            .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("not a recoverable refusal: {err:#}"));
        let text = format!(
            "{} {}",
            refusal.message,
            refusal.hint.clone().unwrap_or_default()
        );
        assert!(text.contains("scope `project`"), "names the scope: {text}");
        // With a vector cache a plain reindex re-embeds under the new model's key; `reembed=true`
        // is named only for a service without one.
        assert!(
            text.contains("run librarian(action=\"reindex\", scope=\"project\"):")
                && text.contains("add reembed=true only when no embedding cache is configured"),
            "names the plain reindex, and reembed only without a cache: {text}"
        );
    }

    /// The Qdrant arm of the dimension refusal, classified from Qdrant's wording (producing it needs a
    /// live server, so the text is the one `semantic_search`'s classifier test pins); an unrelated store
    /// error passes through unchanged.
    // mutation: drop the Qdrant arm; map every store error to the dimension refusal.
    #[test]
    fn a_qdrant_dimension_refusal_names_the_collection_and_reindex() {
        use crate::librarian::tools::LibrarianRecoverableError;
        let e =
            anyhow::anyhow!("search_points: Vector dimension error: expected dim: 768, got 384");
        let e = super::dimension_refusal(e, super::Scope::Repo, "derived_chunks_x_1");
        let r = e
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("not a recoverable refusal: {e:#}"));
        assert!(r.message.contains("scope `repo`"), "{}", r.message);
        let hint = r.hint.clone().unwrap_or_default();
        assert!(
            hint.contains("derived_chunks_x_1") && hint.contains("reindex"),
            "{hint}"
        );
        let other = super::dimension_refusal(
            anyhow::anyhow!("connection refused"),
            super::Scope::Project,
            "s",
        );
        assert!(
            other.downcast_ref::<LibrarianRecoverableError>().is_none(),
            "{other:#}"
        );
    }

    /// R6: at scope `umbrella` (and `all`, its alias) a semantic `find` stays on the old path in
    /// E5a, though the session's checkout has a derived store with vectors: the store is never
    /// asked and the answer carries no coverage.
    // mutation: route every scope to the derived path; route `umbrella` but not `all`.
    #[tokio::test]
    async fn umbrella_scope_semantic_stays_on_the_old_path() {
        let tmp = tempfile::tempdir().unwrap();
        let base = base_of(&tmp);
        let a = md("plan", "active", "A", "");
        let alpha = member(&base, "alpha", "alpha", &[("docs/a.md", &a)]);
        let beta = member(&base, "beta", "beta", &[("docs/b.md", &a)]);
        let store = Arc::new(InMemoryDerivedStore::new());
        let chunks = chunks_of(&alpha);
        let staged: Vec<DerivedVector<'_>> = chunks
            .iter()
            .map(|c| DerivedVector {
                chunk_id: &c.id,
                rel_path: &c.rel_path,
                vector: &[1.0],
            })
            .collect();
        store.upsert(&staged).await.unwrap();
        let dyn_store: Arc<dyn DerivedVectorStore> = store.clone();
        let mut ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_umbrellas(vec![Umbrella {
                name: "u".into(),
                members: vec![alpha.clone(), beta.clone()],
            }])
            .with_root(Root {
                name: "m0".into(),
                path: alpha.clone(),
            })
            .with_root(Root {
                name: "m1".into(),
                path: beta.clone(),
            })
            .with_current_project(Arc::new(in_umbrella(&alpha)))
            .with_derived_reads()
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(AxisEmbedder))))
            .with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(dyn_store)))
            .build();
        ctx.artifact_store = Some(Arc::new(
            crate::librarian::artifact_store::SqliteVecArtifactStore::new(Arc::clone(&ctx.catalog)),
        ));

        for scope in ["umbrella", "all"] {
            let v = semantic(&ctx, json!({"scope": scope})).await;
            assert!(v.get("semantic_coverage").is_none(), "{scope}: {v}");
        }
        assert!(
            store.knn_ks().is_empty(),
            "the derived store is never asked at a scope wider than repo"
        );
    }

    /// The old catalog of a byte-identical comparison: the document `docs/a.md` of `root`, chunked
    /// and its first chunk's vector on the query's axis.
    fn old_catalog(root: &Path) -> Catalog {
        let cat = Catalog::open_in_memory().unwrap();
        let id = id_at(root, "docs/a.md");
        artifact::upsert(
            &cat,
            &TestArtifactRowBuilder::new(&id)
                .with_abs_path(root.join("docs/a.md"))
                .with_title("Old A")
                .with_updated_at(1)
                .build(),
        )
        .unwrap();
        let built = crate::librarian::catalog::chunk::build_chunks(&id, "# A\n\nalpha\n", 2048, 0);
        let rows = crate::librarian::catalog::chunk::replace_chunks(&cat, &id, &built).unwrap();
        let blob: Vec<u8> = near(0.0).iter().flat_map(|f| f.to_le_bytes()).collect();
        cat.conn
            .execute(
                "INSERT OR REPLACE INTO artifact_vec_v2 (id, embedding) VALUES (?1, ?2)",
                rusqlite::params![rows[0].chunk_id, blob],
            )
            .unwrap();
        cat
    }

    /// The answer of `doc(find, semantic="alpha")` at scope `project` over `root` with the old
    /// catalog of [`old_catalog`] and its sqlite-vec store; `derived` reads the checkout's derived
    /// index, and `store`, when given, is the derived vector store.
    async fn old_path_answer(
        root: &Path,
        derived: bool,
        store: Option<Arc<InMemoryDerivedStore>>,
    ) -> Value {
        let mut b = TestToolContextBuilder::new(old_catalog(root))
            .with_root(Root {
                name: "r".into(),
                path: root.to_path_buf(),
            })
            .with_current_project(Arc::new(plain(root)))
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(AxisEmbedder))));
        if derived {
            b = b.with_derived_reads();
        }
        if let Some(store) = store {
            let store: Arc<dyn DerivedVectorStore> = store;
            b = b.with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)));
        }
        let mut ctx = b.build();
        ctx.artifact_store = Some(Arc::new(
            crate::librarian::artifact_store::SqliteVecArtifactStore::new(Arc::clone(&ctx.catalog)),
        ));
        semantic(&ctx, json!({"scope": "project"})).await
    }

    /// A context that does not meet the opt-in answers on the old semantic path, byte for byte as a
    /// context that never reads derived: an opted-in checkout without a derived store, and a derived
    /// store over a checkout that has not opted in.
    // mutation: route on `derived_checkout` alone (ignore a missing store); route on the store alone
    // (ignore the opt-in).
    #[tokio::test]
    async fn not_opted_in_is_byte_identical_to_the_base() {
        let a = md("plan", "active", "A", "");
        // An opted-in checkout, but the context has no derived vector store.
        let (_t1, opted) = opted_in(&[("docs/a.md", &a)]);
        let base = old_path_answer(&opted, false, None).await;
        assert_eq!(
            base["count"], 1,
            "precondition: the old path answers: {base}"
        );
        assert!(base["items"][0]["abs_path"].is_string(), "{base}");
        assert_eq!(old_path_answer(&opted, true, None).await, base);

        // A derived store, but the checkout has not opted in (no committed ignore line).
        let t2 = tempfile::tempdir().unwrap();
        let plain_root = std::fs::canonicalize(t2.path()).unwrap().join("checkout");
        committed_checkout(
            &plain_root,
            &[(".gitignore", "target/\n"), ("docs/a.md", &a)],
        );
        let store = Arc::new(InMemoryDerivedStore::new());
        let base = old_path_answer(&plain_root, false, None).await;
        assert_eq!(
            base["count"], 1,
            "precondition: the old path answers: {base}"
        );
        assert_eq!(
            old_path_answer(&plain_root, true, Some(store.clone())).await,
            base
        );
        assert!(
            store.knn_ks().is_empty(),
            "the derived store is never asked"
        );
    }
    /// A store that answers no candidate at all while the markers say chunks are embedded (the
    /// store was emptied: a Qdrant volume wiped, a collection deleted) says so beside the empty
    /// page, names the scope and both counts, and names the `reembed=true` reindex: a plain one
    /// trusts the markers and embeds nothing. A store that holds the vectors gives no such hint,
    /// and neither does a checkout with no markers (the coverage hint speaks there).
    // mutation: drop the hint; fire it on every empty page; fire it when `embedded` is 0.
    #[tokio::test]
    async fn an_emptied_store_with_surviving_markers_names_the_reembed_reindex() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let total = embeddable(&fx.root);
        let live: Vec<(String, String)> = chunks_of(&fx.root)
            .iter()
            .filter(|c| !c.content.trim().is_empty())
            .map(|c| (c.id.clone(), "hash".to_string()))
            .collect();
        assert_eq!(live.len(), total, "precondition");

        // No markers, no vectors: the coverage hint speaks, this one does not.
        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert!(v["hints"].get("semantic_store_empty_hint").is_none(), "{v}");

        // Every chunk marked, the store empty.
        let mut conn = vectors::open_in(&fx.root).unwrap();
        vectors::record(&mut conn, IN_MEMORY, NO_MODEL, &live).unwrap();
        drop(conn);
        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert!(items(&v).is_empty(), "{v}");
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": total, "chunks": total}),
            "{v}"
        );
        let hint = v["hints"]["semantic_store_empty_hint"]
            .as_str()
            .unwrap_or_else(|| panic!("no store-empty hint: {v}"));
        assert!(hint.contains("scope `project`"), "names the scope: {hint}");
        assert!(
            hint.contains(&format!("{total} of the {total} chunks")),
            "both counts: {hint}"
        );
        assert!(
            hint.contains("librarian(action=\"reindex\", scope=\"project\", reembed=true)"),
            "names the reembed reindex: {hint}"
        );

        // The same markers with the vectors in the store: no hint.
        let chunks = chunks_of(&fx.root);
        let staged: Vec<(&ChunkRow, Vec<f32>)> = chunks
            .iter()
            .filter(|c| !c.content.trim().is_empty())
            .map(|c| (c, near(0.2)))
            .collect();
        fx.stage(&staged, true).await;
        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert!(!items(&v).is_empty(), "{v}");
        assert!(v["hints"].get("semantic_store_empty_hint").is_none(), "{v}");
    }

    /// A filter that matches no document of the checkout answers at once: an empty page after one
    /// KNN, with the coverage beside it and the page called exhausted (no matching document
    /// exists), not a KNN widened toward its cap with an index read per round.
    // mutation: remove the early return on an empty match (the KNN widens: two calls here).
    #[tokio::test]
    async fn a_filter_that_matches_no_document_answers_after_one_knn() {
        let mut spec = String::from("---\nkind: spec\nstatus: active\ntitle: S\n---\n# S\n\n");
        for n in 1..=250 {
            spec.push_str(&format!("## S-{n} — section {n}\n\nalpha {n}\n\n"));
        }
        let fx = fx(&[("docs/s.md", &spec)]);
        let s = chunks_in(&fx.root, "docs/s.md");
        assert!(
            s.len() > 200,
            "precondition: more chunks than the first KNN asks for: {}",
            s.len()
        );
        let staged: Vec<(&ChunkRow, Vec<f32>)> = s
            .iter()
            .enumerate()
            .map(|(i, c)| (c, near(0.1 + i as f32 * 0.001)))
            .collect();
        fx.stage(&staged, true).await;

        let v = semantic(
            &fx.ctx,
            json!({"scope": "project", "kind": "adr", "limit": 1}),
        )
        .await;
        assert!(items(&v).is_empty(), "{v}");
        assert_eq!(fx.store.knn_ks(), [200], "one KNN, no widening");
        assert!(v["semantic_coverage"].is_object(), "{v}");
        assert_eq!(v["hints"]["semantic_exhausted"], true, "{v}");
        assert!(v["hints"].get("semantic_starved").is_none(), "{v}");
    }

    /// A checkout whose repository git cannot open (its config does not parse) answers a semantic
    /// `find` on the old path, byte for byte as a context that never reads derived: the opt-in
    /// cannot be read, so the call is not derived, and it is not refused.
    // mutation: propagate the `derived_checkout` error (`?`) on the semantic path again.
    #[tokio::test]
    async fn a_checkout_git_cannot_open_answers_semantic_find_on_the_old_path() {
        let a = md("plan", "active", "A", "");
        let (_t, root) = opted_in(&[("docs/a.md", &a)]);
        std::fs::write(
            root.join(".git/config"),
            "[core\n\trepositoryformatversion = x\n",
        )
        .unwrap();
        let store = Arc::new(InMemoryDerivedStore::new());
        assert!(
            crate::librarian::tools::derived_checkout(&derived_ctx(
                plain(&root),
                Some(store.clone())
            ))
            .is_err(),
            "precondition: the opt-in cannot be read"
        );

        let base = old_path_answer(&root, false, None).await;
        assert_eq!(
            base["count"], 1,
            "precondition: the old path answers: {base}"
        );
        let wired = old_path_answer(&root, true, Some(store.clone())).await;
        assert!(wired.get("semantic_coverage").is_none(), "{wired}");
        assert_eq!(
            serde_json::to_string(&wired).unwrap(),
            serde_json::to_string(&base).unwrap()
        );
        assert!(
            store.knn_ks().is_empty(),
            "the derived store is never asked"
        );
    }
}
