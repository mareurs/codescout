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

struct LocalDocCache<'a> {
    conn: &'a rusqlite::Connection,
    collections: LazyCollections<'a>,
    by_rel_path: BTreeMap<String, Option<DocFact>>,
    by_unique_key: BTreeMap<String, Option<DocFact>>,
}

impl<'a> LocalDocCache<'a> {
    fn new(root: &'a Path, conn: &'a rusqlite::Connection) -> Self {
        Self {
            conn,
            collections: LazyCollections::new(root),
            by_rel_path: BTreeMap::new(),
            by_unique_key: BTreeMap::new(),
        }
    }

    fn by_rel_path(&mut self, rel_path: &str) -> Option<DocFact> {
        if let Some(cached) = self.by_rel_path.get(rel_path) {
            return cached.clone();
        }
        type Row = (
            String,
            Option<String>,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<i64>,
            i64,
        );
        let row: Option<Row> = self
            .conn
            .prepare_cached(
                "SELECT d.rel_path, d.\"key\", d.kind, d.status, d.title, ed.entry_kind, \
                 (SELECT json_extract(pc.facts_json, '$.entry_archived') \
                  FROM parse_cache pc \
                  WHERE pc.sha256 = d.sha256 AND pc.rel_path = d.rel_path LIMIT 1), \
                 CASE WHEN d.\"key\" IS NOT NULL \
                      THEN (SELECT count(*) FROM document d2 WHERE d2.\"key\" = d.\"key\") \
                      ELSE 0 END \
                 FROM document d LEFT JOIN entry_doc ed ON ed.rel_path = d.rel_path \
                 WHERE d.rel_path = ?1",
            )
            .ok()
            .and_then(|mut stmt| {
                stmt.query_map([rel_path], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                })
                .ok()
                .and_then(|mut rows| rows.next())
                .and_then(Result::ok)
            });
        let fact = row.map(
            |(rp, key_opt, kind, status, title_opt, entry_kind, archived_opt, key_count)| {
                let unique_key = key_opt.filter(|_| key_count == 1);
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
        if let Some(ref f) = fact {
            if f.has_key {
                self.by_unique_key.insert(f.key.clone(), Some(f.clone()));
            }
        }
        self.by_rel_path.insert(rel_path.to_owned(), fact.clone());
        fact
    }

    fn by_unique_key(&mut self, key: &str) -> Option<DocFact> {
        if let Some(cached) = self.by_unique_key.get(key) {
            return cached.clone();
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
        let rows: Vec<Row> = self
            .conn
            .prepare_cached(
                "SELECT d.rel_path, d.\"key\", d.kind, d.status, d.title, ed.entry_kind, \
                 (SELECT json_extract(pc.facts_json, '$.entry_archived') \
                  FROM parse_cache pc \
                  WHERE pc.sha256 = d.sha256 AND pc.rel_path = d.rel_path LIMIT 1) \
                 FROM document d LEFT JOIN entry_doc ed ON ed.rel_path = d.rel_path \
                 WHERE d.\"key\" = ?1",
            )
            .ok()
            .and_then(|mut stmt| {
                stmt.query_map([key], |r| {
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
                .ok()
                .and_then(|iter| iter.collect::<rusqlite::Result<Vec<_>>>().ok())
            })
            .unwrap_or_default();
        let fact = if rows.len() == 1 {
            let (rp, key_opt, kind, status, title_opt, entry_kind, archived_opt) =
                rows.into_iter().next().expect("checked len == 1");
            let archived = archived_opt.is_some_and(|n| n != 0);
            let coll = self.collections.get_for_rel_path(&rp);
            let f = build_doc_fact_with_coll(
                rp.clone(),
                key_opt,
                title_opt.unwrap_or_default(),
                kind,
                status,
                entry_kind,
                archived,
                coll,
            );
            self.by_rel_path.insert(rp, Some(f.clone()));
            Some(f)
        } else {
            None
        };
        self.by_unique_key.insert(key.to_owned(), fact.clone());
        fact
    }

    fn into_docs_by_key(self) -> BTreeMap<String, DocFact> {
        let mut out = BTreeMap::new();
        for fact in self.by_rel_path.into_values().flatten() {
            out.insert(fact.key.clone(), fact);
        }
        for fact in self.by_unique_key.into_values().flatten() {
            out.insert(fact.key.clone(), fact);
        }
        out
    }
}

/// Query ONLY the local 1-hop typed edges, local reverse `depends_on` DAG (`in_cycle`/`unblocks`),
/// and peer `DocFact`s needed by `box show` for a single entry `rel_path` from an open `derived.db`
/// connection. Returns `None` if `rel_path` is not present in `document` or if a SQL query fails
/// (caller falls back to full `RepoGraph`).
pub fn load_local_entry_snapshot_from_conn(
    root: &Path,
    conn: &rusqlite::Connection,
    rel_path: &str,
    stem_key: &str,
) -> Option<LocalEntrySnapshot> {
    let mut cache = LocalDocCache::new(root, conn);
    let self_doc = cache.by_rel_path(rel_path)?;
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
    let query_edges = |sql: &str, param: &str| -> Option<Vec<RawEdge>> {
        conn.prepare_cached(sql)
            .ok()?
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
            })
            .ok()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .ok()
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
        let resolved_dst = if target_repo.is_none() && resolution_kind != "cross_repo" {
            dst_key
                .as_deref()
                .and_then(|dst| cache.by_unique_key(dst).map(|_| dst.to_owned()))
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
            .by_rel_path(&src_rel_path)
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
            cache
                .by_unique_key(dst_key)
                .or_else(|| cache.by_rel_path(dst_key))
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
        let resolved_ok = e
            .dst_key
            .as_deref()
            .is_some_and(|dst| cache.by_unique_key(dst).is_some());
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
            if let Some(d) = cache
                .by_unique_key(src_key)
                .or_else(|| cache.by_rel_path(src_key))
            {
                queue.push_back(d);
            }
        }
    }

    while let Some(curr) = queue.pop_front() {
        let mut prev_docs: Vec<DocFact> = Vec::new();
        if curr.has_key {
            if let Ok(mut stmt) = conn.prepare_cached(
                "SELECT src_rel_path FROM edge \
                 WHERE dst_key = ?1 AND canonical_rel = 'depends_on' \
                   AND origin IN ('body_rel', 'frontmatter_ref') \
                   AND target_repo IS NULL AND kind != 'cross_repo' \
                   AND (direction IS NULL OR direction IN ('forward', 'symmetric'))",
            ) {
                if let Ok(rows) = stmt.query_map([curr.key.as_str()], |r| r.get::<_, String>(0)) {
                    for src_rp in rows.flatten() {
                        if let Some(d) = cache.by_rel_path(&src_rp) {
                            prev_docs.push(d);
                        }
                    }
                }
            }
        }
        if let Ok(mut stmt) = conn.prepare_cached(
            "SELECT dst_key FROM edge \
             WHERE src_rel_path = ?1 AND canonical_rel = 'depends_on' \
               AND origin IN ('body_rel', 'frontmatter_ref') \
               AND target_repo IS NULL AND kind != 'cross_repo' \
               AND dst_key IS NOT NULL \
               AND direction IN ('inverse', 'symmetric')",
        ) {
            if let Ok(rows) = stmt.query_map([curr.rel_path.as_str()], |r| r.get::<_, String>(0)) {
                for dst_k in rows.flatten() {
                    if let Some(d) = cache.by_unique_key(&dst_k) {
                        prev_docs.push(d);
                    }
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
    // key (covers both resolved unique keys and ambiguous shared-stem entries).
    let has_resolved_inverse_foundation = local_norm_edges.iter().any(|(rel, src, dst)| {
        src == &entry_kg_key
            && dst != &entry_kg_key
            && matches!(rel.as_str(), "rests_on" | "implements")
    });
    let has_inverse_foundation_edge = if has_resolved_inverse_foundation {
        true
    } else if !self_doc.has_key {
        conn.prepare_cached(
            "SELECT 1 FROM edge \
             WHERE origin IN ('body_rel', 'frontmatter_ref') AND kind != 'malformed' \
               AND target_key = ?1 AND target_repo IS NULL \
               AND direction = 'inverse' \
               AND canonical_rel IN ('rests_on', 'implements') \
             LIMIT 1",
        )
        .ok()
        .and_then(|mut stmt| {
            stmt.query_map([stem_key], |_| Ok(true))
                .ok()
                .and_then(|mut rows| rows.next())
                .and_then(Result::ok)
        })
        .unwrap_or(false)
    } else {
        false
    };

    Some(LocalEntrySnapshot {
        entry_kg_key,
        self_doc,
        docs_by_key,
        local_norm_edges,
        own_typed_edges,
        dag_state,
        has_inverse_foundation_edge,
    })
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

fn unwrap_target_token(
    raw: &str,
    rel: &str,
    understood: &mut Vec<String>,
    allow_malformed: bool,
) -> Result<(String, String), String> {
    let trimmed = raw.trim();
    let bare = match trimmed
        .strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
    {
        Some(inner) => {
            let note = format!("{rel}: {trimmed} read as {inner}");
            if !understood.contains(&note) {
                understood.push(note);
            }
            inner.trim()
        }
        None => trimmed,
    };
    if bare.is_empty() || bare.chars().any(char::is_whitespace) || bare.contains(['[', ']']) {
        return Err(format!("invalid relation target {raw:?}"));
    }
    match parse_cite_target(bare) {
        Reference::File { .. } | Reference::Entry { .. } => {
            Ok((bare.to_owned(), format!("[[{bare}]]")))
        }
        Reference::Malformed { .. } if allow_malformed => {
            Ok((bare.to_owned(), format!("[[{bare}]]")))
        }
        Reference::Bare { .. } | Reference::Malformed { .. } => {
            Err(format!("target {bare:?} is not a valid document key"))
        }
    }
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
        let (bare, form) = unwrap_target_token(
            raw_target,
            &resolved.target_rel,
            &mut prepared.understood,
            false,
        )
        .map_err(|why| {
            Box::new(FailureWitness::new(
                "graph.broken_relation_target",
                subject_label.to_owned(),
                vec![
                    subject_label.to_owned(),
                    format!("{} -> {raw_target}", resolved.target_rel),
                ],
                format!("valid target key for `{}` ({why})", resolved.target_rel),
                format!("codescout box {box_address} list"),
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
/// an existing live entry before writing to disk.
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
        None,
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
/// before writing any bytes.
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
        let (_, form) = unwrap_target_token(
            raw_target,
            &resolved.target_rel,
            &mut prepared.understood,
            true,
        )
        .map_err(|why| {
            Box::new(FailureWitness::new(
                "graph.broken_relation_target",
                entry_key.to_owned(),
                vec![
                    entry_key.to_owned(),
                    format!("{} -> {raw_target}", resolved.target_rel),
                ],
                format!("valid target key for `{}` ({why})", resolved.target_rel),
                format!("codescout box {box_address} show {entry_key} --full"),
            ))
        })?;
        let labels = candidate_removal_labels(&resolved.target_rel, &resolved.target_label);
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
        let (bare, form) = unwrap_target_token(
            raw_target,
            &resolved.target_rel,
            &mut prepared.understood,
            false,
        )
        .map_err(|why| {
            Box::new(FailureWitness::new(
                "graph.broken_relation_target",
                entry_key.to_owned(),
                vec![
                    entry_key.to_owned(),
                    format!("{} -> {raw_target}", resolved.target_rel),
                ],
                format!("valid target key for `{}` ({why})", resolved.target_rel),
                format!("codescout box {box_address} list"),
            ))
        })?;
        prepared.adds.push((resolved.target_label.clone(), form));
        added_pairs.push((resolved.target_rel, resolved.canonical_rel, bare));
    }

    let existing_raw = read_door::for_project(root)
        .text(&root.join(entry_rel_path))
        .unwrap_or_default();
    let existing_body = frontmatter::parse(&existing_raw)
        .map(|(_, b)| b)
        .unwrap_or(existing_raw.as_str());
    let new_body = apply_relation_edits_to_body(existing_body, &prepared).map_err(|e| {
        Box::new(FailureWitness::new(
            "ontology.unreadable_relation_splice",
            entry_key.to_owned(),
            vec![entry_key.to_owned()],
            format!("body where relation lines read back cleanly ({e})"),
            "close any unclosed code fence in the entry body before editing `--rel`".to_owned(),
        ))
    })?;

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
        if !kg.docs.iter().any(|d| d.key == sib.entry_key) {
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
                if !is_foreign && key.as_str() != sim_key && !valid_keys.contains(key.as_str()) {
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
}
