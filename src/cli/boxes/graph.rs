//! `codescout box [<key>] graph [<entry>] [--in|--out|--both] [--rel R]... [--depth N] [--to <dst>] [--json]`
//!
//! Core Rust Knowledge Graph traversal verb (§ 8.1), replacing collection-local Python scripts
//! (`graph.py`, `neighbors.py`, `path.py`) with zero subprocesses:
//! - **Mode A (Summary — no `<entry>`):** summarizes typed out-edges of live entries in scope
//!   (`every box`, `<box>`, or `<box>/<collection>`), top hubs, and active conflicts.
//! - **Mode B (Neighborhood BFS — `<entry>` without `--to`):** walks `--both` (default), `--in`, or
//!   `--out` up to `--depth 1..=5` (default `1`).
//! - **Mode C (Shortest Path — `<entry> --to <dst>`):** bidirectional shortest path (or directed
//!   when `--out` / `--in` is given explicitly) up to `--depth 1..=10` (default `6`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Value};

use super::core::CORE;
use super::read::{with_notes, without_json};
use crate::cli::hot_view::{not_shown, Outcome};
use crate::librarian::kg::datalog::{evaluate_kg, DocFact, KgInput};
use crate::librarian::kg::hydrate::load_kg_input_readonly;
use crate::librarian::kg::ontology::{
    classify_relation_label, normalize_rel_token, valid_relation_names, EdgeOrigin,
    RelationDirection,
};
use crate::librarian::lifecycle::address::Address;
use crate::librarian::lifecycle::collection::load_collection_lenient;
use crate::librarian::lifecycle::timeline::is_in_force_status;

const READ_SCHEMA_VERSION: u64 = super::READ_SCHEMA_VERSION;
// cap-class: RESULT_CAP box_graph.entry_budget — probed
const ENTRY_BUDGET: usize = 200;
const CITES_REL: &str = "cites";
const ANCHORS_REL: &str = "anchors";

fn usage() -> &'static str {
    CORE.iter()
        .find(|v| v.name == "graph")
        .map_or("", |v| v.usage)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Direction {
    In,
    Out,
    Both,
}

impl Direction {
    fn as_str(self) -> &'static str {
        match self {
            Direction::In => "in",
            Direction::Out => "out",
            Direction::Both => "both",
        }
    }

    fn path_desc(self) -> &'static str {
        match self {
            Direction::Both => "both directions",
            Direction::Out => "out only",
            Direction::In => "in only",
        }
    }
}

#[derive(Debug, Default)]
struct GraphOpts {
    entry: Option<String>,
    to: Option<String>,
    directions: Vec<Direction>,
    rels: Vec<String>,
    depth: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RelFilter {
    any: bool,
    include_cites: bool,
    include_anchors: bool,
    /// When `None` (default), includes all typed relations (`body_rel` and `frontmatter_ref`).
    /// When `Some(set)`, restricts typed relations to `set`.
    typed: Option<BTreeSet<String>>,
    /// Label printed in negative results (`"any"`, `"typed"`, or sorted comma-joined rels).
    label: String,
}

impl RelFilter {
    fn matches(&self, rel: &str, is_cite: bool, is_anchor: bool) -> bool {
        if self.any {
            return !is_anchor || self.include_anchors;
        }
        if is_cite {
            return self.include_cites;
        }
        if is_anchor {
            return self.include_anchors;
        }
        match &self.typed {
            None => true,
            Some(set) => set.contains(rel),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct GraphEdge {
    src: String,
    rel: String,
    dst: String,
}

impl GraphEdge {
    fn line(&self) -> String {
        format!("{} --{}--> {}", self.src, self.rel, self.dst)
    }
}

#[derive(Debug, Clone)]
enum NodeStatus {
    Loaded {
        title: String,
        kind: String,
        status: String,
        collection: Option<String>,
    },
    Missing,
    Ambiguous,
}

struct GraphIndex {
    nodes: BTreeMap<String, NodeStatus>,
    out_edges: BTreeMap<String, Vec<GraphEdge>>,
    in_edges: BTreeMap<String, Vec<GraphEdge>>,
    custom_relations: BTreeSet<String>,
}

impl GraphIndex {
    fn from_kg(kg: &KgInput) -> Self {
        let derived = evaluate_kg(kg);
        let mut nodes: BTreeMap<String, NodeStatus> = BTreeMap::new();
        let mut custom_relations: BTreeSet<String> = BTreeSet::new();
        for sf in &kg.shapes {
            custom_relations.insert(sf.rel.clone());
        }
        for e in &kg.edges {
            if e.origin == EdgeOrigin::FrontmatterRef {
                if let Some(r) = &e.canonical_rel {
                    custom_relations.insert(r.clone());
                }
            }
        }

        for doc in &kg.docs {
            if !doc.has_key {
                continue;
            }
            let kind = doc
                .entry_kind
                .clone()
                .unwrap_or_else(|| doc.doc_kind.clone());
            nodes.insert(
                doc.key.clone(),
                NodeStatus::Loaded {
                    title: doc.title.clone(),
                    kind,
                    status: doc.status.clone(),
                    collection: doc.collection.clone(),
                },
            );
        }

        let mut out_edges: BTreeMap<String, Vec<GraphEdge>> = BTreeMap::new();
        let mut in_edges: BTreeMap<String, Vec<GraphEdge>> = BTreeMap::new();
        let mut push_edge = |edge: GraphEdge, is_cite: bool, is_anchor: bool| {
            let _ = (is_cite, is_anchor);
            let out_list = out_edges.entry(edge.src.clone()).or_default();
            if !out_list.contains(&edge) {
                out_list.push(edge.clone());
            }
            let in_list = in_edges.entry(edge.dst.clone()).or_default();
            if !in_list.contains(&edge) {
                in_list.push(edge);
            }
        };

        // 1. Canonical typed edges from Stratum 1 (`norm_edges`), preserving document order for
        //    each source where possible, then deterministic lexicographic order.
        for (rel, src, dst) in derived.norm_edges.iter() {
            push_edge(
                GraphEdge {
                    src: src.clone(),
                    rel: rel.clone(),
                    dst: dst.clone(),
                },
                false,
                false,
            );
        }

        // 2. Unresolved typed edges (`unknown_key` -> Missing, `key_collision` -> Ambiguous) and
        //    untyped `prose_cite` (`cites`) edges from `kg.edges`.
        for e in &kg.edges {
            if e.target_repo.is_some() || e.resolution_kind == "cross_repo" {
                continue;
            }
            match e.origin {
                EdgeOrigin::BodyRel | EdgeOrigin::FrontmatterRef => {
                    if e.dst_key.is_some() {
                        continue;
                    }
                    let (Some(rel), Some(raw_target)) =
                        (e.canonical_rel.as_ref(), e.target_key.as_ref())
                    else {
                        continue;
                    };
                    if e.resolution_kind == "key_collision"
                        || e.resolution_kind == "ambiguous_token"
                    {
                        nodes
                            .entry(raw_target.clone())
                            .or_insert(NodeStatus::Ambiguous);
                    } else {
                        nodes
                            .entry(raw_target.clone())
                            .or_insert(NodeStatus::Missing);
                    }
                    let (src, dst) = match e.direction.unwrap_or(RelationDirection::Forward) {
                        RelationDirection::Inverse => (raw_target.clone(), e.src_key.clone()),
                        _ => (e.src_key.clone(), raw_target.clone()),
                    };
                    push_edge(
                        GraphEdge {
                            src,
                            rel: rel.clone(),
                            dst,
                        },
                        false,
                        false,
                    );
                }
                EdgeOrigin::ProseCite => {
                    let target = match (&e.dst_key, &e.target_key) {
                        (Some(dst), _) => dst.clone(),
                        (None, Some(tk)) => {
                            if e.resolution_kind == "key_collision" {
                                nodes.entry(tk.clone()).or_insert(NodeStatus::Ambiguous);
                            } else {
                                nodes.entry(tk.clone()).or_insert(NodeStatus::Missing);
                            }
                            tk.clone()
                        }
                        (None, None) => continue,
                    };
                    if target == e.src_key {
                        continue;
                    }
                    push_edge(
                        GraphEdge {
                            src: e.src_key.clone(),
                            rel: CITES_REL.to_owned(),
                            dst: target,
                        },
                        true,
                        false,
                    );
                }
            }
        }

        // 3. Anchor target nodes (`doc --anchors--> target`).
        for a in &kg.anchors {
            let target = match &a.target_fragment {
                Some(frag) => format!("{}#{frag}", a.target_path),
                None => a.target_path.clone(),
            };
            nodes
                .entry(target.clone())
                .or_insert_with(|| NodeStatus::Loaded {
                    title: format!("anchor {}", a.kind),
                    kind: "anchor".to_owned(),
                    status: "anchored".to_owned(),
                    collection: None,
                });
            push_edge(
                GraphEdge {
                    src: a.src_key.clone(),
                    rel: ANCHORS_REL.to_owned(),
                    dst: target,
                },
                false,
                true,
            );
        }

        Self {
            nodes,
            out_edges,
            in_edges,
            custom_relations,
        }
    }

    fn is_walkable(&self, key: &str) -> bool {
        matches!(self.nodes.get(key), Some(NodeStatus::Loaded { .. }))
    }

    fn title_line(&self, key: &str) -> String {
        match self.nodes.get(key) {
            Some(NodeStatus::Loaded { title, .. }) => format!("{key}: {title}"),
            Some(NodeStatus::Ambiguous) => {
                format!("{key}: (cannot be read: key is shared by multiple documents)")
            }
            Some(NodeStatus::Missing) | None => format!("{key}: (not in the index)"),
        }
    }

    fn node_json(&self, key: &str) -> Value {
        match self.nodes.get(key) {
            Some(NodeStatus::Loaded {
                title,
                kind,
                status,
                collection,
            }) => json!({
                "key": key,
                "title": title,
                "kind": kind,
                "status": status,
                "collection": collection,
            }),
            Some(NodeStatus::Ambiguous) => json!({
                "key": key,
                "title": "(cannot be read: key is shared by multiple documents)",
                "kind": null,
                "status": "ambiguous",
                "collection": null,
            }),
            Some(NodeStatus::Missing) | None => json!({
                "key": key,
                "title": "(not in the index)",
                "kind": null,
                "status": "missing",
                "collection": null,
            }),
        }
    }

    fn edges_around(&self, key: &str, dir: Direction, filter: &RelFilter) -> Vec<GraphEdge> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        let accept =
            |e: &GraphEdge| filter.matches(&e.rel, e.rel == CITES_REL, e.rel == ANCHORS_REL);
        if matches!(dir, Direction::Out | Direction::Both) {
            if let Some(list) = self.out_edges.get(key) {
                for e in list {
                    if accept(e) && seen.insert(e.clone()) {
                        out.push(e.clone());
                    }
                }
            }
        }
        if matches!(dir, Direction::In | Direction::Both) {
            if let Some(list) = self.in_edges.get(key) {
                for e in list {
                    if accept(e) && seen.insert(e.clone()) {
                        out.push(e.clone());
                    }
                }
            }
        }
        out
    }
}

fn parse_graph_args(args: &[String]) -> Result<(GraphOpts, Vec<String>), String> {
    let mut opts = GraphOpts::default();
    let mut notes = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--in" => {
                opts.directions.push(Direction::In);
                i += 1;
            }
            "--out" => {
                opts.directions.push(Direction::Out);
                i += 1;
            }
            "--both" => {
                opts.directions.push(Direction::Both);
                i += 1;
            }
            "--rel" => {
                let Some(val) = args.get(i + 1).filter(|v| !v.starts_with("--")) else {
                    return Err(format!("`--rel` needs a relation name; usage: {}", usage()));
                };
                for part in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    opts.rels.push(part.to_owned());
                }
                i += 2;
            }
            _ if arg.starts_with("--rel=") => {
                let val = arg.strip_prefix("--rel=").unwrap_or("");
                if val.trim().is_empty() {
                    return Err(format!("`--rel` needs a relation name; usage: {}", usage()));
                }
                for part in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    opts.rels.push(part.to_owned());
                }
                i += 1;
            }
            "--depth" => {
                let Some(val) = args.get(i + 1) else {
                    return Err(format!("`--depth` needs an integer; usage: {}", usage()));
                };
                let n = val.parse::<i64>().map_err(|_| {
                    format!(
                        "`--depth` takes an integer, not {val:?}; usage: {}",
                        usage()
                    )
                })?;
                opts.depth = Some(n);
                i += 2;
            }
            _ if arg.starts_with("--depth=") => {
                let val = arg.strip_prefix("--depth=").unwrap_or("");
                let n = val.parse::<i64>().map_err(|_| {
                    format!(
                        "`--depth` takes an integer, not {val:?}; usage: {}",
                        usage()
                    )
                })?;
                opts.depth = Some(n);
                i += 1;
            }
            "--to" => {
                let Some(val) = args
                    .get(i + 1)
                    .filter(|v| !v.starts_with("--") && !v.trim().is_empty())
                else {
                    return Err(format!(
                        "`--to` needs a destination entry key or title word; usage: {}",
                        usage()
                    ));
                };
                opts.to = Some(val.clone());
                i += 2;
            }
            _ if arg.starts_with("--to=") => {
                let val = arg.strip_prefix("--to=").unwrap_or("").trim();
                if val.is_empty() {
                    return Err(format!(
                        "`--to` needs a destination entry key or title word; usage: {}",
                        usage()
                    ));
                }
                opts.to = Some(val.to_owned());
                i += 1;
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown flag `{flag}`; usage: {}", usage()));
            }
            word => {
                if opts.entry.is_none() {
                    opts.entry = Some(word.to_owned());
                } else if opts.to.is_none() {
                    opts.to = Some(word.to_owned());
                    notes.push(format!("read second argument `{word}` as `--to {word}`"));
                } else {
                    return Err(format!(
                        "unexpected argument `{word}`; `graph` takes at most `<entry>` and `--to <dst>` (usage: {})",
                        usage()
                    ));
                }
                i += 1;
            }
        }
    }
    if opts.to.is_some() && opts.entry.is_none() {
        return Err(format!("`--to` needs a start `<entry>`: {}", usage()));
    }
    Ok((opts, notes))
}

fn build_rel_filter(
    raw_rels: &[String],
    custom_relations: &BTreeSet<String>,
    notes: &mut Vec<String>,
) -> Result<RelFilter, String> {
    if raw_rels.is_empty() {
        return Ok(RelFilter {
            any: false,
            include_cites: false,
            include_anchors: false,
            typed: None,
            label: "typed".to_owned(),
        });
    }
    let mut any = false;
    let mut include_cites = false;
    let mut include_anchors = false;
    let mut typed = BTreeSet::new();

    for raw in raw_rels {
        let tok = normalize_rel_token(raw);
        match tok.as_str() {
            "any" | "all" => any = true,
            "cites" | "cite" | "prose_cite" => include_cites = true,
            "anchor" | "anchors" => include_anchors = true,
            _ => match classify_relation_label(&tok, custom_relations) {
                Some(res) => {
                    if res.canonical_rel != tok {
                        let note = format!(
                            "read `--rel {raw}` as canonical relation `{}`",
                            res.canonical_rel
                        );
                        if !notes.contains(&note) {
                            notes.push(note);
                        }
                    }
                    typed.insert(res.canonical_rel);
                }
                None => {
                    let mut valid = valid_relation_names(custom_relations);
                    valid.extend(["any".into(), "cites".into(), "anchors".into()]);
                    valid.sort();
                    valid.dedup();
                    return Err(format!(
                        "unknown relation `{raw}` on `--rel`; valid relations: {}",
                        valid.join(", ")
                    ));
                }
            },
        }
    }

    let label = if any {
        "any".to_owned()
    } else {
        let mut names: Vec<String> = typed.iter().cloned().collect();
        if include_cites {
            names.push(CITES_REL.to_owned());
        }
        if include_anchors {
            names.push(ANCHORS_REL.to_owned());
        }
        names.sort();
        names.join(",")
    };
    Ok(RelFilter {
        any,
        include_cites,
        include_anchors,
        typed: Some(typed),
        label,
    })
}

/// Scope over which live entries are summarized (Mode A) and title words are resolved (Modes B/C).
struct GraphScope {
    label: String,
    json_value: Value,
    collections: Option<BTreeSet<String>>,
}

fn resolve_graph_scope(
    root: &Path,
    key: Option<&str>,
    box_collections: Option<(&str, &[Address])>,
) -> Result<GraphScope, String> {
    if let Some((box_key, cols)) = box_collections {
        let set: BTreeSet<String> = cols.iter().map(ToString::to_string).collect();
        return Ok(GraphScope {
            label: box_key.to_owned(),
            json_value: json!(box_key),
            collections: Some(set),
        });
    }
    let Some(key) = key else {
        return Ok(GraphScope {
            label: "every box".to_owned(),
            json_value: Value::Null,
            collections: None,
        });
    };
    let loaded = load_collection_lenient(root, key).map_err(|e| e.to_string())?;
    let addr = loaded.address.to_string();
    Ok(GraphScope {
        label: addr.clone(),
        json_value: json!(addr),
        collections: Some(BTreeSet::from([addr])),
    })
}

fn in_scope_live(doc: &DocFact, scope: &GraphScope) -> bool {
    if !doc.has_key || doc.archived || doc.entry_kind.is_none() {
        return false;
    }
    let Some(coll) = doc.collection.as_deref() else {
        return false;
    };
    if let Some(allowed) = &scope.collections {
        if !allowed.contains(coll) {
            return false;
        }
    }
    doc.live || (doc.is_judged && is_in_force_status(&doc.status))
}

fn resolve_node(
    word: &str,
    scope: &GraphScope,
    kg: &KgInput,
    graph: &GraphIndex,
) -> Result<String, String> {
    let bare = word
        .trim()
        .strip_prefix("[[")
        .and_then(|r| r.strip_suffix("]]"))
        .unwrap_or(word.trim());
    if let Some(NodeStatus::Loaded { .. }) = graph.nodes.get(bare) {
        return Ok(bare.to_owned());
    }
    if let Some(NodeStatus::Ambiguous) = graph.nodes.get(bare) {
        return Err(format!(
            "`{bare}` is shared by multiple documents; rename one so its key is unique"
        ));
    }
    let needle = bare.to_lowercase();
    let hits: Vec<&DocFact> = kg
        .docs
        .iter()
        .filter(|d| in_scope_live(d, scope))
        .filter(|d| {
            d.key.to_lowercase().contains(&needle) || d.title.to_lowercase().contains(&needle)
        })
        .collect();
    if hits.is_empty() {
        return Err(format!(
            "`{word}` is no key, and no live entry of {} has it in its key or title",
            scope.label
        ));
    }
    if hits.len() == 1 {
        return Ok(hits[0].key.clone());
    }
    let exact_title: Vec<&&DocFact> = hits
        .iter()
        .filter(|d| d.title.to_lowercase() == needle)
        .collect();
    if exact_title.len() == 1 {
        return Ok(exact_title[0].key.clone());
    }
    let shown: Vec<String> = hits
        .iter()
        .take(5)
        .map(|d| format!("`{}`", d.key))
        .collect();
    let more = if hits.len() > 5 {
        format!(" and {} more", hits.len() - 5)
    } else {
        String::new()
    };
    Err(format!(
        "`{word}` matches {} entries: {}{more}; give one key",
        hits.len(),
        shown.join(", ")
    ))
}

fn budget_line() -> &'static str {
    "stopped after reading 200 entries; narrow --rel or --depth"
}

fn node_appearance_order(edges: &[GraphEdge]) -> Vec<String> {
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    for e in edges {
        if seen.insert(e.src.clone()) {
            order.push(e.src.clone());
        }
        if seen.insert(e.dst.clone()) {
            order.push(e.dst.clone());
        }
    }
    order
}

/// Entry point for `codescout box [<collection>] graph ...`.
pub fn graph(root: &Path, key: Option<&str>, args: &[String], json: bool) -> Result<Outcome> {
    run_graph(root, key, None, args, json)
}

/// Entry point for `codescout box <multi-collection-box> graph ...`.
pub fn graph_in_box(
    root: &Path,
    box_key: &str,
    collections: &[Address],
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    run_graph(root, None, Some((box_key, collections)), args, json)
}

fn run_graph(
    root: &Path,
    key: Option<&str>,
    box_collections: Option<(&str, &[Address])>,
    args: &[String],
    json: bool,
) -> Result<Outcome> {
    let (args, json) = without_json(args, json);
    let scope = match resolve_graph_scope(root, key, box_collections) {
        Ok(s) => s,
        Err(why) => return Ok(not_shown(json, &why)),
    };
    let (opts, mut notes) = match parse_graph_args(&args) {
        Ok(p) => p,
        Err(why) => return Ok(not_shown(json, &why)),
    };

    let kg = load_kg_input_readonly(root);
    let index = GraphIndex::from_kg(&kg);
    let filter = match build_rel_filter(&opts.rels, &index.custom_relations, &mut notes) {
        Ok(f) => f,
        Err(why) => return Ok(not_shown(json, &why)),
    };

    let distinct_dirs: BTreeSet<Direction> = opts.directions.iter().copied().collect();
    let multi_dir_note = distinct_dirs.len() > 1;
    let direction = if multi_dir_note {
        Direction::Both
    } else {
        opts.directions.first().copied().unwrap_or(Direction::Both)
    };

    let out = match (&opts.entry, &opts.to) {
        (None, None) => {
            if let Some(d) = opts.depth {
                if !(1..=5).contains(&d) {
                    return Ok(not_shown(
                        json,
                        &format!("--depth must be 1 to 5, and {d} was given"),
                    ));
                }
            }
            mode_summary(&scope, &kg, &index, &filter, json)
        }
        (Some(raw_start), None) => {
            let depth = opts.depth.unwrap_or(1);
            if !(1..=5).contains(&depth) {
                return Ok(not_shown(
                    json,
                    &format!("--depth must be 1 to 5, and {depth} was given"),
                ));
            }
            let start = match resolve_node(raw_start, &scope, &kg, &index) {
                Ok(k) => k,
                Err(why) => return Ok(not_shown(json, &why)),
            };
            mode_neighbors(
                &scope,
                &index,
                &filter,
                raw_start,
                &start,
                direction,
                multi_dir_note,
                depth as usize,
                json,
            )
        }
        (Some(raw_src), Some(raw_dst)) => {
            let depth = opts.depth.unwrap_or(6);
            if !(1..=10).contains(&depth) {
                return Ok(not_shown(
                    json,
                    &format!("--depth must be 1 to 10, and {depth} was given"),
                ));
            }
            let src = match resolve_node(raw_src, &scope, &kg, &index) {
                Ok(k) => k,
                Err(why) => return Ok(not_shown(json, &why)),
            };
            let dst = match resolve_node(raw_dst, &scope, &kg, &index) {
                Ok(k) => k,
                Err(why) => return Ok(not_shown(json, &why)),
            };
            mode_path(
                &scope,
                &index,
                &filter,
                raw_src,
                &src,
                raw_dst,
                &dst,
                direction,
                multi_dir_note,
                depth as usize,
                json,
            )
        }
        (None, Some(_)) => unreachable!("checked in parse_graph_args"),
    };
    Ok(with_notes(out, &notes, json))
}

fn mode_summary(
    scope: &GraphScope,
    kg: &KgInput,
    index: &GraphIndex,
    filter: &RelFilter,
    json: bool,
) -> Outcome {
    let live_docs: Vec<&DocFact> = kg.docs.iter().filter(|d| in_scope_live(d, scope)).collect();
    let mut visited_nodes: BTreeSet<String> = BTreeSet::new();
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut seen_edges: BTreeSet<GraphEdge> = BTreeSet::new();
    let mut truncated = false;

    for doc in &live_docs {
        if !visited_nodes.contains(&doc.key) {
            if visited_nodes.len() >= ENTRY_BUDGET {
                truncated = true;
                break;
            }
            visited_nodes.insert(doc.key.clone());
        }
        for edge in index.edges_around(&doc.key, Direction::Out, filter) {
            if !visited_nodes.contains(&edge.dst) {
                if visited_nodes.len() >= ENTRY_BUDGET {
                    truncated = true;
                    break;
                }
                visited_nodes.insert(edge.dst.clone());
            }
            if seen_edges.insert(edge.clone()) {
                edges.push(edge);
            }
        }
        if truncated {
            break;
        }
    }

    // Count active conflict pairs involving live entries in scope.
    let live_non_proposed: BTreeSet<&str> = kg
        .docs
        .iter()
        .filter(|d| {
            d.has_key
                && !d.archived
                && (d.live || (d.is_judged && is_in_force_status(&d.status)))
                && !matches!(d.status.as_str(), "proposed" | "draft")
        })
        .map(|d| d.key.as_str())
        .collect();
    let in_scope_keys: BTreeSet<&str> = live_docs.iter().map(|d| d.key.as_str()).collect();
    let mut conflict_pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
    for e in &edges {
        if e.rel == "conflicts_with"
            && live_non_proposed.contains(e.src.as_str())
            && live_non_proposed.contains(e.dst.as_str())
            && (in_scope_keys.contains(e.src.as_str()) || in_scope_keys.contains(e.dst.as_str()))
        {
            let pair = if e.src <= e.dst {
                (e.src.as_str(), e.dst.as_str())
            } else {
                (e.dst.as_str(), e.src.as_str())
            };
            conflict_pairs.insert(pair);
        }
    }
    let conflicts = conflict_pairs.len();

    let order = node_appearance_order(&edges);
    let mut degree: BTreeMap<&str, usize> = BTreeMap::new();
    for e in &edges {
        *degree.entry(e.src.as_str()).or_default() += 1;
        *degree.entry(e.dst.as_str()).or_default() += 1;
    }
    let mut hubs: Vec<(&str, usize)> = degree.into_iter().collect();
    hubs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    hubs.truncate(5);

    if json {
        let val = json!({
            "schema_version": READ_SCHEMA_VERSION,
            "shown": true,
            "verb": "graph",
            "mode": "summary",
            "scope": scope.json_value,
            "rels": filter.label,
            "edges": edges.iter().map(|e| json!({"src": e.src, "rel": e.rel, "dst": e.dst})).collect::<Vec<_>>(),
            "nodes": order.iter().map(|k| index.node_json(k)).collect::<Vec<_>>(),
            "hubs": hubs.iter().map(|(k, d)| json!({"key": k, "degree": d})).collect::<Vec<_>>(),
            "conflicts": conflicts,
            "truncated": truncated,
        });
        return Outcome {
            code: 0,
            stdout: format!("{val}\n"),
        };
    }

    if edges.is_empty() {
        return Outcome {
            code: 0,
            stdout: format!(
                "no edges among the live entries of {} (rels {})\n",
                scope.label, filter.label
            ),
        };
    }

    let mut out = format!(
        "graph: {}: {} edges, {} nodes, {} conflicts\n",
        scope.label,
        edges.len(),
        order.len(),
        conflicts
    );
    for e in &edges {
        out.push_str(&e.line());
        out.push('\n');
    }
    out.push('\n');
    for k in &order {
        out.push_str(&index.title_line(k));
        out.push('\n');
    }
    if truncated {
        out.push_str(budget_line());
        out.push('\n');
    }
    Outcome {
        code: 0,
        stdout: out,
    }
}

#[allow(clippy::too_many_arguments)]
fn mode_neighbors(
    scope: &GraphScope,
    index: &GraphIndex,
    filter: &RelFilter,
    raw_start: &str,
    start: &str,
    direction: Direction,
    multi_dir_note: bool,
    depth: usize,
    json: bool,
) -> Outcome {
    let mut seen_nodes: BTreeSet<String> = BTreeSet::from([start.to_owned()]);
    let mut seen_edges: BTreeSet<GraphEdge> = BTreeSet::new();
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut frontier: Vec<String> = vec![start.to_owned()];
    let mut truncated = false;

    'bfs: for _ in 0..depth {
        let mut next_frontier = Vec::new();
        for key in &frontier {
            for edge in index.edges_around(key, direction, filter) {
                if seen_edges.contains(&edge) {
                    continue;
                }
                let far = if edge.src == *key {
                    edge.dst.as_str()
                } else {
                    edge.src.as_str()
                };
                if !seen_nodes.contains(far) {
                    if seen_nodes.len() >= ENTRY_BUDGET {
                        truncated = true;
                        break 'bfs;
                    }
                    seen_nodes.insert(far.to_owned());
                    if index.is_walkable(far) {
                        next_frontier.push(far.to_owned());
                    }
                }
                seen_edges.insert(edge.clone());
                edges.push(edge);
            }
        }
        if next_frontier.is_empty() {
            break;
        }
        frontier = next_frontier;
    }

    let order = node_appearance_order(&edges);
    if json {
        let val = json!({
            "schema_version": READ_SCHEMA_VERSION,
            "shown": true,
            "verb": "graph",
            "mode": "neighbors",
            "scope": scope.json_value,
            "start": start,
            "direction": direction.as_str(),
            "depth": depth,
            "rels": filter.label,
            "edges": edges.iter().map(|e| json!({"src": e.src, "rel": e.rel, "dst": e.dst})).collect::<Vec<_>>(),
            "nodes": order.iter().map(|k| index.node_json(k)).collect::<Vec<_>>(),
            "truncated": truncated,
        });
        return Outcome {
            code: 0,
            stdout: format!("{val}\n"),
        };
    }

    let mut out = String::new();
    if multi_dir_note {
        out.push_str("more than one of --in, --out, --both was given: walking both directions\n");
    }
    if start != raw_start {
        out.push_str(&format!("graph of {start} (matched {raw_start:?})\n"));
    }
    if edges.is_empty() {
        out.push_str(&format!(
            "no edges of {start} (direction {}, rels {}, depth {depth})\n",
            direction.as_str(),
            filter.label
        ));
    } else {
        for e in &edges {
            out.push_str(&e.line());
            out.push('\n');
        }
        out.push('\n');
        for k in &order {
            out.push_str(&index.title_line(k));
            out.push('\n');
        }
    }
    if truncated {
        out.push_str(budget_line());
        out.push('\n');
    }
    Outcome {
        code: 0,
        stdout: out,
    }
}

#[allow(clippy::too_many_arguments)]
fn mode_path(
    scope: &GraphScope,
    index: &GraphIndex,
    filter: &RelFilter,
    raw_src: &str,
    src: &str,
    raw_dst: &str,
    dst: &str,
    direction: Direction,
    multi_dir_note: bool,
    depth: usize,
    json: bool,
) -> Outcome {
    #[derive(Clone)]
    struct Hop {
        from: String,
        to: String,
        edge: GraphEdge,
        way: &'static str,
    }

    let mut truncated = false;
    let found_hops: Option<Vec<Hop>> = if src == dst {
        Some(Vec::new())
    } else {
        let mut came: BTreeMap<String, Option<Hop>> = BTreeMap::new();
        came.insert(src.to_owned(), None);
        let mut queue: VecDeque<(String, usize)> = VecDeque::from([(src.to_owned(), 0)]);
        let mut result: Option<Vec<Hop>> = None;

        'path_bfs: while let Some((curr, dist)) = queue.pop_front() {
            if dist >= depth {
                continue;
            }
            if !index.is_walkable(&curr) {
                continue;
            }
            for edge in index.edges_around(&curr, direction, filter) {
                let (far, way) = if edge.src == curr {
                    (edge.dst.as_str(), "out")
                } else {
                    (edge.src.as_str(), "in")
                };
                if came.contains_key(far) {
                    continue;
                }
                if came.len() >= ENTRY_BUDGET {
                    truncated = true;
                    break 'path_bfs;
                }
                let hop = Hop {
                    from: curr.clone(),
                    to: far.to_owned(),
                    edge: edge.clone(),
                    way,
                };
                came.insert(far.to_owned(), Some(hop));
                if far == dst {
                    let mut chain = Vec::new();
                    let mut cur = dst.to_owned();
                    while let Some(Some(h)) = came.get(&cur) {
                        chain.push(h.clone());
                        cur = h.from.clone();
                    }
                    chain.reverse();
                    result = Some(chain);
                    break 'path_bfs;
                }
                if index.is_walkable(far) {
                    queue.push_back((far.to_owned(), dist + 1));
                }
            }
        }
        result
    };

    if json {
        let (hops_json, edges_json, nodes_json) = match &found_hops {
            Some(hops) => {
                let mut order = vec![src.to_owned()];
                for h in hops {
                    order.push(h.to.clone());
                }
                (
                    hops.iter()
                        .map(|h| {
                            json!({
                                "from": h.from,
                                "rel": h.edge.rel,
                                "to": h.to,
                                "way": h.way,
                            })
                        })
                        .collect::<Vec<_>>(),
                    hops.iter()
                        .map(|h| json!({"src": h.edge.src, "rel": h.edge.rel, "dst": h.edge.dst}))
                        .collect::<Vec<_>>(),
                    order.iter().map(|k| index.node_json(k)).collect::<Vec<_>>(),
                )
            }
            None => (Vec::new(), Vec::new(), Vec::new()),
        };
        let val = json!({
            "schema_version": READ_SCHEMA_VERSION,
            "shown": true,
            "verb": "graph",
            "mode": "path",
            "scope": scope.json_value,
            "from": src,
            "to": dst,
            "found": found_hops.is_some(),
            "direction": direction.as_str(),
            "depth": depth,
            "rels": filter.label,
            "hops": hops_json,
            "edges": edges_json,
            "nodes": nodes_json,
            "truncated": truncated,
        });
        return Outcome {
            code: 0,
            stdout: format!("{val}\n"),
        };
    }

    let mut out = String::new();
    if multi_dir_note {
        out.push_str("more than one of --in, --out, --both was given: walking both directions\n");
    }
    if src != raw_src {
        out.push_str(&format!("path from {src} (matched {raw_src:?})\n"));
    }
    if dst != raw_dst {
        out.push_str(&format!("path to {dst} (matched {raw_dst:?})\n"));
    }

    match found_hops {
        Some(hops) if hops.is_empty() => {
            out.push_str(&format!("{src} is {dst} (0 hops)\n"));
        }
        Some(hops) => {
            let mut order = vec![src.to_owned()];
            for h in &hops {
                if h.way == "out" {
                    out.push_str(&format!(
                        "{} --{}--> {}\n",
                        h.edge.src, h.edge.rel, h.edge.dst
                    ));
                } else {
                    out.push_str(&format!(
                        "{} <--{}-- {}\n",
                        h.edge.dst, h.edge.rel, h.edge.src
                    ));
                }
                order.push(h.to.clone());
            }
            out.push('\n');
            for k in &order {
                out.push_str(&index.title_line(k));
                out.push('\n');
            }
        }
        None if truncated => {
            out.push_str(&format!(
                "no path found between {src} and {dst} so far; {}\n",
                budget_line()
            ));
        }
        None => {
            out.push_str(&format!(
                "no path between {src} and {dst} within {depth} hops (rels {}, {})\n",
                filter.label,
                direction.path_desc()
            ));
        }
    }
    Outcome {
        code: 0,
        stdout: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::kg::datalog::{EdgeFact, ShapeFact};
    use crate::librarian::lifecycle::schema::StatusClass;

    #[test]
    fn mode_path_depth_one_caps_large_hub_fanout_at_entry_budget_without_claiming_no_path() {
        let mut docs = Vec::new();
        let mut edges = Vec::new();
        let mk_doc = |key: &str| DocFact {
            key: key.to_owned(),
            has_key: true,
            rel_path: format!("docs/boxes/b/c/{key}.md"),
            title: format!("Title {key}"),
            collection: Some("b/c".to_owned()),
            collection_leaf: Some("c".to_owned()),
            doc_kind: "entry".to_owned(),
            entry_kind: Some("task".to_owned()),
            type_name: Some("task".to_owned()),
            status: "open".to_owned(),
            status_class: Some(StatusClass::Open),
            archived: false,
            live: true,
            is_judged: false,
        };
        docs.push(mk_doc("hub"));
        docs.push(mk_doc("unreachable"));
        for i in 0..350 {
            let leaf = format!("leaf-{i:03}");
            docs.push(mk_doc(&leaf));
            edges.push(EdgeFact {
                src_key: "hub".to_owned(),
                src_rel_path: "docs/boxes/b/c/hub.md".to_owned(),
                line: (i + 1) as u32,
                origin: EdgeOrigin::BodyRel,
                written_rel: Some("Depends on".to_owned()),
                canonical_rel: Some("depends_on".to_owned()),
                direction: Some(RelationDirection::Forward),
                target_repo: None,
                target_key: Some(leaf.clone()),
                target_token: None,
                dst_key: Some(leaf),
                resolution_kind: "file".to_owned(),
                ref_many: false,
                ref_to: None,
                ref_statuses: Vec::new(),
            });
        }
        let kg = KgInput {
            docs,
            edges,
            anchors: Vec::new(),
            shapes: Vec::<ShapeFact>::new(),
        };
        let index = GraphIndex::from_kg(&kg);
        let scope = GraphScope {
            label: "b/c".to_owned(),
            json_value: json!("b/c"),
            collections: Some(BTreeSet::from(["b/c".to_owned()])),
        };
        let filter = RelFilter {
            any: false,
            include_cites: false,
            include_anchors: false,
            typed: None,
            label: "typed".to_owned(),
        };

        // Text mode at `--depth 1` stops at 200 entries and does not claim `no path between`.
        let out_txt = mode_path(
            &scope,
            &index,
            &filter,
            "hub",
            "hub",
            "unreachable",
            "unreachable",
            Direction::Both,
            false,
            1,
            false,
        );
        assert_eq!(out_txt.code, 0);
        assert!(out_txt.stdout.contains(budget_line()), "{}", out_txt.stdout);
        assert!(
            !out_txt.stdout.contains("no path between"),
            "{}",
            out_txt.stdout
        );

        // JSON mode sets `"truncated": true` and `"found": false`.
        let out_json = mode_path(
            &scope,
            &index,
            &filter,
            "hub",
            "hub",
            "unreachable",
            "unreachable",
            Direction::Both,
            false,
            1,
            true,
        );
        let v: Value = serde_json::from_str(&out_json.stdout).unwrap();
        assert_eq!(v["truncated"], true, "{v}");
        assert_eq!(v["found"], false, "{v}");
    }
}
