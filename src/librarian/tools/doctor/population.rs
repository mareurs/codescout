//! Where doctor's derived checks take their documents from (E4d Tasks 2-3): the key checks'
//! `problem` rows and the documents scans 25-44 read, gathered before the catalog lock
//! (E4d-R17) and never refusing the report (E4d-R14).
//!
//! The derived path covers several checkouts (E4d-R4, Task 3c): the session's own, the main
//! checkout of a linked-worktree session, every checkout of the repository at `scope=repo`, and
//! every member of the project's umbrella. Each is served from its own store (E4d-R16): its
//! derived index when it has opted in and its index read by the fan-out deadline, else the old
//! catalog, and the report says which in `summary.served`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Serialize;

use crate::librarian::current_project::{lookup_git_root, CurrentProject};
use crate::librarian::derived::fanout::{
    checkout_name, dir_name, failure_text, fanout_budget, read_members,
};
use crate::librarian::derived::query::{self, CrossRepoCite, DocumentRow, ProblemRecord};
use crate::librarian::derived::reader::Fresh;
use crate::librarian::tools::derived_read::DocNames;
use crate::librarian::tools::doc_ref::OldIds;
use crate::librarian::tools::row_upkeep::{old_rows_maintained, ROWS_NOT_MAINTAINED};
use crate::librarian::tools::scope::Scope;
use crate::librarian::tools::{comparable_path, ToolContext};

use super::{Check, Violation};

/// Why the key checks of a member that was still opening at the fan-out deadline did not run.
const PENDING: &str = "the derived index of this checkout was not ready by the fan-out deadline; \
                       retry the call";

/// What doctor reads from one member's derived index, in one open: its documents, its `problem`
/// rows and its citations of other repositories.
struct MemberIndex {
    documents: Vec<DocumentRow>,
    problems: Vec<ProblemRecord>,
    cross_repo: Vec<CrossRepoCite>,
}

/// The fan-out's read of one member (a `fn`, so every member's thread shares it).
fn read_member_index(fresh: Fresh) -> Result<MemberIndex> {
    Ok(MemberIndex {
        documents: query::documents(&fresh.conn)?,
        problems: query::problems(&fresh.conn)?,
        cross_repo: query::cross_repo_cites(&fresh.conn)?,
    })
}

/// One document of a member checkout as its derived index holds it (E4d Task 3b): what scans
/// 25-44 select on (`kind`, `status`), where its file is (`rel_path`, below the member's root,
/// read through the read door like any other row's file), and how a row about it is named
/// (E4d-R3): `names` and the old id, through [`Violation::derived`], plus `checkout`, the member's
/// name, on a document that is not the session's own checkout's.
#[derive(Debug, Clone)]
pub(super) struct DerivedDoc {
    pub(super) rel_path: String,
    pub(super) key: Option<String>,
    pub(super) kind: String,
    pub(super) status: String,
    pub(super) old_id: String,
    pub(super) names: DocNames,
    /// The index of its member in [`DocSource::Derived`]'s `members`.
    pub(super) member: usize,
    /// The member's name when the member is not the session's own checkout.
    pub(super) checkout: Option<String>,
}

/// Whether `git_root`, the repository a catalog row's directory lies in, is another checkout nested
/// strictly below the member checkout's `root` (a linked worktree under `.worktrees/`), rather
/// than `root` itself. Both sides go through `comparable` (production: `comparable_path`, the rule
/// `containing_root` applies, through [`nested_in`]), so one location in two spellings is the same
/// checkout: the catalog's Windows `//?/C:/…` against the session's `\\?\C:\…`, or a trailing
/// separator. Strictly below means a separator follows `root`, so a sibling sharing its prefix
/// (`/r/co2` beside `/r/co`) is not nested. Pure, so the rule is tested on every host with either
/// spelling.
pub(super) fn nested_checkout(
    root: &Path,
    git_root: &Path,
    comparable: impl Fn(&Path) -> Vec<u8>,
) -> bool {
    let (root, git_root) = (comparable(root), comparable(git_root));
    git_root.len() > root.len() && git_root.starts_with(&root) && git_root[root.len()] == b'/'
}

/// [`nested_checkout`] with the rule production uses, `comparable_path`.
pub(super) fn nested_in(root: &Path, git_root: &Path) -> bool {
    nested_checkout(root, git_root, comparable_path)
}

/// Whether `path` is `root` or lies below it, by `comparable_path` (the rule `containing_root`
/// applies): a sibling sharing the root's prefix does not.
pub(super) fn holds(root: &Path, path: &Path) -> bool {
    let (root, path) = (comparable_path(root), comparable_path(path));
    path == root || (path.starts_with(&root) && path.get(root.len()) == Some(&b'/'))
}

/// How doctor served one member checkout (E4d-R16): from its derived index (`derived`); by nothing
/// (`not_opted_in`: it has not opted in or has no git repository, no old-catalog row of it reaches
/// any check, and `summary.not_opted_in_remedy` says what to commit); or from the old catalog
/// because its derived index was still opening at the fan-out deadline (`pending`) or could not be
/// read (`failed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Source {
    Derived,
    NotOptedIn,
    Pending,
    Failed,
}

/// One entry of `summary.served`: a member checkout, by its name, and how it was served.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Served {
    pub(super) member: String,
    pub(super) source: Source,
}

/// One checkout doctor's derived path covers (E4d-R4, R16).
#[derive(Debug)]
pub(super) struct Member {
    pub(super) root: PathBuf,
    /// How the report names it: its committed name, else its directory's ([`checkout_name`]);
    /// the main checkout of a linked-worktree session, which shares the session's name, is
    /// `<name> (main checkout)`.
    pub(super) name: String,
    /// The repository name a citation of its documents carries (`[[repo/key]]`).
    pub(super) repo: String,
    /// The session's own checkout.
    pub(super) session: bool,
    /// A checkout of the session's repository (the session's own, its main checkout, a linked
    /// worktree at `scope=repo`): its documents are copies of the session repository's, which
    /// the exposure count treats as one repository.
    pub(super) session_repository: bool,
    /// Admitted by the report whole, whatever the scope's roots say: a checkout of the repository
    /// at `scope=repo` (a linked worktree need not lie under the main checkout).
    pub(super) whole: bool,
    pub(super) source: Source,
    /// Its documents, when served from its derived index.
    pub(super) docs: Vec<DerivedDoc>,
    /// Its citations of other repositories, when served from its derived index.
    pub(super) cross_repo: Vec<CrossRepoCite>,
}

/// Where scans 25-44 take their documents from (E4d Task 3b, 3c).
///
/// `Old` is the old catalog: each scan runs its own query, as it did before this type existed, so
/// a report that is not opted in (or whose derived indexes could not be read) is what it was (C1).
/// `Derived` holds the member checkouts: a scan takes the derived documents of each member served
/// from its index in place of the old catalog's rows of that checkout, and keeps the old catalog's
/// rows of every other checkout (a member served from the old catalog, a checkout nested in a
/// member, another repository).
#[derive(Debug, Default)]
pub(super) enum DocSource {
    #[default]
    Old,
    Derived {
        members: Vec<Member>,
        /// Directory -> the git root above it (`lookup_git_root`), asked once per directory for
        /// the whole report, though each of the fifteen scans asks.
        git_roots: RefCell<HashMap<PathBuf, Option<PathBuf>>>,
    },
}

impl DocSource {
    /// `Derived` over `members`, or `Old` when none of them is served from its derived index (the
    /// old catalog then serves every one, as `Old` does).
    pub(super) fn of_members(members: Vec<Member>) -> DocSource {
        if members.iter().any(|m| m.source == Source::Derived) {
            DocSource::Derived {
                members,
                git_roots: RefCell::default(),
            }
        } else {
            DocSource::Old
        }
    }

    /// The member at `index`, on `Derived`.
    pub(super) fn member(&self, index: usize) -> Option<&Member> {
        match self {
            DocSource::Old => None,
            DocSource::Derived { members, .. } => members.get(index),
        }
    }

    /// The member a catalog row at `path` belongs to: the deepest member root that holds it,
    /// unless the row's directory lies in another checkout nested strictly below that root (whose
    /// rows are that checkout's own).
    fn member_of(
        members: &[Member],
        git_roots: &RefCell<HashMap<PathBuf, Option<PathBuf>>>,
        path: &Path,
    ) -> Option<usize> {
        let (index, member) = members
            .iter()
            .enumerate()
            .filter(|(_, m)| holds(&m.root, path))
            .max_by_key(|(_, m)| comparable_path(&m.root).len())?;
        let dir = path.parent().unwrap_or(path);
        let git_root = git_roots
            .borrow_mut()
            .entry(dir.to_path_buf())
            .or_insert_with(|| lookup_git_root(dir))
            .clone();
        match git_root {
            Some(git_root) if nested_in(&member.root, &git_root) => None,
            _ => Some(index),
        }
    }

    /// The documents a scan reads, in `abs_path` order. `sql` is the scan's own query over the old
    /// catalog, selecting `abs_path` alone, `(id, abs_path)`, or `(id, abs_path, status)`; `keep`
    /// is the same selection over a derived document (its `WHERE`, as a predicate).
    ///
    /// On `Old` this is the query's rows and nothing else. On `Derived` the query's rows of each
    /// member served from its index are replaced by that member's derived documents `keep`
    /// accepts, and the rest stay, each tagged with the member it belongs to (if any).
    pub(super) fn documents(
        &self,
        conn: &rusqlite::Connection,
        sql: &str,
        keep: impl Fn(&DerivedDoc) -> bool,
    ) -> Result<Vec<ScanDoc>> {
        let mut stmt = conn.prepare(sql)?;
        let columns = stmt.column_count();
        let mut out: Vec<ScanDoc> = stmt
            .query_map([], |r| {
                let (id, abs_path) = if columns == 1 {
                    (String::new(), r.get(0)?)
                } else {
                    (r.get(0)?, r.get(1)?)
                };
                let status = if columns > 2 {
                    r.get(2)?
                } else {
                    String::new()
                };
                Ok(ScanDoc {
                    id,
                    abs_path,
                    status,
                    names: None,
                    member: None,
                    checkout: None,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        if let DocSource::Derived { members, git_roots } = self {
            out.retain_mut(
                |d| match Self::member_of(members, git_roots, Path::new(&d.abs_path)) {
                    Some(index) if members[index].source == Source::Derived => false,
                    member => {
                        d.member = member;
                        true
                    }
                },
            );
            for member in members.iter().filter(|m| m.source == Source::Derived) {
                out.extend(member.docs.iter().filter(|d| keep(d)).map(|d| ScanDoc {
                    id: d.old_id.clone(),
                    abs_path: member.root.join(&d.rel_path).to_string_lossy().into_owned(),
                    status: d.status.clone(),
                    names: Some(d.names.clone()),
                    member: Some(d.member),
                    checkout: d.checkout.clone(),
                }));
            }
            out.sort_by(|a, b| a.abs_path.cmp(&b.abs_path));
        }
        Ok(out)
    }

    /// The status and key of the derived document whose old id is `id` (a hex id is an old id),
    /// looked up first in the checkout of `member` (else the session's own checkout), then in every
    /// other member served from its index; `None` on `Old` or when no document has that old id.
    /// The citer's checkout comes first because in a worktree session the worktree's copy and the
    /// main checkout's copy of a document have one old id (both hash the main checkout's path while
    /// the worktree has no catalog row): a record is judged against its own checkout's copy. An old
    /// id hashes an absolute path, so a home in another member is still found by it.
    pub(super) fn doc_of_old_id(
        &self,
        id: &str,
        member: Option<usize>,
    ) -> Option<(&str, Option<&str>)> {
        let DocSource::Derived { members, .. } = self else {
            return None;
        };
        let owner = match member {
            Some(index) => members.get(index),
            None => members.iter().find(|m| m.session),
        };
        owner
            .into_iter()
            .chain(members.iter())
            .flat_map(|m| &m.docs)
            .find(|d| d.old_id == id)
            .map(|d| (d.status.as_str(), d.key.as_deref()))
    }

    /// The status of the one document whose key is `key` in the checkout of `member` (keys belong
    /// to one repository), else in the session's own checkout, on `Derived`; `None` on `Old`, when
    /// no document holds the key, or when several do (it names none of them).
    pub(super) fn status_of_key(&self, key: &str, member: Option<usize>) -> Option<&str> {
        let DocSource::Derived { members, .. } = self else {
            return None;
        };
        let owner = match member {
            Some(index) => members.get(index)?,
            None => members.iter().find(|m| m.session)?,
        };
        let mut holders = owner.docs.iter().filter(|d| d.key.as_deref() == Some(key));
        match (holders.next(), holders.next()) {
            (Some(only), None) => Some(only.status.as_str()),
            _ => None,
        }
    }

    /// The relevance exemption's inputs from the derived `cross_repo` edges (E4d Task 3c): the old
    /// ids of the documents outside the scope that a document inside it cites, and the number of
    /// such citations. A citation counts when its document is inside (`inside`, or a member the
    /// report takes whole), it names a member by that member's repository name, exactly one
    /// document of that member holds the key, and that document is outside.
    ///
    /// The cited member is read from its own store (E4d-R16): a member served from its index
    /// through its derived documents, and any other member (not opted in, pending, failed)
    /// through its old catalog rows, each keyed by its path below the member's root
    /// ([`key_of`](crate::librarian::identity::key::key_of)), its catalog id the old id. A
    /// citation of a repository no member serves resolves to nothing and is skipped (fail
    /// closed). `None` on `Old`.
    pub(super) fn cross_root_cites(
        &self,
        conn: &rusqlite::Connection,
        inside: impl Fn(&Path) -> bool,
    ) -> Result<Option<(BTreeSet<String>, usize)>> {
        let DocSource::Derived { members, git_roots } = self else {
            return Ok(None);
        };
        let within = |member: &Member, path: &Path| member.whole || inside(path);
        // Member index -> (key, catalog id, abs_path) of its catalog rows, built on first need.
        let mut catalog_keys: HashMap<usize, Vec<(String, String, String)>> = HashMap::new();
        let mut catalog_rows: Option<Vec<(String, String)>> = None;
        let mut cited = BTreeSet::new();
        let mut edges = 0usize;
        for source in members.iter().filter(|m| m.source == Source::Derived) {
            for cite in &source.cross_repo {
                if !within(source, &source.root.join(&cite.src_rel_path)) {
                    continue;
                }
                let derived = members
                    .iter()
                    .find(|m| m.source == Source::Derived && m.repo == cite.repo);
                let (target, holder) = match derived {
                    Some(target) => {
                        let mut holders = target
                            .docs
                            .iter()
                            .filter(|d| d.key.as_deref() == Some(cite.key.as_str()))
                            .map(|d| (d.old_id.clone(), target.root.join(&d.rel_path)));
                        match (holders.next(), holders.next()) {
                            (Some(only), None) => (target, only),
                            _ => continue,
                        }
                    }
                    None => {
                        let Some((index, target)) = members
                            .iter()
                            .enumerate()
                            .find(|(_, m)| m.source != Source::Derived && m.repo == cite.repo)
                        else {
                            continue;
                        };
                        if !catalog_keys.contains_key(&index) {
                            if catalog_rows.is_none() {
                                let mut stmt = conn.prepare("SELECT id, abs_path FROM artifact")?;
                                let rows = stmt
                                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                                    .collect::<rusqlite::Result<Vec<(String, String)>>>()?;
                                catalog_rows = Some(rows);
                            }
                            let keyed = catalog_keys.entry(index).or_default();
                            let root = target.root.to_string_lossy();
                            for (id, abs_path) in catalog_rows.iter().flatten() {
                                if Self::member_of(members, git_roots, Path::new(abs_path))
                                    != Some(index)
                                {
                                    continue;
                                }
                                let Some(rel) = crate::librarian::tools::rel_path_below(
                                    &root,
                                    abs_path,
                                    cfg!(windows),
                                ) else {
                                    continue;
                                };
                                if let Ok(key) = crate::librarian::identity::key::key_of(&rel) {
                                    keyed.push((
                                        key.as_str().to_string(),
                                        id.clone(),
                                        abs_path.clone(),
                                    ));
                                }
                            }
                        }
                        let mut holders = catalog_keys[&index]
                            .iter()
                            .filter(|(key, _, _)| *key == cite.key)
                            .map(|(_, id, abs_path)| (id.clone(), PathBuf::from(abs_path)));
                        match (holders.next(), holders.next()) {
                            (Some(only), None) => (target, only),
                            _ => continue,
                        }
                    }
                };
                let (old_id, abs_path) = holder;
                if within(target, &abs_path) {
                    continue;
                }
                cited.insert(old_id);
                edges += 1;
            }
        }
        Ok(Some((cited, edges)))
    }
}

/// One document a file-grain scan (25-44) reads: its old id (empty where the scan's query selects
/// none), the file (`abs_path`, also the old path's `path`), its `status` (empty where the query
/// selects none), and, for a document of the derived index, the names a row about it carries
/// (E4d-R3). Every row a scan emits about a document is built here, so the two paths name it each
/// their own way and the scans do not branch.
#[derive(Debug, Clone)]
pub(super) struct ScanDoc {
    pub(super) id: String,
    pub(super) abs_path: String,
    pub(super) status: String,
    pub(super) names: Option<DocNames>,
    /// The member checkout it belongs to, on the derived path (`None` on the old path, and for a
    /// catalog row of no member).
    pub(super) member: Option<usize>,
    /// The member's name, on a derived document of a member that is not the session's own
    /// checkout: a row about it says which checkout its `path` is relative to.
    pub(super) checkout: Option<String>,
}

impl ScanDoc {
    /// A row about this document: the old path's `artifact_id` = the catalog id and `path` =
    /// `abs_path`; the derived path's [`Violation::derived`] (`path` = `rel_path`, `key`, the old
    /// id only where the key cannot address the document, and `checkout` off the session's own).
    pub(super) fn violation(&self, check: &str, detail: impl Into<String>) -> Violation {
        match &self.names {
            None => Violation::new(check, Some(self.id.clone()), self.abs_path.clone(), detail),
            Some(names) => Violation::derived(check, names, &self.id, detail)
                .in_checkout(self.checkout.clone()),
        }
    }

    /// The same for a scan whose old rows carry no `artifact_id` (its query selects no id).
    pub(super) fn violation_without_id(&self, check: &str, detail: impl Into<String>) -> Violation {
        match &self.names {
            None => Violation::new(check, None, self.abs_path.clone(), detail),
            Some(names) => Violation::derived(check, names, &self.id, detail)
                .in_checkout(self.checkout.clone()),
        }
    }

    /// How a detail names this document: `rel_path` on the derived path (G6: never an absolute
    /// path), `<rel_path> in <checkout>` for a document of another member, `abs_path` on the old
    /// path, as it did.
    pub(super) fn shown_path(&self) -> std::borrow::Cow<'_, str> {
        match (&self.names, &self.checkout) {
            (None, _) => self.abs_path.as_str().into(),
            (Some(names), None) => names.rel_path.as_str().into(),
            (Some(names), Some(checkout)) => format!("{} in {checkout}", names.rel_path).into(),
        }
    }
}

/// A check that tried the derived path and could not run (E4d-R14): its name, why, and the
/// checkout it did not cover, by [`checkout_name`] (never a path). Published in
/// `summary.not_run`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct NotRun {
    check: String,
    reason: String,
    scope: String,
}

/// What the derived half of a report gathered before the catalog lock (E4d-R14, R16, R17).
#[derive(Debug)]
pub(super) enum DerivedChecks {
    /// The context does not read derived (`DerivedSource::Absent`, a test's): the old path, whose
    /// `by_check` key set and rows are what they were before the derived checks existed (C1).
    OldPath,
    /// The derived path was tried: the rows of the derived checks that ran, the checks that ran on
    /// at least one checkout, the checks that did not run on a checkout of the scope, each with
    /// its reason, where scans 25-44 take their documents from, how each member was served, and
    /// the roots of the members whose old-catalog rows are not kept (E6b-R20, T13-I1),
    /// whose rows the row-upkeep checks skip.
    Tried {
        rows: Vec<Violation>,
        ran: Vec<Check>,
        not_run: Vec<NotRun>,
        docs: Box<DocSource>,
        served: Vec<Served>,
        stopped: Vec<PathBuf>,
        /// The roots of the members that have not opted in: nothing serves them, so no old-catalog
        /// row under one reaches any check.
        unserved: Vec<PathBuf>,
        /// The one line naming the checkouts of the report that have not opted in and what to
        /// commit; `None` when none.
        remedy: Option<String>,
    },
}

/// A member before the fan-out: where it is, how it is named, what the scope makes of it, and
/// what its opt-in said.
struct Planned {
    root: PathBuf,
    repo: String,
    name: String,
    session: bool,
    /// A checkout of the requested scope: its key checks are part of the report. A member outside
    /// it is read for the exposure corpus only (Ruling 17).
    report: bool,
    whole: bool,
    /// See [`Member::session_repository`].
    session_repository: bool,
    state: OptIn,
}

/// What a member's opt-in said before the fan-out.
enum OptIn {
    /// Opted in: its derived index is read.
    Read,
    /// Not opted in, or no git repository (`no_git`): nothing serves it, and its old-catalog rows
    /// are not checked (E7e-1).
    NotOptedIn { no_git: bool },
    /// Its opt-in could not be read: the old catalog serves it, for this reason.
    Failed(String),
}

/// Add `new` to `planned` unless a member at its root already is; a repeat widens what the scope
/// makes of the one there. `new.name` is set here: its repository name, unless an earlier member
/// holds that name (`main`, the main checkout of a linked-worktree session, shares the session's),
/// so no two entries of `served` read alike.
fn plan(planned: &mut Vec<Planned>, mut new: Planned, main: bool) {
    if let Some(known) = planned
        .iter_mut()
        .find(|p| comparable_path(&p.root) == comparable_path(&new.root))
    {
        known.report |= new.report;
        known.whole |= new.whole;
        known.session_repository |= new.session_repository;
        return;
    }
    let taken = |name: &str| planned.iter().any(|p| p.name == name);
    new.name = if !taken(&new.repo) {
        new.repo.clone()
    } else if main {
        format!("{} (main checkout)", new.repo)
    } else {
        format!("{} ({})", new.repo, dir_name(&new.root))
    };
    planned.push(new);
}

/// A member at `root`, named `repo`, that the scope reports or not, whole or not.
fn planned(root: PathBuf, repo: String, report: bool, whole: bool, state: OptIn) -> Planned {
    Planned {
        root,
        repo,
        name: String::new(),
        session: false,
        report,
        whole,
        session_repository: false,
        state,
    }
}

/// How the opt-in of the git checkout at `root` serves it.
fn opt_in_state(root: &Path) -> OptIn {
    match crate::librarian::derived::guard::opted_in(root) {
        Ok(true) => OptIn::Read,
        Ok(false) => OptIn::NotOptedIn { no_git: false },
        Err(e) => OptIn::Failed(failure_text(&e, root)),
    }
}

/// The checkouts the derived path covers for the session `cp` at `scope` (E4d-R4), in report order:
/// the session's own (`session_opt_in`, what `derived_checkout` said), the main checkout of a
/// linked-worktree session, every linked worktree of the repository at `scope=repo`, and every
/// member of the project's umbrella (at every scope, for the exposure corpus; a checkout of the
/// report only at `scope=umbrella`). Each member's opt-in is read here, one at a time, so a member
/// whose opt-in git cannot read is `failed` and the others are still read (E4d-P16), where
/// `members_of` refuses the whole call.
fn plan_members(
    ctx: &ToolContext,
    cp: &CurrentProject,
    scope: Scope,
    session_opt_in: Result<OptIn>,
) -> Vec<Planned> {
    let repo_scope = scope == Scope::Repo;
    let umbrella_scope = matches!(scope, Scope::Umbrella | Scope::All);
    let mut members = Vec::new();
    let state = match session_opt_in {
        Ok(state) => state,
        Err(e) => OptIn::Failed(failure_text(&e, &cp.git_root)),
    };
    let session = Planned {
        session: true,
        session_repository: true,
        ..planned(
            cp.git_root.clone(),
            checkout_name(&cp.git_root),
            true,
            repo_scope,
            state,
        )
    };
    plan(&mut members, session, false);
    if let Some(main) = &cp.main_root {
        let state = opt_in_state(main);
        let main_checkout = Planned {
            session_repository: true,
            ..planned(main.clone(), checkout_name(main), true, repo_scope, state)
        };
        plan(&mut members, main_checkout, true);
    }
    if repo_scope {
        let main = cp.main_root.as_deref().unwrap_or(&cp.git_root);
        for worktree in crate::util::path_security::list_git_worktrees(main) {
            let Ok(worktree) = std::fs::canonicalize(&worktree) else {
                continue; // a registered worktree whose directory is gone
            };
            let state = opt_in_state(&worktree);
            let repo = checkout_name(&worktree);
            let worktree = Planned {
                session_repository: true,
                ..planned(worktree, repo, true, true, state)
            };
            plan(&mut members, worktree, false);
        }
    }
    if cp.umbrella.is_some() {
        for member in super::scope::umbrella_member_roots(ctx) {
            let path = std::fs::canonicalize(&member).unwrap_or_else(|_| member.clone());
            let new = match lookup_git_root(&path) {
                Some(git_root) => {
                    let state = opt_in_state(&git_root);
                    let repo = checkout_name(&git_root);
                    planned(git_root, repo, umbrella_scope, false, state)
                }
                None => planned(
                    path,
                    dir_name(&member),
                    umbrella_scope,
                    false,
                    OptIn::NotOptedIn { no_git: true },
                ),
            };
            plan(&mut members, new, false);
        }
    }
    members
}

/// The documents of a member served from its index, from its derived `document` rows, each named
/// by [`DocNames`] (a key two documents hold keeps the id, [`DocNames::shared`]; a document with no
/// key keeps it too; a document of a member other than the session's own checkout keeps it,
/// because the session's keys do not address it, [`DocNames::foreign`]) and given its old id from
/// `ids`.
fn member_docs(
    index: usize,
    session: bool,
    name: &str,
    rows: Vec<DocumentRow>,
    ids: &OldIds,
) -> Vec<DerivedDoc> {
    let mut holders: BTreeMap<String, usize> = Default::default();
    for row in &rows {
        if let Some(key) = &row.key {
            *holders.entry(key.clone()).or_insert(0) += 1;
        }
    }
    rows.into_iter()
        .map(|row| {
            let shared = row
                .key
                .as_ref()
                .map_or(1, |key| holders.get(key).copied().unwrap_or(1));
            DerivedDoc {
                names: DocNames::from_row(&row).shared(shared).foreign(!session),
                old_id: ids.id_for(&row.rel_path),
                rel_path: row.rel_path,
                key: row.key,
                kind: row.kind,
                status: row.status,
                member: index,
                checkout: (!session).then(|| name.to_string()),
            }
        })
        .collect()
}

/// Run doctor's derived checks (the key checks, `Check::is_derived_path_only`) and read the
/// documents scans 25-44 take from the derived indexes ([`DocSource`]), before the catalog lock
/// (E4d-R17), and never refuse the report for them (E4d-R14).
///
/// A repository that has not opted in is a member of the plan served by nothing
/// ([`Source::NotOptedIn`]), whatever its umbrella's members have done; only a context that does
/// not read derived is [`DerivedChecks::OldPath`] (C1). Otherwise every member of [`plan_members`]
/// is served from its own store
/// (E4d-R16): the members that opted in are read by one fan-out against one deadline
/// ([`read_members`], half the tool timeout), and a member that is pending at the deadline, whose
/// index cannot be read, or whose opt-in git cannot read is served from the old catalog. A
/// refusal of [`derived_checkout`](crate::librarian::tools::derived_checkout) is the session's
/// own member failing: whether the repository opted in is not known, and a quiet old-path answer
/// would hide that its key checks did not run.
///
/// The key checks run once per member of the scope served from its index (E4d-P2); a member of
/// the scope served otherwise because its read did not finish or failed gets a `not_run` entry per
/// key check, named by the member. A key check is a `by_check` key when it ran on at least one
/// checkout (E4d-R10).
///
/// A member that has opted in and whose old-catalog rows are not kept (`old_rows_maintained`,
/// E6b-R18) is stopped (E6b-R20): its root is in `stopped`, whose rows the row-upkeep checks
/// ([`Check::is_row_upkeep`]) skip, and a checkout of the report among them gets a `not_run` entry
/// per row-upkeep check with [`ROWS_NOT_MAINTAINED`]. Those checks ran when a member of the plan
/// keeps its rows: a checkout of the report, or a member read for the exposure corpus whose rows
/// the scope admits through the relevance exemption.
pub(super) async fn read_derived_checks(ctx: &ToolContext, scope: Scope) -> DerivedChecks {
    let derived: Vec<Check> = Check::ALL
        .iter()
        .copied()
        .filter(|c| c.is_derived_path_only())
        .collect();
    let row_upkeep: Vec<Check> = Check::ALL
        .iter()
        .copied()
        .filter(|c| c.is_row_upkeep())
        .collect();
    let (cp, session_opt_in) = match crate::librarian::tools::derived_checkout(ctx) {
        // A checkout that has not opted in (E7e-1) is a member like the others: served by nothing,
        // named in `served`, its rows not checked. `OldPath` is the context that does not read
        // derived (a test's).
        Ok(None) => match (
            crate::librarian::tools::unopted_session(ctx),
            ctx.current_project.as_deref(),
        ) {
            (Some((_, no_git)), Some(cp)) => (cp, Ok(OptIn::NotOptedIn { no_git })),
            _ => return DerivedChecks::OldPath,
        },
        Ok(Some(project)) => (project, Ok(OptIn::Read)),
        // `derived_checkout` refuses only with a current project (it answers `None` first
        // without one), so the checkout to name is there.
        Err(e) => match ctx.current_project.as_deref() {
            Some(cp) => (cp, Err(e)),
            None => return DerivedChecks::OldPath,
        },
    };
    let planned = plan_members(ctx, cp, scope, session_opt_in);

    // Every member that opted in, read concurrently against one deadline: one `read_members` per
    // root, so each answer is known by its root, whatever two members are named.
    let roots: Vec<PathBuf> = planned
        .iter()
        .filter(|p| matches!(p.state, OptIn::Read))
        .map(|p| p.root.clone())
        .collect();
    let deadline = tokio::time::Instant::now() + fanout_budget(ctx.tool_timeout_secs);
    let opener = crate::librarian::tools::find_derived::member_opener();
    let mut reads = futures::future::join_all(roots.iter().map(|root| {
        read_members(
            std::slice::from_ref(root),
            deadline,
            opener,
            read_member_index,
        )
    }))
    .await
    .into_iter();

    let mut members = Vec::new();
    let mut rows = Vec::new();
    let mut not_run = Vec::new();
    let mut ran = false;
    let mut stopped = Vec::new();
    let mut unserved = Vec::new();
    let mut unopted = Vec::new();
    let mut unopted_no_git = Vec::new();
    let mut rows_ran = false;
    for (index, p) in planned.into_iter().enumerate() {
        // E6b-R20 (T13-I1): asked here, before the report's catalog lock, of every member that
        // reads its index. A member whose rows are not kept has them skipped by the row-upkeep
        // checks; a checkout of the report also lists those checks in `not_run`. A member whose
        // rows are kept (one whose opt-in failed) is where those checks ran. A member that has
        // not opted in (E7e-1) has its rows skipped too, and is named by `not_opted_in_remedy`
        // instead of by `not_run`.
        let rows_kept = match p.state {
            OptIn::Read => old_rows_maintained(ctx, &p.root),
            OptIn::NotOptedIn { .. } => false,
            OptIn::Failed(_) => true,
        };
        if rows_kept {
            rows_ran = true;
        } else {
            stopped.push(p.root.clone());
        }
        if let OptIn::NotOptedIn { no_git } = p.state {
            unserved.push(p.root.clone());
            if p.report {
                unopted.push(p.name.clone());
                if no_git {
                    unopted_no_git.push(p.name.clone());
                }
            }
        }
        let unopted_member = matches!(p.state, OptIn::NotOptedIn { .. });
        let read = match p.state {
            OptIn::Read => {
                let mut fanout = reads.next().expect("one read per member that opted in");
                match (fanout.answered.pop(), fanout.failed.pop()) {
                    (Some(answered), _) => Ok(answered.value),
                    (None, Some((_, reason))) => Err((Source::Failed, reason)),
                    (None, None) => Err((Source::Pending, PENDING.to_string())),
                }
            }
            OptIn::NotOptedIn { .. } => Err((Source::NotOptedIn, String::new())),
            OptIn::Failed(reason) => Err((Source::Failed, reason)),
        };
        // The session's old ids come from its own catalog rows in a linked worktree (`old_ids`
        // takes and releases its own short lock, before the report's); every other member's are
        // its paths' ids.
        let read = read.and_then(|index_read| {
            let ids = if p.session {
                crate::librarian::tools::doc_ref::old_ids(ctx, cp)
                    .map_err(|e| (Source::Failed, failure_text(&e, &p.root)))?
            } else {
                OldIds::for_root(&p.root)
            };
            Ok((index_read, ids))
        });
        let (source, docs, cross_repo) = match read {
            Ok((index_read, ids)) => {
                if p.report {
                    ran = true;
                    let mut key_rows = key_violations(&index_read.problems, &ids);
                    if !p.session {
                        for row in &mut key_rows {
                            row.checkout = Some(p.name.clone());
                        }
                    }
                    rows.extend(key_rows);
                }
                let docs = member_docs(index, p.session, &p.name, index_read.documents, &ids);
                (Source::Derived, docs, index_read.cross_repo)
            }
            Err((source, reason)) => {
                if p.report && matches!(source, Source::Pending | Source::Failed) {
                    not_run.extend(derived.iter().map(|c| NotRun {
                        check: c.as_str().to_string(),
                        reason: reason.clone(),
                        scope: p.name.clone(),
                    }));
                }
                (source, Vec::new(), Vec::new())
            }
        };
        if p.report && !rows_kept && !unopted_member {
            not_run.extend(row_upkeep.iter().map(|c| NotRun {
                check: c.as_str().to_string(),
                reason: ROWS_NOT_MAINTAINED.to_string(),
                scope: p.name.clone(),
            }));
        }
        members.push(Member {
            root: p.root,
            name: p.name,
            repo: p.repo,
            session: p.session,
            session_repository: p.session_repository,
            whole: p.whole,
            source,
            docs,
            cross_repo,
        });
    }
    let served = members
        .iter()
        .map(|m| Served {
            member: m.name.clone(),
            source: m.source,
        })
        .collect();
    let mut ran = if ran { derived } else { Vec::new() };
    if rows_ran {
        ran.extend(row_upkeep);
    }
    DerivedChecks::Tried {
        rows,
        ran,
        not_run,
        docs: Box::new(DocSource::of_members(members)),
        served,
        stopped,
        unserved,
        remedy: crate::librarian::tools::not_opted_in_line(&unopted, &unopted_no_git),
    }
}

/// The key checks' rows for `problems` (the `problem` rows of one checkout), in the order the
/// reader gives them. Pure, so a test feeds it rows without an index.
///
/// `duplicate_key`: one row for each holder of a key, because a row names one document and a
/// shared key addresses none of them alone: `path` the holder's `rel_path`, `key` the shared key,
/// `artifact_id` its old id ([`DocNames::shared`]), and the detail names every holder by
/// `rel_path`. `invalid_key`: one row for the file whose name gives no key; the document has no
/// key (`key` absent), so the row keeps the old id, and the detail is the key rule's own sentence
/// about that path ([`key_of`](crate::librarian::identity::key::key_of)). No row of either check
/// names an absolute path.
pub(super) fn key_violations(problems: &[ProblemRecord], ids: &OldIds) -> Vec<Violation> {
    use crate::librarian::identity::key::key_of;

    let mut rows = Vec::new();
    for problem in problems {
        match problem.kind.as_str() {
            "duplicate_key" => {
                let holders = problem.rel_paths.len();
                let key = problem.key.as_deref().unwrap_or_default();
                let detail = format!(
                    "key `{key}` is held by {holders} documents ({}); no `[[{key}]]` names one of \
                     them alone. Rename a file, or its folder when it is a readme, so each \
                     document has its own key.",
                    problem.rel_paths.join(", ")
                );
                for rel_path in &problem.rel_paths {
                    let names =
                        DocNames::new(rel_path.clone(), problem.key.clone()).shared(holders);
                    rows.push(Violation::derived(
                        "duplicate_key",
                        &names,
                        &ids.id_for(rel_path),
                        detail.clone(),
                    ));
                }
            }
            "invalid_key" => {
                let Some(rel_path) = problem.rel_paths.first() else {
                    continue;
                };
                let detail = match key_of(rel_path) {
                    Err(refusal) => refusal.to_string(),
                    Ok(_) => format!(
                        "the file name of {rel_path:?} gives no valid document key{}",
                        problem
                            .key
                            .as_deref()
                            .map(|key| format!(" (it gave {key:?})"))
                            .unwrap_or_default()
                    ),
                };
                rows.push(Violation::derived(
                    "invalid_key",
                    &DocNames::new(rel_path.clone(), None),
                    &ids.id_for(rel_path),
                    detail,
                ));
            }
            _ => {}
        }
    }
    rows
}
