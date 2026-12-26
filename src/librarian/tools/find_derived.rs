//! The page of a structured `doc(find)` when the call reads derived indexes (E4a Task 6, E4a-R9;
//! E4b-2 Tasks 8 and 9, E4b2-R9 to R11).
//!
//! [`derived_page`] lists the documents of the checkout's committed files and working tree,
//! filtered by the caller's AST as `filter::eval_catalog` matches it (E4a-R19) and ordered as
//! E4a-R9 rules: at `project` the documents under the project's subdirectory, at `repo` every
//! document of the checkout. It counts the matches of the whole checkout as well, so `more_in_repo`
//! at `project` is the count `repo` delivers (E4b2-R11). [`derived_page_scoped`] lists the member
//! checkouts of scope `umbrella` (which `all` aliases) the same way, merged into one order, under
//! the fan-out deadline (E4b2-R10). A `semantic` call at `project` or `repo` reads the checkout's
//! vector store beside this index ([`super::find_semantic_derived`], E5a-R6), filtered by the same
//! [`match_checkout`]. `find`'s `augmented` selection and each item's `entry_collection` come from
//! the same index read: its committed sidecars ([`query::augmentation_shapes`]), by `rel_path`. An
//! umbrella with a member that has not opted in answers from the other members and names it
//! (`mark_skipped_members`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::doc_ref::{old_ids, OldIds};
use super::find::PageItem;
use super::get_derived::read_fresh;
use super::scope::{Members, Scope};
use super::ToolContext;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::build::NAME_COMMITTED;
use crate::librarian::derived::fanout::{dir_name, fanout_budget, read_members};
use crate::librarian::derived::query::{self, AugmentationShape, DocumentRow};
use crate::librarian::derived::reader::{open_fresh, Fresh};
use crate::librarian::filter::{self, FilterNode};
use crate::librarian::preview::row::ArtifactRow;

/// What a document of the derived index adds to its [`PageItem`]'s row.
pub(super) struct DerivedFacts {
    /// The document's key; `None` for a file whose name gives none.
    pub key: Option<String>,
    /// The document's path relative to its own checkout's git root (E4c1-R4): at scope `umbrella`
    /// the checkout of the item's `repo`, not the session's.
    pub rel_path: String,
    /// The document is in the working-tree layer (E4a-R15).
    pub uncommitted: bool,
    /// Milliseconds of the newest `doc_history.committed_at` of the document, `None` without
    /// history: a value of the history CACHE (E4a-R15), which the item shows as `updated_at`.
    pub updated_at_ms: Option<i64>,
    /// The repo name of the document's checkout on a page of several checkouts (scope
    /// `umbrella`, E4b2-R11), which the item shows as `repo`; `None` on a page of one.
    pub repo: Option<String>,
    /// Another document of the same checkout holds the key, counted over every document of the
    /// checkout whatever the scope (E4c2-R3 (b)).
    pub shared: bool,
    /// The document's checkout is not the session's: its root differs from the session's git root
    /// (E4c2-R3 (c)). Decided by the roots, not by `repo`, which an item of the session's own
    /// checkout also carries at scope `umbrella`.
    pub foreign: bool,
    /// The document's committed sidecar gives a prompt: `Some` with the entry collection it names
    /// (`None` inside when it names none). `None` for a document that is not augmented.
    pub entry_collection: Option<Option<String>>,
}

/// One page of the derived documents that match, with what the rest of `find` needs of the whole
/// match set.
pub(super) struct DerivedPage {
    /// The page, in E4a-R9's order.
    pub items: Vec<PageItem>,
    /// What `find`'s hints read of the whole match set.
    pub counts: DerivedCounts,
    /// The matches by kind (the cold-call `index` summary).
    pub by_kind: BTreeMap<String, usize>,
    /// How many matches are augmented (the summary's `augmented` count).
    pub augmented: usize,
    /// How many documents of the checkouts read are augmented, whatever the scope and the filter:
    /// what an `augmented=true` page that matched nothing names.
    pub augmented_total: usize,
    /// The committed sidecar shapes of each checkout read, keyed by checkout `git_root` and then
    /// document `rel_path`, read in the same index snapshot as `items`.
    pub shapes: HashMap<PathBuf, HashMap<String, AugmentationShape>>,
}

/// The counts of the derived path that `find`'s hints of this scope are measured from.
#[derive(Clone, Copy)]
pub(super) struct DerivedCounts {
    /// How many documents match in all (`more_in_scope`).
    pub total: usize,
    /// How many documents the archived-hide keeps off the page (`hidden_archived`); `None` when
    /// the call hides nothing ([`ArchivedCount::NotHidden`]).
    pub hidden_archived: Option<usize>,
    /// How many documents of the whole checkout match, whatever the scope's prefix: what the same
    /// call at scope `repo` lists in all (`more_in_repo` at scope `project`, E4b2-R11). Equal to
    /// `total` at scope `repo` and at scope `umbrella`, which no narrower scope widens.
    pub in_repo: usize,
}

/// Whether the page hides archived documents, and so whether [`derived_page`] counts them.
pub(super) enum ArchivedCount<'a> {
    /// Nothing is hidden: `include_archived`, or the caller's filter constrains `status`.
    NotHidden,
    /// `find`'s archived-hide is part of the filter; this is the caller's filter without it
    /// (`None`: no filter, every document in scope). The documents it matches and the page's
    /// filter does not are the hidden ones.
    Hidden(Option<&'a FilterNode>),
}
impl<'a> ArchivedCount<'a> {
    /// `Some(the caller's filter without the hide)` when the page hides archived documents.
    fn unhidden(&self) -> Option<Option<&'a FilterNode>> {
        match self {
            ArchivedCount::NotHidden => None,
            ArchivedCount::Hidden(unhidden) => Some(*unhidden),
        }
    }
}

impl DerivedPage {
    /// The cold-call `index` summary: the documents in scope that match (`total`, `by_kind`) and
    /// how many of them are augmented.
    pub(super) fn index_summary(&self) -> Value {
        json!({
            "total": self.counts.total,
            "by_kind": self.by_kind,
            "augmented": self.augmented,
        })
    }
}

/// `find`'s `augmented` selection over one checkout: the documents to which its committed sidecars
/// give a prompt, by `rel_path` ([`query::augmentation_shapes`]), and whether the call keeps those
/// (`Some(true)`), the others (`Some(false)`) or every document (`None`).
#[derive(Clone, Copy)]
pub(super) struct Augmented<'a> {
    pub want: Option<bool>,
    pub shapes: &'a HashMap<String, AugmentationShape>,
}

impl Augmented<'_> {
    /// Does the selection keep the document at `rel_path`?
    fn keeps(&self, rel_path: &str) -> bool {
        self.want
            .is_none_or(|want| self.shapes.contains_key(rel_path) == want)
    }
}

/// The documents of `project`'s checkout in `scope` that `filter` and `augmented` keep, the page
/// `offset..offset + limit` of them, and their counts.
///
/// `filter` is `find`'s `base`: the caller's AST with the `kind`/`status` shortcuts, the
/// `rel_path` lift and the archived-hide merged in, before `apply_scope`. It is refused as `compile`
/// refuses it, with `key` accepted too ([`filter::check_allowed`]), whatever the documents in
/// scope, and each document is matched as [`document_json`] shapes it. `augmented` is `find`'s
/// `augmented` parameter, matched against the checkout's committed sidecars ([`Augmented`]).
///
/// `scope` is [`Scope::Project`] or [`Scope::Repo`] (E4b2-R9). At `project`, a project that is a
/// subdirectory of its git root keeps the documents under it only; `rel_path` stays relative to
/// the git root there, so `docs/a.md` of project `sub` is matched as `sub/docs/a.md` (E4a-R19).
/// At `repo` every document of the checkout is in scope: no prefix, no other index. Either way the
/// matches of the whole checkout are counted too ([`DerivedCounts::in_repo`], E4b2-R11). In a
/// linked worktree the index is the worktree's own, so no main twin is counted.
///
/// With [`ArchivedCount::Hidden`], the documents in scope the caller's filter matches without the
/// archived-hide are counted over the same documents, and the difference is
/// [`DerivedCounts::hidden_archived`].
///
/// The order is E4a-R9's, a total one: uncommitted documents first, then `updated_at` descending
/// (a document with no history after every dated one), then `rel_path` ascending.
///
/// The index is opened, refreshed and read on a blocking thread with no catalog lock held
/// ([`read_fresh`]), its documents and its sidecar shapes in one read; the old ids come from
/// [`old_ids`] after it.
pub(super) async fn derived_page(
    project: &CurrentProject,
    scope: Scope,
    filter: Option<&FilterNode>,
    augmented: Option<bool>,
    archived: ArchivedCount<'_>,
    limit: usize,
    offset: usize,
) -> Result<DerivedPage> {
    let unhidden = archived.unhidden();
    for f in [filter, unhidden.flatten()].into_iter().flatten() {
        filter::check_allowed(f, &["key"])?;
    }
    let under = match scope {
        Scope::Project => subdirectory_prefix(project)?,
        Scope::Repo => None,
        Scope::Umbrella | Scope::All => {
            anyhow::bail!("internal: the derived page reads one checkout, at scope project or repo")
        }
    };
    let (documents, shapes) = read_fresh(project, |fresh| {
        Ok((
            query::documents(&fresh.conn)?,
            query::augmentation_shapes(&fresh.conn)?,
        ))
    })
    .await?;
    let ids = old_ids(project);
    let holders = key_holders(&documents);
    let CheckoutMatches {
        mut matched,
        unhidden: unhidden_matches,
        in_repo,
    } = match_checkout(
        documents,
        &project.git_root,
        &ids,
        |rel_path| {
            under
                .as_deref()
                .is_none_or(|prefix| rel_path.starts_with(prefix))
        },
        filter,
        unhidden,
        Augmented {
            want: augmented,
            shapes: &shapes,
        },
    )?;
    matched.sort_by(|(a, _), (b, _)| by_recency(a, b).then_with(|| a.rel_path.cmp(&b.rel_path)));

    let total = matched.len();
    let counts = DerivedCounts {
        total,
        hidden_archived: unhidden.map(|_| unhidden_matches.saturating_sub(total)),
        in_repo,
    };
    let mut by_kind = BTreeMap::new();
    for (document, _) in &matched {
        *by_kind.entry(document.kind.clone()).or_insert(0) += 1;
    }
    let augmented_matches = matched
        .iter()
        .filter(|(document, _)| shapes.contains_key(&document.rel_path))
        .count();
    let augmented_total = shapes.len();
    let items = matched
        .into_iter()
        .skip(offset)
        .take(limit)
        // The session's own checkout: never foreign (E4c2-R3 (c)).
        .map(|(document, id)| {
            let shape = shapes.get(&document.rel_path);
            page_item(
                &project.git_root,
                document,
                id,
                None,
                &holders,
                false,
                shape,
            )
        })
        .collect();
    Ok(DerivedPage {
        items,
        counts,
        by_kind,
        augmented: augmented_matches,
        augmented_total,
        shapes: HashMap::from([(project.git_root.clone(), shapes)]),
    })
}
/// What the fan-out of a scoped page left out (E4b2-R10): the members still opening at the
/// deadline, each failed member with its message, all named by their repo names, and how many
/// member checkouts the scope has.
pub(super) struct FanoutNotes {
    pub pending: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub members: usize,
}
impl FanoutNotes {
    /// The hints of a partial `find` page (E4b2-R10): [`FanoutNotes::partial_hints_covering`] the
    /// counts `find` gives.
    pub(super) fn partial_hints(&self) -> Option<Map<String, Value>> {
        self.partial_hints_covering(
            "`count`, the items, `more_in_scope`, `hidden_archived` and `index`",
        )
    }

    /// The hints of a partial answer (E4b2-R10): `checkouts_pending`, `checkouts_failed` (each
    /// `{repo, message}`) and `partial_hint`, which says how much of the scope `covered` (the
    /// caller's fields, as text) covers; `None` when every member answered, so a complete answer
    /// carries none of them.
    pub(super) fn partial_hints_covering(&self, covered: &str) -> Option<Map<String, Value>> {
        if self.pending.is_empty() && self.failed.is_empty() {
            return None;
        }
        let answered = self
            .members
            .saturating_sub(self.pending.len() + self.failed.len());
        let mut text = format!(
            "{answered} of {} member checkouts answered: {covered} cover those only.",
            self.members
        );
        let mut hints = Map::new();
        if !self.pending.is_empty() {
            hints.insert("checkouts_pending".into(), json!(self.pending));
            text.push_str(
                " The checkouts in `checkouts_pending` are still opening their derived index, \
                 and the open goes on: repeat this call to include them.",
            );
        }
        if !self.failed.is_empty() {
            let failed: Vec<Value> = self
                .failed
                .iter()
                .map(|(repo, message)| json!({"repo": repo, "message": message}))
                .collect();
            hints.insert("checkouts_failed".into(), json!(failed));
            text.push_str(
                " The checkouts in `checkouts_failed` could not be read; each `message` says why.",
            );
        }
        hints.insert("partial_hint".into(), json!(text));
        Some(hints)
    }
}

/// Name in `response` the members of an umbrella scope that were left out of the page because they
/// have not opted in to the derived read (E7e-1 R5): `hints.not_opted_in` names them (`names`, by
/// repo name; a member with no git by its directory name) and `hints.not_opted_in_hint` is one line
/// with the remedy ([`super::not_opted_in_line`]). Sets no `scope_store` and no `partial`: the page
/// is the derived store's. `find` and `workspace_state_at` say it alike.
pub(super) fn mark_skipped_members(response: &mut Value, names: &[String], no_git: &[String]) {
    response["hints"]["not_opted_in"] = json!(names);
    if let Some(line) = super::not_opted_in_line(names, no_git) {
        response["hints"]["not_opted_in_hint"] = json!(line);
    }
}

/// Mark `response` as partial (E4b2-R10): top-level `partial: true` and the `partial` hints
/// ([`FanoutNotes::partial_hints_covering`]) merged into `hints`.
pub(super) fn mark_partial(response: &mut Value, partial: Map<String, Value>) {
    response["partial"] = json!(true);
    for (key, value) in partial {
        response["hints"][key] = value;
    }
}

/// The documents of the member checkouts of `members` (scope `umbrella`, which `all` aliases) that
/// `filter` and `augmented` keep, merged into one order, the page `offset..offset + limit` of them,
/// their counts, and what the fan-out left out (E4b2-R9 to R11).
///
/// Every checkout of `members` has opted in (the caller passes the opted-in members only and
/// names the others, `mark_skipped_members`). Their indexes are opened concurrently against
/// one deadline, half of the project's `tool_timeout_secs` ([`fanout_budget`], [`read_members`]); a
/// member not finished by then is named in [`FanoutNotes::pending`], one whose open fails in
/// [`FanoutNotes::failed`], and neither has a document on the page or in a count: `total`,
/// `hidden_archived`, `by_kind`, `augmented` and `augmented_total` cover the answering members only.
///
/// Each answering member keeps the documents under its prefixes ([`Member::prefixes`]), is matched
/// as [`derived_page`] matches one checkout, against its own sidecars, and names its items' `repo` by the name its index was
/// built with (the `checkout` row: the committed `.codescout/repo.toml`, else the directory name,
/// the rule [`checkout_name`] follows). Its old ids are the session's own rule ([`old_ids`]) for
/// the session's own checkout (in a linked worktree, the worktree, whose ids are the main
/// checkout's), and [`OldIds::for_root`] for every other member.
///
/// The order is E4a-R9's across the members: uncommitted documents first, then `updated_at`
/// descending (a document with no history after every dated one), then the member's repo name,
/// then `rel_path`, then the checkout's root (two members of one name). `offset` and `limit` apply
/// to that merged order, so every matching document of every answering member is read and sorted
/// before the page is cut. `in_repo` equals `total`: no `more_in_repo` at a wider scope.
///
/// [`Member::prefixes`]: super::scope::Member::prefixes
/// [`checkout_name`]: crate::librarian::derived::fanout::checkout_name
pub(super) async fn derived_page_scoped(
    ctx: &ToolContext,
    members: &Members,
    filter: Option<&FilterNode>,
    augmented: Option<bool>,
    archived: ArchivedCount<'_>,
    limit: usize,
    offset: usize,
) -> Result<(DerivedPage, FanoutNotes)> {
    let unhidden = archived.unhidden();
    for f in [filter, unhidden.flatten()].into_iter().flatten() {
        filter::check_allowed(f, &["key"])?;
    }
    let roots: Vec<PathBuf> = members
        .checkouts
        .iter()
        .map(|member| member.git_root.clone())
        .collect();
    let deadline = tokio::time::Instant::now() + fanout_budget(ctx.tool_timeout_secs);
    let fanout = read_members(&roots, deadline, member_opener(), |fresh| {
        let documents = query::documents(&fresh.conn)?;
        let shapes = query::augmentation_shapes(&fresh.conn)?;
        let (name, source) = query::checkout_name(&fresh.conn)?;
        let repo = if source == NAME_COMMITTED {
            name
        } else {
            dir_name(&fresh.root)
        };
        Ok((documents, repo, shapes))
    })
    .await;

    let current = ctx.current_project.as_deref();
    // Each answering member, and each match with its member's index.
    let mut answering: Vec<Answering> = Vec::new();
    let mut matched: Vec<(DocumentRow, String, usize)> = Vec::new();
    let mut unhidden_matches = 0usize;
    for answered in fanout.answered {
        let Some(member) = members
            .checkouts
            .iter()
            .find(|member| member.git_root == answered.root)
        else {
            anyhow::bail!("internal: a member checkout answered that the scope does not hold");
        };
        // The session's own checkout is the member whose root is the session's git root (in a
        // linked worktree the worktree, which the scope gives for its main checkout's member).
        let own = current.filter(|cp| cp.git_root == member.git_root);
        let ids = match own {
            Some(cp) => old_ids(cp),
            None => OldIds::for_root(&member.git_root),
        };
        let (documents, repo, shapes) = answered.value;
        let holders = key_holders(&documents);
        let found = match_checkout(
            documents,
            &member.git_root,
            &ids,
            |rel_path| {
                member
                    .prefixes
                    .iter()
                    .any(|prefix| rel_path.starts_with(prefix.as_str()))
            },
            filter,
            unhidden,
            Augmented {
                want: augmented,
                shapes: &shapes,
            },
        )?;
        let at = answering.len();
        answering.push(Answering {
            root: member.git_root.clone(),
            repo,
            holders,
            foreign: own.is_none(),
            shapes,
        });
        unhidden_matches += found.unhidden;
        matched.extend(
            found
                .matched
                .into_iter()
                .map(|(document, id)| (document, id, at)),
        );
    }
    matched.sort_by(|(a, _, at_a), (b, _, at_b)| {
        let (one, other) = (&answering[*at_a], &answering[*at_b]);
        by_recency(a, b)
            .then_with(|| one.repo.cmp(&other.repo))
            .then_with(|| a.rel_path.cmp(&b.rel_path))
            .then_with(|| one.root.cmp(&other.root))
    });

    let total = matched.len();
    let counts = DerivedCounts {
        total,
        hidden_archived: unhidden.map(|_| unhidden_matches.saturating_sub(total)),
        in_repo: total,
    };
    let mut by_kind = BTreeMap::new();
    for (document, _, _) in &matched {
        *by_kind.entry(document.kind.clone()).or_insert(0) += 1;
    }
    let augmented_matches = matched
        .iter()
        .filter(|(document, _, at)| answering[*at].shapes.contains_key(&document.rel_path))
        .count();
    let augmented_total = answering.iter().map(|member| member.shapes.len()).sum();
    let items = matched
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(document, id, at)| {
            let member = &answering[at];
            let shape = member.shapes.get(&document.rel_path);
            page_item(
                &member.root,
                document,
                id,
                Some(member.repo.clone()),
                &member.holders,
                member.foreign,
                shape,
            )
        })
        .collect();
    let shapes: HashMap<PathBuf, HashMap<String, AugmentationShape>> = answering
        .into_iter()
        .map(|member| (member.root, member.shapes))
        .collect();
    let notes = FanoutNotes {
        pending: fanout.pending,
        failed: fanout.failed,
        members: members.checkouts.len(),
    };
    Ok((
        DerivedPage {
            items,
            counts,
            by_kind,
            augmented: augmented_matches,
            augmented_total,
            shapes,
        },
        notes,
    ))
}

/// One answering member of a scoped page.
struct Answering {
    /// The member's checkout root.
    root: PathBuf,
    /// The repo name its index was built with.
    repo: String,
    /// How many of its documents hold each key ([`key_holders`]).
    holders: HashMap<String, usize>,
    /// Its root is not the session's git root (E4c2-R3 (c)).
    foreign: bool,
    /// Its committed sidecars' shapes, by `rel_path` ([`query::augmentation_shapes`]).
    shapes: HashMap<String, AugmentationShape>,
}

/// The opener of a scoped page's fan-out: [`open_fresh`], or in a test the opener the test scoped
/// with [`MEMBER_OPENER`].
pub(super) fn member_opener() -> fn(&Path) -> Result<Fresh> {
    #[cfg(test)]
    if let Ok(opener) = MEMBER_OPENER.try_with(|opener| *opener) {
        return opener;
    }
    open_fresh
}

/// What one checkout's documents give a page.
pub(super) struct CheckoutMatches {
    /// The documents in scope that the page's filter matches, with their old ids, unordered.
    pub matched: Vec<(DocumentRow, String)>,
    /// How many documents in scope the caller's filter without the archived-hide matches (0 when
    /// nothing is hidden).
    pub unhidden: usize,
    /// How many documents of the whole checkout the page's filter matches.
    pub in_repo: usize,
}

/// Match `documents` of the checkout at `root` against `filter` (and `unhidden`, the caller's
/// filter without the archived-hide, when the page hides archived documents) and `augmented`, each
/// shaped by [`document_json`] with its old id from `ids`; `in_scope` keeps the documents of the
/// scope. The one filter evaluation of the derived `find` pages, structured and semantic alike.
pub(super) fn match_checkout(
    documents: Vec<DocumentRow>,
    root: &Path,
    ids: &OldIds,
    in_scope: impl Fn(&str) -> bool,
    filter: Option<&FilterNode>,
    unhidden: Option<Option<&FilterNode>>,
    augmented: Augmented<'_>,
) -> Result<CheckoutMatches> {
    let mut found = CheckoutMatches {
        matched: Vec::new(),
        unhidden: 0,
        in_repo: 0,
    };
    for document in documents {
        if !augmented.keeps(&document.rel_path) {
            continue;
        }
        let in_scope = in_scope(&document.rel_path);
        let id = ids.id_for(&document.rel_path);
        let abs_path = root.join(&document.rel_path);
        let entry = document_json(&document, &id, &abs_path);
        let matches =
            |f: Option<&FilterNode>| f.map_or(Ok(true), |f| filter::eval_catalog(f, &entry));
        if let Some(unhidden) = unhidden.filter(|_| in_scope) {
            if matches(unhidden)? {
                found.unhidden += 1;
            }
        }
        if matches(filter)? {
            found.in_repo += 1;
            if in_scope {
                found.matched.push((document, id));
            }
        }
    }
    Ok(found)
}

/// E4a-R9's order before its tie-breaks: uncommitted documents first, then `updated_at`
/// descending, a document with no history after every dated one.
fn by_recency(a: &DocumentRow, b: &DocumentRow) -> Ordering {
    b.uncommitted
        .cmp(&a.uncommitted)
        .then_with(|| match (a.updated_at_ms, b.updated_at_ms) {
            (Some(x), Some(y)) => y.cmp(&x),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        })
}

#[cfg(test)]
tokio::task_local! {
    /// The opener a test's fan-out uses instead of `open_fresh`, for the call it scopes.
    pub(crate) static MEMBER_OPENER: fn(&Path) -> anyhow::Result<Fresh>;
}

/// `"<dir>/"` for a project that is the subdirectory `<dir>` of its git root, `None` for a project
/// that is its git root.
pub(super) fn subdirectory_prefix(project: &CurrentProject) -> Result<Option<String>> {
    let Some(prefix) = super::scope::rel_prefix(&project.git_root, &project.abs_path) else {
        anyhow::bail!("internal: the current project is not inside its git root");
    };
    Ok((!prefix.is_empty()).then_some(prefix))
}

/// The JSON a document is matched as (E4a-R19): the fields of `compile`'s field list and `key`.
/// `tags` and `owners` are always arrays; a scalar the document has not got and a time it has
/// not got are absent keys, never `null`. `rel_path` is the repository-relative path, `abs_path`
/// the git root joined with it (forward slashes), `id` the old id.
fn document_json(document: &DocumentRow, id: &str, abs_path: &Path) -> Map<String, Value> {
    let mut entry = Map::new();
    entry.insert("id".into(), json!(id));
    entry.insert("kind".into(), json!(document.kind));
    entry.insert("status".into(), json!(document.status));
    entry.insert("confidence".into(), json!(document.confidence));
    entry.insert("tags".into(), json!(document.tags));
    entry.insert("owners".into(), json!(document.owners));
    entry.insert("rel_path".into(), json!(document.rel_path));
    entry.insert(
        "abs_path".into(),
        json!(crate::util::fs::RepoPath::from(abs_path).into_string()),
    );
    for (field, value) in [
        ("key", &document.key),
        ("title", &document.title),
        ("topic", &document.topic),
        ("time_scope", &document.time_scope),
    ] {
        if let Some(value) = value {
            entry.insert(field.into(), json!(value));
        }
    }
    for (field, value) in [
        ("created_at", document.created_at_ms),
        ("updated_at", document.updated_at_ms),
    ] {
        if let Some(value) = value {
            entry.insert(field.into(), json!(value));
        }
    }
    entry
}

/// The [`PageItem`] of a matched document of the checkout at `root`: its row carries the old id,
/// the absolute path and the index's metadata (the row's two times are 0: rendering reads
/// [`DerivedFacts`] instead); `repo` names its checkout on a page of several (E4b2-R11). `holders`
/// counts the keys of every document of that checkout ([`key_holders`]); `foreign` says that the
/// checkout is not the session's; `shape` is the document's sidecar shape, when it has one.
pub(super) fn page_item(
    root: &Path,
    document: DocumentRow,
    id: String,
    repo: Option<String>,
    holders: &HashMap<String, usize>,
    foreign: bool,
    shape: Option<&AugmentationShape>,
) -> PageItem {
    let shared = document
        .key
        .as_deref()
        .is_some_and(|key| holders.get(key).copied().unwrap_or(0) > 1);
    let derived = DerivedFacts {
        key: document.key,
        rel_path: document.rel_path.clone(),
        uncommitted: document.uncommitted,
        updated_at_ms: document.updated_at_ms,
        repo,
        shared,
        foreign,
        entry_collection: shape.map(|s| s.entry_collection.clone()),
    };
    PageItem {
        row: ArtifactRow {
            id,
            abs_path: root.join(&document.rel_path),
            kind: document.kind,
            status: document.status,
            title: document.title,
            owners: document.owners,
            tags: document.tags,
            topic: document.topic,
            time_scope: document.time_scope,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: document.confidence,
        },
        distance: None,
        chunk: None,
        derived,
    }
}

/// How many documents of `documents` (every document of one checkout) hold each key: the
/// documents are in memory already, so the count costs no query (E4c2-R4).
pub(super) fn key_holders(documents: &[DocumentRow]) -> HashMap<String, usize> {
    let mut holders = HashMap::new();
    for key in documents.iter().filter_map(|d| d.key.as_deref()) {
        *holders.entry(key.to_owned()).or_insert(0) += 1;
    }
    holders
}

#[cfg(test)]
#[path = "find_derived_tests.rs"]
pub(crate) mod find_derived_tests;
