//! Hydrate [`KgInput`] (`DocFact`, `EdgeFact`, `AnchorFact`, `ShapeFact`) for `box check` and
//! write-time closed-world relation validation.
//!
//! Uses `.codescout/derived.db` directly when it exists and opens fresh for `root`; falls back to
//! a lenient repository/filesystem Markdown scan when `derived.db` is absent (for example in
//! non-git temporary directories used by unit tests).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use super::datalog::{
    evaluate_kg, is_abandoned_dependency_status, is_satisfying_dependency_status,
    is_settled_normative_doc, AnchorFact, DagItemState, DocFact, EdgeFact, KgInput, ShapeFact,
};
use super::ontology::{
    classify_relation_label, resolve_cli_relation, EdgeOrigin, RelationDirection, CORE_RELATIONS,
};
use super::witness::FailureWitness;
use crate::librarian::classify::{classify, default_rules, CompiledRule};
use crate::librarian::derived::build::parse_document;
use crate::librarian::derived::guard::opted_in;
use crate::librarian::derived::index_reads::IndexReads;
use crate::librarian::derived::reader::open_fresh;
use crate::librarian::identity::grammar::{parse_target as parse_cite_target, Reference};
use crate::librarian::identity::index::{DocInput, KeyIndex, Resolution};
use crate::librarian::identity::key::{key_of, Key};
use crate::librarian::identity::repo_name::{self, RepoName, REPO_FILE_REL};
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::anchor::document::ENDED_STATUSES;
use crate::librarian::lifecycle::box_folder::collection_addresses;
use crate::librarian::lifecycle::collection::{readme_schema, refuse_old_layout};
use crate::librarian::lifecycle::layout::{place, Role};
use crate::librarian::lifecycle::relations::relations_outside_events;
use crate::librarian::lifecycle::schema::{CollectionSchema, FieldType, StatusClass};
use crate::librarian::lifecycle::timeline::load::repo_markdown;
use crate::librarian::lifecycle::types::core_types;
use crate::librarian::read_door;
use crate::librarian::text::link_text::{label_for_rel, remove_relation, splice_relation};
use crate::markdown::frontmatter;

/// Map an `entry_kind` to the core `TypeDef` name (`bug`, `decision`, `law`, `memory`, `task`)
/// when one of the core types declares it.
pub fn core_type_of_kind(entry_kind: &str) -> Option<String> {
    for t in core_types() {
        let holds = t
            .keys
            .get("entry_kinds")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| arr.iter().any(|k| k.as_str() == Some(entry_kind)));
        if holds {
            return Some(t.name.clone());
        }
    }
    None
}

#[derive(Clone, Debug)]
struct RefFieldMeta {
    many: bool,
    to: String,
    statuses: Vec<String>,
}

struct CollectionMeta {
    address: String,
    leaf: String,
    ended: bool,
    types: Vec<String>,
    kind_types: BTreeMap<String, String>,
    statuses: BTreeMap<String, StatusClass>,
    judged_kinds: BTreeSet<String>,
    custom_relations: BTreeSet<String>,
    ref_fields: BTreeMap<String, RefFieldMeta>,
}

/// What each collection's readme declares, by folder. No entry file is opened: every read of the
/// graph asks this, and a repository holds thousands of entries.
fn load_collections(root: &Path) -> (BTreeMap<String, CollectionMeta>, Vec<ShapeFact>) {
    let mut by_dir = BTreeMap::new();
    let mut shapes = Vec::new();
    if refuse_old_layout(root).is_err() {
        return (by_dir, shapes);
    }
    for address in collection_addresses(root) {
        if let Some(schema) = readme_schema(root, &address) {
            insert_collection(&address, &schema, &mut by_dir, &mut shapes);
        }
    }
    (by_dir, shapes)
}

fn insert_collection(
    address: &Address,
    schema: &CollectionSchema,
    by_dir: &mut BTreeMap<String, CollectionMeta>,
    shapes: &mut Vec<ShapeFact>,
) {
    let addr_str = address.to_string();
    for (rel, shape) in &schema.relations {
        shapes.push(ShapeFact {
            collection: addr_str.clone(),
            rel: rel.clone(),
            shape: shape.clone(),
        });
    }
    let mut kind_types = BTreeMap::new();
    for t_name in &schema.types {
        if let Some(def) = core_types().iter().find(|t| &t.name == t_name) {
            if let Some(arr) = def.keys.get("entry_kinds").and_then(|v| v.as_array()) {
                for k in arr.iter().filter_map(|v| v.as_str()) {
                    kind_types.insert(k.to_owned(), t_name.clone());
                }
            }
        }
    }
    let judged_kinds = schema.judged().into_iter().map(str::to_owned).collect();
    let custom_relations = schema.relations.keys().cloned().collect();
    let ref_fields = schema
        .fields
        .iter()
        .filter_map(|(name, ty)| match ty {
            FieldType::Ref { to, status, many } => Some((
                name.clone(),
                RefFieldMeta {
                    many: *many,
                    to: to.clone(),
                    statuses: status.clone().unwrap_or_default(),
                },
            )),
            _ => None,
        })
        .collect();
    by_dir.insert(
        address.dir(),
        CollectionMeta {
            address: addr_str,
            leaf: address.collection.leaf().as_str().to_owned(),
            ended: schema.ended.is_some(),
            types: schema.types.clone(),
            kind_types,
            statuses: schema.statuses.clone(),
            judged_kinds,
            custom_relations,
            ref_fields,
        },
    );
}

/// Hydrate the full repository [`KgInput`] under `root` (for write-time validation paths that may
/// refresh/seed `derived.db` on opted-in checkouts).
pub fn load_kg_input(root: &Path) -> KgInput {
    let (collections, shapes) = load_collections(root);
    if let Some(input) = try_from_derived(root, &collections, &shapes) {
        return input;
    }
    from_worktree(root, &collections, shapes)
}

/// Strictly zero-write read-only [`KgInput`] hydration for a read that asks once; a command that
/// asks more than once makes a [`RepoGraph`](super::repo_graph::RepoGraph).
pub fn load_kg_input_readonly(root: &Path) -> KgInput {
    kg_input_from(root, Some(&IndexReads::new(root)))
}

/// The [`KgInput`] of `root` from `index`, and from the working tree via `ReadDoor` when it gives
/// no answer. It writes nothing.
pub(super) fn kg_input_from(root: &Path, index: Option<&IndexReads>) -> KgInput {
    let (collections, shapes) = load_collections(root);
    index
        .and_then(|index| index.read(|conn| hydrate_from_conn(conn, &collections, &shapes)))
        .unwrap_or_else(|| from_worktree(root, &collections, shapes))
}

/// Deterministically compute the `chunk_id` of chunk 0 (`chunk_ix == 0`) for `rel_path` and an
/// already-parsed Markdown `body`, matching `derived::build::parse_document` without scanning
/// `derived.db`'s `chunk` table.
pub fn first_chunk_id_of_body(rel_path: &str, body: &str) -> Option<String> {
    use sha2::{Digest, Sha256};
    let first = codescout_embed::chunker::split_markdown_with_depth(body, 2048, 0, 6)
        .into_iter()
        .next()?;
    let mut c_hasher = Sha256::new();
    c_hasher.update(first.content.as_bytes());
    let content_hash = format!("{:x}", c_hasher.finalize());

    let mut id_hasher = Sha256::new();
    id_hasher.update(rel_path.as_bytes());
    id_hasher.update(b"\n0\n");
    id_hasher.update(content_hash.as_bytes());
    Some(format!("{:x}", id_hasher.finalize()))
}

/// Compute [`first_chunk_id_of_body`] from raw Markdown text (frontmatter + body).
pub fn first_chunk_id_of_markdown(rel_path: &str, raw_text: &str) -> Option<String> {
    let body = match frontmatter::parse(raw_text) {
        Ok((_, b)) => b,
        Err(_) => raw_text,
    };
    first_chunk_id_of_body(rel_path, body)
}

#[allow(clippy::too_many_arguments)]
fn build_doc_fact_with_coll(
    rel_path: String,
    unique_key: Option<String>,
    title: String,
    doc_kind: String,
    status: String,
    entry_kind: Option<String>,
    archived: bool,
    placed_entry: Option<&CollectionMeta>,
) -> DocFact {
    let (has_key, key) = match unique_key {
        Some(k) => (true, k),
        None => (false, rel_path.clone()),
    };
    if let (Some(coll), Some(ek)) = (placed_entry, entry_kind.as_deref()) {
        let status_class = coll.statuses.get(&status).copied();
        let live = !coll.ended && !archived && status_class != Some(StatusClass::Terminal);
        let is_judged = !coll.ended && coll.judged_kinds.contains(ek);
        let type_name = coll
            .kind_types
            .get(ek)
            .cloned()
            .or_else(|| (coll.types.len() == 1).then(|| coll.types[0].clone()))
            .or_else(|| core_type_of_kind(ek));
        DocFact {
            key,
            has_key,
            rel_path,
            title,
            collection: Some(coll.address.clone()),
            collection_leaf: Some(coll.leaf.clone()),
            doc_kind: "entry".to_owned(),
            entry_kind: Some(ek.to_owned()),
            type_name,
            status,
            status_class,
            archived,
            live,
            is_judged,
        }
    } else {
        let live =
            !archived && !ENDED_STATUSES.contains(&status.trim().to_ascii_lowercase().as_str());
        let type_name = entry_kind.as_deref().and_then(core_type_of_kind);
        DocFact {
            key,
            has_key,
            rel_path,
            title,
            collection: None,
            collection_leaf: None,
            doc_kind,
            entry_kind,
            type_name,
            status,
            status_class: None,
            archived,
            live,
            is_judged: false,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_doc_fact(
    rel_path: String,
    unique_key: Option<String>,
    title: String,
    doc_kind: String,
    status: String,
    entry_kind: Option<String>,
    archived: bool,
    collections: &BTreeMap<String, CollectionMeta>,
) -> DocFact {
    let placed_entry = match place(&rel_path) {
        Some(Ok(pl)) if pl.role == Role::Entry => collections.get(&pl.collection_dir),
        _ => None,
    };
    build_doc_fact_with_coll(
        rel_path,
        unique_key,
        title,
        doc_kind,
        status,
        entry_kind,
        archived,
        placed_entry,
    )
}

/// Single-entry local KG neighborhood queried directly from `derived.db` for `box show`,
/// avoiding hydrating all repository documents/edges/anchors or running repo-wide Datalog.
#[derive(Debug, Clone)]
pub struct LocalEntrySnapshot {
    /// KG primary key of the target entry (`unique_key`, or `rel_path` when the stem is shared).
    pub entry_kg_key: String,
    /// `DocFact` of the target entry itself.
    pub self_doc: DocFact,
    /// `DocFact`s of the target entry and every peer / reverse-dependency node touched.
    pub docs_by_key: BTreeMap<String, DocFact>,
    /// Normalized 1-hop triples `(canonical_rel, src_key, dst_key)` touching `entry_kg_key`,
    /// sorted and deduplicated identically to `KgDerived::norm_edges`.
    pub local_norm_edges: Vec<(String, String, String)>,
    /// Raw typed edges (`BodyRel` / `FrontmatterRef`) written on `entry_kg_key` itself.
    pub own_typed_edges: Vec<EdgeFact>,
    /// Work-DAG state for `entry_kg_key` alone (`has_dependencies`, `waiting_on`,
    /// `dependency_abandoned`, `broken_dependencies`, `in_cycle`, `unblocks`).
    pub dag_state: DagItemState,
    /// Whether any other indexed document holds an inverse `rests_on` (`Supports`) or `implements`
    /// (`Implemented by`) edge targeting this entry's stem key (including shared-stem entries).
    pub has_inverse_foundation_edge: bool,
}

struct LazyCollections<'a> {
    root: &'a Path,
    valid_layout: bool,
    by_dir: BTreeMap<String, Option<CollectionMeta>>,
}

impl<'a> LazyCollections<'a> {
    fn new(root: &'a Path) -> Self {
        Self {
            root,
            valid_layout: refuse_old_layout(root).is_ok(),
            by_dir: BTreeMap::new(),
        }
    }

    fn get_for_rel_path(&mut self, rel_path: &str) -> Option<&CollectionMeta> {
        if !self.valid_layout {
            return None;
        }
        let pl = match place(rel_path) {
            Some(Ok(pl)) if pl.role == Role::Entry => pl,
            _ => return None,
        };
        if !self.by_dir.contains_key(&pl.collection_dir) {
            let meta = readme_schema(self.root, &pl.address).map(|schema| {
                let mut map = BTreeMap::new();
                let mut shapes = Vec::new();
                insert_collection(&pl.address, &schema, &mut map, &mut shapes);
                map.remove(&pl.collection_dir)
                    .expect("insert_collection inserts under address.dir()")
            });
            self.by_dir.insert(pl.collection_dir.clone(), meta);
        }
        self.by_dir.get(&pl.collection_dir).and_then(Option::as_ref)
    }
}

enum KeySlot {
    Unique(String),
    Shared,
}

struct LocalDocCache<'a> {
    conn: &'a rusqlite::Connection,
    collections: LazyCollections<'a>,
    /// Single scan of `SELECT "key", rel_path FROM document WHERE "key" IS NOT NULL` so
    /// per-peer uniqueness and key-to-path resolution never re-scan `document`.
    key_index: BTreeMap<String, KeySlot>,
    by_rel_path: BTreeMap<String, Option<DocFact>>,
}

impl<'a> LocalDocCache<'a> {
    fn new(root: &'a Path, conn: &'a rusqlite::Connection) -> rusqlite::Result<Self> {
        let mut key_index: BTreeMap<String, KeySlot> = BTreeMap::new();
        let mut stmt = conn
            .prepare_cached("SELECT \"key\", rel_path FROM document WHERE \"key\" IS NOT NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (key, rel_path) = row?;
            key_index
                .entry(key)
                .and_modify(|slot| *slot = KeySlot::Shared)
                .or_insert(KeySlot::Unique(rel_path));
        }
        Ok(Self {
            conn,
            collections: LazyCollections::new(root),
            key_index,
            by_rel_path: BTreeMap::new(),
        })
    }

    fn by_rel_path(&mut self, rel_path: &str) -> rusqlite::Result<Option<DocFact>> {
        if let Some(cached) = self.by_rel_path.get(rel_path) {
            return Ok(cached.clone());
        }
        type Row = (
            String,
            Option<String>,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<i64>,
        );
        let mut stmt = self.conn.prepare_cached(
            "SELECT d.rel_path, d.\"key\", d.kind, d.status, d.title, ed.entry_kind, \
             (SELECT json_extract(pc.facts_json, '$.entry_archived') \
              FROM parse_cache pc \
              WHERE pc.sha256 = d.sha256 AND pc.rel_path = d.rel_path LIMIT 1) \
             FROM document d LEFT JOIN entry_doc ed ON ed.rel_path = d.rel_path \
             WHERE d.rel_path = ?1",
        )?;
        let row: Option<Row> = stmt
            .query_map([rel_path], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })?
            .next()
            .transpose()?;
        let fact = row.map(
            |(rp, key_opt, kind, status, title_opt, entry_kind, archived_opt)| {
                let unique_key =
                    key_opt.filter(|k| matches!(self.key_index.get(k), Some(KeySlot::Unique(_))));
                let archived = archived_opt.is_some_and(|n| n != 0);
                let coll = self.collections.get_for_rel_path(&rp);
                build_doc_fact_with_coll(
                    rp,
                    unique_key,
                    title_opt.unwrap_or_default(),
                    kind,
                    status,
                    entry_kind,
                    archived,
                    coll,
                )
            },
        );
        self.by_rel_path.insert(rel_path.to_owned(), fact.clone());
        Ok(fact)
    }

    fn by_unique_key(&mut self, key: &str) -> rusqlite::Result<Option<DocFact>> {
        let rel_path = match self.key_index.get(key) {
            Some(KeySlot::Unique(rp)) => rp.clone(),
            Some(KeySlot::Shared) | None => return Ok(None),
        };
        self.by_rel_path(&rel_path)
    }

    fn into_docs_by_key(self) -> BTreeMap<String, DocFact> {
        let mut out = BTreeMap::new();
        for fact in self.by_rel_path.into_values().flatten() {
            out.insert(fact.key.clone(), fact);
        }
        out
    }
}

/// Query ONLY the local 1-hop typed edges, local reverse `depends_on` DAG (`in_cycle`/`unblocks`),
/// and peer `DocFact`s needed by `box show` for a single entry `rel_path` from an open `derived.db`
/// connection. Returns `Ok(None)` if `rel_path` is not present in `document`, and `Err` on any
/// SQLite error so the caller cleanly falls back to full `RepoGraph`.
pub fn load_local_entry_snapshot_from_conn(
    root: &Path,
    conn: &rusqlite::Connection,
    rel_path: &str,
    stem_key: &str,
) -> rusqlite::Result<Option<LocalEntrySnapshot>> {
    let mut cache = LocalDocCache::new(root, conn)?;
    let Some(self_doc) = cache.by_rel_path(rel_path)? else {
        return Ok(None);
    };
    let entry_kg_key = self_doc.key.clone();

    type RawEdge = (
        String,
        u32,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        Option<String>,
    );
    let query_edges = |sql: &str, param: &str| -> rusqlite::Result<Vec<RawEdge>> {
        conn.prepare_cached(sql)?
            .query_map([param], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                ))
            })?
            .collect()
    };

    let raw_own = query_edges(
        "SELECT src_rel_path, line, kind, target_repo, target_key, target_token, dst_key, \
         rel, origin, canonical_rel, direction FROM edge \
         WHERE src_rel_path = ?1 AND origin IN ('body_rel', 'frontmatter_ref') \
         ORDER BY ord",
        rel_path,
    )?;

    let raw_incoming = if self_doc.has_key {
        query_edges(
            "SELECT src_rel_path, line, kind, target_repo, target_key, target_token, dst_key, \
             rel, origin, canonical_rel, direction FROM edge \
             WHERE dst_key = ?1 AND origin IN ('body_rel', 'frontmatter_ref') \
             ORDER BY src_rel_path, ord",
            &entry_kg_key,
        )?
    } else {
        Vec::new()
    };

    let mut local_norm_set: BTreeSet<(String, String, String)> = BTreeSet::new();
    let mut own_typed_edges: Vec<EdgeFact> = Vec::with_capacity(raw_own.len());

    for (
        src_rel_path,
        line,
        resolution_kind,
        target_repo,
        target_key,
        target_token,
        dst_key,
        written_rel,
        origin_str,
        canonical_rel,
        dir_str,
    ) in raw_own
    {
        let Some(origin) = EdgeOrigin::parse(&origin_str) else {
            continue;
        };
        let direction = dir_str.as_deref().and_then(RelationDirection::parse);
        // Cache every resolved `dst_key` regardless of `target_repo` (a citation qualified with
        // this repo's own name has `target_repo = Some` and `dst_key = Some`, so `docs_by_key`
        // must hold it just like the full graph path; apply `target_repo` only to normalization).
        let cached_dst = match dst_key.as_deref() {
            Some(dst) => cache.by_unique_key(dst)?.map(|_| dst.to_owned()),
            None => None,
        };
        let resolved_dst = if target_repo.is_none() && resolution_kind != "cross_repo" {
            cached_dst
        } else {
            None
        };
        if let (Some(rel), Some(dst)) = (canonical_rel.as_ref(), resolved_dst.as_ref()) {
            match direction.unwrap_or(RelationDirection::Forward) {
                RelationDirection::Forward => {
                    local_norm_set.insert((rel.clone(), entry_kg_key.clone(), dst.clone()));
                }
                RelationDirection::Inverse => {
                    local_norm_set.insert((rel.clone(), dst.clone(), entry_kg_key.clone()));
                }
                RelationDirection::Symmetric => {
                    local_norm_set.insert((rel.clone(), entry_kg_key.clone(), dst.clone()));
                    local_norm_set.insert((rel.clone(), dst.clone(), entry_kg_key.clone()));
                }
            }
        }
        let (ref_many, ref_to, ref_statuses) = if origin == EdgeOrigin::FrontmatterRef {
            match cache
                .collections
                .get_for_rel_path(&src_rel_path)
                .and_then(|c| c.ref_fields.get(written_rel.as_deref().unwrap_or("")))
            {
                Some(m) => (m.many, Some(m.to.clone()), m.statuses.clone()),
                None => (false, None, Vec::new()),
            }
        } else {
            (false, None, Vec::new())
        };
        own_typed_edges.push(EdgeFact {
            src_key: entry_kg_key.clone(),
            src_rel_path,
            line,
            origin,
            written_rel,
            canonical_rel,
            direction,
            target_repo,
            target_key,
            target_token,
            dst_key,
            resolution_kind,
            ref_many,
            ref_to,
            ref_statuses,
        });
    }

    for (
        src_rel_path,
        _line,
        resolution_kind,
        target_repo,
        _target_key,
        _target_token,
        _dst_key,
        _written_rel,
        origin_str,
        canonical_rel,
        dir_str,
    ) in raw_incoming
    {
        if EdgeOrigin::parse(&origin_str).is_none() {
            continue;
        }
        if target_repo.is_some() || resolution_kind == "cross_repo" {
            continue;
        }
        let Some(rel) = canonical_rel else {
            continue;
        };
        let src_key = cache
            .by_rel_path(&src_rel_path)?
            .map_or(src_rel_path, |d| d.key);
        let direction = dir_str.as_deref().and_then(RelationDirection::parse);
        match direction.unwrap_or(RelationDirection::Forward) {
            RelationDirection::Forward => {
                local_norm_set.insert((rel, src_key, entry_kg_key.clone()));
            }
            RelationDirection::Inverse => {
                local_norm_set.insert((rel, entry_kg_key.clone(), src_key));
            }
            RelationDirection::Symmetric => {
                local_norm_set.insert((rel.clone(), src_key.clone(), entry_kg_key.clone()));
                local_norm_set.insert((rel, entry_kg_key.clone(), src_key));
            }
        }
    }

    let local_norm_edges: Vec<(String, String, String)> = local_norm_set.into_iter().collect();

    // Local WorkDag state for `entry_kg_key` alone (matching `evaluate_work_dag`).
    let mut dag_state = DagItemState::default();
    for (rel, src_key, dst_key) in &local_norm_edges {
        if rel != "depends_on" || src_key != &entry_kg_key {
            continue;
        }
        dag_state.has_dependencies = true;
        let dst_doc = if dst_key == &entry_kg_key {
            Some(self_doc.clone())
        } else {
            match cache.by_unique_key(dst_key)? {
                Some(doc) => Some(doc),
                None => cache.by_rel_path(dst_key)?,
            }
        };
        match dst_doc {
            Some(doc) => {
                if is_abandoned_dependency_status(&doc) {
                    if !dag_state.dependency_abandoned.contains(dst_key) {
                        dag_state.dependency_abandoned.push(dst_key.clone());
                    }
                } else if !is_satisfying_dependency_status(&doc)
                    && !dag_state.waiting_on.contains(dst_key)
                {
                    dag_state.waiting_on.push(dst_key.clone());
                }
            }
            None => {
                if !dag_state.broken_dependencies.contains(dst_key) {
                    dag_state.broken_dependencies.push(dst_key.clone());
                }
            }
        }
    }

    for e in &own_typed_edges {
        if e.target_repo.is_some() || e.resolution_kind == "cross_repo" {
            continue;
        }
        if e.canonical_rel.as_deref() != Some("depends_on") {
            continue;
        }
        let resolved_ok = match e.dst_key.as_deref() {
            Some(dst) => cache.by_unique_key(dst)?.is_some(),
            None => false,
        };
        if resolved_ok {
            continue;
        }
        if e.direction == Some(RelationDirection::Inverse) {
            continue;
        }
        let cited = e.cited_target().unwrap_or_else(|| "<malformed>".to_owned());
        dag_state.has_dependencies = true;
        if !dag_state.broken_dependencies.contains(&cited) {
            dag_state.broken_dependencies.push(cited);
        }
    }

    // Reverse BFS along `norm_edge("depends_on", prev, curr)` starting from `entry_kg_key` to
    // compute exact `in_cycle` and transitive downstream `unblocks` without evaluating the whole
    // repository graph. When `entry_kg_key` has no incoming `depends_on` edges, 0 extra queries run.
    let mut visited_dependents: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<DocFact> = VecDeque::new();
    for (rel, src_key, dst_key) in &local_norm_edges {
        if rel != "depends_on" || dst_key != &entry_kg_key {
            continue;
        }
        if src_key == &entry_kg_key {
            dag_state.in_cycle = true;
        } else if visited_dependents.insert(src_key.clone()) {
            let doc = match cache.by_unique_key(src_key)? {
                Some(d) => Some(d),
                None => cache.by_rel_path(src_key)?,
            };
            if let Some(d) = doc {
                queue.push_back(d);
            }
        }
    }

    while let Some(curr) = queue.pop_front() {
        let mut prev_docs: Vec<DocFact> = Vec::new();
        if curr.has_key {
            let mut stmt = conn.prepare_cached(
                "SELECT src_rel_path FROM edge \
                 WHERE dst_key = ?1 AND canonical_rel = 'depends_on' \
                   AND origin IN ('body_rel', 'frontmatter_ref') \
                   AND target_repo IS NULL AND kind != 'cross_repo' \
                   AND (direction IS NULL OR direction IN ('forward', 'symmetric'))",
            )?;
            let src_paths: Vec<String> = stmt
                .query_map([curr.key.as_str()], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for src_rp in src_paths {
                if let Some(d) = cache.by_rel_path(&src_rp)? {
                    prev_docs.push(d);
                }
            }
        }
        {
            let mut stmt = conn.prepare_cached(
                "SELECT dst_key FROM edge \
                 WHERE src_rel_path = ?1 AND canonical_rel = 'depends_on' \
                   AND origin IN ('body_rel', 'frontmatter_ref') \
                   AND target_repo IS NULL AND kind != 'cross_repo' \
                   AND dst_key IS NOT NULL \
                   AND direction IN ('inverse', 'symmetric')",
            )?;
            let dst_keys: Vec<String> = stmt
                .query_map([curr.rel_path.as_str()], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for dst_k in dst_keys {
                if let Some(d) = cache.by_unique_key(&dst_k)? {
                    prev_docs.push(d);
                }
            }
        }
        for prev in prev_docs {
            if prev.key == entry_kg_key {
                dag_state.in_cycle = true;
            } else if visited_dependents.insert(prev.key.clone()) {
                queue.push_back(prev);
            }
        }
    }

    let docs_by_key = cache.into_docs_by_key();
    let mut unblocks = 0usize;
    for d_key in &visited_dependents {
        if let Some(d_doc) = docs_by_key.get(d_key) {
            if d_doc.entry_kind.is_some()
                && !d_doc.archived
                && d_doc.live
                && !is_settled_normative_doc(d_doc)
            {
                unblocks += 1;
            }
        }
    }
    dag_state.unblocks = unblocks;
    dag_state.waiting_on.sort();
    dag_state.dependency_abandoned.sort();
    dag_state.broken_dependencies.sort();
    let open_unclaimed = self_doc.entry_kind.is_some()
        && !self_doc.archived
        && self_doc.live
        && self_doc.status_class == Some(StatusClass::Open)
        && !matches!(self_doc.status.as_str(), "taken" | "blocked")
        && !is_settled_normative_doc(&self_doc);
    dag_state.ready = open_unclaimed && dag_state.dependencies_satisfied();

    // Check whether any inverse `Supports` / `Implemented by` edge points to this entry's stem
    // key (covers resolved unique keys, shared-stem entries, and unresolved token citations like
    // `**Supports:** [[self:Z-9]]` where `dst_key IS NULL` even when `self_doc.has_key == true`).
    let has_resolved_inverse_foundation = local_norm_edges.iter().any(|(rel, src, dst)| {
        src == &entry_kg_key
            && dst != &entry_kg_key
            && matches!(rel.as_str(), "rests_on" | "implements")
    });
    let has_inverse_foundation_edge = if has_resolved_inverse_foundation {
        true
    } else {
        conn.prepare_cached(
            "SELECT 1 FROM edge \
             WHERE origin IN ('body_rel', 'frontmatter_ref') AND kind != 'malformed' \
               AND target_key = ?1 AND target_repo IS NULL \
               AND direction = 'inverse' \
               AND canonical_rel IN ('rests_on', 'implements') \
             LIMIT 1",
        )?
        .query_map([stem_key], |_| Ok(true))?
        .next()
        .transpose()?
        .unwrap_or(false)
    };

    Ok(Some(LocalEntrySnapshot {
        entry_kg_key,
        self_doc,
        docs_by_key,
        local_norm_edges,
        own_typed_edges,
        dag_state,
        has_inverse_foundation_edge,
    }))
}

fn try_from_derived(
    root: &Path,
    collections: &BTreeMap<String, CollectionMeta>,
    shapes: &[ShapeFact],
) -> Option<KgInput> {
    if !opted_in(root).unwrap_or(false) {
        return None;
    }
    let fresh = open_fresh(root).ok()?;
    hydrate_from_conn(&fresh.conn, collections, shapes)
}

fn hydrate_from_conn(
    conn: &rusqlite::Connection,
    collections: &BTreeMap<String, CollectionMeta>,
    shapes: &[ShapeFact],
) -> Option<KgInput> {
    let shared = crate::librarian::derived::query::shared_keys(conn).ok()?;

    type RawDoc = (
        String,
        Option<String>,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<i64>,
    );
    let raw_docs: Vec<RawDoc> = conn
        .prepare_cached(
            "SELECT d.rel_path, d.\"key\", d.kind, d.status, d.title, ed.entry_kind, \
             (SELECT json_extract(pc.facts_json, '$.entry_archived') \
              FROM parse_cache pc WHERE pc.rel_path = d.rel_path AND pc.sha256 = d.sha256 LIMIT 1) \
             FROM document d LEFT JOIN entry_doc ed ON ed.rel_path = d.rel_path \
             ORDER BY d.rel_path",
        )
        .ok()?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })
        .ok()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .ok()?;

    let mut docs = Vec::with_capacity(raw_docs.len());
    let mut key_by_rel_path: BTreeMap<String, String> = BTreeMap::new();
    for (rel_path, key_opt, kind, status, title_opt, entry_kind, archived_opt) in raw_docs {
        let unique_key = key_opt.filter(|k| !shared.contains(k));
        let archived = archived_opt.is_some_and(|n| n != 0);
        let fact = build_doc_fact(
            rel_path.clone(),
            unique_key,
            title_opt.unwrap_or_default(),
            kind,
            status,
            entry_kind,
            archived,
            collections,
        );
        key_by_rel_path.insert(rel_path, fact.key.clone());
        docs.push(fact);
    }

    type RawEdge = (
        String,
        u32,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        Option<String>,
    );
    let raw_edges: Vec<RawEdge> = conn
        .prepare_cached(
            "SELECT src_rel_path, line, kind, target_repo, target_key, target_token, dst_key, \
             rel, origin, canonical_rel, direction FROM edge ORDER BY src_rel_path, ord",
        )
        .ok()?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
            ))
        })
        .ok()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .ok()?;

    let edges: Vec<EdgeFact> = raw_edges
        .into_iter()
        .filter_map(
            |(
                src_rel_path,
                line,
                resolution_kind,
                target_repo,
                target_key,
                target_token,
                dst_key,
                written_rel,
                origin_str,
                canonical_rel,
                dir_str,
            )| {
                let origin = EdgeOrigin::parse(&origin_str)?;
                let src_key = key_by_rel_path
                    .get(&src_rel_path)
                    .cloned()
                    .unwrap_or_else(|| src_rel_path.clone());
                let direction = dir_str.as_deref().and_then(RelationDirection::parse);
                let (ref_many, ref_to, ref_statuses) = if origin == EdgeOrigin::FrontmatterRef {
                    let meta = match place(&src_rel_path) {
                        Some(Ok(pl)) if pl.role == Role::Entry => collections
                            .get(&pl.collection_dir)
                            .and_then(|c| c.ref_fields.get(written_rel.as_deref().unwrap_or(""))),
                        _ => None,
                    };
                    match meta {
                        Some(m) => (m.many, Some(m.to.clone()), m.statuses.clone()),
                        None => (false, None, Vec::new()),
                    }
                } else {
                    (false, None, Vec::new())
                };
                Some(EdgeFact {
                    src_key,
                    src_rel_path,
                    line,
                    origin,
                    written_rel,
                    canonical_rel,
                    direction,
                    target_repo,
                    target_key,
                    target_token,
                    dst_key,
                    resolution_kind,
                    ref_many,
                    ref_to,
                    ref_statuses,
                })
            },
        )
        .collect();

    type RawAnchor = (String, u32, String, Option<String>, String, String);
    let raw_anchors: Vec<RawAnchor> = conn
        .prepare_cached(
            "SELECT src_rel_path, ord, target_path, target_fragment, kind, anchor_scope \
             FROM anchor ORDER BY src_rel_path, ord",
        )
        .ok()?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .ok()?
        .collect::<rusqlite::Result<Vec<_>>>()
        .ok()?;

    let anchors: Vec<AnchorFact> = raw_anchors
        .into_iter()
        .map(
            |(src_rel_path, ord, target_path, target_fragment, kind, anchor_scope)| {
                let src_key = key_by_rel_path
                    .get(&src_rel_path)
                    .cloned()
                    .unwrap_or_else(|| src_rel_path.clone());
                AnchorFact {
                    src_key,
                    src_rel_path,
                    ord,
                    target_path,
                    target_fragment,
                    kind,
                    anchor_scope,
                }
            },
        )
        .collect();

    Some(KgInput {
        docs,
        edges,
        anchors,
        shapes: shapes.to_vec(),
    })
}

fn from_worktree(
    root: &Path,
    collections: &BTreeMap<String, CollectionMeta>,
    shapes: Vec<ShapeFact>,
) -> KgInput {
    let paths = match repo_markdown(root) {
        Ok(paths) => paths,
        Err(_) => walk_markdown_files(root),
    };
    let door = read_door::for_project(root);
    let rules: Vec<CompiledRule> = default_rules().unwrap_or_default();
    let repo_name = door
        .text(&root.join(REPO_FILE_REL))
        .ok()
        .and_then(|t| repo_name::parse_text(&t).ok())
        .or_else(|| RepoName::parse("repo").ok())
        .expect("fallback repo name");

    let mut raw_files: Vec<(String, String)> = Vec::with_capacity(paths.len());
    for rel_path in paths {
        if let Ok(text) = door.text(&root.join(&rel_path)) {
            raw_files.push((rel_path, text));
        }
    }
    raw_files.sort_by(|a, b| a.0.cmp(&b.0));

    let index = KeyIndex::build(
        repo_name,
        raw_files.iter().map(|(rel_path, text)| DocInput {
            rel_path: rel_path.clone(),
            text: text.clone(),
        }),
    );

    let mut key_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (rel_path, _) in &raw_files {
        if let Ok(k) = key_of(rel_path) {
            *key_counts.entry(k.as_str().to_owned()).or_default() += 1;
        }
    }

    let mut docs = Vec::with_capacity(raw_files.len());
    let mut edges = Vec::new();
    let mut anchors = Vec::new();

    for (rel_path, text) in &raw_files {
        let parsed = parse_document(rel_path, text, &rules);
        let unique_key = key_of(rel_path)
            .ok()
            .map(|k| k.as_str().to_owned())
            .filter(|k| key_counts.get(k).copied() == Some(1));
        let entry_kind = match &parsed.entry_doc {
            crate::librarian::derived::build::EntryDoc::Parsed(row) => Some(row.entry_kind.clone()),
            _ => None,
        };
        let doc_kind = if parsed.metadata.kind == "unknown" {
            classify(&rules, rel_path)
                .map(|r| r.kind)
                .unwrap_or_else(|| "unknown".to_owned())
        } else {
            parsed.metadata.kind.clone()
        };
        let doc_fact = build_doc_fact(
            rel_path.clone(),
            unique_key,
            parsed.metadata.title.clone().unwrap_or_default(),
            doc_kind,
            parsed.metadata.status.clone(),
            entry_kind,
            parsed.entry_archived,
            collections,
        );
        let src_key = doc_fact.key.clone();

        let coll_meta = match place(rel_path) {
            Some(Ok(pl)) if pl.role == Role::Entry => collections.get(&pl.collection_dir),
            _ => None,
        };
        let empty_custom = BTreeSet::new();
        let custom_rels = coll_meta
            .map(|c| &c.custom_relations)
            .unwrap_or(&empty_custom);

        for citation in &parsed.citations {
            let resolution = index.resolve(rel_path, &citation.reference);
            let Some(res_kind) = resolution_kind_str(&resolution) else {
                continue;
            };
            let (target_repo, target_key, target_token) = citation_target(&citation.reference);
            let dst_key = resolution_dst_key(&resolution);
            let raw_rel = match citation.reference {
                Reference::File { .. } | Reference::Entry { .. } => {
                    parsed.relation_rels.get(&citation.line)
                }
                _ => None,
            };
            let (origin, written_rel, canonical_rel, direction) = match raw_rel
                .and_then(|r| classify_relation_label(r, custom_rels).map(|res| (r, res)))
            {
                Some((raw, resolved)) => (
                    EdgeOrigin::BodyRel,
                    Some(raw.clone()),
                    Some(resolved.canonical_rel),
                    Some(resolved.direction),
                ),
                None => (EdgeOrigin::ProseCite, None, None, None),
            };
            edges.push(EdgeFact {
                src_key: src_key.clone(),
                src_rel_path: rel_path.clone(),
                line: citation.line,
                origin,
                written_rel,
                canonical_rel,
                direction,
                target_repo,
                target_key,
                target_token,
                dst_key,
                resolution_kind: res_kind.to_owned(),
                ref_many: false,
                ref_to: None,
                ref_statuses: Vec::new(),
            });
        }

        if let (crate::librarian::derived::build::EntryDoc::Parsed(row), Some(coll)) =
            (&parsed.entry_doc, coll_meta)
        {
            if !coll.ref_fields.is_empty() {
                if let Ok(serde_json::Value::Object(fields_map)) =
                    serde_json::from_str::<serde_json::Value>(&row.fields_json)
                {
                    for (field_name, ref_meta) in &coll.ref_fields {
                        let Some(val) = fields_map.get(field_name) else {
                            continue;
                        };
                        let raw_targets: Vec<&str> = if ref_meta.many {
                            match val.as_array() {
                                Some(arr) => match arr
                                    .iter()
                                    .map(serde_json::Value::as_str)
                                    .collect::<Option<Vec<_>>>()
                                {
                                    Some(v) => v,
                                    None => continue,
                                },
                                None => continue,
                            }
                        } else {
                            match val.as_str() {
                                Some(s) => vec![s],
                                None => continue,
                            }
                        };
                        for raw_target in raw_targets {
                            let bare = raw_target
                                .strip_prefix("[[")
                                .and_then(|rest| rest.strip_suffix("]]"))
                                .unwrap_or(raw_target);
                            let (res_kind, dst_key) = match Key::parse(bare) {
                                Ok(target_key) => {
                                    let reference = Reference::File {
                                        repo: None,
                                        key: target_key,
                                    };
                                    let resolution = index.resolve(rel_path, &reference);
                                    let Some(k) = resolution_kind_str(&resolution) else {
                                        continue;
                                    };
                                    (k, resolution_dst_key(&resolution))
                                }
                                Err(_) => ("malformed", None),
                            };
                            edges.push(EdgeFact {
                                src_key: src_key.clone(),
                                src_rel_path: rel_path.clone(),
                                line: 0,
                                origin: EdgeOrigin::FrontmatterRef,
                                written_rel: Some(field_name.clone()),
                                canonical_rel: Some(field_name.clone()),
                                direction: Some(RelationDirection::Forward),
                                target_repo: None,
                                target_key: Some(bare.to_owned()),
                                target_token: None,
                                dst_key,
                                resolution_kind: res_kind.to_owned(),
                                ref_many: ref_meta.many,
                                ref_to: Some(ref_meta.to.clone()),
                                ref_statuses: ref_meta.statuses.clone(),
                            });
                        }
                    }
                }
            }
        }

        for (ord, a) in parsed.anchors.into_iter().enumerate() {
            anchors.push(AnchorFact {
                src_key: src_key.clone(),
                src_rel_path: rel_path.clone(),
                ord: ord as u32,
                target_path: a.target_path,
                target_fragment: a.target_fragment,
                kind: a.kind,
                anchor_scope: a.anchor_scope,
            });
        }

        docs.push(doc_fact);
    }

    KgInput {
        docs,
        edges,
        anchors,
        shapes,
    }
}

fn resolution_kind_str(res: &Resolution) -> Option<&'static str> {
    Some(match res {
        Resolution::File { .. } => "file",
        Resolution::Entry { .. } => "entry",
        Resolution::Local { .. } => "local",
        Resolution::NotLocal => return None,
        Resolution::UnknownKey { .. } => "unknown_key",
        Resolution::KeyCollision { .. } => "key_collision",
        Resolution::UndefinedToken { .. } => "undefined_token",
        Resolution::AmbiguousToken { .. } => "ambiguous_token",
        Resolution::CrossRepo { .. } => "cross_repo",
        Resolution::Malformed { .. } => "malformed",
    })
}

fn resolution_dst_key(res: &Resolution) -> Option<String> {
    match res {
        Resolution::File { dst } | Resolution::Entry { dst, .. } => Some(dst.as_str().to_owned()),
        _ => None,
    }
}

fn citation_target(reference: &Reference) -> (Option<String>, Option<String>, Option<String>) {
    match reference {
        Reference::File { repo, key } => (
            repo.as_ref().map(|r| r.as_str().to_owned()),
            Some(key.as_str().to_owned()),
            None,
        ),
        Reference::Entry { repo, key, token } => (
            repo.as_ref().map(|r| r.as_str().to_owned()),
            Some(key.as_str().to_owned()),
            Some(token.clone()),
        ),
        Reference::Bare { .. } => (None, None, None),
        Reference::Malformed { raw } => (None, Some(raw.clone()), None),
    }
}

fn walk_markdown_files(root: &Path) -> Vec<String> {
    fn visit(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if ft.is_dir() {
                if name_str.starts_with('.')
                    || matches!(name_str, "target" | "node_modules" | "__pycache__")
                {
                    continue;
                }
                visit(root, &entry.path(), out);
            } else if ft.is_file() && name_str.ends_with(".md") {
                if let Ok(rel) = entry.path().strip_prefix(root) {
                    out.push(crate::util::fs::to_forward_slash(rel));
                }
            }
        }
    }

    let mut out = Vec::new();
    visit(root, root, &mut out);
    out.sort();
    out
}

// ---------------------------------------------------------------------------
// Write-Time CLI / JSON Relation Parsing, Normalization & Closed-World Gate
// ---------------------------------------------------------------------------

/// Collision-free CLI relation shorthands accepted by `box add` and `box edit`.
/// (Note: `--related` and `--parent` are intentionally omitted as bare flags so they never collide
/// with declared collection fields such as `bug`'s `related`; they remain usable via `--rel related=K`
/// and `--rel parent=K`.)
pub const CLI_RELATION_SHORTHANDS: &[(&str, &str)] = &[
    ("--depends-on", "depends_on"),
    ("--blocks", "blocks"),
    ("--blocked-by", "blocked_by"),
    ("--waits-on", "waits_on"),
    ("--rests-on", "rests_on"),
    ("--supports", "supports"),
    ("--assumes", "assumes"),
    ("--supersedes", "supersedes"),
    ("--conflicts-with", "conflicts_with"),
    ("--contradicts", "contradicts"),
    ("--excludes", "excludes"),
    ("--implements", "implements"),
    ("--implemented-by", "implemented_by"),
    ("--verified-by", "verified_by"),
    ("--verifies", "verifies"),
    ("--proved-by", "proved_by"),
    ("--part-of", "part_of"),
    ("--contains", "contains"),
    ("--relates-to", "relates_to"),
    ("--see-also", "see_also"),
    ("--duplicates", "duplicates"),
    ("--promoted-from", "promoted_from"),
    ("--promoted-to", "promoted_to"),
    ("--discovered-from", "discovered_from"),
    ("--grown-from", "grown_from"),
    ("--caused-by", "caused_by"),
];

/// Parse `--rel`, `--unrel`, or an ergonomic relation shorthand at `args[i]`.
///
/// Returns:
/// - `Ok(None)` when `args[i]` is not a relation flag,
/// - `Ok(Some((is_remove, raw_rel, raw_target, consumed_args)))` on match,
/// - `Err(reason)` on malformed usage (for example missing `=`, missing target, or `--unrel` on `add`).
pub fn parse_rel_cli_arg(
    args: &[String],
    i: usize,
    allow_unrel: bool,
) -> Result<Option<(bool, String, String, usize)>, String> {
    let arg = args[i].as_str();
    let is_json_like = |s: &str| {
        let t = s.trim_start();
        t.starts_with('{') || t.starts_with('@')
    };

    if arg == "--rel"
        || arg.starts_with("--rel=")
        || arg == "--unrel"
        || arg.starts_with("--unrel=")
    {
        let is_remove = arg == "--unrel" || arg.starts_with("--unrel=");
        let flag_name = if is_remove { "--unrel" } else { "--rel" };
        if is_remove && !allow_unrel {
            return Err(
                "`--unrel` removes a relation from an existing entry; use `codescout box <key> edit <entry> --unrel <rel>=<target>`"
                    .to_owned(),
            );
        }
        if let Some(inline) = arg.strip_prefix(&format!("{flag_name}=")) {
            let Some((rel, target)) = inline.split_once('=') else {
                return Err(format!(
                    "`{flag_name}` requires `<rel>=<key>` (for example `{flag_name} depends_on=other-key`)"
                ));
            };
            if rel.trim().is_empty() || target.trim().is_empty() {
                return Err(format!(
                    "`{flag_name}` requires non-empty `<rel>=<key>` (for example `{flag_name} depends_on=other-key`)"
                ));
            }
            return Ok(Some((
                is_remove,
                rel.trim().to_owned(),
                target.trim().to_owned(),
                1,
            )));
        }
        let Some(first) = args.get(i + 1).map(String::as_str) else {
            return Err(format!(
                "`{flag_name}` needs `<rel>=<key>` (for example `{flag_name} depends_on=other-key`)"
            ));
        };
        if first.starts_with("--") {
            return Err(format!(
                "`{flag_name}` needs `<rel>=<key>` (for example `{flag_name} depends_on=other-key`)"
            ));
        }
        if let Some((rel, target)) = first.split_once('=') {
            if rel.trim().is_empty() || target.trim().is_empty() {
                return Err(format!(
                    "`{flag_name}` requires non-empty `<rel>=<key>` (for example `{flag_name} depends_on=other-key`)"
                ));
            }
            return Ok(Some((
                is_remove,
                rel.trim().to_owned(),
                target.trim().to_owned(),
                2,
            )));
        }
        // Two-argument form: `--rel <rel> <key>`.
        if let Some(second) = args.get(i + 2).map(String::as_str) {
            if !second.starts_with("--") && !is_json_like(second) && !second.trim().is_empty() {
                return Ok(Some((
                    is_remove,
                    first.trim().to_owned(),
                    second.trim().to_owned(),
                    3,
                )));
            }
        }
        return Err(format!(
            "`{flag_name}` needs `<rel>=<key>` or `<rel> <key>` (for example `{flag_name} depends_on=other-key`)"
        ));
    }

    for &(flag, rel_name) in CLI_RELATION_SHORTHANDS {
        if arg == flag {
            let Some(target) = args.get(i + 1).map(String::as_str) else {
                return Err(format!("`{flag}` needs a target entry key: `{flag} <key>`"));
            };
            if target.starts_with("--") || target.trim().is_empty() {
                return Err(format!("`{flag}` needs a target entry key: `{flag} <key>`"));
            }
            return Ok(Some((
                false,
                rel_name.to_owned(),
                target.trim().to_owned(),
                2,
            )));
        }
        if let Some(inline) = arg.strip_prefix(&format!("{flag}=")) {
            if inline.trim().is_empty() {
                return Err(format!("`{flag}` needs a target entry key: `{flag}=<key>`"));
            }
            return Ok(Some((
                false,
                rel_name.to_owned(),
                inline.trim().to_owned(),
                1,
            )));
        }
    }

    Ok(None)
}

/// Parse `--distinct-from <key>` or `--distinct-from=<key>` at `args[i]`.
///
/// Strips optional `[[...]]` brackets around `<key>`. Returns:
/// - `Ok(None)` when `args[i]` is not `--distinct-from`,
/// - `Ok(Some((bare_key, consumed_args)))` on match,
/// - `Err(reason)` when `<key>` is missing or empty.
pub fn parse_distinct_from_cli_arg(
    args: &[String],
    i: usize,
) -> Result<Option<(String, usize)>, String> {
    let arg = args[i].as_str();
    let clean = |raw: &str| -> String {
        let t = raw.trim();
        t.strip_prefix("[[")
            .and_then(|r| r.strip_suffix("]]"))
            .unwrap_or(t)
            .trim()
            .to_owned()
    };
    if arg == "--distinct-from" {
        let Some(target) = args.get(i + 1).map(String::as_str) else {
            return Err(
                "`--distinct-from` needs a target entry key: `--distinct-from <key>`".to_owned(),
            );
        };
        if target.starts_with("--") {
            return Err(
                "`--distinct-from` needs a target entry key: `--distinct-from <key>`".to_owned(),
            );
        }
        let bare = clean(target);
        if bare.is_empty() {
            return Err(
                "`--distinct-from` needs a non-empty entry key: `--distinct-from <key>`".to_owned(),
            );
        }
        return Ok(Some((bare, 2)));
    }
    if let Some(inline) = arg.strip_prefix("--distinct-from=") {
        let bare = clean(inline);
        if bare.is_empty() {
            return Err(
                "`--distinct-from` needs a non-empty entry key: `--distinct-from=<key>`".to_owned(),
            );
        }
        return Ok(Some((bare, 1)));
    }
    Ok(None)
}

/// Parse JSON `"relations"` or `"unrelations"` into `(raw_rel, raw_target)` pairs.
/// Accepts `{"depends_on": "k"}`, `{"depends_on": ["k1", "k2"]}`, or `["depends_on=k"]`.
pub fn parse_json_relation_map(
    val: &serde_json::Value,
    key_name: &str,
) -> Result<Vec<(String, String)>, String> {
    if val.is_null() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    if let Some(map) = val.as_object() {
        for (rel, targets) in map {
            match targets {
                serde_json::Value::String(s) => {
                    if s.trim().is_empty() {
                        return Err(format!(
                            "`{key_name}.{rel}` must hold non-empty target keys"
                        ));
                    }
                    out.push((rel.clone(), s.trim().to_owned()));
                }
                serde_json::Value::Array(arr) => {
                    for item in arr {
                        let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                            return Err(format!(
                                "`{key_name}.{rel}` must be a key string or an array of non-empty key strings"
                            ));
                        };
                        out.push((rel.clone(), s.to_owned()));
                    }
                }
                _ => {
                    return Err(format!(
                        "`{key_name}.{rel}` must be a key string or an array of key strings"
                    ));
                }
            }
        }
        return Ok(out);
    }
    if let Some(arr) = val.as_array() {
        for item in arr {
            let Some(pair) = item.as_str() else {
                return Err(format!(
                    "`{key_name}` array items must be `<rel>=<key>` strings"
                ));
            };
            let Some((rel, target)) = pair.split_once('=') else {
                return Err(format!(
                    "`{key_name}` item {pair:?} must have shape `<rel>=<key>`"
                ));
            };
            if rel.trim().is_empty() || target.trim().is_empty() {
                return Err(format!(
                    "`{key_name}` item {pair:?} must have non-empty `<rel>=<key>`"
                ));
            }
            out.push((rel.trim().to_owned(), target.trim().to_owned()));
        }
        return Ok(out);
    }
    Err(format!(
        "`{key_name}` must be an object mapping relation names to target keys (such as {{\"depends_on\": [\"other-key\"]}})"
    ))
}

/// Prepared structural body relation mutations (`(candidate_labels_to_remove, form)` and
/// `(target_label_to_add, form)`), plus one-line `"understood ..."` notes.
#[derive(Debug, Clone, Default)]
pub struct PreparedRelationEdits {
    pub adds: Vec<(String, String)>,
    pub removes: Vec<(Vec<String>, String)>,
    pub understood: Vec<String>,
}

/// Result of resolving an address-qualified target token (such as `<box>/<collection>/<key>` or
/// `<box>/<collection>/<key>:TOKEN`) against the repository's collections and KG documents.
enum QualifiedTarget {
    /// Target is not address-qualified (0 slashes, 1 slash when `allow_leaf_prefix` is false, or
    /// tail is not a valid document key, e.g. a source file path like `src/main.rs`).
    NotAddressQualified,
    /// Unambiguously matched an existing unique-key entry in the named collection; `normalized` is
    /// the bare key (or `key:TOKEN`).
    Resolved { normalized: String },
    /// Multiple documents share the derived stem `<key>`, so the bare key is ambiguous.
    AmbiguousKey { key: String, locations: Vec<String> },
    /// The entry `<key>` exists, but in `actual_collection` rather than `given_prefix`.
    WrongCollection {
        given_prefix: String,
        key: String,
        bare_target: String,
        actual_collection: String,
    },
    /// `given_prefix` is a known collection in this repository and `key` has valid key syntax,
    /// but no entry with that key exists in `given_prefix`.
    MissingInCollection {
        given_prefix: String,
        key: String,
        bare_target: String,
    },
    /// `given_prefix` has collection-address syntax and `key` has valid key syntax, but no
    /// collection with address `given_prefix` exists in this repository.
    UnknownCollection {
        given_prefix: String,
        bare_target: String,
    },
}

fn shared_stem_locations(kg: &KgInput, key_str: &str) -> Vec<String> {
    kg.docs
        .iter()
        .filter(|d| {
            !d.has_key
                && key_of(&d.rel_path)
                    .ok()
                    .is_some_and(|k| k.as_str() == key_str)
        })
        .map(|d| match &d.collection {
            Some(coll) => format!("`{coll}` ({})", d.rel_path),
            None => d.rel_path.clone(),
        })
        .collect()
}

fn collection_matches_prefix(collection: &str, prefix: &str) -> bool {
    collection == prefix || collection.ends_with(&format!("/{prefix}"))
}

fn resolve_qualified_target(
    root: &Path,
    kg: &KgInput,
    siblings: &[super::overlay::OverlayDecision],
    bare: &str,
    allow_leaf_prefix: bool,
) -> QualifiedTarget {
    let Some((prefix, tail)) = bare.rsplit_once('/') else {
        return QualifiedTarget::NotAddressQualified;
    };
    let multi_slash = prefix.contains('/');
    if !multi_slash && !allow_leaf_prefix {
        return QualifiedTarget::NotAddressQualified;
    }
    let key_str = match parse_cite_target(tail) {
        Reference::File { repo: None, key } => key.as_str().to_owned(),
        Reference::Entry {
            repo: None, key, ..
        } if !allow_leaf_prefix => key.as_str().to_owned(),
        _ => return QualifiedTarget::NotAddressQualified,
    };

    // Check local shared-stem collisions BEFORE sibling-worktree overlay lookup so an active
    // sibling decision cannot hide local stem ambiguity.
    let shared_locations = shared_stem_locations(kg, &key_str);
    if !shared_locations.is_empty() {
        return QualifiedTarget::AmbiguousKey {
            key: key_str,
            locations: shared_locations,
        };
    }

    let actual_collection = kg
        .docs
        .iter()
        .find(|d| d.has_key && d.key == key_str)
        .and_then(|d| d.collection.clone())
        .or_else(|| {
            siblings
                .iter()
                .find(|s| s.entry_key == key_str)
                .map(|s| s.box_key.clone())
        });

    let mut known_collections: BTreeSet<String> = collection_addresses(root)
        .into_iter()
        .map(|a| a.to_string())
        .collect();
    for d in &kg.docs {
        if let Some(c) = &d.collection {
            known_collections.insert(c.clone());
        }
    }
    for s in siblings {
        known_collections.insert(s.box_key.clone());
    }

    let is_address_shaped = if multi_slash {
        matches!(
            crate::librarian::lifecycle::address::parse_target(prefix),
            Ok(crate::librarian::lifecycle::address::Target::Address(_))
        )
    } else {
        Key::parse(prefix).is_ok()
    };

    if let Some(actual) = actual_collection {
        if collection_matches_prefix(&actual, prefix) {
            return QualifiedTarget::Resolved {
                normalized: tail.to_owned(),
            };
        }
        if known_collections
            .iter()
            .any(|c| collection_matches_prefix(c, prefix))
            || is_address_shaped
        {
            return QualifiedTarget::WrongCollection {
                given_prefix: prefix.to_owned(),
                key: key_str,
                bare_target: tail.to_owned(),
                actual_collection: actual,
            };
        }
        return QualifiedTarget::NotAddressQualified;
    }

    let suffix_matches: Vec<&String> = known_collections
        .iter()
        .filter(|c| collection_matches_prefix(c, prefix))
        .collect();
    if let [only] = suffix_matches.as_slice() {
        return QualifiedTarget::MissingInCollection {
            given_prefix: (*only).clone(),
            key: key_str,
            bare_target: tail.to_owned(),
        };
    }
    if suffix_matches.len() > 1 {
        return QualifiedTarget::MissingInCollection {
            given_prefix: prefix.to_owned(),
            key: key_str,
            bare_target: tail.to_owned(),
        };
    }
    if is_address_shaped {
        QualifiedTarget::UnknownCollection {
            given_prefix: prefix.to_owned(),
            bare_target: tail.to_owned(),
        }
    } else {
        QualifiedTarget::NotAddressQualified
    }
}

struct TargetResolutionError {
    expected: String,
    remedy: String,
}

#[allow(clippy::too_many_arguments)]
fn resolve_relation_target(
    root: &Path,
    kg: &KgInput,
    siblings: &[super::overlay::OverlayDecision],
    box_address: &str,
    raw: &str,
    rel: &str,
    understood: &mut Vec<String>,
    allow_malformed: bool,
) -> Result<(String, String), TargetResolutionError> {
    let trimmed = raw.trim();
    let (inner, had_brackets) = match trimmed
        .strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
    {
        Some(inner) => (inner.trim(), true),
        None => (trimmed, false),
    };
    if inner.is_empty() || inner.chars().any(char::is_whitespace) || inner.contains(['[', ']']) {
        return Err(TargetResolutionError {
            expected: format!("valid target key for `{rel}` (invalid relation target {raw:?})"),
            remedy: format!(
                "pass a bare entry key (lowercase letters, digits, hyphens), or run `codescout box {box_address} list`"
            ),
        });
    }

    match resolve_qualified_target(root, kg, siblings, inner, false) {
        QualifiedTarget::Resolved { normalized } => {
            let note = format!("{rel}: {trimmed} read as {normalized}");
            if !understood.contains(&note) {
                understood.push(note);
            }
            return Ok((normalized.clone(), format!("[[{normalized}]]")));
        }
        QualifiedTarget::AmbiguousKey { key, locations } if !allow_malformed => {
            return Err(TargetResolutionError {
                expected: format!(
                    "unique document key for `{rel}` (`{key}` is shared by multiple documents: {})",
                    locations.join(", ")
                ),
                remedy: format!(
                    "rename one of the files sharing key `{key}` so its key is unique, then link the bare key"
                ),
            });
        }
        QualifiedTarget::WrongCollection {
            given_prefix,
            key,
            bare_target,
            actual_collection,
        } if !allow_malformed => {
            return Err(TargetResolutionError {
                expected: format!(
                    "valid target key for `{rel}` (target {inner:?} names collection `{given_prefix}`, but `{key}` lives in `{actual_collection}`)"
                ),
                remedy: format!(
                    "drop the address prefix and pass the bare key `{bare_target}` (or run `codescout box {actual_collection} list`)"
                ),
            });
        }
        QualifiedTarget::MissingInCollection {
            given_prefix,
            key,
            bare_target,
        } if !allow_malformed => {
            return Err(TargetResolutionError {
                expected: format!(
                    "relation `{rel}` target `{bare_target}` to resolve (no entry in `{given_prefix}` has key `{key}`)"
                ),
                remedy: format!(
                    "pass the bare entry key (drop `{given_prefix}/`); run `codescout box {given_prefix} list`"
                ),
            });
        }
        QualifiedTarget::UnknownCollection {
            given_prefix,
            bare_target,
        } if !allow_malformed => {
            return Err(TargetResolutionError {
                expected: format!(
                    "valid target key for `{rel}` (target {inner:?} is not a valid document key; no collection `{given_prefix}` exists)"
                ),
                remedy: format!(
                    "drop the `{given_prefix}/` address prefix and pass the bare entry key (e.g. `{bare_target}`), or run `codescout box {box_address} list`"
                ),
            });
        }
        _ => {}
    }

    match parse_cite_target(inner) {
        Reference::File { .. } | Reference::Entry { .. } => {
            if had_brackets {
                let note = format!("{rel}: {trimmed} read as {inner}");
                if !understood.contains(&note) {
                    understood.push(note);
                }
            }
            Ok((inner.to_owned(), format!("[[{inner}]]")))
        }
        Reference::Malformed { .. } if allow_malformed => {
            if had_brackets {
                let note = format!("{rel}: {trimmed} read as {inner}");
                if !understood.contains(&note) {
                    understood.push(note);
                }
            }
            Ok((inner.to_owned(), format!("[[{inner}]]")))
        }
        Reference::Bare { .. } | Reference::Malformed { .. } => {
            let remedy = if inner.contains('/') {
                format!(
                    "pass a bare entry key (drop any path or `<box>/<collection>/` prefix), or run `codescout box {box_address} list`"
                )
            } else {
                format!(
                    "pass a bare document key (lowercase letters, digits, hyphens), or run `codescout box {box_address} list`"
                )
            };
            Err(TargetResolutionError {
                expected: format!(
                    "valid target key for `{rel}` (target {inner:?} is not a valid document key)"
                ),
                remedy,
            })
        }
    }
}

/// True when `body` holds a removable relation matching `(labels, form)` literally.
fn body_holds_literal_relation(body: &str, labels: &[String], form: &str) -> bool {
    if body.is_empty() {
        return false;
    }
    let sim_doc = format!("---\ntitle: t\n---\n\n{}", body.trim_start_matches('\n'));
    labels
        .iter()
        .any(|lbl| matches!(remove_relation(&sim_doc, lbl, form), Ok(Some(_))))
}

/// Resolve `--distinct-from` / JSON `"distinct_from"` target tokens against the repository KG
/// and active sibling-worktree decisions.
///
/// Bare keys pass through untouched with no KG load. Tokens containing `/` are resolved as
/// `<box>/<collection>/<key>` (or unambiguous `<collection>/<key>`): valid entries normalize to
/// the bare key with a one-line `understood` note, while wrong-collection, shared-stem, or
/// unknown-address targets are refused honestly with a [`crate::error::RecoverableError`].
pub fn resolve_distinct_from_targets(
    root: &Path,
    raw_targets: &[String],
    overlay_ctx: Option<&super::overlay::OverlayContext>,
) -> Result<(Vec<String>, Vec<String>), crate::error::RecoverableError> {
    if raw_targets.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    fn strip(raw: &str) -> (&str, &str) {
        let trimmed = raw.trim();
        let inner = trimmed
            .strip_prefix("[[")
            .and_then(|r| r.strip_suffix("]]"))
            .map(str::trim)
            .unwrap_or(trimmed);
        (trimmed, inner)
    }
    let needs_kg = raw_targets.iter().any(|raw| strip(raw).1.contains('/'));
    let (kg_opt, siblings) = if needs_kg {
        let default_overlay;
        let eff_overlay = match overlay_ctx {
            Some(ctx) => ctx,
            None => {
                default_overlay = super::overlay::OverlayContext::from_env();
                &default_overlay
            }
        };
        let siblings = super::overlay::active_sibling_decisions_readonly(root, eff_overlay);
        (Some(load_kg_input(root)), siblings)
    } else {
        (None, Vec::new())
    };

    let mut resolved = Vec::with_capacity(raw_targets.len());
    let mut understood = Vec::new();
    for raw in raw_targets {
        let (trimmed, inner) = strip(raw);
        if inner.is_empty() {
            continue;
        }
        if !inner.contains('/') {
            if !resolved.iter().any(|k| k == inner) {
                resolved.push(inner.to_owned());
            }
            continue;
        }
        let kg = kg_opt
            .as_ref()
            .expect("kg loaded whenever any distinct_from target contains '/'");
        match resolve_qualified_target(root, kg, &siblings, inner, true) {
            QualifiedTarget::Resolved { normalized } => {
                if !resolved.iter().any(|k| k == &normalized) {
                    resolved.push(normalized.clone());
                }
                let note = format!("distinct_from: {trimmed} read as {normalized}");
                if !understood.contains(&note) {
                    understood.push(note);
                }
            }
            QualifiedTarget::AmbiguousKey { key, locations } => {
                return Err(crate::error::RecoverableError::with_hint(
                    format!(
                        "`--distinct-from {trimmed}`: key `{key}` is shared by multiple documents ({})",
                        locations.join(", ")
                    ),
                    format!(
                        "rename one of the files sharing key `{key}` so its key is unique"
                    ),
                ));
            }
            QualifiedTarget::WrongCollection {
                given_prefix,
                key,
                bare_target,
                actual_collection,
            } => {
                return Err(crate::error::RecoverableError::with_hint(
                    format!(
                        "`--distinct-from {trimmed}` names collection `{given_prefix}`, but `{key}` lives in `{actual_collection}`"
                    ),
                    format!(
                        "drop the address prefix and pass `--distinct-from {bare_target}` (or `--distinct-from {actual_collection}/{bare_target}`)"
                    ),
                ));
            }
            QualifiedTarget::MissingInCollection {
                given_prefix, key, ..
            } => {
                return Err(crate::error::RecoverableError::with_hint(
                    format!("`--distinct-from {trimmed}`: no entry in `{given_prefix}` has key `{key}`"),
                    format!(
                        "pass the bare entry key of the overlapping entry (check `codescout box {given_prefix} list`)"
                    ),
                ));
            }
            QualifiedTarget::UnknownCollection {
                given_prefix,
                bare_target,
            } => {
                return Err(crate::error::RecoverableError::with_hint(
                    format!("`--distinct-from {trimmed}`: no collection `{given_prefix}` exists"),
                    format!(
                        "drop `{given_prefix}/` and pass the bare entry key `--distinct-from {bare_target}`"
                    ),
                ));
            }
            QualifiedTarget::NotAddressQualified => {
                return Err(crate::error::RecoverableError::with_hint(
                    format!("`--distinct-from {trimmed}` is not a valid entry key"),
                    "pass the bare entry key (without file extensions or paths)",
                ));
            }
        }
    }
    Ok((resolved, understood))
}

pub fn candidate_removal_labels(target_rel: &str, target_label: &str) -> Vec<String> {
    let mut labels = vec![target_label.to_owned()];
    for spec in &CORE_RELATIONS {
        if spec.canonical == target_rel {
            for alias in spec.aliases {
                if let Ok(lbl) = label_for_rel(alias) {
                    if !labels.contains(&lbl) {
                        labels.push(lbl);
                    }
                }
            }
        }
    }
    labels
}

/// Apply `PreparedRelationEdits` onto a Markdown body string (with no frontmatter prefix),
/// returning the new body text.
pub fn apply_relation_edits_to_body(
    body: &str,
    edits: &PreparedRelationEdits,
) -> anyhow::Result<String> {
    if edits.adds.is_empty() && edits.removes.is_empty() {
        return Ok(body.to_owned());
    }
    let had_leading_newline = body.starts_with('\n');
    let mut doc = if body.is_empty() {
        "---\ntitle: t\n---\n".to_owned()
    } else {
        format!("---\ntitle: t\n---\n\n{}", body.trim_start_matches('\n'))
    };
    for (labels, form) in &edits.removes {
        for lbl in labels {
            if let Some(next) = remove_relation(&doc, lbl, form)? {
                doc = next;
            }
        }
    }
    for (lbl, form) in &edits.adds {
        if let Some(next) = splice_relation(&doc, lbl, form)? {
            doc = next;
        }
    }
    let (_, after) = frontmatter::parse(&doc)?;
    let cleaned = if !had_leading_newline {
        after.strip_prefix('\n').unwrap_or(after)
    } else {
        after
    };
    Ok(cleaned.to_owned())
}

/// Resolve CLI/JSON relation names against ontology + `schema.relations`, check target existence,
/// splice into `body` (on `add`), and enforce closed-world `RelationShape` + acyclicity + conflict
/// rules via [`evaluate_kg`], returning `(new_body, understood_notes)` or a [`FailureWitness`].
#[allow(clippy::too_many_arguments)]
pub fn validate_and_apply_relations_on_add(
    root: &Path,
    box_address: &str,
    schema: &CollectionSchema,
    subject_label: &str,
    kind: &str,
    status: &str,
    body: &str,
    rel_adds: &[(String, String)],
    overlay_ctx: Option<&super::overlay::OverlayContext>,
) -> Result<(String, Vec<String>), Box<FailureWitness>> {
    let custom_relations: BTreeSet<String> = schema.relations.keys().cloned().collect();
    if rel_adds.is_empty() && schema.relations.is_empty() {
        return Ok((body.to_owned(), Vec::new()));
    }

    let mut kg = load_kg_input(root);
    let default_overlay;
    let eff_overlay = match overlay_ctx {
        Some(ctx) => ctx,
        None => {
            default_overlay = super::overlay::OverlayContext::from_env();
            &default_overlay
        }
    };
    let siblings = super::overlay::active_sibling_decisions_readonly(root, eff_overlay);

    let mut prepared = PreparedRelationEdits::default();
    let mut added_pairs: Vec<(String, String, String)> = Vec::new();
    for (raw_rel, raw_target) in rel_adds {
        let resolved = match resolve_cli_relation(raw_rel, &custom_relations) {
            Ok(r) => r,
            Err(valid) => {
                return Err(Box::new(FailureWitness::new(
                    "ontology.unknown_relation",
                    subject_label.to_owned(),
                    vec![subject_label.to_owned(), format!("{raw_rel} -> {raw_target}")],
                    format!("known relation in [{}]", valid.join(", ")),
                    format!("codescout box {box_address} add --title {subject_label:?} --rel relates_to={raw_target}"),
                )));
            }
        };
        if resolved.was_alias {
            let note = format!(
                "{}: read as {} (**{}:**)",
                resolved.written_rel, resolved.target_rel, resolved.target_label
            );
            if !prepared.understood.contains(&note) {
                prepared.understood.push(note);
            }
        }
        let (bare, form) = resolve_relation_target(
            root,
            &kg,
            &siblings,
            box_address,
            raw_target,
            &resolved.target_rel,
            &mut prepared.understood,
            false,
        )
        .map_err(|err| {
            Box::new(FailureWitness::new(
                "graph.broken_relation_target",
                subject_label.to_owned(),
                vec![
                    subject_label.to_owned(),
                    format!("{} -> {raw_target}", resolved.target_rel),
                ],
                err.expected,
                err.remedy,
            ))
        })?;
        prepared.adds.push((resolved.target_label.clone(), form));
        added_pairs.push((resolved.target_rel, resolved.canonical_rel, bare));
    }

    let new_body = apply_relation_edits_to_body(body, &prepared).map_err(|e| {
        Box::new(FailureWitness::new(
            "ontology.unreadable_relation_splice",
            subject_label.to_owned(),
            vec![subject_label.to_owned()],
            format!("body where relation lines read back cleanly ({e})"),
            "close any unclosed code fence in the body before adding `--rel`".to_owned(),
        ))
    })?;

    let sim_key = "__new_entry__".to_owned();
    check_simulated_kg(
        root,
        &mut kg,
        &sim_key,
        subject_label,
        box_address,
        schema,
        kind,
        status,
        &new_body,
        &added_pairs,
        None,
        None,
        overlay_ctx,
    )?;

    Ok((new_body, prepared.understood))
}

/// Validate a pre-spliced or hand-authored `add` entry body (and optional `fields`) against
/// closed-world shapes, broken relation targets, cycles, and active conflicts. Shared by both CLI
/// `box add` and MCP `memory(action="add")` through `file_entry_in`.
#[allow(clippy::too_many_arguments)]
pub fn validate_entry_body_on_add(
    root: &Path,
    box_address: &str,
    schema: &CollectionSchema,
    subject_label: &str,
    kind: &str,
    status: &str,
    body: &str,
    fields: Option<&serde_json::Value>,
    overlay_ctx: Option<&super::overlay::OverlayContext>,
) -> Result<(), Box<FailureWitness>> {
    let custom_relations: BTreeSet<String> = schema.relations.keys().cloned().collect();
    let full_sim_doc = format!("---\ntitle: t\n---\n\n{body}");
    let has_typed_body_rel = relations_outside_events(&full_sim_doc)
        .iter()
        .any(|r| classify_relation_label(&r.label, &custom_relations).is_some());
    let fields_obj = fields.and_then(serde_json::Value::as_object);
    let has_ref_field = fields_obj.is_some_and(|m| {
        m.keys()
            .any(|k| matches!(schema.fields.get(k), Some(FieldType::Ref { .. })))
    });
    if schema.relations.is_empty() && !has_typed_body_rel && !has_ref_field {
        return Ok(());
    }

    let mut kg = load_kg_input(root);
    let sim_key = "__new_entry__".to_owned();
    check_simulated_kg(
        root,
        &mut kg,
        &sim_key,
        subject_label,
        box_address,
        schema,
        kind,
        status,
        body,
        &[],
        fields_obj,
        None,
        overlay_ctx,
    )
}

/// Validate a raw body rewrite (`--old`/`--new`, `--text body`, or MCP `memory(action="edit")`) on
/// an existing live entry before writing to disk. `updated_fields` are the declared fields the same
/// write sets.
#[allow(clippy::too_many_arguments)]
pub fn validate_body_rewrite_on_edit(
    root: &Path,
    box_address: &str,
    schema: &CollectionSchema,
    entry_key: &str,
    kind: &str,
    status: &str,
    old_body: &str,
    new_body: &str,
    updated_fields: Option<&serde_json::Map<String, serde_json::Value>>,
    overlay_ctx: Option<&super::overlay::OverlayContext>,
) -> Result<(), Box<FailureWitness>> {
    let custom_relations: BTreeSet<String> = schema.relations.keys().cloned().collect();
    let typed_rels_of = |b: &str| -> Vec<(String, String)> {
        let doc = format!("---\ntitle: t\n---\n\n{b}");
        relations_outside_events(&doc)
            .into_iter()
            .filter_map(|r| {
                let res = classify_relation_label(&r.label, &custom_relations)?;
                Some((res.written_rel, format!("{:?}", r.reference)))
            })
            .collect()
    };
    let old_rels = typed_rels_of(old_body);
    let new_rels = typed_rels_of(new_body);
    if old_rels == new_rels {
        return Ok(());
    }

    let mut kg = load_kg_input(root);
    let baseline = evaluate_kg(&kg).witnesses;
    check_simulated_kg(
        root,
        &mut kg,
        entry_key,
        entry_key,
        box_address,
        schema,
        kind,
        status,
        new_body,
        &[],
        updated_fields,
        Some(&baseline),
        overlay_ctx,
    )
}

/// Validate closing a judged entry into a terminal-yet-in-force status (such as `adopted` on
/// `type: decision`), ensuring `conflict.active_conflict`, closed-world `when_status` shapes, and
/// DAG cycle rules run before any bytes are written.
#[allow(clippy::too_many_arguments)]
pub fn validate_close_into_in_force(
    root: &Path,
    box_address: &str,
    schema: &CollectionSchema,
    entry_key: &str,
    kind: &str,
    next_status: &str,
    post_body: &str,
    overlay_ctx: Option<&super::overlay::OverlayContext>,
) -> Result<(), Box<FailureWitness>> {
    let mut kg = load_kg_input(root);
    let baseline = evaluate_kg(&kg).witnesses;
    check_simulated_kg(
        root,
        &mut kg,
        entry_key,
        entry_key,
        box_address,
        schema,
        kind,
        next_status,
        post_body,
        &[],
        None,
        Some(&baseline),
        overlay_ctx,
    )
}

/// Validate and prepare structural relation mutations (plus status and field updates) on `box edit`
/// before writing any bytes. `body` is the body the write leaves before those relation edits, when
/// the same write changes it; without one the body on disk is judged.
#[allow(clippy::too_many_arguments)]
pub fn validate_and_prepare_relations_on_edit(
    root: &Path,
    box_address: &str,
    schema: &CollectionSchema,
    entry_key: &str,
    entry_rel_path: &str,
    kind: &str,
    current_status: &str,
    next_status: &str,
    updated_fields: Option<&serde_json::Map<String, serde_json::Value>>,
    rel_adds: &[(String, String)],
    rel_removes: &[(String, String)],
    overlay_ctx: Option<&super::overlay::OverlayContext>,
    body: Option<&str>,
) -> Result<PreparedRelationEdits, Box<FailureWitness>> {
    let custom_relations: BTreeSet<String> = schema.relations.keys().cloned().collect();
    let has_field_updates = updated_fields.is_some_and(|m| !m.is_empty());
    if rel_adds.is_empty()
        && rel_removes.is_empty()
        && next_status == current_status
        && !has_field_updates
        && schema.relations.is_empty()
    {
        return Ok(PreparedRelationEdits::default());
    }

    let mut kg = load_kg_input(root);
    let default_overlay;
    let eff_overlay = match overlay_ctx {
        Some(ctx) => ctx,
        None => {
            default_overlay = super::overlay::OverlayContext::from_env();
            &default_overlay
        }
    };
    let siblings = super::overlay::active_sibling_decisions_readonly(root, eff_overlay);

    let existing_raw = match body {
        Some(_) => String::new(),
        None => read_door::for_project(root)
            .text(&root.join(entry_rel_path))
            .unwrap_or_default(),
    };
    let existing_body = body.unwrap_or_else(|| {
        frontmatter::parse(&existing_raw)
            .map(|(_, b)| b)
            .unwrap_or(existing_raw.as_str())
    });

    let mut prepared = PreparedRelationEdits::default();
    let mut added_pairs: Vec<(String, String, String)> = Vec::new();

    for (raw_rel, raw_target) in rel_removes {
        let resolved = match resolve_cli_relation(raw_rel, &custom_relations) {
            Ok(r) => r,
            Err(valid) => {
                return Err(Box::new(FailureWitness::new(
                    "ontology.unknown_relation",
                    entry_key.to_owned(),
                    vec![entry_key.to_owned(), format!("unrel {raw_rel} -> {raw_target}")],
                    format!("known relation in [{}]", valid.join(", ")),
                    format!("codescout box {box_address} edit {entry_key} --unrel relates_to={raw_target}"),
                )));
            }
        };
        if resolved.was_alias {
            let note = format!(
                "{}: read as {} (**{}:**)",
                resolved.written_rel, resolved.target_rel, resolved.target_label
            );
            if !prepared.understood.contains(&note) {
                prepared.understood.push(note);
            }
        }
        let labels = candidate_removal_labels(&resolved.target_rel, &resolved.target_label);
        let trimmed = raw_target.trim();
        let (inner, had_brackets) = match trimmed
            .strip_prefix("[[")
            .and_then(|rest| rest.strip_suffix("]]"))
        {
            Some(inner) => (inner.trim(), true),
            None => (trimmed, false),
        };
        let literal_form = (!inner.is_empty()
            && !inner.chars().any(char::is_whitespace)
            && !inner.contains(['[', ']']))
        .then(|| format!("[[{inner}]]"));
        let form = if let Some(lit) = literal_form
            .as_ref()
            .filter(|f| body_holds_literal_relation(existing_body, &labels, f))
        {
            if had_brackets {
                let note = format!("{}: {trimmed} read as {inner}", resolved.target_rel);
                if !prepared.understood.contains(&note) {
                    prepared.understood.push(note);
                }
            }
            lit.clone()
        } else {
            let mut unrel_notes = Vec::new();
            let (_, resolved_form) = resolve_relation_target(
                root,
                &kg,
                &siblings,
                box_address,
                raw_target,
                &resolved.target_rel,
                &mut unrel_notes,
                true,
            )
            .map_err(|err| {
                Box::new(FailureWitness::new(
                    "graph.broken_relation_target",
                    entry_key.to_owned(),
                    vec![
                        entry_key.to_owned(),
                        format!("{} -> {raw_target}", resolved.target_rel),
                    ],
                    err.expected,
                    format!("codescout box {box_address} show {entry_key} --full"),
                ))
            })?;
            // If `--unrel` passed a multi-slash `<box>/<collection>/<tail>` whose target entry
            // was deleted, moved, or became ambiguous (so `resolve_relation_target` fell through
            // to the literal form), check whether the body holds `[[<tail>]]` literally and
            // remove that stale bare link with an `understood:` note.
            let tail_fallback = (literal_form.as_deref() == Some(resolved_form.as_str()))
                .then(|| inner.rsplit_once('/'))
                .flatten()
                .filter(|(prefix, tail)| {
                    prefix.contains('/')
                        && !tail.is_empty()
                        && !tail.chars().any(char::is_whitespace)
                        && !tail.contains(['[', ']'])
                })
                .and_then(|(_, tail)| {
                    let tf = format!("[[{tail}]]");
                    body_holds_literal_relation(existing_body, &labels, &tf).then_some((tail, tf))
                });
            if let Some((tail, tf)) = tail_fallback {
                let note = format!("{}: {trimmed} read as {tail}", resolved.target_rel);
                if !prepared.understood.contains(&note) {
                    prepared.understood.push(note);
                }
                tf
            } else {
                for note in unrel_notes {
                    if !prepared.understood.contains(&note) {
                        prepared.understood.push(note);
                    }
                }
                resolved_form
            }
        };
        prepared.removes.push((labels, form));
    }

    for (raw_rel, raw_target) in rel_adds {
        let resolved = match resolve_cli_relation(raw_rel, &custom_relations) {
            Ok(r) => r,
            Err(valid) => {
                return Err(Box::new(FailureWitness::new(
                    "ontology.unknown_relation",
                    entry_key.to_owned(),
                    vec![entry_key.to_owned(), format!("{raw_rel} -> {raw_target}")],
                    format!("known relation in [{}]", valid.join(", ")),
                    format!("codescout box {box_address} edit {entry_key} --rel relates_to={raw_target}"),
                )));
            }
        };
        if resolved.was_alias {
            let note = format!(
                "{}: read as {} (**{}:**)",
                resolved.written_rel, resolved.target_rel, resolved.target_label
            );
            if !prepared.understood.contains(&note) {
                prepared.understood.push(note);
            }
        }
        let (bare, form) = resolve_relation_target(
            root,
            &kg,
            &siblings,
            box_address,
            raw_target,
            &resolved.target_rel,
            &mut prepared.understood,
            false,
        )
        .map_err(|err| {
            Box::new(FailureWitness::new(
                "graph.broken_relation_target",
                entry_key.to_owned(),
                vec![
                    entry_key.to_owned(),
                    format!("{} -> {raw_target}", resolved.target_rel),
                ],
                err.expected,
                err.remedy,
            ))
        })?;
        prepared.adds.push((resolved.target_label.clone(), form));
        added_pairs.push((resolved.target_rel, resolved.canonical_rel, bare));
    }

    let new_body = apply_relation_edits_to_body(existing_body, &prepared).map_err(|e| {
        Box::new(FailureWitness::new(
            "ontology.unreadable_relation_splice",
            entry_key.to_owned(),
            vec![entry_key.to_owned()],
            format!("body where relation lines read back cleanly ({e})"),
            "close any unclosed code fence in the entry body before editing `--rel`".to_owned(),
        ))
    })?;

    let baseline = evaluate_kg(&kg).witnesses;
    check_simulated_kg(
        root,
        &mut kg,
        entry_key,
        entry_key,
        box_address,
        schema,
        kind,
        next_status,
        &new_body,
        &added_pairs,
        updated_fields,
        Some(&baseline),
        overlay_ctx,
    )?;

    Ok(prepared)
}

#[allow(clippy::too_many_arguments)]
fn check_simulated_kg(
    root: &Path,
    kg: &mut KgInput,
    sim_key: &str,
    display_subject: &str,
    box_address: &str,
    schema: &CollectionSchema,
    kind: &str,
    status: &str,
    new_body: &str,
    added_pairs: &[(String, String, String)],
    updated_fields: Option<&serde_json::Map<String, serde_json::Value>>,
    baseline: Option<&[FailureWitness]>,
    overlay_ctx: Option<&super::overlay::OverlayContext>,
) -> Result<(), Box<FailureWitness>> {
    let own_repo = read_door::for_project(root)
        .text(&root.join(REPO_FILE_REL))
        .ok()
        .and_then(|t| repo_name::parse_text(&t).ok());

    // Seed active sibling-worktree `overlay_decision` keys so write-time `--status proposed
    // --conflicts-with <sibling_key>` and `--distinct-from <sibling_key>` remedies resolve
    // cleanly before the sibling worktree merges.
    let default_overlay;
    let eff_overlay = match overlay_ctx {
        Some(ctx) => ctx,
        None => {
            default_overlay = super::overlay::OverlayContext::from_env();
            &default_overlay
        }
    };
    for sib in super::overlay::active_sibling_decisions_readonly(root, eff_overlay) {
        if !kg.docs.iter().any(|d| d.key == sib.entry_key)
            && shared_stem_locations(kg, &sib.entry_key).is_empty()
        {
            let leaf = sib
                .box_key
                .rsplit('/')
                .next()
                .unwrap_or(&sib.box_key)
                .to_owned();
            kg.docs.push(DocFact {
                key: sib.entry_key.clone(),
                has_key: true,
                rel_path: format!("docs/boxes/{}/{}.md", sib.box_key, sib.entry_key),
                title: sib.title,
                collection: Some(sib.box_key),
                collection_leaf: Some(leaf),
                doc_kind: "entry".to_owned(),
                entry_kind: Some(sib.entry_kind.clone()),
                type_name: core_type_of_kind(&sib.entry_kind),
                status: sib.status,
                status_class: Some(StatusClass::Open),
                archived: false,
                live: true,
                is_judged: true,
            });
        }
    }

    let valid_keys: BTreeSet<String> = kg
        .docs
        .iter()
        .filter(|d| d.has_key)
        .map(|d| d.key.clone())
        .collect();

    // Direct target check for every newly added relation on this call.
    for (written_rel, _canon, bare) in added_pairs {
        match parse_cite_target(bare) {
            Reference::File { repo, key } | Reference::Entry { repo, key, .. } => {
                let is_foreign = repo.as_ref().is_some_and(|r| own_repo.as_ref() != Some(r));
                if !is_foreign && key.as_str() != sim_key {
                    let shared_locations = shared_stem_locations(kg, key.as_str());
                    if !shared_locations.is_empty() {
                        return Err(Box::new(FailureWitness::new(
                            "graph.broken_relation_target",
                            display_subject.to_owned(),
                            vec![
                                display_subject.to_owned(),
                                format!("{written_rel} -> {bare}"),
                            ],
                            format!(
                                "unique document key for `{written_rel}` (`{}` is shared by multiple documents: {})",
                                key.as_str(),
                                shared_locations.join(", ")
                            ),
                            format!(
                                "rename one of the files sharing key `{}` so its key is unique, then link the bare key",
                                key.as_str()
                            ),
                        )));
                    }
                    if !valid_keys.contains(key.as_str()) {
                        return Err(Box::new(FailureWitness::new(
                            "graph.broken_relation_target",
                            display_subject.to_owned(),
                            vec![
                                display_subject.to_owned(),
                                format!("{written_rel} -> {bare}"),
                            ],
                            format!(
                                "relation `{written_rel}` target `{}` to resolve (no document or entry in this repository has this key)",
                                key.as_str()
                            ),
                            format!("codescout box {box_address} list"),
                        )));
                    }
                }
            }
            _ => {}
        }
    }

    // Replace simulated entry's `DocFact` and `BodyRel` edges in `kg`.
    let status_class = schema.statuses.get(status).copied();
    let live = status_class != Some(StatusClass::Terminal);
    let leaf = box_address
        .rsplit('/')
        .next()
        .unwrap_or(box_address)
        .to_owned();
    let sim_rel_path = format!("docs/boxes/{box_address}/{sim_key}.md");

    kg.docs.retain(|d| d.key != sim_key);
    kg.docs.push(DocFact {
        key: sim_key.to_owned(),
        has_key: true,
        rel_path: sim_rel_path.clone(),
        title: display_subject.to_owned(),
        collection: Some(box_address.to_owned()),
        collection_leaf: Some(leaf),
        doc_kind: "entry".to_owned(),
        entry_kind: Some(kind.to_owned()),
        type_name: core_type_of_kind(kind),
        status: status.to_owned(),
        status_class,
        archived: false,
        live,
        is_judged: schema.judged().contains(&kind),
    });

    // Ensure `schema.relations` are present in `kg.shapes` for `box_address`.
    kg.shapes.retain(|sf| sf.collection != box_address);
    for (rel, shape) in &schema.relations {
        kg.shapes.push(ShapeFact {
            collection: box_address.to_owned(),
            rel: rel.clone(),
            shape: shape.clone(),
        });
    }

    // Replace body edges of `sim_key`, and update `FrontmatterRef` edges if `updated_fields` was supplied.
    kg.edges
        .retain(|e| !(e.src_key == sim_key && e.origin != EdgeOrigin::FrontmatterRef));
    if let Some(fields_patch) = updated_fields {
        for (field_name, field_val) in fields_patch {
            let Some(FieldType::Ref { to, status, many }) = schema.fields.get(field_name) else {
                continue;
            };
            kg.edges.retain(|e| {
                !(e.src_key == sim_key
                    && e.origin == EdgeOrigin::FrontmatterRef
                    && e.written_rel.as_deref() == Some(field_name.as_str()))
            });
            if field_val.is_null() {
                continue;
            }
            let raw_targets: Vec<&str> = if *many {
                field_val
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(serde_json::Value::as_str)
                    .collect()
            } else {
                field_val.as_str().into_iter().collect()
            };
            for raw_t in raw_targets {
                let bare = raw_t
                    .strip_prefix("[[")
                    .and_then(|r| r.strip_suffix("]]"))
                    .unwrap_or(raw_t);
                let exists = bare == sim_key || valid_keys.contains(bare);
                let (res_kind, dst_key) = if Key::parse(bare).is_err() {
                    ("malformed", None)
                } else if exists {
                    ("file", Some(bare.to_owned()))
                } else {
                    ("unknown_key", None)
                };
                kg.edges.push(EdgeFact {
                    src_key: sim_key.to_owned(),
                    src_rel_path: sim_rel_path.clone(),
                    line: 0,
                    origin: EdgeOrigin::FrontmatterRef,
                    written_rel: Some(field_name.clone()),
                    canonical_rel: Some(field_name.clone()),
                    direction: Some(RelationDirection::Forward),
                    target_repo: None,
                    target_key: Some(bare.to_owned()),
                    target_token: None,
                    dst_key,
                    resolution_kind: res_kind.to_owned(),
                    ref_many: *many,
                    ref_to: Some(to.clone()),
                    ref_statuses: status.clone().unwrap_or_default(),
                });
            }
        }
    }

    let custom_relations: BTreeSet<String> = schema.relations.keys().cloned().collect();
    let full_sim_doc = format!("---\ntitle: t\n---\n\n{new_body}");
    for rel_item in relations_outside_events(&full_sim_doc) {
        let Some(resolved) = classify_relation_label(&rel_item.label, &custom_relations) else {
            continue;
        };
        let (target_repo, target_key, target_token, is_foreign) = match &rel_item.reference {
            Reference::File { repo, key } => {
                let foreign = repo.as_ref().is_some_and(|r| own_repo.as_ref() != Some(r));
                (
                    repo.as_ref().map(|r| r.as_str().to_owned()),
                    Some(key.as_str().to_owned()),
                    None,
                    foreign,
                )
            }
            Reference::Entry { repo, key, token } => {
                let foreign = repo.as_ref().is_some_and(|r| own_repo.as_ref() != Some(r));
                (
                    repo.as_ref().map(|r| r.as_str().to_owned()),
                    Some(key.as_str().to_owned()),
                    Some(token.clone()),
                    foreign,
                )
            }
            _ => continue,
        };
        let exists = target_key
            .as_deref()
            .is_some_and(|tk| tk == sim_key || valid_keys.contains(tk));
        let (res_kind, dst_key) = if is_foreign {
            ("cross_repo", None)
        } else if exists {
            ("file", target_key.clone())
        } else {
            ("unknown_key", None)
        };
        kg.edges.push(EdgeFact {
            src_key: sim_key.to_owned(),
            src_rel_path: sim_rel_path.clone(),
            line: rel_item.line,
            origin: EdgeOrigin::BodyRel,
            written_rel: Some(resolved.written_rel),
            canonical_rel: Some(resolved.canonical_rel),
            direction: Some(resolved.direction),
            target_repo,
            target_key,
            target_token,
            dst_key,
            resolution_kind: res_kind.to_owned(),
            ref_many: false,
            ref_to: None,
            ref_statuses: Vec::new(),
        });
    }

    let derived = evaluate_kg(kg);
    let my_keys = BTreeSet::from([sim_key.to_owned()]);
    for mut w in derived.witnesses {
        // Gate write-time refusals on closed-world shapes, broken targets, cycles, and active conflicts.
        if !matches!(
            w.rule.as_str(),
            "shape.min_count"
                | "shape.max_count"
                | "shape.target_type"
                | "shape.target_collection"
                | "shape.target_status"
                | "graph.broken_relation_target"
                | "dag.relation_cycle"
                | "conflict.active_conflict"
        ) {
            continue;
        }
        // `FieldType::Ref` broken targets on write are refused by `lifecycle::refs::evaluate`
        // inside `doc(create)` / `doc(update)` with its canonical `RefProblem` message.
        if w.rule == "graph.broken_relation_target" && w.remedy.contains("'{\"fields\":") {
            continue;
        }
        if !w.involves_any(&my_keys) {
            continue;
        }
        if let Some(before) = baseline {
            if before.iter().any(|b| {
                b.rule == w.rule
                    && b.subject == w.subject
                    && b.witness_path == w.witness_path
                    && b.expected == w.expected
            }) {
                continue;
            }
        }
        if sim_key == "__new_entry__" {
            if w.subject == sim_key {
                w.subject = display_subject.to_owned();
            }
            for step in &mut w.witness_path {
                if step == sim_key {
                    *step = display_subject.to_owned();
                } else if step.contains(sim_key) {
                    *step = step.replace(sim_key, display_subject);
                }
            }
            w.remedy = w.remedy.replace(sim_key, "<entry>");
        }
        return Err(Box::new(w));
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Cross-Box Judged Anchor-Clash Hard Gate (§ 6.2.1)
// ---------------------------------------------------------------------------

/// One live `in_force` judged entry whose anchor overlaps the written/edited entry's anchors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgedAnchorClash {
    pub key: String,
    pub collection: String,
    pub entry_kind: Option<String>,
    pub title: String,
    pub anchors: Vec<String>,
}

fn split_anchor_for_overlap(raw: &str) -> (String, Option<String>) {
    let before_hash = raw.split(" sha256:").next().unwrap_or(raw).trim();
    if let Ok(parsed) = crate::librarian::lifecycle::anchor::parse_target(before_hash) {
        (parsed.path().to_owned(), parsed.fragment())
    } else {
        match before_hash.split_once('#') {
            Some((p, f)) => (p.to_owned(), Some(f.to_owned())),
            None => (before_hash.to_owned(), None),
        }
    }
}

/// Check cross-box (and same-box, respecting same-box `shared_anchor_kinds`) anchor overlap of a
/// judged entry against all live `in_force` judged entries across every collection in `root`.
///
/// Escapes allowed without refusal:
/// 1. `superseded_keys` (`supersede <old>...`),
/// 2. `my_status == "proposed"` AND a `conflicts_with` edge links the entry and `<old>`,
/// 3. `distinct_from` names `<old>` (or `<old>` is already linked via `relates_to`).
#[allow(clippy::too_many_arguments)]
pub fn check_judged_anchor_clashes(
    root: &Path,
    my_collection: &str,
    my_schema: &CollectionSchema,
    my_key: Option<&str>,
    my_kind: &str,
    my_status: &str,
    my_anchors: &[String],
    my_body: &str,
    distinct_from: &[String],
    superseded_keys: &[&str],
) -> Vec<JudgedAnchorClash> {
    check_judged_anchor_clashes_with_overlay(
        root,
        my_collection,
        my_schema,
        my_key,
        my_kind,
        my_status,
        my_anchors,
        my_body,
        distinct_from,
        superseded_keys,
        None,
    )
}

/// Entry kinds that assert mutually exclusive normative rules and therefore participate in the
/// Exit 2 cross-box/cross-worktree anchor-clash hard gate (§ 6.2.1). Descriptive judged entries
/// (`memory`, `reference`, `surface`, `fragment`) still participate in `decisions --judged`,
/// multi-hop `SUSPECT`, and soft `possible_conflicts`/`candidate_links` warnings without
/// hard-blocking whole-file summaries like `memories/core/project-overview` against ADRs.
pub fn is_normative_clash_kind(entry_kind: &str) -> bool {
    matches!(entry_kind, "decision" | "law" | "gotcha")
}

/// [`check_judged_anchor_clashes`] with an optional explicit [`super::overlay::OverlayContext`]
/// for inspecting unmerged sibling-worktree `overlay_decision` rows.
#[allow(clippy::too_many_arguments)]
pub fn check_judged_anchor_clashes_with_overlay(
    root: &Path,
    my_collection: &str,
    my_schema: &CollectionSchema,
    my_key: Option<&str>,
    my_kind: &str,
    my_status: &str,
    my_anchors: &[String],
    my_body: &str,
    distinct_from: &[String],
    superseded_keys: &[&str],
    overlay_ctx: Option<&super::overlay::OverlayContext>,
) -> Vec<JudgedAnchorClash> {
    if my_anchors.is_empty()
        || !my_schema.judged().contains(&my_kind)
        || !is_normative_clash_kind(my_kind)
    {
        return Vec::new();
    }
    if matches!(my_status, "superseded" | "dropped" | "promoted") {
        return Vec::new();
    }
    if my_schema.statuses.get(my_status) == Some(&StatusClass::Terminal) && my_kind != "decision" {
        return Vec::new();
    }

    let kg = load_kg_input(root);

    let mut exempt: BTreeSet<String> = distinct_from
        .iter()
        .map(|s| {
            s.trim()
                .strip_prefix("[[")
                .and_then(|r| r.strip_suffix("]]"))
                .unwrap_or(s.trim())
                .to_owned()
        })
        .collect();
    for &s in superseded_keys {
        exempt.insert(s.to_owned());
    }

    let mut conflicts_declared: BTreeSet<String> = BTreeSet::new();
    let custom_rels: BTreeSet<String> = my_schema.relations.keys().cloned().collect();
    let full_doc = format!("---\ntitle: t\n---\n\n{my_body}");
    for r in relations_outside_events(&full_doc) {
        let Some(res) = classify_relation_label(&r.label, &custom_rels) else {
            continue;
        };
        let target_opt = match &r.reference {
            Reference::File { repo: None, key }
            | Reference::Entry {
                repo: None, key, ..
            } => Some(key.as_str()),
            _ => None,
        };
        if let Some(tk) = target_opt {
            if res.canonical_rel == "relates_to" {
                exempt.insert(tk.to_owned());
            } else if res.canonical_rel == "conflicts_with" {
                conflicts_declared.insert(tk.to_owned());
            }
        }
    }
    if let Some(mk) = my_key {
        // `my_body` already reflects `mk`'s post-edit outgoing edges; include only incoming
        // symmetric edges (`relates_to`, `conflicts_with`) declared on other documents.
        for e in &kg.edges {
            if e.src_key != mk && e.dst_key.as_deref() == Some(mk) {
                if e.canonical_rel.as_deref() == Some("relates_to") {
                    exempt.insert(e.src_key.clone());
                } else if e.canonical_rel.as_deref() == Some("conflicts_with") {
                    conflicts_declared.insert(e.src_key.clone());
                }
            }
        }
    }

    let parsed_mine: Vec<(String, Option<String>, &str)> = my_anchors
        .iter()
        .map(|raw| {
            let (p, f) = split_anchor_for_overlap(raw);
            (p, f, raw.as_str())
        })
        .collect();

    let mut anchors_by_key: BTreeMap<&str, Vec<&AnchorFact>> = BTreeMap::new();
    for a in &kg.anchors {
        anchors_by_key
            .entry(a.src_key.as_str())
            .or_default()
            .push(a);
    }

    let shares_same_box = my_schema.shared_anchor_kinds.iter().any(|k| k == my_kind);
    let mut clashes = Vec::new();
    for doc in &kg.docs {
        if !doc.has_key
            || doc.archived
            || !doc.is_judged
            || !doc
                .entry_kind
                .as_deref()
                .is_some_and(is_normative_clash_kind)
            || !crate::librarian::lifecycle::timeline::is_in_force_status(&doc.status)
        {
            continue;
        }
        if my_key == Some(doc.key.as_str()) || exempt.contains(&doc.key) {
            continue;
        }
        if my_status == "proposed" && conflicts_declared.contains(&doc.key) {
            continue;
        }
        let doc_coll = doc.collection.as_deref().unwrap_or("");
        if doc_coll == my_collection && shares_same_box {
            continue;
        }
        let Some(held_list) = anchors_by_key.get(doc.key.as_str()) else {
            continue;
        };
        let mut shared = Vec::new();
        for held in held_list {
            let held_display = match &held.target_fragment {
                Some(frag) => format!("{}#{frag}", held.target_path),
                None => held.target_path.clone(),
            };
            let overlaps = parsed_mine.iter().any(|(mp, mf, _)| {
                *mp == held.target_path
                    && (mf.is_none()
                        || held.target_fragment.is_none()
                        || *mf == held.target_fragment)
            });
            if overlaps && !shared.contains(&held_display) {
                shared.push(held_display);
            }
        }
        if !shared.is_empty() {
            clashes.push(JudgedAnchorClash {
                key: doc.key.clone(),
                collection: doc_coll.to_owned(),
                entry_kind: doc.entry_kind.clone(),
                title: doc.title.clone(),
                anchors: shared,
            });
        }
    }

    // Also inspect active `in_force` `overlay_decision` rows from OTHER live worktrees of the same
    // repository (`row.worktree_root != current_worktree_root`, where `row.worktree_root` still
    // exists on disk and `entry_key` is not already superseded/ended locally).
    let default_overlay;
    let eff_overlay = match overlay_ctx {
        Some(ctx) => ctx,
        None => {
            default_overlay = super::overlay::OverlayContext::from_env();
            &default_overlay
        }
    };
    let local_docs_by_key: BTreeMap<&str, &DocFact> = kg
        .docs
        .iter()
        .filter(|d| d.has_key)
        .map(|d| (d.key.as_str(), d))
        .collect();
    for sib in super::overlay::active_sibling_decisions_readonly(root, eff_overlay) {
        if !is_normative_clash_kind(&sib.entry_kind)
            || !crate::librarian::lifecycle::timeline::is_in_force_status(&sib.status)
        {
            continue;
        }
        if my_key == Some(sib.entry_key.as_str()) || exempt.contains(&sib.entry_key) {
            continue;
        }
        if my_key.is_some_and(|mk| sib.distinct_from.iter().any(|d| d == mk)) {
            continue;
        }
        if my_status == "proposed"
            && (conflicts_declared.contains(&sib.entry_key)
                || my_key.is_some_and(|mk| sib.conflicts_with.iter().any(|c| c == mk)))
        {
            continue;
        }
        if sib.box_key == my_collection && shares_same_box {
            continue;
        }
        if let Some(local_doc) = local_docs_by_key.get(sib.entry_key.as_str()) {
            // Skip if already ended/superseded locally or already checked as in-force locally.
            if (!local_doc.live
                && !crate::librarian::lifecycle::timeline::is_in_force_status(&local_doc.status))
                || crate::librarian::lifecycle::timeline::is_in_force_status(&local_doc.status)
            {
                continue;
            }
        }
        if clashes.iter().any(|c| c.key == sib.entry_key) {
            continue;
        }
        let mut shared = Vec::new();
        for held_raw in &sib.anchors {
            let (hp, hf) = split_anchor_for_overlap(held_raw);
            let held_display = match &hf {
                Some(frag) => format!("{hp}#{frag}"),
                None => hp.clone(),
            };
            let overlaps = parsed_mine
                .iter()
                .any(|(mp, mf, _)| *mp == hp && (mf.is_none() || hf.is_none() || *mf == hf));
            if overlaps && !shared.contains(&held_display) {
                shared.push(held_display);
            }
        }
        if !shared.is_empty() {
            clashes.push(JudgedAnchorClash {
                key: sib.entry_key,
                collection: sib.box_key,
                entry_kind: Some(sib.entry_kind),
                title: sib.title,
                anchors: shared,
            });
        }
    }

    clashes
}

/// Splice `**Relates to:** [[<key>]]` into `body` for every key in `distinct_from` that resolves in
/// the repository KG or active sibling-worktree `overlay_decision` rows (preserving
/// orthogonal-anchor provenance across later `reaffirm` and `edit` calls per § 6.2.1). Leaves
/// `body` unchanged if `distinct_from` is empty or cannot splice.
pub fn splice_distinct_from_relations(
    root: &Path,
    body: &str,
    distinct_from: &[String],
    overlay_ctx: Option<&super::overlay::OverlayContext>,
) -> String {
    if distinct_from.is_empty() {
        return body.to_owned();
    }
    let kg = load_kg_input(root);
    let mut valid_keys: BTreeSet<String> = kg
        .docs
        .iter()
        .filter(|d| d.has_key)
        .map(|d| d.key.clone())
        .collect();
    let default_overlay;
    let eff_overlay = match overlay_ctx {
        Some(ctx) => ctx,
        None => {
            default_overlay = super::overlay::OverlayContext::from_env();
            &default_overlay
        }
    };
    for sib in super::overlay::active_sibling_decisions_readonly(root, eff_overlay) {
        valid_keys.insert(sib.entry_key);
    }
    let mut edits = PreparedRelationEdits::default();
    for raw in distinct_from {
        let bare = raw
            .trim()
            .strip_prefix("[[")
            .and_then(|r| r.strip_suffix("]]"))
            .unwrap_or(raw.trim());
        if valid_keys.contains(bare) {
            edits
                .adds
                .push(("Relates to".to_owned(), format!("[[{bare}]]")));
        }
    }
    if edits.adds.is_empty() {
        return body.to_owned();
    }
    apply_relation_edits_to_body(body, &edits).unwrap_or_else(|_| body.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::schema::derived_catalog_in;
    use crate::librarian::derived::testkit::linked_worktree;
    use crate::librarian::lifecycle::anchor::hash_text;

    #[test]
    fn try_from_derived_equals_from_worktree_and_seeds_fresh_linked_worktrees() {
        let hash = hash_text("pub fn init() {}\n");
        let tasks_readme = "---\ntitle: Tasks\nlifetime: ledger\nentry_kinds: [task, decision]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n\
            anchored_kinds: [decision]\n\
            fields:\n  parent_ref: {type: ref, to: refs}\n  many_refs: {type: ref, to: refs, many: true}\n\
            relations:\n  provides: {to_types: [task]}\n---\nTasks.\n";
        let refs_readme = "---\ntitle: Refs\nlifetime: ledger\nentry_kinds: [item]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nRefs.\n";
        let entry_a = format!(
            "---\nentry_kind: decision\ntitle: Entry A\nstatus: open\nstatus_since: 2026-12-01\n\
             created: 2026-12-01\nparent_ref: ref-1\nmany_refs: [ref-1, ghost-ref]\n\
             anchors:\n- src/lib.rs#init@signature sha256:{hash}\n- docs/guide.md#@intro sha256:{hash}\n---\n\
             **Root cause:** prose cite [[ref-1]]\n\n\
             ## Relations\n\n\
             **Blocks:** [[entry-b]]\n\n\
             **Contradicts:** [[entry-b]]\n\n\
             **Provides:** [[entry-b]]\n\n\
             **Waits on:** [[doc-tok:F-9]]\n"
        );
        let entry_b =
            "---\nentry_kind: task\ntitle: Entry B\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nTask B.\n";
        let entry_arch = "---\nentry_kind: task\ntitle: Arch\nstatus: open\narchived: 2026-12-05\n\
            status_since: 2026-12-01\ncreated: 2026-12-01\n---\nArchived.\n";
        let ref_1 = "---\nentry_kind: item\ntitle: Ref 1\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nRef one.\n";

        let (_tmp, main_root, wt_root, _proj) = linked_worktree(&[
            ("src/lib.rs", "pub fn init() {}\n"),
            (
                "docs/guide.md",
                "<!-- @seg intro -->\nIntro\n<!-- @end intro -->\n",
            ),
            ("docs/doc-tok.md", "# Doc\n\n## F-1 — real\n"),
            ("docs/dup-one/same-key.md", "# Dup 1\n"),
            ("docs/dup-two/same-key.md", "# Dup 2\n"),
            ("docs/boxes/w/tasks/readme.md", tasks_readme),
            ("docs/boxes/w/tasks/entry-a.md", &entry_a),
            ("docs/boxes/w/tasks/entry-b.md", entry_b),
            ("docs/boxes/w/tasks/entry-arch.md", entry_arch),
            ("docs/boxes/w/refs/readme.md", refs_readme),
            ("docs/boxes/w/refs/ref-1.md", ref_1),
        ]);

        // Build `derived.db` on `main_root`, leaving `wt_root` with NO `.codescout/derived.db` file yet.
        let _ = open_fresh(&main_root).unwrap();
        assert!(derived_catalog_in(&main_root).is_file());
        assert!(
            !derived_catalog_in(&wt_root).exists(),
            "precondition: fresh linked worktree has no derived.db before hydration"
        );

        let (colls, shapes) = load_collections(&wt_root);
        let from_db = try_from_derived(&wt_root, &colls, &shapes)
            .expect("opted-in linked worktree must hydrate via open_fresh + seed_from_main");
        assert!(
            derived_catalog_in(&wt_root).is_file(),
            "try_from_derived seeded derived.db in the fresh linked worktree"
        );

        let from_wt = from_worktree(&wt_root, &colls, shapes);
        assert_eq!(from_db.docs, from_wt.docs, "DocFact parity");
        assert_eq!(from_db.edges, from_wt.edges, "EdgeFact parity");
        assert_eq!(from_db.anchors, from_wt.anchors, "AnchorFact parity");
        assert_eq!(from_db.shapes, from_wt.shapes, "ShapeFact parity");

        // Verify `first_chunk_id_of_markdown` matches `parse_document`'s chunk 0 id exactly.
        let rules = default_rules().unwrap();
        let parsed = parse_document("docs/boxes/w/tasks/entry-a.md", &entry_a, &rules);
        assert_eq!(
            first_chunk_id_of_markdown("docs/boxes/w/tasks/entry-a.md", &entry_a).as_deref(),
            Some(parsed.chunks[0].chunk_id.as_str())
        );

        // Verify `load_kg_input_readonly` writes ZERO files under `.codescout/` when `derived.db*`
        // is absent on an opted-in repository!
        for suffix in ["", "-wal", "-shm"] {
            let p = wt_root.join(format!(".codescout/derived.db{suffix}"));
            let _ = std::fs::remove_file(p);
        }
        let _ = std::fs::remove_file(wt_root.join(".codescout/.build-lock"));
        let ro_kg = load_kg_input_readonly(&wt_root);
        assert_eq!(ro_kg.docs, from_wt.docs);
        assert!(
            !derived_catalog_in(&wt_root).exists()
                && !wt_root.join(".codescout/.build-lock").exists(),
            "load_kg_input_readonly must never create derived.db or .build-lock"
        );
    }

    #[test]
    fn address_qualified_relation_targets_resolve_when_unambiguous_and_refuse_with_remedy_otherwise(
    ) {
        let tasks_readme = "---\ntitle: Tasks\nlifetime: ledger\nentry_kinds: [task]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nTasks.\n";
        let refs_readme = "---\ntitle: Refs\nlifetime: ledger\nentry_kinds: [item]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nRefs.\n";
        let entry_b =
            "---\nentry_kind: task\ntitle: Entry B\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nTask B.\n";
        let ref_1 = "---\nentry_kind: item\ntitle: Ref 1\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nRef one.\n";
        let (_tmp, _main_root, wt_root, _proj) = linked_worktree(&[
            ("src/lib.rs", "pub fn init() {}\n"),
            ("docs/guide.md", "# Guide\n"),
            ("docs/boxes/w/tasks/readme.md", tasks_readme),
            ("docs/boxes/w/tasks/entry-b.md", entry_b),
            ("docs/boxes/w/refs/readme.md", refs_readme),
            ("docs/boxes/w/refs/ref-1.md", ref_1),
        ]);
        let schema = readme_schema(
            &wt_root,
            &crate::librarian::lifecycle::collection::resolve(&wt_root, "w/tasks").unwrap(),
        )
        .unwrap();

        // 1. Valid `<box>/<collection>/<key>` normalizes to bare `<key>` with an `understood` note.
        let (body_ok, understood_ok) = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "New task",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "w/refs/ref-1".to_owned())],
            None,
        )
        .expect("unambiguous <box>/<collection>/<key> must resolve to bare key");
        assert!(
            body_ok.contains("**Relates to:** [[ref-1]]"),
            "must splice bare [[ref-1]]:\n{body_ok}"
        );
        assert_eq!(
            understood_ok,
            vec!["relates_to: w/refs/ref-1 read as ref-1".to_owned()]
        );

        // 2. Bracketed `[[<box>/<collection>/<key>]]` also normalizes with a single clean note.
        let (body_br, understood_br) = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "New task",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "[[w/refs/ref-1]]".to_owned())],
            None,
        )
        .expect("bracketed <box>/<collection>/<key> must resolve to bare key");
        assert!(body_br.contains("**Relates to:** [[ref-1]]"), "{body_br}");
        assert_eq!(
            understood_br,
            vec!["relates_to: [[w/refs/ref-1]] read as ref-1".to_owned()]
        );

        // 3. Wrong collection prefix (`w/tasks/ref-1` when `ref-1` lives in `w/refs`) MUST refuse
        //    honestly (never silently link the entry from the wrong collection) and say to drop the prefix.
        let wrong_coll = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "New task",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "w/tasks/ref-1".to_owned())],
            None,
        )
        .expect_err("wrong collection address must be refused");
        assert_eq!(wrong_coll.rule, "graph.broken_relation_target");
        assert!(
            wrong_coll.expected.contains("w/tasks") && wrong_coll.expected.contains("w/refs"),
            "expected must name both collections: {wrong_coll:?}"
        );
        assert!(
            wrong_coll.remedy.contains("ref-1") && wrong_coll.remedy.contains("drop"),
            "remedy must explain dropping the address prefix: {wrong_coll:?}"
        );

        // 4. Missing key in an existing collection (`w/refs/no-such-key`) refuses with an actionable remedy.
        let missing_in_coll = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "New task",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "w/refs/no-such-key".to_owned())],
            None,
        )
        .expect_err("missing key in real collection must refuse");
        assert_eq!(missing_in_coll.rule, "graph.broken_relation_target");
        assert!(
            missing_in_coll.remedy.contains("w/refs/")
                && missing_in_coll.remedy.contains("codescout box w/refs list"),
            "remedy must tell user to drop `w/refs/` and list `w/refs`: {missing_in_coll:?}"
        );

        // 5. Unknown box/collection prefix (`fake/box/entry-b`) refuses (never silently strips an unknown box)
        //    and tells the user to drop the prefix.
        let unknown_coll = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "New task",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "fake/box/ghost-key".to_owned())],
            None,
        )
        .expect_err("unknown collection prefix must refuse");
        assert!(
            unknown_coll.remedy.contains("drop") && unknown_coll.remedy.contains("fake/box/"),
            "remedy must mention dropping `fake/box/`: {unknown_coll:?}"
        );

        // 6. Real source/doc file paths (`src/lib.rs`, `docs/guide.md`, `docs/boxes/w/refs/ref-1.md`)
        //    MUST be refused (never silently converted into entry keys) with a clear bare-key remedy.
        for file_path in ["src/lib.rs", "docs/guide.md", "docs/boxes/w/refs/ref-1.md"] {
            let err = validate_and_apply_relations_on_add(
                &wt_root,
                "w/tasks",
                &schema,
                "New task",
                "task",
                "open",
                "Body.\n",
                &[("relates_to".to_owned(), file_path.to_owned())],
                None,
            )
            .expect_err(&format!("{file_path} must be refused"));
            assert_eq!(err.rule, "graph.broken_relation_target");
            assert!(
                err.remedy.contains("bare") && err.remedy.contains("drop"),
                "remedy for file path {file_path} must explain passing a bare key: {err:?}"
            );
        }

        // 7. 1-slash foreign cross-repo citation (`other-repo/ext-doc`) still passes untouched.
        let (body_xrepo, understood_xrepo) = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "New task",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "other-repo/ext-doc".to_owned())],
            None,
        )
        .expect("foreign repo/key citation must remain accepted");
        assert!(
            body_xrepo.contains("**Relates to:** [[other-repo/ext-doc]]"),
            "{body_xrepo}"
        );
        assert!(understood_xrepo.is_empty(), "{understood_xrepo:?}");

        // 8. `validate_and_prepare_relations_on_edit` accepts `<box>/<collection>/<key>` for both
        //    `--rel` and `--unrel`, while still letting `--unrel` remove a literal malformed token.
        let prep = validate_and_prepare_relations_on_edit(
            &wt_root,
            "w/tasks",
            &schema,
            "entry-b",
            "docs/boxes/w/tasks/entry-b.md",
            "task",
            "open",
            "open",
            None,
            &[("relates_to".to_owned(), "w/refs/ref-1".to_owned())],
            &[
                ("depends_on".to_owned(), "w/refs/ref-1".to_owned()),
                ("see_also".to_owned(), "broken/raw/link".to_owned()),
            ],
            None,
            None,
        )
        .expect("edit --rel and --unrel must handle <box>/<collection>/<key> and malformed unrel");
        assert_eq!(
            prep.adds,
            vec![("Relates to".to_owned(), "[[ref-1]]".to_owned())]
        );
        assert!(
            prep.removes.iter().any(|(_, form)| form == "[[ref-1]]")
                && prep
                    .removes
                    .iter()
                    .any(|(_, form)| form == "[[broken/raw/link]]"),
            "{:?}",
            prep.removes
        );
        assert!(
            prep.understood
                .iter()
                .any(|u| u == "relates_to: w/refs/ref-1 read as ref-1"),
            "{:?}",
            prep.understood
        );
    }

    #[test]
    fn resolve_distinct_from_targets_normalizes_qualified_keys_and_refuses_wrong_or_unknown() {
        let tasks_readme = "---\ntitle: Tasks\nlifetime: ledger\nentry_kinds: [task]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nTasks.\n";
        let refs_readme = "---\ntitle: Refs\nlifetime: ledger\nentry_kinds: [item]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nRefs.\n";
        let entry_b =
            "---\nentry_kind: task\ntitle: Entry B\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nTask B.\n";
        let ref_1 = "---\nentry_kind: item\ntitle: Ref 1\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nRef one.\n";
        let (_tmp, _main_root, wt_root, _proj) = linked_worktree(&[
            ("docs/boxes/w/tasks/readme.md", tasks_readme),
            ("docs/boxes/w/tasks/entry-b.md", entry_b),
            ("docs/boxes/w/refs/readme.md", refs_readme),
            ("docs/boxes/w/refs/ref-1.md", ref_1),
        ]);

        // Bare key passes through untouched with no notes.
        let (bare, bare_notes) =
            resolve_distinct_from_targets(&wt_root, &["ref-1".to_owned()], None).unwrap();
        assert_eq!(bare, vec!["ref-1"]);
        assert!(bare_notes.is_empty());

        // `<box>/<collection>/<key>`, bracketed form, and unambiguous `<leaf>/<key>` normalize cleanly.
        let (qual, qual_notes) = resolve_distinct_from_targets(
            &wt_root,
            &[
                "w/refs/ref-1".to_owned(),
                "[[w/tasks/entry-b]]".to_owned(),
                "refs/ref-1".to_owned(),
            ],
            None,
        )
        .unwrap();
        assert_eq!(qual, vec!["ref-1", "entry-b"]);
        assert_eq!(
            qual_notes,
            vec![
                "distinct_from: w/refs/ref-1 read as ref-1".to_owned(),
                "distinct_from: [[w/tasks/entry-b]] read as entry-b".to_owned(),
                "distinct_from: refs/ref-1 read as ref-1".to_owned(),
            ]
        );

        // Wrong collection refuses honestly, naming both collections.
        let wrong = resolve_distinct_from_targets(&wt_root, &["w/tasks/ref-1".to_owned()], None)
            .expect_err("wrong collection must refuse");
        assert!(
            wrong.message.contains("w/tasks") && wrong.message.contains("w/refs"),
            "{wrong:?}"
        );
        assert!(
            wrong
                .guidance
                .as_ref()
                .is_some_and(|g| g.text().contains("--distinct-from ref-1")),
            "{wrong:?}"
        );

        // Missing key in real collection refuses with actionable hint.
        let missing =
            resolve_distinct_from_targets(&wt_root, &["w/refs/no-such-key".to_owned()], None)
                .expect_err("missing key in collection must refuse");
        assert!(missing.message.contains("w/refs"), "{missing:?}");

        // Unknown collection refuses with actionable hint.
        let unknown = resolve_distinct_from_targets(&wt_root, &["fake/box/ghost".to_owned()], None)
            .expect_err("unknown collection must refuse");
        assert!(
            unknown.message.contains("fake/box")
                && unknown
                    .guidance
                    .as_ref()
                    .is_some_and(|g| g.text().contains("--distinct-from ghost")),
            "{unknown:?}"
        );

        // File path refuses cleanly.
        let file_err = resolve_distinct_from_targets(&wt_root, &["src/lib.rs".to_owned()], None)
            .expect_err("file path must refuse");
        assert!(
            file_err.message.contains("not a valid entry key"),
            "{file_err:?}"
        );
    }

    #[test]
    fn address_qualified_edge_cases_unrel_literal_wrong_box_shared_stem_token_archived_and_nested()
    {
        let tasks_readme = "---\ntitle: Tasks\nlifetime: ledger\nentry_kinds: [task]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nTasks.\n";
        let refs_readme = "---\ntitle: Refs\nlifetime: ledger\nentry_kinds: [item]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nRefs.\n";
        let nested_readme = "---\ntitle: Context Miner\nlifetime: ledger\nentry_kinds: [item]\n\
            statuses: {open: open, done: terminal}\ninitial_status: open\n---\nCM.\n";
        let entry_b =
            "---\nentry_kind: task\ntitle: Entry B\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nTask B.\n";
        let ref_1 = "---\nentry_kind: item\ntitle: Ref 1\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\n## F-1 — token heading\n\nRef one.\n";
        let archived_ref =
            "---\nentry_kind: item\ntitle: Archived ref\nstatus: done\narchived: 2026-12-05\n\
            status_since: 2026-12-01\ncreated: 2026-12-01\n---\nArchived.\n";
        let nested_entry =
            "---\nentry_kind: item\ntitle: Nested item\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nNested.\n";
        let dup_task =
            "---\nentry_kind: task\ntitle: Dup task\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nDup task.\n";
        let dup_ref =
            "---\nentry_kind: item\ntitle: Dup ref\nstatus: open\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nDup ref.\n";

        let (_tmp, main_root, wt_root, _proj) = linked_worktree(&[
            ("docs/boxes/w/tasks/readme.md", tasks_readme),
            ("docs/boxes/w/tasks/entry-b.md", entry_b),
            ("docs/boxes/w/tasks/shared-dup.md", dup_task),
            ("docs/boxes/w/refs/readme.md", refs_readme),
            ("docs/boxes/w/refs/ref-1.md", ref_1),
            ("docs/boxes/w/refs/archived-ref.md", archived_ref),
            ("docs/boxes/w/refs/shared-dup.md", dup_ref),
            ("docs/boxes/harness/evals/cm/readme.md", nested_readme),
            ("docs/boxes/harness/evals/cm/nested-item.md", nested_entry),
        ]);
        let schema = readme_schema(
            &wt_root,
            &crate::librarian::lifecycle::collection::resolve(&wt_root, "w/tasks").unwrap(),
        )
        .unwrap();

        // 1. `--unrel` removes literal `[[w/refs/ref-1]]` when present in body, AND leaves a
        //    separate valid `[[ref-1]]` intact when both forms exist!
        let both_body = "Body.\n\n## Relations\n\n**Relates to:** [[ref-1]]\n\n**Relates to:** [[w/refs/ref-1]]\n";
        let prep_lit = validate_and_prepare_relations_on_edit(
            &wt_root,
            "w/tasks",
            &schema,
            "entry-b",
            "docs/boxes/w/tasks/entry-b.md",
            "task",
            "open",
            "open",
            None,
            &[],
            &[("relates_to".to_owned(), "w/refs/ref-1".to_owned())],
            None,
            Some(both_body),
        )
        .expect("unrel literal qualified link must succeed");
        assert!(
            prep_lit.understood.is_empty(),
            "literal match must not claim normalization: {:?}",
            prep_lit.understood
        );
        let after_lit = apply_relation_edits_to_body(both_body, &prep_lit).unwrap();
        assert!(
            !after_lit.contains("[[w/refs/ref-1]]"),
            "literal malformed link must be removed:\n{after_lit}"
        );
        assert!(
            after_lit.contains("**Relates to:** [[ref-1]]"),
            "separate valid [[ref-1]] must remain intact:\n{after_lit}"
        );

        // When ONLY `[[ref-1]]` is in body, `--unrel relates_to=w/refs/ref-1` normalizes and removes it.
        let only_bare_body = "Body.\n\n## Relations\n\n**Relates to:** [[ref-1]]\n";
        let prep_norm = validate_and_prepare_relations_on_edit(
            &wt_root,
            "w/tasks",
            &schema,
            "entry-b",
            "docs/boxes/w/tasks/entry-b.md",
            "task",
            "open",
            "open",
            None,
            &[],
            &[("relates_to".to_owned(), "w/refs/ref-1".to_owned())],
            None,
            Some(only_bare_body),
        )
        .expect("unrel normalizing to existing bare link must succeed");
        assert_eq!(
            prep_norm.understood,
            vec!["relates_to: w/refs/ref-1 read as ref-1".to_owned()]
        );
        let after_norm = apply_relation_edits_to_body(only_bare_body, &prep_norm).unwrap();
        assert!(
            !after_norm.contains("[[ref-1]]"),
            "normalized bare link must be removed:\n{after_norm}"
        );

        // 2. Existing key under an unknown prefix (`fake/box/entry-b`) suggests `actual_collection`
        //    (`w/tasks`), NOT the nonexistent `fake/box`.
        let wrong_unknown = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "New task",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "fake/box/entry-b".to_owned())],
            None,
        )
        .expect_err("existing key under unknown prefix must refuse");
        assert!(
            wrong_unknown.remedy.contains("codescout box w/tasks list")
                && !wrong_unknown.remedy.contains("codescout box fake/box list"),
            "remedy must name actual_collection, not fake/box: {wrong_unknown:?}"
        );

        // 3. Qualified `:TOKEN` resolves when collection matches, and preserves `:TOKEN` in
        //    WrongCollection remedy when collection mismatches.
        let (tok_body, tok_notes) = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "Token task",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "w/refs/ref-1:F-1".to_owned())],
            None,
        )
        .expect("qualified key:TOKEN must resolve");
        assert!(
            tok_body.contains("**Relates to:** [[ref-1:F-1]]"),
            "{tok_body}"
        );
        assert_eq!(
            tok_notes,
            vec!["relates_to: w/refs/ref-1:F-1 read as ref-1:F-1".to_owned()]
        );
        let tok_wrong = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "Token wrong coll",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "w/tasks/ref-1:F-1".to_owned())],
            None,
        )
        .expect_err("wrong collection with :TOKEN must refuse");
        assert!(
            tok_wrong.remedy.contains("`ref-1:F-1`")
                && tok_wrong.remedy.contains("codescout box w/refs list"),
            "remedy must preserve :TOKEN and name actual_collection: {tok_wrong:?}"
        );

        // 4. Shared-stem entry (`shared-dup` in both `w/tasks` and `w/refs`) refuses honestly as
        //    shared/ambiguous rather than claiming no entry exists.
        let dup_rel = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "Dup link",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "w/refs/shared-dup".to_owned())],
            None,
        )
        .expect_err("shared-stem target must refuse as ambiguous");
        assert!(
            dup_rel.expected.contains("shared by multiple documents")
                && dup_rel.expected.contains("w/refs")
                && dup_rel.expected.contains("w/tasks")
                && !dup_rel.expected.contains("no entry"),
            "must report shared-stem ambiguity, not missing entry: {dup_rel:?}"
        );
        let dup_df =
            resolve_distinct_from_targets(&wt_root, &["w/refs/shared-dup".to_owned()], None)
                .expect_err("shared-stem distinct_from must refuse as ambiguous");
        assert!(
            dup_df.message.contains("shared by multiple documents")
                && dup_df.message.contains("w/refs")
                && dup_df.message.contains("w/tasks"),
            "{dup_df:?}"
        );

        // 5. Archived target and nested 3-segment collection address (`harness/evals/cm/nested-item`)
        //    both resolve cleanly to bare keys with `understood` notes.
        let (arch_body, arch_notes) = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "Archived link",
            "task",
            "open",
            "Body.\n",
            &[
                ("relates_to".to_owned(), "w/refs/archived-ref".to_owned()),
                (
                    "depends_on".to_owned(),
                    "harness/evals/cm/nested-item".to_owned(),
                ),
            ],
            None,
        )
        .expect("archived and nested-collection qualified targets must resolve");
        assert!(
            arch_body.contains("**Relates to:** [[archived-ref]]")
                && arch_body.contains("**Depends on:** [[nested-item]]"),
            "{arch_body}"
        );
        assert_eq!(
            arch_notes,
            vec![
                "relates_to: w/refs/archived-ref read as archived-ref".to_owned(),
                "depends_on: harness/evals/cm/nested-item read as nested-item".to_owned(),
            ]
        );

        // 6. `--unrel` with a qualified address for a DELETED/gone target (`w/refs/gone` and
        //    `[[w/refs/gone:F-1]]`) removes the stale bare `[[gone]]` / `[[gone:F-1]]` from body!
        let stale_body =
            "Body.\n\n## Relations\n\n**Relates to:** [[gone]]\n\n**Depends on:** [[gone:F-1]]\n";
        let prep_gone = validate_and_prepare_relations_on_edit(
            &wt_root,
            "w/tasks",
            &schema,
            "entry-b",
            "docs/boxes/w/tasks/entry-b.md",
            "task",
            "open",
            "open",
            None,
            &[],
            &[
                ("relates_to".to_owned(), "w/refs/gone".to_owned()),
                ("depends_on".to_owned(), "[[w/refs/gone:F-1]]".to_owned()),
            ],
            None,
            Some(stale_body),
        )
        .expect("unrel of deleted target by qualified address must succeed");
        assert_eq!(
            prep_gone.understood,
            vec![
                "relates_to: w/refs/gone read as gone".to_owned(),
                "depends_on: [[w/refs/gone:F-1]] read as gone:F-1".to_owned(),
            ]
        );
        let after_gone = apply_relation_edits_to_body(stale_body, &prep_gone).unwrap();
        assert!(
            !after_gone.contains("[[gone]]") && !after_gone.contains("[[gone:F-1]]"),
            "stale bare links must be removed:\n{after_gone}"
        );

        // 7. Bare `--relates-to shared-dup` refuses honestly as shared/ambiguous (naming colliding
        //    locations) instead of claiming no document has this key.
        let bare_dup = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "Bare dup",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "shared-dup".to_owned())],
            None,
        )
        .expect_err("bare shared-stem target must refuse as ambiguous");
        assert!(
            bare_dup.expected.contains("shared by multiple documents")
                && bare_dup.expected.contains("w/refs")
                && bare_dup.expected.contains("w/tasks")
                && !bare_dup.expected.contains("no document or entry"),
            "bare shared-stem must not report missing entry: {bare_dup:?}"
        );

        // 8. Partial nested collection suffix (`evals/cm/nested-item`) resolves cleanly, and
        //    `evals/cm/no-such-key` reports `MissingInCollection` (naming `harness/evals/cm`),
        //    not `UnknownCollection`!
        let (suffix_body, suffix_notes) = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "Suffix link",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "evals/cm/nested-item".to_owned())],
            None,
        )
        .expect("partial collection suffix evals/cm/nested-item must resolve");
        assert!(
            suffix_body.contains("**Relates to:** [[nested-item]]"),
            "{suffix_body}"
        );
        assert_eq!(
            suffix_notes,
            vec!["relates_to: evals/cm/nested-item read as nested-item".to_owned()]
        );
        let suffix_missing = validate_and_apply_relations_on_add(
            &wt_root,
            "w/tasks",
            &schema,
            "Suffix missing",
            "task",
            "open",
            "Body.\n",
            &[("relates_to".to_owned(), "evals/cm/no-such-key".to_owned())],
            None,
        )
        .expect_err("missing key under partial collection suffix must refuse");
        assert!(
            suffix_missing.expected.contains("no entry in `harness/evals/cm`")
                && suffix_missing
                    .remedy
                    .contains("codescout box harness/evals/cm list")
                && !suffix_missing.expected.contains("no collection"),
            "partial suffix missing key must report MissingInCollection, not UnknownCollection: {suffix_missing:?}"
        );

        // 9. One-slash `--distinct-from refs/ref-1` resolves cleanly even when TWO boxes have a
        //    `refs` collection, because `ref-1` uniquely lives in `w/refs`!
        std::fs::create_dir_all(wt_root.join("docs/boxes/other/refs")).unwrap();
        std::fs::write(wt_root.join("docs/boxes/other/refs/readme.md"), refs_readme).unwrap();
        let (dup_leaf_df, dup_leaf_notes) =
            resolve_distinct_from_targets(&wt_root, &["refs/ref-1".to_owned()], None)
                .expect("refs/ref-1 must resolve when ref-1 uniquely lives in w/refs");
        assert_eq!(dup_leaf_df, vec!["ref-1"]);
        assert_eq!(
            dup_leaf_notes,
            vec!["distinct_from: refs/ref-1 read as ref-1".to_owned()]
        );

        // 10. Sibling overlay decision with `entry_key == "shared-dup"` MUST NOT mask local
        //     shared-stem ambiguity for either qualified `w/refs/shared-dup` or bare `shared-dup`!
        let resident = _tmp.path().join("resident-overlay");
        let ctx_main = crate::librarian::kg::overlay::OverlayContext {
            resident_root: Some(resident.clone()),
            session_id: Some("sib-main-sess".to_owned()),
            liveness: std::sync::Arc::new(|_| crate::librarian::kg::overlay::OverlayLiveness::Live),
            now_unix: 10_000,
        };
        let ctx_wt = crate::librarian::kg::overlay::OverlayContext {
            resident_root: Some(resident),
            session_id: Some("sib-wt-sess".to_owned()),
            liveness: std::sync::Arc::new(|_| crate::librarian::kg::overlay::OverlayLiveness::Live),
            now_unix: 10_005,
        };
        crate::librarian::kg::overlay::upsert_decision(
            &main_root,
            &crate::librarian::kg::overlay::UpsertDecision {
                entry_key: "shared-dup",
                box_key: "w/refs",
                entry_kind: "decision",
                status: "open",
                title: "Sibling dup",
                anchors: &[],
                conflicts_with: &[],
                distinct_from: &[],
            },
            &ctx_main,
        )
        .unwrap();
        assert!(
            crate::librarian::kg::overlay::active_sibling_decisions_readonly(&wt_root, &ctx_wt)
                .iter()
                .any(|d| d.entry_key == "shared-dup"),
            "precondition: sibling overlay row for shared-dup is visible from wt_root"
        );
        for target in ["w/refs/shared-dup", "shared-dup"] {
            let err = validate_and_apply_relations_on_add(
                &wt_root,
                "w/tasks",
                &schema,
                "Overlay dup",
                "task",
                "open",
                "Body.\n",
                &[("relates_to".to_owned(), target.to_owned())],
                Some(&ctx_wt),
            )
            .expect_err(&format!(
                "{target} must still refuse as shared-stem despite sibling overlay row"
            ));
            assert!(
                err.expected.contains("shared by multiple documents")
                    && err.expected.contains("w/refs")
                    && err.expected.contains("w/tasks"),
                "target {target}: {err:?}"
            );
        }

        // 11. Qualified `--unrel` moved case (`w/tasks/ref-1` when `ref-1` moved to `w/refs`),
        //     shared-stem case (`w/refs/shared-dup`), and 1-slash foreign `--unrel` (`other-repo/gone`)
        //     not touching local `[[gone]]`. Write `unrel_cases_body` into `entry-b.md` so `[[gone]]`
        //     is part of the pre-edit baseline (just as on disk).
        let unrel_cases_body = "Body.\n\n## Relations\n\n**Relates to:** [[ref-1]]\n\n**Relates to:** [[shared-dup]]\n\n**Relates to:** [[gone]]\n";
        std::fs::write(
            wt_root.join("docs/boxes/w/tasks/entry-b.md"),
            format!(
                "---\nentry_kind: task\ntitle: Entry B\nstatus: open\nstatus_since: 2026-12-01\n\
                 created: 2026-12-01\n---\n\n{unrel_cases_body}"
            ),
        )
        .unwrap();
        let prep_cases = validate_and_prepare_relations_on_edit(
            &wt_root,
            "w/tasks",
            &schema,
            "entry-b",
            "docs/boxes/w/tasks/entry-b.md",
            "task",
            "open",
            "open",
            None,
            &[],
            &[
                ("relates_to".to_owned(), "w/tasks/ref-1".to_owned()),
                ("relates_to".to_owned(), "w/refs/shared-dup".to_owned()),
                ("relates_to".to_owned(), "other-repo/gone".to_owned()),
            ],
            None,
            None,
        )
        .expect("qualified moved/shared unrel and foreign 1-slash unrel must succeed");
        assert!(
            prep_cases
                .understood
                .contains(&"relates_to: w/tasks/ref-1 read as ref-1".to_owned())
                && prep_cases
                    .understood
                    .contains(&"relates_to: w/refs/shared-dup read as shared-dup".to_owned()),
            "{:?}",
            prep_cases.understood
        );
        let after_cases = apply_relation_edits_to_body(unrel_cases_body, &prep_cases).unwrap();
        assert!(
            !after_cases.contains("[[ref-1]]")
                && !after_cases.contains("[[shared-dup]]")
                && after_cases.contains("**Relates to:** [[gone]]"),
            "moved and shared links must be removed while local [[gone]] stays untouched by foreign other-repo/gone:\n{after_cases}"
        );
    }
}
