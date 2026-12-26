//! `context` at scope `project` and `repo` over an opted-in checkout (E5a-R9, E7e-3): the pack is the
//! derived index's. With a `topic`, an embedder and a derived vector store the candidates are the
//! derived hits, in hit order, each named by its old id; the tests below the vector ones cover the
//! rest of the derived arm (substring topic, goal trackers, anchors, the tap, the live header).
//! Each test builds a temp project that is its own opted-in git repository and stages vectors
//! straight into an [`InMemoryDerivedStore`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::call;
use crate::librarian::derived::reader::open_fresh;
use crate::librarian::derived::testkit::opted_in;
use crate::librarian::derived_vectors::test_support::{
    InMemoryDerivedFactory, InMemoryDerivedStore,
};
use crate::librarian::derived_vectors::{DerivedVector, DerivedVectorStore};
use crate::librarian::embedding::EmbeddingService;
use crate::librarian::tools::find_derived::find_derived_tests::md;
use crate::librarian::tools::testfixture::{id_at, plain};
use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
use crate::librarian::workspace::Root;

/// Substring of no title or topic: a call that fell to the title/topic fallback finds nothing.
const TOPIC: &str = "zzz-matches-no-title-or-topic-zzz";

/// Embeds every text as the unit vector of axis 0: the query is `[1, 0]`.
struct QueryEmbedder;

#[async_trait::async_trait]
impl codescout_embed::Embedder for QueryEmbedder {
    fn dimensions(&self) -> usize {
        2
    }
    async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<codescout_embed::Embedding>> {
        Ok(texts.iter().map(|_| vec![1.0, 0.0]).collect())
    }
}

/// A vector at distance `d` (0 to 1) from the query.
fn near(d: f32) -> Vec<f32> {
    vec![1.0 - d, 0.0]
}

fn embedding() -> Arc<EmbeddingService> {
    Arc::new(EmbeddingService::new(Arc::new(QueryEmbedder)))
}

fn chunk_ids(root: &Path, rel: &str) -> Vec<String> {
    let fresh = open_fresh(root).unwrap();
    let mut stmt = fresh
        .conn
        .prepare("SELECT chunk_id FROM chunk WHERE rel_path = ?1 ORDER BY chunk_ix")
        .unwrap();
    let ids = stmt
        .query_map([rel], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    ids
}

struct Fx {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    ctx: ToolContext,
}

/// An opted-in checkout of `files` and a derived store holding, for each `(rel, distance)` of
/// `staged`, every chunk of `rel` at that distance.
async fn fx(files: &[(&str, &str)], staged: &[(&str, f32)]) -> Fx {
    fx_with(files, staged, InMemoryDerivedStore::new()).await
}

/// [`fx`] over a given derived store (one with a small `max_knn_k`, say).
async fn fx_with(
    files: &[(&str, &str)],
    staged: &[(&str, f32)],
    store: InMemoryDerivedStore,
) -> Fx {
    let (tmp, root) = opted_in(files);
    let store = Arc::new(store);
    for (rel, d) in staged {
        let ids = chunk_ids(&root, rel);
        assert!(!ids.is_empty(), "precondition: {rel} has chunks");
        let v = near(*d);
        let items: Vec<DerivedVector<'_>> = ids
            .iter()
            .map(|id| DerivedVector {
                chunk_id: id,
                rel_path: rel,
                vector: &v,
            })
            .collect();
        store.upsert(&items).await.unwrap();
    }
    let ctx = TestToolContextBuilder::new()
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_embedding(embedding())
        .with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)))
        .build();
    Fx {
        _tmp: tmp,
        root,
        ctx,
    }
}

fn included(v: &Value) -> Vec<String> {
    v["included_ids"]
        .as_array()
        .unwrap_or_else(|| panic!("no included_ids: {v}"))
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

/// The topic's candidates are the derived hits' old ids, nearest first: the nearest document leads
/// the pack, whatever its path sorts to, and the field naming dropped hits is present and zero.
// mutation: sort the derived
// hits by path; build the candidates from the derived ids instead of the old ones.
#[tokio::test]
async fn topic_candidates_come_from_the_derived_vectors_when_opted_in() {
    let doc = |t: &str| md("spec", "active", t, "");
    let fx = fx(
        &[
            ("docs/a.md", &doc("A")),
            ("docs/b.md", &doc("B")),
            ("docs/c.md", &doc("C")),
        ],
        &[("docs/c.md", 0.1), ("docs/a.md", 0.2), ("docs/b.md", 0.3)],
    )
    .await;

    let v = call(&fx.ctx, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(
        included(&v),
        [
            id_at(&fx.root, "docs/c.md"),
            id_at(&fx.root, "docs/a.md"),
            id_at(&fx.root, "docs/b.md")
        ],
        "{v}"
    );
    assert!(v.get("derived_candidates_without_old_id").is_none(), "{v}");
    assert_eq!(v["overflow"]["candidates"], json!(3), "{v}");
}

/// A derived page that stopped at the KNN's budget before finding 51 documents says so: the pack
/// reports that candidate discovery hit its cap, as the old path does.
// mutation: drop the `|| page.candidates_capped` (the page holds one hit, far from 51).
#[tokio::test]
async fn a_derived_page_that_hit_the_knn_budget_reports_candidates_capped() {
    let doc = |t: &str| md("spec", "active", t, "");
    let fx = fx_with(
        &[("docs/a.md", &doc("A")), ("docs/b.md", &doc("B"))],
        &[("docs/a.md", 0.1), ("docs/b.md", 0.2)],
        // The KNN can ask for one candidate only: the page is short because of the budget.
        InMemoryDerivedStore::new().with_max_knn_k(1),
    )
    .await;

    let v = call(&fx.ctx, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(included(&v), [id_at(&fx.root, "docs/a.md")], "{v}");
    assert_eq!(v["overflow"]["candidates_capped"], json!(true), "{v}");
}

/// 51 hits: the pack keeps the nearest 50 and says that discovery hit its cap.
// mutation: truncate to 49; read `candidates_capped` after the truncation (50 is not > 50).
#[tokio::test]
async fn fifty_one_hits_pack_fifty_and_report_the_cap() {
    let docs: Vec<(String, String)> = (0..52)
        .map(|i| {
            (
                format!("docs/d{i:02}.md"),
                md("spec", "active", &format!("D{i}"), ""),
            )
        })
        .collect();
    let files: Vec<(&str, &str)> = docs.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    // d51, the farthest, is past the 51 the page holds.
    let staged: Vec<(&str, f32)> = docs
        .iter()
        .enumerate()
        .map(|(i, (p, _))| (p.as_str(), 0.001 * (i + 1) as f32))
        .collect();
    let fx = fx(&files, &staged).await;

    let v = call(&fx.ctx, json!({"topic": TOPIC, "max_tokens": 100000}))
        .await
        .unwrap();
    assert!(v.get("derived_candidates_without_old_id").is_none(), "{v}");
    assert_eq!(v["overflow"]["candidates"], json!(50), "{v}");
    assert_eq!(v["overflow"]["candidates_capped"], json!(true), "{v}");
    assert_eq!(text_only(&v), "", "matched by meaning: {v}");
    assert_eq!(included(&v)[0], id_at(&fx.root, "docs/d00.md"), "{v}");
}

/// A context over the opted-in checkout at `root` with an embedder and no derived vector store.
fn no_store_ctx(root: &Path) -> ToolContext {
    TestToolContextBuilder::new()
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .with_embedding(embedding())
        .build()
}

/// The hint of a pack whose topic was matched as text; a pack matched by meaning has none.
fn text_only(v: &Value) -> &str {
    v["hints"]["text_only"].as_str().unwrap_or("")
}

/// Without a derived vector store a topic on an opted-in checkout is a title/topic substring over
/// the index.
#[tokio::test]
async fn without_a_derived_vector_store_the_topic_is_a_substring_over_the_index() {
    let doc = |t: &str| md("spec", "active", t, "");
    let (_tmp, root) = opted_in(&[("docs/a.md", &doc("Alpha")), ("docs/b.md", &doc("Beta"))]);

    let derived = no_store_ctx(&root);

    let none = call(&derived, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .unwrap();
    assert!(included(&none).is_empty(), "{none}");
    assert!(text_only(&none).contains("no embedder"), "{none}");
    let beta = call(&derived, json!({"topic": "Beta", "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(included(&beta), [id_at(&root, "docs/b.md")], "{beta}");
}

/// A topic on an opted-in checkout whose vector backend cannot be reached (the derived factory's
/// `for_checkout` fails: a lean build with Qdrant selected, Qdrant down) falls to the title/topic
/// substring over the index, as it does with no derived vector store, and does not fail the call.
// mutation: let the `for_checkout` error propagate out of the topic discovery.
#[tokio::test]
async fn an_unreachable_vector_backend_leaves_the_topic_a_substring_over_the_index() {
    let doc = |t: &str| md("spec", "active", t, "");
    let (_tmp, root) = opted_in(&[("docs/a.md", &doc("Alpha")), ("docs/b.md", &doc("Beta"))]);
    let ctx = TestToolContextBuilder::new()
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_embedding(embedding())
        .with_derived_vectors(Arc::new(
            crate::librarian::derived_vectors::test_support::UnreachableDerivedFactory,
        ))
        .build();

    let beta = call(&ctx, json!({"topic": "Beta", "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(included(&beta), [id_at(&root, "docs/b.md")], "{beta}");
    let none = call(&ctx, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .unwrap();
    assert!(included(&none).is_empty(), "{none}");
    assert!(text_only(&none).contains("cannot be reached"), "{none}");
}

/// A topic on an opted-in checkout whose store is made but fails its query (a Qdrant that is down
/// fails at `knn`, not at `for_checkout`) falls to the title/topic substring over the index, and a
/// store that refuses for the vector size still fails the call.
// mutation: pass a non-dimension `knn` error through `dimension_refusal` unchanged.
#[tokio::test]
async fn a_vector_backend_that_fails_at_knn_leaves_the_topic_a_substring_over_the_index() {
    use crate::librarian::derived_vectors::test_support::{
        InMemoryDerivedFactory, InMemoryDerivedStore,
    };
    let doc = |t: &str| md("spec", "active", t, "");
    let (_tmp, root) = opted_in(&[("docs/a.md", &doc("Alpha")), ("docs/b.md", &doc("Beta"))]);
    let build = |message: &'static str| {
        TestToolContextBuilder::new()
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(plain(&root)))
            .with_embedding(embedding())
            .with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(Arc::new(
                InMemoryDerivedStore::failing_knn(message),
            ))))
            .build()
    };

    let down =
        build("status: Unavailable, message: \"error trying to connect: tcp connect error\"");
    let beta = call(&down, json!({"topic": "Beta", "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(included(&beta), [id_at(&root, "docs/b.md")], "{beta}");

    let wrong_size = build("search_points: Vector dimension error: expected dim: 768, got 384");
    let e = call(&wrong_size, json!({"topic": "Beta", "max_tokens": 5000}))
        .await
        .unwrap_err();
    assert!(format!("{e:#}").contains("reindex"), "{e:#}");
}

/// At scope `umbrella`, with every member's backend unreachable (a `for_checkout` that fails, or a
/// store that fails its query), a topic falls to the title/topic substring over the members'
/// indexes, as the single-checkout arm does.
// mutation: return the first member's error from `discover_members` instead of taking the
// substring branch.
#[tokio::test]
async fn an_umbrella_topic_with_every_vector_backend_unreachable_is_a_substring_over_the_members() {
    use crate::librarian::derived_vectors::test_support::{
        InMemoryDerivedFactory, InMemoryDerivedStore, UnreachableDerivedFactory,
    };
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let doc = |t: &str| md("spec", "active", t, "");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/a.md", &doc("Umbrella Alpha"))],
    );
    let beta = member(
        &base,
        "beta",
        "beta",
        &[("docs/b.md", &doc("Umbrella Beta"))],
    );
    let factories: [Arc<dyn crate::librarian::derived_vectors::DerivedVectorsFactory>; 2] = [
        Arc::new(UnreachableDerivedFactory),
        Arc::new(InMemoryDerivedFactory::new(Arc::new(
            InMemoryDerivedStore::failing_knn(
                "status: Unavailable, message: \"error trying to connect: tcp connect error\"",
            ),
        ))),
    ];

    for factory in factories {
        let mut ctx = members_only_ctx(in_umbrella(&alpha), &[&alpha, &beta]);
        ctx.embedding = Some(embedding());
        ctx.derived_vectors = Some(factory);

        let v = call(
            &ctx,
            json!({"scope": "umbrella", "topic": "Beta", "max_tokens": 5000}),
        )
        .await
        .unwrap();

        let text = markdown_of(&v);
        assert!(text.contains("Umbrella Beta"), "{v}");
        assert!(!text.contains("Umbrella Alpha"), "{v}");
        assert!(text_only(&v).contains("cannot be reached"), "{v}");
    }
}

/// On an opted-in checkout whose derived vector store is reachable but holds 0 of N embedded
/// chunks (`page.items.is_empty() && page.embedded == 0 && page.chunks > 0`), `context(topic=…)`
/// falls back to the lexical `topic_filter` over the derived index instead of returning an empty
/// pack.
// mutation: remove the `page.items.is_empty() && page.embedded == 0 && page.chunks > 0` arm in
// `discover`.
#[tokio::test]
async fn zero_embedded_chunks_falls_back_to_topic_filter_on_single_checkout() {
    let doc = |t: &str| md("spec", "active", t, "");
    // Empty vector store: 0 of N chunks embedded, store is reachable.
    let fx = fx(
        &[("docs/a.md", &doc("Alpha")), ("docs/b.md", &doc("Beta"))],
        &[],
    )
    .await;

    let beta = call(&fx.ctx, json!({"topic": "Beta", "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(included(&beta), [id_at(&fx.root, "docs/b.md")], "{beta}");

    let none = call(&fx.ctx, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .unwrap();
    assert!(included(&none).is_empty(), "{none}");
    for v in [&beta, &none] {
        assert!(text_only(v).contains("0 of the "), "{v}");
    }
}

/// At scope `umbrella`, when every answering member has 0 of N chunks embedded
/// (`page.items.is_empty() && page.embedded == 0 && page.chunks > 0`), `context(topic=…)` falls
/// back to `substring_topic` over the members' derived indexes.
// mutation: remove the `page.items.is_empty() && page.embedded == 0 && page.chunks > 0` arm in
// `discover_members`.
#[tokio::test]
async fn zero_embedded_chunks_falls_back_to_substring_topic_on_umbrella() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let doc = |t: &str| md("spec", "active", t, "");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/a.md", &doc("Umbrella Alpha"))],
    );
    let beta = member(
        &base,
        "beta",
        "beta",
        &[("docs/b.md", &doc("Umbrella Beta"))],
    );
    let empty_store: Arc<dyn DerivedVectorStore> = Arc::new(InMemoryDerivedStore::new());
    let mut ctx = members_only_ctx(in_umbrella(&alpha), &[&alpha, &beta]);
    ctx.embedding = Some(embedding());
    ctx.derived_vectors = Some(Arc::new(InMemoryDerivedFactory::new(empty_store)));

    let v = call(
        &ctx,
        json!({"scope": "umbrella", "topic": "Beta", "max_tokens": 5000}),
    )
    .await
    .unwrap();
    let text = markdown_of(&v);
    assert!(text_only(&v).contains("0 of the "), "{v}");
    assert!(text.contains("Umbrella Beta"), "{v}");
    assert!(!text.contains("Umbrella Alpha"), "{v}");
}

/// Control invariant: when `page.embedded > 0` and semantic search returns 0 items (e.g. the
/// embedded document is archived/filtered out), `context(topic=…)` must NOT fall back to the
/// lexical `topic_filter` / `substring_topic` path.
// mutation: drop `&& page.embedded == 0` so any empty semantic page triggers substring fallback.
#[tokio::test]
async fn embedded_nonzero_with_zero_semantic_hits_does_not_trigger_substring_fallback() {
    use crate::librarian::derived::vectors;

    let archived_doc = md("spec", "archived", "Archived", "");
    let active_beta = md("spec", "active", "Beta", "");

    // Single-checkout control: `docs/archived.md` is embedded and marked (`embedded == 1 > 0`),
    // while `docs/beta.md` is active with title "Beta" and has no vector. `hidden_clause` filters
    // out `docs/archived.md`, yielding `page.items.is_empty()` with `page.embedded == 1`.
    let store = InMemoryDerivedStore::new();
    let store_id = store.store_id();
    let fx = fx_with(
        &[
            ("docs/archived.md", &archived_doc),
            ("docs/beta.md", &active_beta),
        ],
        &[("docs/archived.md", 0.1)],
        store,
    )
    .await;
    let archived_ids = chunk_ids(&fx.root, "docs/archived.md");
    assert!(!archived_ids.is_empty());
    let rows: Vec<(String, String)> = archived_ids
        .into_iter()
        .map(|id| (id, "hash".to_string()))
        .collect();
    let svc = embedding();
    let model_key = svc.model_key().map_or("", |k| k.as_str());
    {
        let mut conn = vectors::open_in(&fx.root).unwrap();
        vectors::record(&mut conn, &store_id, model_key, &rows).unwrap();
    }

    let v = call(&fx.ctx, json!({"topic": "Beta", "max_tokens": 5000}))
        .await
        .unwrap();
    assert!(
        included(&v).is_empty(),
        "embedded > 0 with 0 semantic hits must not fall back to lexical topic_filter: {v}"
    );

    // Umbrella control: `alpha` has an embedded archived doc (`embedded == 1 > 0`), `beta` has an
    // active doc titled "Umbrella Beta" with no vector.
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/archived.md", &archived_doc)],
    );
    let beta = member(
        &base,
        "beta",
        "beta",
        &[("docs/b.md", &md("spec", "active", "Umbrella Beta", ""))],
    );
    let umbrella_store = Arc::new(InMemoryDerivedStore::new());
    let u_store_id = umbrella_store.store_id();
    let alpha_ids = chunk_ids(&alpha, "docs/archived.md");
    let vec = near(0.1);
    let items: Vec<DerivedVector<'_>> = alpha_ids
        .iter()
        .map(|id| DerivedVector {
            chunk_id: id,
            rel_path: "docs/archived.md",
            vector: &vec,
        })
        .collect();
    umbrella_store.upsert(&items).await.unwrap();
    let u_rows: Vec<(String, String)> = alpha_ids
        .into_iter()
        .map(|id| (id, "hash".to_string()))
        .collect();
    {
        let mut conn = vectors::open_in(&alpha).unwrap();
        vectors::record(&mut conn, &u_store_id, model_key, &u_rows).unwrap();
    }
    let dyn_store: Arc<dyn DerivedVectorStore> = umbrella_store;
    let mut u_ctx = members_only_ctx(in_umbrella(&alpha), &[&alpha, &beta]);
    u_ctx.embedding = Some(svc);
    u_ctx.derived_vectors = Some(Arc::new(InMemoryDerivedFactory::new(dyn_store)));

    let uv = call(
        &u_ctx,
        json!({"scope": "umbrella", "topic": "Beta", "max_tokens": 5000}),
    )
    .await
    .unwrap();
    assert!(
        included(&uv).is_empty(),
        "umbrella embedded > 0 with 0 semantic hits must not fall back to substring_topic: {uv}"
    );
}

/// A topic on a sqlite-vec checkout whose sidecar is not a database is a local fault: the call
/// fails with that error, and never answers a substring as if the backend were merely unreachable.
// mutation: map every store error that is not a dimension error to the unreachable backend.
#[tokio::test]
async fn a_sidecar_that_is_not_a_database_fails_the_topic_with_its_own_error() {
    let doc = |t: &str| md("spec", "active", t, "");
    let (_tmp, root) = opted_in(&[("docs/a.md", &doc("Alpha")), ("docs/b.md", &doc("Beta"))]);
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(
        crate::librarian::derived::vectors::vectors_in(&root),
        b"this is not a sqlite database, whatever else it may be, so it must be refused",
    )
    .unwrap();
    let sqlite: Arc<dyn DerivedVectorStore> =
        Arc::new(crate::librarian::derived_vectors::SqliteVecDerivedStore::new(&root));
    let ctx = TestToolContextBuilder::new()
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_embedding(embedding())
        .with_derived_vectors(Arc::new(
            crate::librarian::derived_vectors::test_support::InMemoryDerivedFactory::new(sqlite),
        ))
        .build();

    let err = call(&ctx, json!({"topic": "Beta", "max_tokens": 5000}))
        .await
        .expect_err("the sidecar cannot be opened");

    assert!(format!("{err:#}").contains("not a database"), "{err:#}");
}

/// A checkout whose repository git cannot open (its config does not parse) refuses a topic with the
/// refusal of `derived_checkout` itself, which names no path and not the line to commit, though the
/// context has a derived store: the opt-in cannot be read, so the call is not derived (E7e-1, R4).
// mutation: read the `derived_checkout` error as the old path again, as the topic path did.
#[tokio::test]
async fn a_checkout_git_cannot_open_refuses_the_topic() {
    let doc = |t: &str| md("spec", "active", t, "");
    let (_tmp, root) = opted_in(&[("docs/a.md", &doc("A")), ("docs/b.md", &doc("B"))]);
    let mut wired = no_store_ctx(&root);
    let store = Arc::new(InMemoryDerivedStore::new());
    let dyn_store: Arc<dyn DerivedVectorStore> = store.clone();
    wired.derived_vectors = Some(Arc::new(InMemoryDerivedFactory::new(dyn_store)));
    std::fs::write(
        root.join(".git/config"),
        "[core\n\trepositoryformatversion = x\n",
    )
    .unwrap();
    let opt_in_refusal = crate::librarian::tools::derived_checkout(&wired)
        .expect_err("precondition: the opt-in cannot be read")
        .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
        .expect("recoverable")
        .message;

    let err = call(&wired, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .expect_err("an unreadable opt-in refuses the topic");

    let msg = err
        .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
        .expect("recoverable")
        .message;
    assert_eq!(msg, opt_in_refusal);
    assert!(
        !msg.contains(root.to_str().unwrap()),
        "names no path: {msg}"
    );
    assert!(
        store.knn_ks().is_empty(),
        "the derived store is never asked"
    );
}

// ---------------------------------------------------------------------------------------------
// E7e-3 Task 1: `context` at `project` and `repo` builds its whole pack from the derived index.
// ---------------------------------------------------------------------------------------------

/// A context over an opted-in checkout of `files`, no embedder and no derived vector store.
fn plain_fx(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let (tmp, root) = opted_in(files);
    let ctx = crate::librarian::tools::testfixture::derived_ctx(plain(&root));
    (tmp, root, ctx)
}

fn markdown_of(v: &Value) -> &str {
    v["markdown"]
        .as_str()
        .unwrap_or_else(|| panic!("no markdown: {v}"))
}

/// With no topic and no anchor, a derived `context` packs the active goal tracker the index holds
/// under `## Active goals`, and no other document.
// mutation: pack a document that is not a goal tracker under `## Active goals`.
#[tokio::test]
async fn a_derived_context_with_no_topic_packs_the_active_goals_the_index_holds() {
    let goal = md("tracker", "active", "Goal One", "tags: [goal]\n");
    let other = md("spec", "active", "Not A Goal", "");
    let (_tmp, _root, ctx) = plain_fx(&[("docs/goal.md", &goal), ("docs/other.md", &other)]);

    let v = call(&ctx, json!({"max_tokens": 5000})).await.unwrap();

    assert!(markdown_of(&v).starts_with("## Active goals"), "{v}");
    assert!(markdown_of(&v).contains("Goal One"), "{v}");
    assert!(!markdown_of(&v).contains("Not A Goal"), "{v}");
}

/// A document the index holds is found by its title and packed with title, kind and status; its
/// old id is the id its path gives.
#[tokio::test]
async fn a_document_only_the_index_holds_is_packed() {
    let fresh_doc = md("spec", "draft", "Brand New Doc", "");
    let (_tmp, root, ctx) = plain_fx(&[("docs/new.md", &fresh_doc)]);

    let v = call(&ctx, json!({"topic": "Brand New", "max_tokens": 5000}))
        .await
        .unwrap();

    let md = markdown_of(&v);
    assert!(md.contains("## Brand New Doc  — spec/draft"), "{md}");
    assert!(md.contains("docs/new.md"), "{md}");
    assert_eq!(included(&v), [id_at(&root, "docs/new.md")], "{v}");
    assert!(v.get("derived_candidates_without_old_id").is_none(), "{v}");
}

/// A file-grain anchor, by key and by hex id, packs the anchor first, then the documents it cites
/// and those citing it, each once; a neighbour's body excerpt is in the pack.
// mutation: drop the incoming edges (`edges_to`); drop the outgoing edges (`edges_from`); put the
// anchor last.
#[tokio::test]
async fn a_file_grain_anchor_packs_its_derived_neighbours() {
    let (_tmp, root, ctx) = plain_fx(&[
        ("docs/a.md", "# A\n\nCites [[b]].\n"),
        ("docs/b.md", "# B\n\nBODY-OF-B\n"),
        ("docs/c.md", "# C\n\nCites [[a]].\n"),
        ("docs/d.md", "# D\n\nUnrelated.\n"),
    ]);
    let want = [
        id_at(&root, "docs/a.md"),
        id_at(&root, "docs/b.md"),
        id_at(&root, "docs/c.md"),
    ];

    for anchor in ["a".to_string(), "[[a]]".to_string()] {
        let v = call(&ctx, json!({"anchor_id": anchor, "max_tokens": 5000}))
            .await
            .unwrap();
        assert_eq!(included(&v), want, "anchor {anchor}: {v}");
        assert!(markdown_of(&v).contains("BODY-OF-B"), "{v}");
        assert!(!markdown_of(&v).contains("Unrelated"), "{v}");
    }
}

/// The ledger of the entry-anchor tests: `l` holds `F-1` (cites `m:F-2`) and a distractor `F-5`
/// that cites `q:Z-9`; `m:F-2` cites `l:F-1` back; `n` cites `l:F-1` from `G-1` and the distractor
/// `l:F-5` from `G-2`.
fn entry_fixture() -> (tempfile::TempDir, PathBuf, ToolContext) {
    plain_fx(
        &[
            (
                "docs/l.md",
                "# L\n\n## F-1 — x\n\nBODY-F1 cites [[m:F-2]].\n\n## F-5 — distractor\n\nCites [[q:Z-9]].\n",
            ),
            (
                "docs/m.md",
                "# M\n\n## F-2 — y\n\nBODY-F2 cites [[l:F-1]].\n",
            ),
            (
                "docs/n.md",
                "# N\n\n## G-1 — z\n\nBODY-G1 cites [[l:F-1]].\n\n## G-2 — w\n\nBODY-G2 cites [[l:F-5]].\n",
            ),
            ("docs/q.md", "# Q\n\n## Z-9 — far\n\nBODY-Z9.\n"),
        ])
}

/// An entry anchor `<key>:<token>` packs the entry, its `cites`, `cited-by` and `mutual`
/// neighbours, each reference once and as `<key>:<token>`; an entry cited by another entry of the
/// anchor's document, or citing another entry, is not a neighbour.
// mutation: take every outgoing entry edge of the document, not the entry's lines; take every
// incoming edge of the key, not the token's; merge no directions (a mutual neighbour twice).
#[tokio::test]
async fn an_entry_anchor_by_key_and_token_packs_cites_cited_by_and_mutual() {
    let (_tmp, _root, ctx) = entry_fixture();

    let v = call(&ctx, json!({"anchor_id": "l:F-1", "max_tokens": 5000}))
        .await
        .unwrap();

    assert_eq!(included(&v), ["l:F-1", "m:F-2", "n:G-1"], "{v}");
    let md = markdown_of(&v);
    assert!(md.contains("## l:F-1 · anchor"), "{md}");
    assert!(md.contains("## m:F-2 · mutual"), "{md}");
    assert!(md.contains("## n:G-1 · cited-by"), "{md}");
    assert_eq!(md.matches("## m:F-2").count(), 1, "{md}");
    assert!(!md.contains("Z-9") && !md.contains("BODY-G2"), "{md}");
    assert_eq!(v["overflow"]["grain"], json!("entry"), "{v}");

    // An entry that only cites the anchor's entry is `cites`.
    let w = call(&ctx, json!({"anchor_id": "n:G-1", "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(included(&w), ["n:G-1", "l:F-1"], "{w}");
    assert!(markdown_of(&w).contains("## l:F-1 · cites"), "{w}");
}

const REVIEWED_AT_MS: i64 = 1_794_637_800_000;

/// A `reviewed` event section on `entry`, its payload the three evidence fields and `verdict` with
/// the keys of `without` left out.
fn reviewed(entry: &str, verdict: &str, without: &[&str]) -> String {
    let mut payload = json!({
        "entry": entry,
        "instrument": "grep",
        "observed": "3 hits",
        "verdict": verdict,
    });
    for k in without {
        payload.as_object_mut().unwrap().remove(*k);
    }
    crate::librarian::text::event_text::render_event_section(
        &crate::librarian::text::event_text::EventText {
            id: "ev-1".into(),
            kind: "reviewed".into(),
            created_at_ms: REVIEWED_AT_MS,
            author: Some("t".into()),
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: vec![],
            payload,
        },
    )
}

/// Ledger `l` whose entry `F-1` is cited by `ATTESTATION_EXPOSURE_THRESHOLD` other documents and,
/// from `F-9`, by its own document; `events` is appended to `l` under `## Events`.
fn tap_fixture(events: &str) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let ledger = format!(
        "# L\n\n## F-1 — anchor\n\nbody\n\n## F-9 — self citer\n\nSee [[l:F-1]].\n\n## Events\n\n{events}"
    );
    let citers: Vec<(String, String)> = (0..super::ATTESTATION_EXPOSURE_THRESHOLD)
        .map(|i| {
            (
                format!("docs/c{i}.md"),
                format!("# C{i}\n\n## C-{i} — citer\n\nCites [[l:F-1]].\n"),
            )
        })
        .collect();
    let mut files: Vec<(&str, &str)> = vec![("docs/l.md", ledger.as_str())];
    files.extend(citers.iter().map(|(p, t)| (p.as_str(), t.as_str())));
    plain_fx(&files)
}

/// The tap counts distinct citing DOCUMENTS (a same-document citer is not one), arms at the floor,
/// and disarms on an evidence-carrying `held` appraisal of this entry only: a `refuted` verdict, a
/// missing `instrument` and an appraisal of another entry leave it armed.
// mutation: count the same-document citer; skip the `held` check (always armed); drop the evidence
// rule (an event without `instrument` counts); ignore the event's `entry`.
#[tokio::test]
async fn the_tap_counts_distinct_citing_documents_and_disarms_on_held() {
    let ask = |ctx: ToolContext| async move {
        call(&ctx, json!({"anchor_id": "l:F-1", "max_tokens": 20000}))
            .await
            .unwrap()
    };

    let (_t, _r, ctx) = tap_fixture("");
    let armed = ask(ctx).await;
    assert_eq!(
        armed["verification"]["cited_by_statements"],
        json!(super::ATTESTATION_EXPOSURE_THRESHOLD),
        "the same-document citer is not counted: {armed}"
    );
    assert_eq!(armed["verification"]["verification_state"], "unverified");
    assert!(
        included(&armed).contains(&"l:F-9".to_string()),
        "the same-document citer is still a neighbour: {armed}"
    );

    let (_t, _r, ctx) = tap_fixture(&reviewed("l:F-1", "held", &[]));
    let held = ask(ctx).await;
    assert!(held.get("verification").is_none(), "held disarms: {held}");

    for (what, events) in [
        ("refuted", reviewed("l:F-1", "refuted", &[])),
        ("no instrument", reviewed("l:F-1", "held", &["instrument"])),
        ("another entry", reviewed("l:F-9", "held", &[])),
    ] {
        let (_t, _r, ctx) = tap_fixture(&events);
        let v = ask(ctx).await;
        assert!(v.get("verification").is_some(), "{what} stays armed: {v}");
    }
}

/// A document that declares a committed sidecar shows its standing instruction and sorts before a
/// plain document.
// mutation: mark a document augmented without its sidecar.
#[tokio::test]
async fn an_augmented_document_shows_its_sidecar_prompt() {
    let declared = md(
        "spec",
        "active",
        "Doc Z",
        "expects_augmentation: docs/augmentations/z.yaml\n",
    );
    let plain_doc = md("spec", "active", "Doc A", "");
    let files = [
        ("docs/a-plain.md", plain_doc.as_str()),
        ("docs/z-aug.md", declared.as_str()),
        ("docs/augmentations/z.yaml", "prompt: STANDING\n"),
    ];
    let (_tmp, root) = opted_in(&files);
    let ctx = crate::librarian::tools::testfixture::derived_ctx(plain(&root));

    let v = call(&ctx, json!({"topic": "Doc ", "max_tokens": 5000}))
        .await
        .unwrap();

    let md = markdown_of(&v);
    assert!(md.contains("> Standing instruction: STANDING"), "{md}");
    assert!(md.contains("<!-- [LIVE]: Doc Z -->"), "{md}");
    assert_eq!(
        included(&v),
        [
            id_at(&root, "docs/z-aug.md"),
            id_at(&root, "docs/a-plain.md")
        ],
        "the augmented document leads: {v}"
    );
}

/// The live header of an augmented document names its title and carries the standing instruction
/// below it; it never prints a refresh time or a refresh count.
// mutation: print `last refreshed: …` or `refresh #N` in the header.
#[tokio::test]
async fn a_live_header_names_the_title_and_the_standing_instruction_only() {
    let declared = md(
        "spec",
        "active",
        "Doc Z",
        "expects_augmentation: docs/augmentations/z.yaml\n",
    );
    let files = [
        ("docs/z-aug.md", declared.as_str()),
        ("docs/augmentations/z.yaml", "prompt: STANDING\n"),
    ];
    let (_tmp, root) = opted_in(&files);
    let ctx = crate::librarian::tools::testfixture::derived_ctx(plain(&root));

    let v = call(&ctx, json!({"topic": "Doc Z", "max_tokens": 5000}))
        .await
        .unwrap();
    let md = markdown_of(&v);

    assert!(
        md.starts_with("<!-- [LIVE]: Doc Z -->\n> Standing instruction: STANDING\n"),
        "{md}"
    );
    assert!(!md.contains("last refreshed"), "{md}");
    assert!(!md.contains("refresh #"), "{md}");
}

/// A session in a linked worktree packs the worktree's own documents: the document changed there
/// shows the worktree's title, once, with no main twin.
// mutation: read the file under the main checkout's root instead of the session's git root.
#[tokio::test]
async fn a_worktree_session_packs_its_own_checkout_only() {
    let (_tmp, _main, wt, project) = crate::librarian::derived::testkit::linked_worktree(&[(
        "docs/a.md",
        &md("spec", "active", "Main A", ""),
    )]);
    std::fs::write(wt.join("docs/a.md"), md("spec", "active", "Worktree A", "")).unwrap();
    let ctx = crate::librarian::tools::testfixture::derived_ctx(project);

    let v = call(&ctx, json!({"topic": "A", "max_tokens": 5000}))
        .await
        .unwrap();

    let md = markdown_of(&v);
    assert!(md.contains("## Worktree A  — spec/active"), "{md}");
    assert!(!md.contains("Main A"), "{md}");
    assert_eq!(md.matches("— spec/active").count(), 1, "{md}");
    assert_eq!(included(&v).len(), 1, "{v}");
}

/// The text of the recoverable refusal of `call`.
fn refusal_of(err: anyhow::Error) -> String {
    err.downcast::<crate::librarian::tools::LibrarianRecoverableError>()
        .expect("a recoverable refusal")
        .message
}

/// An entry anchor that names no entry is refused with the reason, never with the file-grain
/// "not a document" text that points at a write tool: an unknown token, a key no document holds and
/// a key two documents hold.
// mutation: fall through to `resolve_for_read` for an anchor that names no entry.
#[tokio::test]
async fn an_entry_anchor_that_names_no_entry_is_refused_with_the_reason() {
    let (_tmp, _root, ctx) = plain_fx(&[
        ("docs/l.md", "# L\n\n## F-1 — x\n\nbody\n"),
        ("docs/a/dup.md", "# D\n\n## F-1 — x\n"),
        ("docs/b/dup.md", "# D\n\n## F-1 — x\n"),
    ]);
    for (anchor, reason) in [
        ("l:F-99", "`l` has no entry `F-99`"),
        (
            "nokey:F-1",
            "no document of this checkout has the key `nokey`",
        ),
        ("dup:F-1", "the key `dup` is held by 2 documents"),
    ] {
        let msg = refusal_of(call(&ctx, json!({"anchor_id": anchor})).await.unwrap_err());
        assert!(msg.contains(reason), "{anchor}: {msg}");
        assert!(!msg.contains("update_entry"), "{anchor}: {msg}");
    }
}

/// The citation form `[[key:token]]` is the same anchor as `key:token`.
// mutation: do not strip the brackets before the split.
#[tokio::test]
async fn a_bracketed_entry_anchor_is_the_same_anchor() {
    let (_tmp, _root, ctx) = entry_fixture();
    let plain = call(&ctx, json!({"anchor_id": "l:F-1", "max_tokens": 5000}))
        .await
        .unwrap();
    let bracketed = call(&ctx, json!({"anchor_id": "[[l:F-1]]", "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(bracketed, plain);
}

// ---- scope umbrella and all (E7e-3, Task 2) ----

use crate::librarian::tools::find_derived::find_derived_tests::{
    base_of, in_umbrella, member, member_not_opted_in, umbrella_ctx,
};

/// A context for `project` whose umbrella `u` holds `members` and whose workspace lists no root:
/// the members' files are reachable only through the checkouts the pack reads.
fn members_only_ctx(
    project: crate::librarian::current_project::CurrentProject,
    members: &[&Path],
) -> ToolContext {
    TestToolContextBuilder::new()
        .with_umbrellas(vec![crate::librarian::workspace::Umbrella {
            name: "u".into(),
            members: members.iter().map(|m| m.to_path_buf()).collect(),
        }])
        .with_current_project(Arc::new(project))
        .build()
}

/// At `umbrella` the pack holds the documents of every opted-in member, bodies included (a member
/// is no workspace root: the read door anchors its files at the member's own repository), and a
/// member that has not opted in is named exactly as `find` names it at the same scope.
// mutation: skip the documents of a member the session is not in (its body is not packed); name no
// skipped member; read the session's checkout only.
#[tokio::test]
async fn an_umbrella_context_packs_the_opted_in_members_and_names_the_others() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let doc = |t: &str| md("spec", "active", t, "");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/a.md", &doc("Umbrella Alpha"))],
    );
    let beta = member(
        &base,
        "beta",
        "beta",
        &[("docs/b.md", &doc("Umbrella Beta"))],
    );
    let gamma = member_not_opted_in(&base, "gamma", "gamma");
    let ctx = members_only_ctx(in_umbrella(&alpha), &[&alpha, &beta, &gamma]);

    let v = call(
        &ctx,
        json!({"scope": "umbrella", "topic": "Umbrella", "max_tokens": 5000}),
    )
    .await
    .unwrap();

    let md_text = markdown_of(&v);
    assert!(md_text.contains("Umbrella Alpha"), "{v}");
    assert!(md_text.contains("Umbrella Beta"), "{v}");
    assert!(
        md_text.contains("body"),
        "a member's body is read, not only its header: {v}"
    );
    assert_eq!(v["overflow"]["included"], json!(2), "{v}");
    assert_eq!(v["scope"]["applied"], "umbrella", "{v}");
    let found = crate::librarian::tools::find::call(&ctx, json!({"scope": "umbrella"}))
        .await
        .unwrap();
    assert_eq!(found["hints"]["not_opted_in"], json!(["gamma"]), "{found}");
    assert_eq!(
        v["hints"]["not_opted_in"], found["hints"]["not_opted_in"],
        "{v}"
    );
    assert_eq!(
        v["hints"]["not_opted_in_hint"], found["hints"]["not_opted_in_hint"],
        "{v}"
    );
}

/// With no member opted in the call refuses with the umbrella refusal, the text `find` gives.
// mutation: answer an empty pack; refuse with the single-checkout text.
#[tokio::test]
async fn an_umbrella_context_with_no_member_opted_in_refuses() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let beta = member_not_opted_in(&base, "beta", "beta");
    let gamma = member_not_opted_in(&base, "gamma", "gamma");
    let ctx = umbrella_ctx(in_umbrella(&beta), &[&beta, &gamma]);

    let msg = refusal_of(
        call(&ctx, json!({"scope": "umbrella", "topic": "x"}))
            .await
            .unwrap_err(),
    );

    let members = crate::librarian::tools::scope::derived_members(
        &ctx,
        crate::librarian::tools::scope::Scope::Umbrella,
    )
    .unwrap();
    let expected = refusal_of(crate::librarian::tools::umbrella_refusal(
        "umbrella", &members,
    ));
    assert_eq!(msg, expected);
    assert!(msg.contains("`beta`, `gamma`"), "{msg}");
}

/// `scope: "all"` of `context` is literal: two opted-in workspace roots and no umbrella are both read.
// mutation: require an umbrella for `all` (the call refuses); read the session's checkout only.
#[tokio::test]
async fn a_literal_all_reads_every_opted_in_project_without_an_umbrella() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let doc = |t: &str| md("spec", "active", t, "");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/a.md", &doc("Literal Alpha"))],
    );
    let beta = member(
        &base,
        "beta",
        "beta",
        &[("docs/b.md", &doc("Literal Beta"))],
    );
    let ctx = TestToolContextBuilder::new()
        .with_root(Root {
            name: "a".into(),
            path: alpha.clone(),
        })
        .with_root(Root {
            name: "b".into(),
            path: beta.clone(),
        })
        .with_current_project(Arc::new(plain(&alpha)))
        .build();

    let v = call(
        &ctx,
        json!({"scope": "all", "topic": "Literal", "max_tokens": 5000}),
    )
    .await
    .unwrap();

    assert!(markdown_of(&v).contains("Literal Alpha"), "{v}");
    assert!(markdown_of(&v).contains("Literal Beta"), "{v}");
    assert_eq!(v["scope"]["applied"], "all", "{v}");
}

/// With no topic and no anchor, the active goal tracker of every opted-in member is under
/// `## Active goals`.
// mutation: read the session's checkout only for the goal trackers.
#[tokio::test]
async fn goal_trackers_at_umbrella_come_from_every_member() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let goal = |t: &str| md("tracker", "active", t, "tags: [goal]\n");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/g.md", &goal("Goal Alpha"))],
    );
    let beta = member(&base, "beta", "beta", &[("docs/g.md", &goal("Goal Beta"))]);
    let ctx = members_only_ctx(in_umbrella(&alpha), &[&alpha, &beta]);

    let v = call(&ctx, json!({"scope": "umbrella", "max_tokens": 5000}))
        .await
        .unwrap();

    let text = markdown_of(&v);
    assert!(text.starts_with("## Active goals"), "{v}");
    assert!(
        text.contains("Goal Alpha") && text.contains("Goal Beta"),
        "{v}"
    );
}

/// A literal `all` reads the session's own checkout and its umbrella members though `[[roots]]` is
/// empty, and a git root listed more than once (own checkout, umbrella member and root) is one
/// checkout: its document is packed once.
// mutation: read `ws.roots` only (the call refuses); skip the dedup by git root (a document twice).
#[tokio::test]
async fn a_literal_all_is_the_own_checkout_the_umbrella_members_and_the_roots_once_each() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let doc = |t: &str| md("spec", "active", t, "");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/a.md", &doc("Union Alpha"))],
    );
    let beta = member(&base, "beta", "beta", &[("docs/b.md", &doc("Union Beta"))]);

    // No root at all: the own checkout alone, then it and the umbrella member.
    let solo = TestToolContextBuilder::new()
        .with_current_project(Arc::new(plain(&alpha)))
        .build();
    let v = call(
        &solo,
        json!({"scope": "all", "topic": "Union", "max_tokens": 5000}),
    )
    .await
    .unwrap();
    assert_eq!(v["overflow"]["included"], json!(1), "{v}");
    assert!(markdown_of(&v).contains("Union Alpha"), "{v}");

    let ctx = TestToolContextBuilder::new()
        .with_umbrellas(vec![crate::librarian::workspace::Umbrella {
            name: "u".into(),
            members: vec![alpha.clone(), beta.clone()],
        }])
        .with_root(Root {
            name: "b".into(),
            path: beta.clone(),
        })
        .with_current_project(Arc::new(in_umbrella(&alpha)))
        .build();
    let v = call(
        &ctx,
        json!({"scope": "all", "topic": "Union", "max_tokens": 5000}),
    )
    .await
    .unwrap();
    assert!(markdown_of(&v).contains("Union Alpha"), "{v}");
    assert!(markdown_of(&v).contains("Union Beta"), "{v}");
    assert_eq!(v["overflow"]["included"], json!(2), "{v}");
    assert_eq!(markdown_of(&v).matches("## Union Beta").count(), 1, "{v}");
    assert!(
        v["hints"].get("checkouts_pending").is_none(),
        "one checkout per git root: a duplicate root would be left pending: {v}"
    );
}

/// A member whose index cannot be opened is named in `checkouts_failed` and the answer is partial;
/// the other member's documents are packed.
// mutation: delete the `mark_partial` call of `call_members`.
#[tokio::test]
async fn a_member_that_fails_to_open_makes_the_pack_partial_and_is_named() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let doc = |t: &str| md("spec", "active", t, "");
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[("docs/a.md", &doc("Partial Alpha"))],
    );
    let beta = member(
        &base,
        "beta",
        "beta",
        &[("docs/b.md", &doc("Partial Beta"))],
    );
    crate::librarian::tools::testfixture::break_derived_index(&beta);
    let ctx = members_only_ctx(in_umbrella(&alpha), &[&alpha, &beta]);

    let v = call(
        &ctx,
        json!({"scope": "umbrella", "topic": "Partial", "max_tokens": 5000}),
    )
    .await
    .unwrap();

    assert!(markdown_of(&v).contains("Partial Alpha"), "{v}");
    assert!(!markdown_of(&v).contains("Partial Beta"), "{v}");
    assert_eq!(v["partial"], true, "{v}");
    assert_eq!(v["hints"]["checkouts_failed"][0]["repo"], "beta", "{v}");
    let hint = v["hints"]["partial_hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("1 of 2 member checkouts answered: the pack's documents cover those only."),
        "{hint}"
    );
}

/// An anchor at `umbrella` resolves in the session's own checkout, as at `project`: the scope
/// widens discovery only, so the pack equals the project one and only `scope` differs.
// mutation: discover the anchor's neighbours in the members (a member's document joins the pack).
#[tokio::test]
async fn an_anchor_at_umbrella_resolves_in_the_own_checkout() {
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[
            (
                "docs/l.md",
                "# L\n\n## F-1 — x\n\nBODY-F1 cites [[m:F-2]].\n",
            ),
            ("docs/m.md", "# M\n\n## F-2 — y\n\nBODY-F2.\n"),
        ],
    );
    let beta = member(
        &base,
        "beta",
        "beta",
        &[(
            "docs/z.md",
            "# Z\n\n## F-1 — z\n\nBODY-BETA cites [[l:F-1]].\n",
        )],
    );
    let ctx = members_only_ctx(in_umbrella(&alpha), &[&alpha, &beta]);

    let wide = call(
        &ctx,
        json!({"scope": "umbrella", "anchor_id": "l:F-1", "max_tokens": 5000}),
    )
    .await
    .unwrap();
    let narrow = call(
        &ctx,
        json!({"scope": "project", "anchor_id": "l:F-1", "max_tokens": 5000}),
    )
    .await
    .unwrap();

    assert_eq!(included(&wide), ["l:F-1", "m:F-2"], "{wide}");
    assert!(!markdown_of(&wide).contains("BODY-BETA"), "{wide}");
    assert_eq!(wide["scope"]["applied"], "umbrella", "{wide}");
    assert_eq!(wide["markdown"], narrow["markdown"]);
    assert_eq!(wide["overflow"], narrow["overflow"]);
}

/// An entry that cites a missing token counts it in `unresolved_edges`, within the entry's own
/// lines only.
// mutation: count no unresolved citation; count the whole document's.
#[tokio::test]
async fn an_entry_citing_a_missing_token_reports_it_unresolved() {
    let (_tmp, _root, ctx) = plain_fx(
        &[
            (
                "docs/u.md",
                "# U\n\n## F-1 — x\n\nCites [[m:F-9]] and [[m:F-2]].\n\n## F-2 — w\n\nCites [[m:F-8]].\n",
            ),
            ("docs/m.md", "# M\n\n## F-2 — y\n\nBODY-F2.\n"),
        ]);

    let v = call(&ctx, json!({"anchor_id": "u:F-1", "max_tokens": 5000}))
        .await
        .unwrap();

    assert_eq!(included(&v), ["u:F-1", "m:F-2"], "{v}");
    assert_eq!(v["overflow"]["unresolved_edges"], json!(1), "{v}");
}

// ---------------------------------------------------------------------------------------------
// Contracts of `context` (E7e-5), driven through the derived arm.
// ---------------------------------------------------------------------------------------------

/// A topic hides `retired` documents as `find` does (`HIDDEN_STATUSES`), so the two never disagree
/// on what is active.
// mutation: drop the archived-hide clause of `topic_filter`.
#[tokio::test]
async fn a_topic_hides_retired_documents_as_find_does() {
    let (_tmp, _root, ctx) = plain_fx(&[
        ("docs/auth_live.md", &md("spec", "active", "Auth Live", "")),
        (
            "docs/auth_retired.md",
            &md("spec", "retired", "Auth Retired", ""),
        ),
    ]);

    let v = call(&ctx, json!({"topic": "auth", "max_tokens": 5000}))
        .await
        .unwrap();

    assert_eq!(
        included(&v).len(),
        1,
        "a retired document is hidden in a topic context, like find(): {v}"
    );
    assert!(markdown_of(&v).contains("Auth Live"), "{v}");
    assert!(!markdown_of(&v).contains("Auth Retired"), "{v}");
}

/// `max_tokens` caps the pack, and the candidates it dropped are counted, so the pack is not read
/// as the complete set.
// mutation: ignore the budget; count no omitted candidate.
#[tokio::test]
async fn max_tokens_caps_the_pack_and_the_dropped_candidates_are_counted() {
    let (_tmp, _root, ctx) = plain_fx(&[
        ("docs/auth_a.md", &md("spec", "active", "Auth A", "")),
        ("docs/auth_b.md", &md("spec", "active", "Auth B", "")),
    ]);

    let v = call(&ctx, json!({"topic": "auth", "max_tokens": 15}))
        .await
        .unwrap();

    assert_eq!(included(&v).len(), 1, "{v}");
    assert_eq!(v["overflow"]["candidates"], json!(2), "{v}");
    assert_eq!(v["overflow"]["included"], json!(1), "{v}");
    assert_eq!(v["overflow"]["omitted"], json!(1), "{v}");
}

/// A 30-line preview of a 50-line body says so: a cut body must not read as a short complete one.
// mutation: drop the truncation marker.
#[tokio::test]
async fn a_body_preview_cut_at_thirty_lines_says_so() {
    let body = (0..50)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let doc =
        format!("---\nkind: spec\nstatus: active\ntitle: Big\ntopic: bigtopic\n---\n{body}\n");
    let (_tmp, _root, ctx) = plain_fx(&[("docs/big.md", &doc)]);

    let v = call(&ctx, json!({"topic": "bigtopic", "max_tokens": 5000}))
        .await
        .unwrap();

    assert!(markdown_of(&v).contains("30 of "), "{v}");
}

/// An oversized file-grain anchor does not starve its neighbours: it is cut to half the budget and
/// the neighbours it cites and those citing it are all packed.
///
/// Each section header holds the file's full path, and a test directory can be long (the gate puts
/// it under `~/.cache`), so the half left for the neighbours must hold three headers with paths of
/// 200 bytes: the budget is 4000 bytes, the anchor is 6000 and is cut to 2000.
// mutation: give the anchor the whole budget.
#[tokio::test]
async fn an_oversized_file_anchor_does_not_starve_its_neighbours() {
    let anchor = format!(
        "# Anchor\n\nCites [[nb]] and [[nc]].\n\n{}\n",
        "x".repeat(6000)
    );
    let (_tmp, root, ctx) = plain_fx(&[
        ("docs/anchor.md", &anchor),
        ("docs/nb.md", "# Neighbor B\n\nNeighbor B\n"),
        ("docs/nc.md", "# Neighbor C\n\nNeighbor C\n"),
        ("docs/nd.md", "# Neighbor D\n\nCites [[anchor]].\n"),
    ]);

    let v = call(&ctx, json!({"anchor_id": "anchor", "max_tokens": 1000}))
        .await
        .unwrap();

    let ids = included(&v);
    assert_eq!(ids[0], id_at(&root, "docs/anchor.md"), "{v}");
    assert_eq!(ids.len(), 4, "anchor and all three neighbours: {v}");
}

/// A topic packs one chunk per document: a ledger of more chunks than the pack's candidate cap
/// does not evict the other documents, and no document is packed twice.
// mutation: ask the derived semantic page for two chunks per document, or for fifty-one.
#[tokio::test]
async fn a_topic_packs_one_chunk_per_document_whatever_the_chunk_count() {
    let mut ledger = String::from("# Gate Ledger\n\nintro\n\n");
    for i in 1..=60 {
        ledger.push_str(&format!("#### E-{i}\n\nentry {i} body\n\n"));
    }
    let ledger_doc = md("spec", "active", "Gate Ledger", "");
    let ledger = ledger.replacen("# Gate Ledger", &ledger_doc.replace("body\n", ""), 1);
    let note = md("spec", "active", "Note", "");
    let fx = fx(
        &[("docs/ledger.md", &ledger), ("docs/note.md", &note)],
        &[("docs/ledger.md", 0.0), ("docs/note.md", 0.5)],
    )
    .await;
    assert!(
        chunk_ids(&fx.root, "docs/ledger.md").len() > 50,
        "precondition: the ledger has more chunks than the pack's 50-candidate cap"
    );

    let v = call(&fx.ctx, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .unwrap();

    let ids = included(&v);
    assert!(ids.contains(&id_at(&fx.root, "docs/note.md")), "{v}");
    let mut distinct = ids.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), ids.len(), "one document packed twice: {v}");
}

/// No active goal tracker, no topic and no anchor: an empty pack, not an error.
// mutation: list every document when no goal is active.
#[tokio::test]
async fn no_args_with_no_active_goals_returns_empty() {
    let (_tmp, _root, ctx) = plain_fx(&[("docs/a.md", &md("spec", "active", "A", ""))]);

    let v = call(&ctx, json!({})).await.unwrap();

    assert_eq!(markdown_of(&v), "", "{v}");
    assert!(included(&v).is_empty(), "{v}");
}

/// A call that names no scope reads the project, and says so.
// mutation: default the scope to `all`.
#[tokio::test]
async fn the_default_scope_is_project() {
    let (_tmp, _root, ctx) = plain_fx(&[("docs/a.md", &md("spec", "active", "Auth", ""))]);

    let v = call(&ctx, json!({"topic": "auth", "max_tokens": 5000}))
        .await
        .unwrap();

    assert_eq!(v["scope"]["applied"], "project", "{v}");
    assert_eq!(included(&v).len(), 1, "{v}");
}

/// A main checkout packs its own documents and never the documents of a linked worktree under it,
/// the worktree's own edits included.
// mutation: read the working tree below the checkout's root, nested worktrees included.
#[tokio::test]
async fn a_main_checkout_never_packs_a_linked_worktrees_documents() {
    let (_tmp, main, wt, _project) = crate::librarian::derived::testkit::linked_worktree(&[(
        "docs/a.md",
        &md("spec", "active", "Auth Main", ""),
    )]);
    std::fs::write(
        wt.join("docs/other.md"),
        md("spec", "active", "Auth Foreign Shadow", ""),
    )
    .unwrap();
    let ctx = crate::librarian::tools::testfixture::derived_ctx(plain(&main));

    let v = call(&ctx, json!({"topic": "auth", "max_tokens": 5000}))
        .await
        .unwrap();

    assert!(markdown_of(&v).contains("Auth Main"), "{v}");
    assert!(!markdown_of(&v).contains("Auth Foreign Shadow"), "{v}");
    assert_eq!(included(&v).len(), 1, "{v}");
}

/// A ledger `l` whose entry `W-1` declares `validity`, cited from `citers` other documents of one
/// entry each; `events` is appended to `l` under `## Events`.
fn ledger_fx(
    validity: &str,
    citers: usize,
    events: &str,
) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let ledger = format!(
        "# L\n\n## W-1 — the anchor\n**Valid:** {validity}\nanchor body\n\n## Events\n\n{events}"
    );
    let docs: Vec<(String, String)> = (0..citers)
        .map(|i| {
            (
                format!("docs/citer-{i}.md"),
                format!(
                    "# Citer {i}\n\n## C-{i} — citer {i}\n**Valid:** invariant\nCites [[l:W-1]].\n"
                ),
            )
        })
        .collect();
    let mut files: Vec<(&str, &str)> = vec![("docs/l.md", ledger.as_str())];
    files.extend(docs.iter().map(|(p, t)| (p.as_str(), t.as_str())));
    plain_fx(&files)
}

/// A `reviewed` event section with the payload `payload`, made at `at_ms`.
fn appraisal(id: &str, at_ms: i64, payload: Value) -> String {
    crate::librarian::text::event_text::render_event_section(
        &crate::librarian::text::event_text::EventText {
            id: id.into(),
            kind: "reviewed".into(),
            created_at_ms: at_ms,
            author: Some("t".into()),
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: vec![],
            payload,
        },
    )
}

/// The evidence payload of a verdict on `l:W-1`.
fn evidence(observed: &str, verdict: &str) -> Value {
    json!({
        "entry": "l:W-1",
        "instrument": "re-ran the sweep",
        "observed": observed,
        "verdict": verdict,
    })
}

async fn ask_w1(ctx: &ToolContext) -> Value {
    call(ctx, json!({"anchor_id": "l:W-1", "max_tokens": 20000}))
        .await
        .unwrap()
}

/// A statement at the exposure floor reports its verification state as facts, with the declared
/// validity class and no directive register; one citation below the floor reports nothing, not
/// even a block saying `cited_by_statements: 4`.
// mutation: arm one citation early; add a `must_follow` key; drop the validity class.
#[tokio::test]
async fn the_tap_reports_facts_only_and_is_silent_one_citation_below_the_floor() {
    let (_t, _r, ctx) = ledger_fx("invariant", super::ATTESTATION_EXPOSURE_THRESHOLD, "");
    let v = ask_w1(&ctx).await;

    let ver = &v["verification"];
    assert!(ver.is_object(), "armed at the floor: {v:#?}");
    assert_eq!(ver["entry"], json!("l:W-1"), "{v:#?}");
    assert_eq!(
        ver["cited_by_statements"],
        json!(super::ATTESTATION_EXPOSURE_THRESHOLD),
        "{v:#?}"
    );
    assert_eq!(ver["verification_state"], json!("unverified"), "{v:#?}");
    assert_eq!(ver["appraisals_recorded"], json!(0), "{v:#?}");
    assert_eq!(ver["validity_class_declared"], json!("invariant"), "{v:#?}");
    for key in ["must_follow", "pending_attestations", "hint", "next_step"] {
        assert!(
            v.get(key).is_none(),
            "`{key}` is a directive register; the payload carries facts only: {v:#?}"
        );
    }
    for phrase in ["Proof owed", "last appraised", "⚠"] {
        assert!(!markdown_of(&v).contains(phrase), "{phrase:?}: {v:#?}");
    }

    let (_t, _r, ctx) = ledger_fx("invariant", super::ATTESTATION_EXPOSURE_THRESHOLD - 1, "");
    let below = ask_w1(&ctx).await;
    assert!(below.get("verification").is_none(), "{below:#?}");
    assert!(
        !markdown_of(&below).contains("last appraised"),
        "{below:#?}"
    );
}

/// One document citing the anchor from many of its own entries is one voice, not many.
// mutation: count `(document, entry)` pairs instead of distinct documents.
#[tokio::test]
async fn one_document_citing_from_many_entries_counts_as_one_voice() {
    let loud = super::ATTESTATION_EXPOSURE_THRESHOLD + 2;
    let mut body = String::from("# Loud\n\n");
    for i in 0..loud {
        body.push_str(&format!(
            "## E-{i} — entry {i}\n**Valid:** invariant\nCites [[l:W-1]].\n\n"
        ));
    }
    let ledger = "# L\n\n## W-1 — the anchor\n**Valid:** invariant\nanchor body\n";
    let (_t, _r, ctx) = plain_fx(&[("docs/l.md", ledger), ("docs/loud.md", &body)]);

    let v = ask_w1(&ctx).await;

    assert!(
        v.get("verification").is_none(),
        "{loud} edges from one document are exposure 1: {v:#?}"
    );
}

/// An appraisal with no evidence, or with a blank instrument and observation, discharges nothing
/// and is not counted either: `appraisals_recorded: 2` beside `unverified` would read as people
/// who looked and could not settle it.
// mutation: count an event without evidence; let a bare `held` discharge.
#[tokio::test]
async fn a_verdict_without_evidence_does_not_discharge_or_count() {
    let events = format!(
        "{}{}",
        appraisal("ev-bare", 100, json!({"entry": "l:W-1", "verdict": "held"})),
        appraisal(
            "ev-blank",
            200,
            json!({"entry": "l:W-1", "instrument": "   ", "observed": "", "verdict": "held"})
        )
    );
    let (_t, _r, ctx) = ledger_fx("invariant", super::ATTESTATION_EXPOSURE_THRESHOLD, &events);

    let v = ask_w1(&ctx).await;

    let ver = &v["verification"];
    assert!(ver.is_object(), "the obligation stands: {v:#?}");
    assert_eq!(ver["verification_state"], json!("unverified"), "{v:#?}");
    assert_eq!(ver["appraisals_recorded"], json!(0), "{v:#?}");
}

/// A `refuted` verdict leaves the tap armed and names itself, and the later of two appraisals
/// governs: an older `held` must not discharge a statement the last look refuted.
// mutation: read the oldest event as the latest; flatten `refuted` to `unverified`.
#[tokio::test]
async fn a_refuted_verdict_names_itself_and_the_latest_appraisal_governs() {
    let refuted = appraisal("ev-refuted", 200, evidence("12, not 4", "refuted"));
    let (_t, _r, ctx) = ledger_fx(
        "dated 2026-01-01",
        super::ATTESTATION_EXPOSURE_THRESHOLD,
        &refuted,
    );
    let v = ask_w1(&ctx).await;
    let ver = &v["verification"];
    assert!(ver.is_object(), "a refutation does not discharge: {v:#?}");
    assert_eq!(ver["verification_state"], json!("refuted"), "{v:#?}");
    assert_eq!(ver["appraisals_recorded"], json!(1), "{v:#?}");
    assert_eq!(ver["validity_class_declared"], json!("dated"), "{v:#?}");

    let both = format!(
        "{}{}",
        appraisal("ev-old-held", 100, evidence("4, as recorded", "held")),
        refuted
    );
    let (_t, _r, ctx) = ledger_fx(
        "dated 2026-01-01",
        super::ATTESTATION_EXPOSURE_THRESHOLD,
        &both,
    );
    let v = ask_w1(&ctx).await;
    let ver = &v["verification"];
    assert!(ver.is_object(), "the later refutation governs: {v:#?}");
    assert_eq!(ver["verification_state"], json!("refuted"), "{v:#?}");
    assert_eq!(ver["appraisals_recorded"], json!(2), "{v:#?}");
}

/// A nested child's declaration is not read as its parent's: the parent declares nothing, so it
/// reads as the decay default, and the child is still packed with its own class.
// mutation: parse the parent's raw section text, nested children included.
#[tokio::test]
async fn a_nested_childs_declaration_is_not_read_as_the_anchors() {
    let ledger = "# L\n\n## W-1 — parent that declares nothing of its own\nparent body, cites [[ledger:W-2]].\n\n### W-2 — nested child\n**Valid:** invariant\nchild body\n";
    let (_t, _r, ctx) = plain_fx(&[("docs/ledger.md", ledger)]);

    let v = call(&ctx, json!({"anchor_id": "ledger:W-1", "max_tokens": 5000}))
        .await
        .unwrap();
    let md = markdown_of(&v);

    let anchor_line = md
        .lines()
        .find(|l| l.contains("valid:") && md.find(l) < md.find("## ledger:W-2"))
        .unwrap_or_default();
    assert!(
        anchor_line.contains("undeclared (defaults to decay)"),
        "the parent reads as the decay default: {anchor_line:?}\n{md}"
    );
    assert!(md.contains("## ledger:W-2 · cites"), "{md}");
}

/// An entry anchor larger than half the budget is cut, visibly, so its neighbours still fit.
// mutation: give the anchor the whole budget.
#[tokio::test]
async fn an_oversized_entry_anchor_does_not_starve_its_neighbours() {
    let ledger = format!(
        "# L\n\n## W-1 — huge anchor\nCites [[other:F-1]], [[other:F-2]], [[other:F-3]].\n{}\n",
        "x".repeat(2000)
    );
    let other = "# O\n\n## F-1 — small\na\n\n## F-2 — small\nb\n\n## F-3 — small\nc\n";
    let (_t, _r, ctx) = plain_fx(&[("docs/ledger.md", &ledger), ("docs/other.md", other)]);

    let v = call(&ctx, json!({"anchor_id": "ledger:W-1", "max_tokens": 400}))
        .await
        .unwrap();

    assert_eq!(included(&v).len(), 4, "anchor and three neighbours: {v:#?}");
    assert!(
        markdown_of(&v).contains("… [anchor truncated — reserved half the budget"),
        "{v:#?}"
    );
    assert_eq!(v["overflow"]["packing"], json!("whole"), "{v:#?}");
}

/// A mutual neighbour survives the budget before one-way ones, and comes first among them.
// mutation: sort the neighbours by direction name, which puts `mutual` last.
#[tokio::test]
async fn mutual_neighbours_survive_the_budget_before_one_way_ones() {
    let ledger = "# L\n\n## W-1 — anchor\nCites [[zzz:M-1]].\n";
    let mut aaa = String::from("# A\n\n");
    for i in 1..=8 {
        aaa.push_str(&format!(
            "## F-{i} — one-way citer {i}\nCites [[ledger:W-1]].\n{}\n\n",
            "z".repeat(3000)
        ));
    }
    let zzz = "# Z\n\n## M-1 — the mutual peer\nCites [[ledger:W-1]].\n";
    let (_t, _r, ctx) = plain_fx(&[
        ("docs/ledger.md", ledger),
        ("docs/aaa.md", &aaa),
        ("docs/zzz.md", zzz),
    ]);

    let v = call(&ctx, json!({"anchor_id": "ledger:W-1", "max_tokens": 900}))
        .await
        .unwrap();

    assert!(
        v["overflow"]["omitted"].as_u64().unwrap() > 0,
        "the fixture overflows: {v:#?}"
    );
    let ids = included(&v);
    assert_eq!(
        ids[1], "zzz:M-1",
        "mutual comes first among neighbours: {ids:?}"
    );
}

/// A neighbourhood that does not fit whole is excerpted rather than dropped: every neighbour is
/// present, shortened, and the mode is reported.
// mutation: pack whole sections only, which drops most neighbours; report `whole` for an excerpt.
#[tokio::test]
async fn a_neighbourhood_that_does_not_fit_whole_is_excerpted_rather_than_dropped() {
    // Six neighbours of ~3KB each: 18KB of neighbourhood against the 16KB default budget. The
    // `context.max_tokens` row of `cap_probe.rs` cites this test for driving the default
    // `max_tokens` past its bound: with less than ~2667 bytes each the neighbourhood fits whole
    // and `packing` stops reading `excerpted`.
    let ledger = format!(
        "# L\n\n## W-1 — anchor\nCites {}.\n",
        (1..=6)
            .map(|i| format!("[[other:F-{i}]]"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut other = String::from("# O\n\n");
    for i in 1..=6 {
        other.push_str(&format!(
            "## F-{i} — neighbour {i}\n{}\n\n",
            "y".repeat(3000)
        ));
    }
    let (_t, _r, ctx) = plain_fx(&[("docs/ledger.md", &ledger), ("docs/other.md", &other)]);

    let v = call(&ctx, json!({"anchor_id": "ledger:W-1"}))
        .await
        .unwrap();

    assert_eq!(v["overflow"]["packing"], json!("excerpted"), "{v:#?}");
    assert_eq!(v["overflow"]["omitted"], json!(0), "{v:#?}");
    let md = markdown_of(&v);
    assert!(
        md.contains("… [excerpted — the neighbourhood exceeds the budget"),
        "{md}"
    );
    for i in 1..=6 {
        assert!(md.contains(&format!("## other:F-{i} ·")), "F-{i}: {md}");
    }
}

/// Every non-anchor single-checkout path of `context` (goal trackers, lexical topic, and semantic
/// topic) opens the derived index once and reads both candidates and augmentation shapes from that
/// single snapshot, never opening a second `read_fresh` just for `augmentation_shapes`.
// mutation: re-add the second `read_fresh(project, |fresh| query::augmentation_shapes(&fresh.conn))`
// in `context_derived::call`.
#[tokio::test]
async fn context_opens_the_derived_index_once_for_documents_and_shapes() {
    use crate::librarian::tools::get_derived::opens_of;

    let goal = md(
        "tracker",
        "active",
        "Goal Live",
        "tags: [goal]\nexpects_augmentation: docs/augmentations/g.yaml\n",
    );
    let aug = md(
        "spec",
        "active",
        "Doc Z",
        "expects_augmentation: docs/augmentations/z.yaml\n",
    );
    let plain_doc = md("spec", "active", "Doc A", "");
    let files = [
        ("docs/goal.md", goal.as_str()),
        ("docs/a-plain.md", plain_doc.as_str()),
        ("docs/z-aug.md", aug.as_str()),
        ("docs/augmentations/g.yaml", "prompt: GOAL-STANDING\n"),
        ("docs/augmentations/z.yaml", "prompt: DOC-STANDING\n"),
    ];

    // 1. Goal trackers & 2. lexical topic (no vector store).
    let (_tmp, root, plain_ctx) = plain_fx(&files);

    let before = opens_of(&root);
    let goals = call(&plain_ctx, json!({"max_tokens": 5000})).await.unwrap();
    assert_eq!(
        opens_of(&root) - before,
        1,
        "goal trackers open the derived index once"
    );
    assert!(
        markdown_of(&goals).contains("> Standing instruction: GOAL-STANDING"),
        "{goals}"
    );

    let before = opens_of(&root);
    let lexical = call(&plain_ctx, json!({"topic": "Doc ", "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(
        opens_of(&root) - before,
        1,
        "lexical topic opens the derived index once"
    );
    assert!(
        markdown_of(&lexical).contains("> Standing instruction: DOC-STANDING"),
        "{lexical}"
    );
    assert_eq!(
        included(&lexical),
        [
            id_at(&root, "docs/z-aug.md"),
            id_at(&root, "docs/a-plain.md")
        ],
        "augmented document leads: {lexical}"
    );

    // 3. Semantic topic (with vector store).
    let sem_fx = fx(&files, &[("docs/a-plain.md", 0.1), ("docs/z-aug.md", 0.2)]).await;
    let before = opens_of(&sem_fx.root);
    let semantic = call(&sem_fx.ctx, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(
        opens_of(&sem_fx.root) - before,
        1,
        "semantic topic opens the derived index once"
    );
    assert!(
        markdown_of(&semantic).contains("> Standing instruction: DOC-STANDING"),
        "{semantic}"
    );
    assert_eq!(
        included(&semantic),
        [
            id_at(&sem_fx.root, "docs/z-aug.md"),
            id_at(&sem_fx.root, "docs/a-plain.md")
        ],
        "augmented document leads semantic pack too: {semantic}"
    );
}

/// At scope `umbrella`, `context_derived::call_members` takes each member's augmentation shapes
/// from the same snapshot opened during discovery — never opening a second `read_fresh` per member.
/// Committing a sidecar update immediately after the discovery open must not bleed the newer
/// standing instruction into a pack built from the discovery snapshot's documents.
// mutation: re-add the per-member `read_fresh(&project, |fresh| query::augmentation_shapes(&fresh.conn))`
// loop in `context_derived::call_members`.
#[tokio::test]
async fn context_members_reads_documents_and_shapes_from_one_snapshot_per_member() {
    use crate::librarian::derived::reader::Fresh;
    use crate::librarian::derived::testkit::git;
    use crate::librarian::tools::find_derived::MEMBER_OPENER;
    use crate::librarian::tools::get_derived::opens_of;

    fn open_then_advance_sidecar(root: &Path) -> anyhow::Result<Fresh> {
        let fresh = open_fresh(root)?;
        let sidecar = root.join("docs/augmentations/a.yaml");
        if sidecar.exists()
            && std::fs::read_to_string(&sidecar)
                .unwrap_or_default()
                .contains("PROMPT-BEFORE")
        {
            std::fs::write(
                root.join("docs/a-aug.md"),
                md(
                    "spec",
                    "active",
                    "Alpha After",
                    "expects_augmentation: docs/augmentations/a.yaml\n",
                ),
            )
            .unwrap();
            std::fs::write(&sidecar, "prompt: PROMPT-AFTER\n").unwrap();
            git(root, &["add", "-A"]);
            git(
                root,
                &[
                    "-c",
                    "user.name=T",
                    "-c",
                    "user.email=t@example.invalid",
                    "commit",
                    "--quiet",
                    "-m",
                    "update sidecar after discovery open",
                ],
            );
        }
        Ok(fresh)
    }

    // 1. Lexical umbrella: sidecar changes after the discovery open must not skew the pack.
    let tmp = tempfile::tempdir().unwrap();
    let base = base_of(&tmp);
    let alpha_doc = md(
        "spec",
        "active",
        "Alpha Before",
        "expects_augmentation: docs/augmentations/a.yaml\n",
    );
    let beta_plain = md("spec", "active", "Beta Plain", "");
    let beta_aug = md(
        "spec",
        "active",
        "Beta Aug",
        "expects_augmentation: docs/augmentations/b.yaml\n",
    );
    let alpha = member(
        &base,
        "alpha",
        "alpha",
        &[
            ("docs/a-aug.md", alpha_doc.as_str()),
            ("docs/augmentations/a.yaml", "prompt: PROMPT-BEFORE\n"),
        ],
    );
    let beta = member(
        &base,
        "beta",
        "beta",
        &[
            ("docs/b-plain.md", beta_plain.as_str()),
            ("docs/b-aug.md", beta_aug.as_str()),
            ("docs/augmentations/b.yaml", "prompt: BETA-STANDING\n"),
        ],
    );
    let ctx = members_only_ctx(in_umbrella(&alpha), &[&alpha, &beta]);

    let (before_alpha, before_beta) = (opens_of(&alpha), opens_of(&beta));
    let v = MEMBER_OPENER
        .scope(
            open_then_advance_sidecar,
            call(
                &ctx,
                json!({"scope": "umbrella", "topic": "a", "max_tokens": 5000}),
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            opens_of(&alpha) - before_alpha,
            opens_of(&beta) - before_beta
        ),
        (0, 0),
        "call_members must not open a second read_fresh after derived_page_scoped"
    );
    let text = markdown_of(&v);
    assert!(text.contains("## Alpha Before"), "{text}");
    assert!(
        text.contains("> Standing instruction: PROMPT-BEFORE"),
        "must carry the shape from the discovery snapshot: {text}"
    );
    assert!(
        !text.contains("PROMPT-AFTER"),
        "a sidecar commit after discovery must not bleed into the pack: {text}"
    );
    assert!(
        text.contains("> Standing instruction: BETA-STANDING"),
        "{text}"
    );

    // 2. Semantic umbrella: one read_fresh per member (not two), and standing instruction intact.
    let tmp2 = tempfile::tempdir().unwrap();
    let base2 = base_of(&tmp2);
    let a_sem_doc = md(
        "spec",
        "active",
        "Alpha Semantic",
        "expects_augmentation: docs/augmentations/s.yaml\n",
    );
    let b_sem_doc = md("spec", "active", "Beta Semantic", "");
    let alpha2 = member(
        &base2,
        "alpha",
        "alpha",
        &[
            ("docs/a.md", a_sem_doc.as_str()),
            ("docs/augmentations/s.yaml", "prompt: ALPHA-SEMANTIC\n"),
        ],
    );
    let beta2 = member(&base2, "beta", "beta", &[("docs/b.md", b_sem_doc.as_str())]);
    let store = Arc::new(InMemoryDerivedStore::new());
    for (root, rel, d) in [(&alpha2, "docs/a.md", 0.2), (&beta2, "docs/b.md", 0.1)] {
        let ids = chunk_ids(root, rel);
        let v = near(d);
        let items: Vec<DerivedVector<'_>> = ids
            .iter()
            .map(|id| DerivedVector {
                chunk_id: id,
                rel_path: rel,
                vector: &v,
            })
            .collect();
        store.upsert(&items).await.unwrap();
    }
    let dyn_store: Arc<dyn DerivedVectorStore> = store;
    let mut sem_ctx = members_only_ctx(in_umbrella(&alpha2), &[&alpha2, &beta2]);
    sem_ctx.embedding = Some(embedding());
    sem_ctx.derived_vectors = Some(Arc::new(InMemoryDerivedFactory::new(dyn_store)));

    let (before_a2, before_b2) = (opens_of(&alpha2), opens_of(&beta2));
    let sv = call(
        &sem_ctx,
        json!({"scope": "umbrella", "topic": TOPIC, "max_tokens": 5000}),
    )
    .await
    .unwrap();
    assert_eq!(
        (opens_of(&alpha2) - before_a2, opens_of(&beta2) - before_b2),
        (1, 1),
        "semantic umbrella context opens each member index once"
    );
    let stext = markdown_of(&sv);
    assert!(
        stext.contains("<!-- [LIVE]: Alpha Semantic -->")
            && stext.contains("> Standing instruction: ALPHA-SEMANTIC"),
        "{stext}"
    );
    assert!(stext.contains("## Beta Semantic"), "{stext}");
}
