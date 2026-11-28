//! The derived arm of `context` (E7e-3): at scope `project` and `repo`, a checkout that has opted in
//! builds the whole pack from its derived index. Candidate discovery is `find`'s derived page (a
//! topic substring or the goal trackers) or semantic page (a topic with an embedder and derived
//! vectors); a file-grain anchor reads the index's edges; an entry anchor `<key>:<token>` reads its
//! entry edges and `reviewed` events. The rows are the index's, the bodies are read from the
//! checkout's own files through the read door, and the old catalog is read for two things only:
//! the old ids that name the documents in the answer, and the live fields of an augmentation
//! header.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use anyhow::Result;
use serde_json::{json, Value};

use super::{
    assemble_entry_pack, node_of_section, scope_summary, Args, StatementNode, Tap,
    ATTESTATION_EXPOSURE_THRESHOLD, HIDDEN_STATUSES,
};
use crate::librarian::catalog::augmentation;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query::{self, AugmentationShape, DocumentRow};
use crate::librarian::derived::reader::Fresh;
use crate::librarian::filter::FilterNode;
use crate::librarian::read_door::ReadDoor;
use crate::librarian::tools::doc_ref::{old_ids, resolve_for_read, ReadResolution};
use crate::librarian::tools::find_derived::{
    derived_page, derived_page_scoped, mark_partial, mark_skipped_members, ArchivedCount,
    FanoutNotes,
};
use crate::librarian::tools::find_semantic_derived::{semantic_page, semantic_page_scoped};
use crate::librarian::tools::get_derived::read_fresh;
use crate::librarian::tools::link_scan::extract::{entry_sections, EntrySection};
use crate::librarian::tools::scope::{Member, Members, Scope};
use crate::librarian::tools::ToolContext;

/// One document of a pack: what the index says of it and the old id the answer names it by.
pub(super) struct PackDoc {
    pub id: String,
    pub rel_path: String,
    pub kind: String,
    pub status: String,
    pub title: Option<String>,
    /// The place of the document among all candidates of the call, ascending. The pack keeps this
    /// order within a class; sources that hold one checkout each leave it 0 and keep their own.
    pub rank: usize,
}

/// One checkout's share of a pack: its git root (the files are read under it), the documents of
/// the candidates that lie in it, in candidate order, and the augmentation shapes of its index.
pub(super) struct PackSource {
    pub git_root: PathBuf,
    pub documents: Vec<PackDoc>,
    pub shapes: HashMap<String, AugmentationShape>,
}

fn hidden_clause() -> FilterNode {
    FilterNode::Leaf(
        [("status".to_string(), json!({"nin": HIDDEN_STATUSES}))]
            .into_iter()
            .collect(),
    )
}

fn leaf(field: &str, predicate: Value) -> FilterNode {
    FilterNode::Leaf([(field.to_string(), predicate)].into_iter().collect())
}

fn pack_doc(row: &DocumentRow, id: String) -> PackDoc {
    PackDoc {
        id,
        rel_path: row.rel_path.clone(),
        kind: row.kind.clone(),
        status: row.status.clone(),
        title: row.title.clone(),
        rank: 0,
    }
}

/// `context` over the derived index of `project`'s checkout.
pub(super) async fn call(
    ctx: &ToolContext,
    project: &CurrentProject,
    a: &Args,
    scope: Scope,
    scope_fallback: bool,
    char_cap: usize,
) -> Result<Value> {
    if let Some(anchor) = a.anchor_id.as_deref() {
        // The index is read here and not held across an await.
        let fresh = read_fresh(project, Ok).await?;
        if let Some(v) = entry_pack(
            ctx,
            project,
            &fresh,
            anchor,
            char_cap,
            scope,
            scope_fallback,
        )? {
            return Ok(v);
        }
        let ids = old_ids(ctx, project)?;
        let ReadResolution::Checkout(target) =
            resolve_for_read(ctx, project, &fresh, "anchor_id", anchor)?;
        let mut paths: Vec<String> = vec![target.rel_path.clone()];
        let (outgoing, _) = query::edges_from(&fresh.conn, &target.rel_path)?;
        for edge in outgoing {
            if !paths.contains(&edge.dst_rel_path) {
                paths.push(edge.dst_rel_path);
            }
        }
        if let Some(key) = query::document_at(&fresh.conn, &target.rel_path)?.and_then(|d| d.key) {
            for edge in query::edges_to(&fresh.conn, &key)? {
                if !paths.contains(&edge.src_rel_path) {
                    paths.push(edge.src_rel_path);
                }
            }
        }
        let mut documents = Vec::new();
        for path in &paths {
            if let Some(row) = query::document_at(&fresh.conn, path)? {
                let id = if *path == target.rel_path {
                    target.old_id.clone()
                } else {
                    ids.id_for(path)
                };
                documents.push(pack_doc(&row, id));
            }
        }
        let source = PackSource {
            git_root: project.git_root.clone(),
            documents,
            shapes: query::augmentation_shapes(&fresh.conn)?,
        };
        return pack_derived(
            ctx,
            &[source],
            a,
            Some(&target.old_id),
            false,
            char_cap,
            scope,
            Some(project),
            scope_fallback,
        );
    }

    let (documents, capped) = discover(ctx, project, a, scope).await?;
    let shapes = read_fresh(project, |fresh| {
        Ok(query::augmentation_shapes(&fresh.conn)?)
    })
    .await?;
    let source = PackSource {
        git_root: project.git_root.clone(),
        documents,
        shapes,
    };
    pack_derived(
        ctx,
        &[source],
        a,
        None,
        capped,
        char_cap,
        scope,
        Some(project),
        scope_fallback,
    )
}

/// `context` over the derived indexes of the member checkouts of `members`, the ones that have
/// opted in (scope `umbrella` or `all`). The scope widens discovery only: an anchor resolves in the
/// session's own checkout, as at `project`. Members that have not opted in, and members that did not
/// answer in time, are named as `find` names them.
pub(super) async fn call_members(
    ctx: &ToolContext,
    members: &Members,
    a: &Args,
    scope: Scope,
    scope_fallback: bool,
    char_cap: usize,
) -> Result<Value> {
    if a.anchor_id.is_some() {
        let project = crate::librarian::tools::derived_checkout_for_read(ctx)?
            .ok_or_else(|| anyhow::anyhow!("internal: a members read has no session checkout"))?;
        return call(ctx, project, a, scope, scope_fallback, char_cap).await;
    }
    let (found, capped, notes) = discover_members(ctx, members, a).await?;
    let mut by_member: Vec<Vec<PackDoc>> = members.checkouts.iter().map(|_| Vec::new()).collect();
    for (at, doc) in found {
        by_member[at].push(doc);
    }
    let mut sources = Vec::new();
    for (member, documents) in members.checkouts.iter().zip(by_member) {
        if documents.is_empty() {
            continue;
        }
        let project = member_project(ctx, member);
        let shapes = read_fresh(&project, |fresh| {
            Ok(query::augmentation_shapes(&fresh.conn)?)
        })
        .await?;
        sources.push(PackSource {
            git_root: member.git_root.clone(),
            documents,
            shapes,
        });
    }
    let mut response = pack_derived(
        ctx,
        &sources,
        a,
        None,
        capped,
        char_cap,
        scope,
        ctx.current_project.as_deref(),
        scope_fallback,
    )?;
    if !members.not_opted_in.is_empty() {
        mark_skipped_members(&mut response, &members.not_opted_in, &members.no_git);
    }
    if let Some(partial) = notes.partial_hints_covering("the pack") {
        mark_partial(&mut response, partial);
    }
    Ok(response)
}

/// The project that opens `member`'s index: the session's own when it is the member (a linked
/// worktree session reads its own checkout), else a bare one at the member's root.
fn member_project(ctx: &ToolContext, member: &Member) -> CurrentProject {
    match ctx
        .current_project
        .as_deref()
        .filter(|cp| cp.git_root == member.git_root)
    {
        Some(cp) => cp.clone(),
        None => CurrentProject {
            abs_path: member.git_root.clone(),
            git_root: member.git_root.clone(),
            main_root: None,
            umbrella: None,
        },
    }
}

/// [`discover`] over the members: the candidates, each with the index of the member (of
/// `members.checkouts`) that holds it, in the order of the merged page, ranked by that order; whether
/// discovery hit its cap; and what the fan-out left out.
async fn discover_members(
    ctx: &ToolContext,
    members: &Members,
    a: &Args,
) -> Result<(Vec<(usize, PackDoc)>, bool, FanoutNotes)> {
    let (items, capped, notes) = match a.topic.as_deref() {
        None => {
            let mut clauses = vec![
                leaf("kind", json!({"eq": "tracker"})),
                leaf("tags", json!({"contains": "goal"})),
                leaf("status", json!({"eq": "active"})),
            ];
            if !a.include_archived {
                clauses.push(hidden_clause());
            }
            let (page, notes) = derived_page_scoped(
                ctx,
                members,
                Some(&FilterNode::And { and: clauses }),
                ArchivedCount::NotHidden,
                11,
                0,
            )
            .await?;
            let capped = page.items.len() > 10;
            (
                page.items.into_iter().take(10).collect::<Vec<_>>(),
                capped,
                notes,
            )
        }
        Some(topic) => {
            let archived = (!a.include_archived).then(hidden_clause);
            if let (Some(svc), Some(_)) = (&ctx.embedding, &ctx.derived_vectors) {
                let vec = svc.embedder.embed_query(topic).await?;
                let (page, notes, _) =
                    semantic_page_scoped(ctx, members, &vec, archived.as_ref(), 1, 51, 0).await?;
                let capped = page.items.len() > 50 || page.candidates_capped;
                (page.items.into_iter().take(50).collect(), capped, notes)
            } else {
                let topic_clause = FilterNode::Or {
                    or: vec![
                        leaf("title", json!({"contains": topic})),
                        leaf("topic", json!({"contains": topic})),
                    ],
                };
                let filter = match archived {
                    Some(hidden) => FilterNode::And {
                        and: vec![hidden, topic_clause],
                    },
                    None => topic_clause,
                };
                let (page, notes) = derived_page_scoped(
                    ctx,
                    members,
                    Some(&filter),
                    ArchivedCount::NotHidden,
                    51,
                    0,
                )
                .await?;
                let capped = page.items.len() > 50;
                (page.items.into_iter().take(50).collect(), capped, notes)
            }
        }
    };
    let found = items
        .into_iter()
        .enumerate()
        .filter_map(|(rank, item)| {
            let mut doc = item_doc(item.row.id.clone(), &item);
            doc.rank = rank;
            let at = members
                .checkouts
                .iter()
                .position(|m| m.git_root.join(&doc.rel_path) == item.row.abs_path)?;
            Some((at, doc))
        })
        .collect();
    Ok((found, capped, notes))
}

/// The candidates of a call with no anchor: a topic (semantic with an embedder and derived vectors,
/// else a title/topic substring) or the active goal trackers, and whether discovery hit its cap.
async fn discover(
    ctx: &ToolContext,
    project: &CurrentProject,
    a: &Args,
    scope: Scope,
) -> Result<(Vec<PackDoc>, bool)> {
    let Some(topic) = a.topic.as_deref() else {
        // No anchor, no topic: the active goal trackers, 10 and one more to see the cap.
        let mut clauses = vec![
            leaf("kind", json!({"eq": "tracker"})),
            leaf("tags", json!({"contains": "goal"})),
            leaf("status", json!({"eq": "active"})),
        ];
        if !a.include_archived {
            clauses.push(hidden_clause());
        }
        let page = derived_page(
            ctx,
            project,
            scope,
            Some(&FilterNode::And { and: clauses }),
            ArchivedCount::NotHidden,
            11,
            0,
        )
        .await?;
        let capped = page.items.len() > 10;
        let docs = page
            .items
            .into_iter()
            .take(10)
            .map(|i| item_doc(i.row.id.clone(), &i))
            .collect();
        return Ok((docs, capped));
    };
    let archived = (!a.include_archived).then(hidden_clause);

    if let (Some(svc), Some(_)) = (&ctx.embedding, &ctx.derived_vectors) {
        let vec = svc.embedder.embed_query(topic).await?;
        // One chunk per document and 51 to see whether the 50 are capped: `context` packs a
        // neighbourhood, and several chunks of one document would crowd the others out.
        let page = semantic_page(ctx, project, scope, &vec, archived.as_ref(), 1, 51, 0).await?;
        let capped = page.items.len() > 50 || page.candidates_capped;
        let docs = page
            .items
            .into_iter()
            .take(50)
            .map(|i| item_doc(i.row.id.clone(), &i))
            .collect();
        return Ok((docs, capped));
    }

    let topic_clause = FilterNode::Or {
        or: vec![
            leaf("title", json!({"contains": topic})),
            leaf("topic", json!({"contains": topic})),
        ],
    };
    let filter = match archived {
        Some(hidden) => FilterNode::And {
            and: vec![hidden, topic_clause],
        },
        None => topic_clause,
    };
    let page = derived_page(
        ctx,
        project,
        scope,
        Some(&filter),
        ArchivedCount::NotHidden,
        51,
        0,
    )
    .await?;
    let capped = page.items.len() > 50;
    let docs = page
        .items
        .into_iter()
        .take(50)
        .map(|i| item_doc(i.row.id.clone(), &i))
        .collect();
    Ok((docs, capped))
}

/// The pack document of a page item: its path comes from the derived facts every derived item has.
fn item_doc(id: String, item: &crate::librarian::tools::find::PageItem) -> PackDoc {
    PackDoc {
        id,
        rel_path: item
            .derived
            .as_ref()
            .map(|d| d.rel_path.clone())
            .unwrap_or_default(),
        kind: item.row.kind.clone(),
        status: item.row.status.clone(),
        title: item.row.title.clone(),
        rank: 0,
    }
}

/// The pack of the documents of `sources`, in candidate order with the trackers first and then the
/// documents with a standing instruction: `<title> — <kind>/<status> (<path>)` and the first 30
/// lines of the body, under a `[LIVE]` header for a document that has a sidecar. A document whose
/// file the read door refuses or cannot read is left out, as it is on the old catalog.
///
/// `anchor` is the old id of the anchor document, whose section is cut to half the budget when it
/// has neighbours. The live header's `refresh #`, `last refreshed` and `params` are the old
/// augmentation row's, by old id: `refresh #0`, `never` and `{}` for a document that has none.
#[allow(clippy::too_many_arguments)]
pub(super) fn pack_derived(
    ctx: &ToolContext,
    sources: &[PackSource],
    a: &Args,
    anchor: Option<&str>,
    candidates_capped: bool,
    char_cap: usize,
    scope: Scope,
    current: Option<&CurrentProject>,
    scope_fallback: bool,
) -> Result<Value> {
    let documents: Vec<(&PackSource, &PackDoc)> = sources
        .iter()
        .flat_map(|s| s.documents.iter().map(move |d| (s, d)))
        .collect();
    let ids: Vec<String> = documents.iter().map(|(_, d)| d.id.clone()).collect();
    let live: HashMap<String, augmentation::AugmentationRow> = {
        let cat = ctx.catalog.lock();
        augmentation::get_batch(&cat, &ids)?
    };
    let mut sorted = documents;
    sorted.sort_by_key(|(source, d)| {
        let class = match (d.kind == "tracker", source.shapes.contains_key(&d.rel_path)) {
            (true, _) => 0u8,
            (false, true) => 1,
            _ => 2,
        };
        (class, d.rank)
    });

    let active_goals_header = a.topic.is_none() && a.anchor_id.is_none() && !sorted.is_empty();
    let mut markdown = if active_goals_header {
        String::from("## Active goals\n\n")
    } else {
        String::new()
    };
    let mut included_ids: Vec<String> = Vec::new();
    let door = ReadDoor::new(crate::librarian::tools::managed_roots(ctx));
    // A large anchor otherwise consumes the whole budget before any neighbour is considered:
    // reserve half of `char_cap` for neighbours whenever the anchor has any.
    let anchor_reserve_cap = (anchor.is_some() && sorted.len() > 1).then_some(char_cap / 2);

    for (source, doc) in &sorted {
        let abs_path = source.git_root.join(&doc.rel_path);
        let Ok(content) = door.text(&abs_path) else {
            continue;
        };
        let body = match crate::librarian::frontmatter::parse(&content) {
            Ok((_, body)) => body.to_string(),
            Err(_) => content.clone(),
        };
        let total_lines = body.lines().count();
        let mut first_30: String = body.lines().take(30).collect::<Vec<_>>().join("\n");
        if total_lines > 30 {
            first_30.push_str(&format!(
                "\n… [30 of {total_lines} lines — doc(get, id=…) for the full body]"
            ));
        }
        let title = doc.title.as_deref().unwrap_or("(untitled)");
        let mut section = if let Some(shape) = source.shapes.get(&doc.rel_path) {
            let old = live.get(&doc.id);
            let refreshed = old
                .and_then(|r| r.last_refreshed_at.as_deref())
                .unwrap_or("never");
            let refresh_count = old.map_or(0, |r| r.refresh_count);
            let params: Value = old
                .and_then(|r| serde_json::from_str(&r.params).ok())
                .unwrap_or(Value::Object(Default::default()));
            let rendered = shape.render_template.as_deref().map(|tmpl| {
                match crate::librarian::tools::render::render_params(tmpl, &params) {
                    Ok(s) => format!("{s}\n\n"),
                    Err(e) => format!("<!-- render_template error: {e} -->\n\n"),
                }
            });
            format!(
                "<!-- [LIVE]: {} | last refreshed: {} | refresh #{} -->\n\
                 > Standing instruction: {}\n\n\
                 {}## {}  — {}/{}  ({})\n{}\n\n",
                title,
                refreshed,
                refresh_count,
                shape.prompt,
                rendered.as_deref().unwrap_or(""),
                title,
                doc.kind,
                doc.status,
                abs_path.display(),
                first_30
            )
        } else {
            format!(
                "## {}  — {}/{}  ({})\n{}\n\n",
                title,
                doc.kind,
                doc.status,
                abs_path.display(),
                first_30
            )
        };
        if Some(doc.id.as_str()) == anchor {
            if let Some(cap) = anchor_reserve_cap {
                if section.len() > cap {
                    let mut cut = cap;
                    while !section.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    section.truncate(cut);
                    section.push_str(
                        "\n\n… [anchor truncated — reserved half the budget for its \
                         link neighbors; use `doc(get, id=…)` for the full body]\n\n",
                    );
                }
            }
        }
        if !markdown.is_empty() && (markdown.len() + section.len()) > char_cap {
            break;
        }
        markdown.push_str(&section);
        included_ids.push(doc.id.clone());
        if markdown.len() >= char_cap {
            break;
        }
    }

    let total_candidates = sorted.len();
    let included = included_ids.len();
    let omitted = total_candidates.saturating_sub(included);
    let mut overflow = json!({
        "candidates": total_candidates,
        "included": included,
        "omitted": omitted,
        "candidates_capped": candidates_capped,
    });
    if omitted > 0 || candidates_capped {
        let mut hint = String::new();
        if omitted > 0 {
            hint.push_str(&format!(
                "{omitted} candidate(s) omitted (token budget) — raise `max_tokens` or narrow `topic`. "
            ));
        }
        if candidates_capped {
            hint.push_str(
                "candidate discovery hit its cap; more artifacts may match than were considered. ",
            );
        }
        overflow["hint"] = json!(hint.trim_end());
    }
    Ok(json!({
        "markdown": markdown,
        "included_ids": included_ids,
        "overflow": overflow,
        "scope": scope_summary(scope, current, scope_fallback),
    }))
}

/// The entry sections of the document at `rel_path` of the checkout at `root`, through the read
/// door; `None` for a file the door refuses or cannot read.
fn sections_of(
    door: &ReadDoor,
    root: &std::path::Path,
    rel_path: &str,
) -> Option<Vec<EntrySection>> {
    let text = door.text(&root.join(rel_path)).ok()?;
    Some(entry_sections(&text))
}

/// The section of `sections` that holds `line`: the innermost, as a nested entry lies in its
/// parent's lines too.
fn section_at(sections: &[EntrySection], line: u32) -> Option<&EntrySection> {
    sections
        .iter()
        .filter(|s| s.heading_line <= line && line <= s.end_line)
        .max_by_key(|s| s.heading_line)
}

/// The entry-grain pack of the anchor `<key>:<token>`: the entry itself, the entries it cites
/// (`cites`), the entries that cite it (`cited-by`, `mutual` when both), and the tap. `Ok(None)`
/// when the anchor has no `key:token` shape, so the caller goes on with the file-grain path; a
/// `key:token` anchor that names no entry is refused with the reason.
fn entry_pack(
    ctx: &ToolContext,
    project: &CurrentProject,
    fresh: &Fresh,
    anchor: &str,
    char_cap: usize,
    scope: Scope,
    scope_fallback: bool,
) -> Result<Option<Value>> {
    // One `[[…]]` pair is the citation form of the same anchor.
    let text = anchor.trim();
    let text = text
        .strip_prefix("[[")
        .and_then(|t| t.strip_suffix("]]"))
        .unwrap_or(text);
    let Some((key, token)) = text.rsplit_once(':') else {
        return Ok(None);
    };
    if key.is_empty() || token.is_empty() {
        return Ok(None);
    }
    // A `key:token` anchor names an entry: when it names none, say why.
    let refuse = |message: String| -> anyhow::Error {
        crate::librarian::tools::LibrarianRecoverableError::new(message)
    };
    let paths = query::documents_with_key(&fresh.conn, key)?;
    let [rel_path] = paths.as_slice() else {
        return Err(refuse(if paths.is_empty() {
            format!("`anchor_id`: no document of this checkout has the key `{key}`; doc(action=\"find\") lists the keys")
        } else {
            format!(
                "`anchor_id`: the key `{key}` is held by {} documents of this checkout, so it names no entry; rename one of them",
                paths.len()
            )
        }));
    };
    let root = project.git_root.as_path();
    let door = ReadDoor::new(crate::librarian::tools::managed_roots(ctx));
    let Some(sections) = sections_of(&door, root, rel_path) else {
        return Err(refuse(format!(
            "`anchor_id`: the file of `{key}` cannot be read, so it names no entry"
        )));
    };
    let Some(section) = sections.iter().find(|s| s.id == token) else {
        return Err(refuse(format!(
            "`anchor_id`: `{key}` has no entry `{token}`"
        )));
    };
    let reference = format!("{key}:{token}");
    let anchor_node = node_of_section(
        reference.clone(),
        rel_path.clone(),
        section,
        &sections,
        "anchor",
    );

    let mut cache: HashMap<String, Option<Vec<EntrySection>>> = HashMap::new();
    cache.insert(rel_path.clone(), Some(sections.clone()));
    let mut nodes: Vec<StatementNode> = Vec::new();
    let mut unresolved = 0usize;

    // Outward: the citations written inside the entry's own lines. A citation of a whole document
    // names a file, not a Statement: counted, never packed.
    let (outgoing, _) = query::edges_from(&fresh.conn, rel_path)?;
    for edge in outgoing
        .iter()
        .filter(|e| section.heading_line <= e.line && e.line <= section.end_line)
    {
        let (Some(local), "entry") = (edge.token.as_deref(), edge.kind.as_str()) else {
            unresolved += 1;
            continue;
        };
        let target = cache
            .entry(edge.dst_rel_path.clone())
            .or_insert_with(|| sections_of(&door, root, &edge.dst_rel_path));
        match target
            .as_deref()
            .and_then(|all| all.iter().find(|s| s.id == local).map(|s| (s, all)))
        {
            Some((found, all)) => nodes.push(node_of_section(
                format!("{}:{local}", edge.dst_key),
                edge.dst_rel_path.clone(),
                found,
                all,
                "cites",
            )),
            None => unresolved += 1,
        }
    }

    // Inward: the entry citations of this entry's token, each from the entry section of the citing
    // document that holds the line. Exposure counts distinct citing documents other than the
    // anchor's own: an entry citing a sibling in its own document is the document talking to itself.
    let mut citers: BTreeSet<String> = BTreeSet::new();
    for edge in query::edges_to(&fresh.conn, key)?
        .iter()
        .filter(|e| e.kind == "entry" && e.token.as_deref() == Some(token))
    {
        if edge.src_rel_path != *rel_path {
            citers.insert(edge.src_rel_path.clone());
        }
        let src_key = query::document_at(&fresh.conn, &edge.src_rel_path)?.and_then(|d| d.key);
        let citing = cache
            .entry(edge.src_rel_path.clone())
            .or_insert_with(|| sections_of(&door, root, &edge.src_rel_path));
        match (
            src_key,
            citing
                .as_deref()
                .and_then(|all| section_at(all, edge.line).map(|s| (s, all))),
        ) {
            (Some(src_key), Some((found, all))) => nodes.push(node_of_section(
                format!("{src_key}:{}", found.id),
                edge.src_rel_path.clone(),
                found,
                all,
                "cited-by",
            )),
            _ => unresolved += 1,
        }
    }

    // The tap: armed at the exposure floor, until an evidence-carrying `reviewed` event on the
    // anchor's document says `held` of this entry (`refuted` and `inconclusive` leave it armed).
    let exposure = citers.len();
    let (appraisal_count, appraisal) = if exposure >= ATTESTATION_EXPOSURE_THRESHOLD {
        last_appraisal(fresh, rel_path, &reference)?
    } else {
        (0, None)
    };
    let armed =
        exposure >= ATTESTATION_EXPOSURE_THRESHOLD && !matches!(appraisal.as_deref(), Some("held"));

    Ok(Some(assemble_entry_pack(
        anchor_node,
        nodes,
        unresolved,
        Tap {
            exposure,
            armed,
            appraisal,
            appraisal_count,
        },
        char_cap,
        scope,
        Some(project),
        scope_fallback,
    )))
}

/// How many evidence-carrying appraisals of `reference` the document at `rel_path` has, and the
/// latest verdict: the old `last_appraisal`'s rule over the index's `reviewed` events. An event
/// counts only when its payload names the entry and carries a non-blank `instrument`, `observed`
/// and `verdict`; one without is a note and moves nothing.
fn last_appraisal(
    fresh: &Fresh,
    rel_path: &str,
    reference: &str,
) -> Result<(usize, Option<String>)> {
    let mut count = 0usize;
    let mut latest: Option<String> = None;
    let kinds = ["reviewed".to_string()];
    for event in query::events_of(&fresh.conn, rel_path, Some(&kinds), None, None, 200)? {
        let payload = &event.payload;
        if payload.get("entry").and_then(Value::as_str) != Some(reference) {
            continue;
        }
        let carries = |k: &str| {
            payload
                .get(k)
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
        };
        if !(carries("instrument") && carries("observed") && carries("verdict")) {
            continue;
        }
        count += 1;
        // Newest first: the first qualifying event is the latest verdict.
        if latest.is_none() {
            latest = payload
                .get("verdict")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
    }
    Ok((count, latest))
}
