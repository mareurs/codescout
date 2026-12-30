//! Where doctor's checks take their documents from (E4d Tasks 2-3, E8-2 T4): the key and
//! augmentation checks' `problem` rows and the documents the file-grain scans read, gathered
//! before the report runs, never refusing it (E4d-R14).
//!
//! The report covers several checkouts (E4d-R4, Task 3c): the session's own, the main checkout of
//! a linked-worktree session, every checkout of the repository at `scope=repo`, and every member
//! of the project's umbrella. Each is served from its own derived index when it has opted in and
//! its index read by the fan-out deadline, else by nothing (R3), and the report says which in
//! `summary.served`.

use std::collections::{BTreeMap, BTreeSet};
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
use crate::librarian::tools::scope::Scope;
use crate::librarian::tools::{comparable_path, ToolContext};

use super::{Check, Violation};

/// The derived checks about one document's augmentation declaration: unlike the key checks, which
/// judge a checkout's key index whole, each is scoped like a row-grain check.
const AUGMENTATION_CHECKS: [&str; 3] = [
    "augmentation_declaration_unparseable",
    "augmentation_declared_but_absent",
    "sidecar_unparseable",
];

/// Why the key checks of a member that was still opening at the fan-out deadline did not run.
const PENDING: &str = "the derived index of this checkout was not ready by the fan-out deadline; \
                       retry the call";

/// Why a member whose opt-in read ended in a panic is `failed`.
const COULD_NOT_PLAN: &str = "could not read the opt-in of this checkout";

/// Why the key checks of a member whose opt-in git had not answered for by the deadline did not run.
const LATE: &str = "git had not read the opt-in of this checkout by the deadline; retry the call";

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

/// One document of a member checkout as its derived index holds it (E4d Task 3b): what the scans
/// select on (`kind`, `status`), where its file is (`rel_path`, below the member's root, read
/// through the read door), how a row about it is named (E4d-R3, K3: `names`, through
/// [`Violation::derived`], plus `checkout`, the member's name, on a document that is not the
/// session's own checkout's), and its old id, which a `TRACKED` home spelled as 16-hex and the
/// relevance exemption look it up by.
#[derive(Debug, Clone)]
pub(super) struct DerivedDoc {
    pub(super) rel_path: String,
    pub(super) key: Option<String>,
    pub(super) kind: String,
    pub(super) status: String,
    pub(super) old_id: String,
    pub(super) names: DocNames,
    /// The index of its member in [`DocSource`]'s `members`.
    pub(super) member: usize,
    /// The member's name when the member is not the session's own checkout.
    pub(super) checkout: Option<String>,
}

/// How doctor served one member checkout (E4d-R16, R3): from its derived index (`derived`); by
/// nothing (`not_opted_in`: it has not opted in or has no git repository, and
/// `summary.not_opted_in_remedy` says what to commit); or by nothing too, because its derived index
/// was still opening at the fan-out deadline (`pending`) or could not be read (`failed`). A
/// checkout served by nothing gets no check.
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

/// Where the file-grain scans take their documents from (E4d Task 3b, 3c; R3): the derived
/// documents of each member checkout served from its index. A checkout that is not served (not
/// opted in, pending, failed) and a checkout that is no member contribute nothing. A source with
/// no member holds no document, which is what a scope holds until
/// [`DoctorScope::serve`](super::scope::DoctorScope::serve) gives it its members.
#[derive(Debug, Default)]
pub(super) struct DocSource {
    members: Vec<Member>,
}

impl DocSource {
    /// The source over `members`.
    pub(super) fn of_members(members: Vec<Member>) -> DocSource {
        DocSource { members }
    }

    /// The member at `index`.
    pub(super) fn member(&self, index: usize) -> Option<&Member> {
        self.members.get(index)
    }

    /// The documents a scan reads, in `abs_path` order: the derived documents `keep` accepts, of
    /// every member served from its index, each tagged with its member.
    pub(super) fn documents(&self, keep: impl Fn(&DerivedDoc) -> bool) -> Vec<ScanDoc> {
        let mut out: Vec<ScanDoc> = self
            .members
            .iter()
            .filter(|m| m.source == Source::Derived)
            .flat_map(|member| {
                member.docs.iter().filter(|d| keep(d)).map(|d| ScanDoc {
                    id: d.old_id.clone(),
                    abs_path: member.root.join(&d.rel_path).to_string_lossy().into_owned(),
                    status: d.status.clone(),
                    names: d.names.clone(),
                    member: d.member,
                    checkout: d.checkout.clone(),
                })
            })
            .collect();
        out.sort_by(|a, b| a.abs_path.cmp(&b.abs_path));
        out
    }

    /// The status of the home a `TRACKED` caveat of a document of `member` names by `word`: the one
    /// document of that checkout whose key is `word`, or whose repo-relative path is; `None` when
    /// none is, or when several hold the key (it names none of them).
    pub(super) fn status_of_home(&self, word: &str, member: usize) -> Option<&str> {
        let owner = self.members.get(member)?;
        if let Some(doc) = owner.docs.iter().find(|d| d.rel_path == word) {
            return Some(doc.status.as_str());
        }
        let mut holders = owner.docs.iter().filter(|d| d.key.as_deref() == Some(word));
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
    /// The cited member is read from its own derived documents (E4d-R16). A citation of a
    /// repository no member serves from its index (not opted in, pending, failed, or no member at
    /// all) resolves to nothing and is skipped (fail closed).
    pub(super) fn cross_root_cites(
        &self,
        inside: impl Fn(&Path) -> bool,
    ) -> (BTreeSet<String>, usize) {
        let within = |member: &Member, path: &Path| member.whole || inside(path);
        let mut cited = BTreeSet::new();
        let mut edges = 0usize;
        for source in self.members.iter().filter(|m| m.source == Source::Derived) {
            for cite in &source.cross_repo {
                if !within(source, &source.root.join(&cite.src_rel_path)) {
                    continue;
                }
                let Some(target) = self
                    .members
                    .iter()
                    .find(|m| m.source == Source::Derived && m.repo == cite.repo)
                else {
                    continue;
                };
                let mut holders = target
                    .docs
                    .iter()
                    .filter(|d| d.key.as_deref() == Some(cite.key.as_str()))
                    .map(|d| (d.old_id.clone(), target.root.join(&d.rel_path)));
                let (old_id, abs_path) = match (holders.next(), holders.next()) {
                    (Some(only), None) => only,
                    _ => continue,
                };
                if within(target, &abs_path) {
                    continue;
                }
                cited.insert(old_id);
                edges += 1;
            }
        }
        (cited, edges)
    }
}

/// One document a file-grain scan reads: its old id (what the relevance exemption and a 16-hex
/// `TRACKED` home look it up by), its file (`abs_path`), its `status`, the names a row about it
/// carries (E4d-R3, K3), its member and, off the session's own checkout, that member's name. Every
/// row a scan emits about a document is built here.
#[derive(Debug, Clone)]
pub(super) struct ScanDoc {
    pub(super) id: String,
    pub(super) abs_path: String,
    pub(super) status: String,
    pub(super) names: DocNames,
    /// The index of its member checkout in [`DocSource`]'s `members`.
    pub(super) member: usize,
    /// The member's name, on a document of a member that is not the session's own checkout: a
    /// row about it says which checkout its `path` is relative to.
    pub(super) checkout: Option<String>,
}

impl ScanDoc {
    /// A row about this document: [`Violation::derived`] (`path` = `rel_path`, `key`, and
    /// `checkout` off the session's own).
    pub(super) fn violation(&self, check: &str, detail: impl Into<String>) -> Violation {
        Violation::derived(check, &self.names, detail).in_checkout(self.checkout.clone())
    }

    /// How a detail names this document: its `rel_path` (G6: never an absolute path), or
    /// `<rel_path> in <checkout>` for a document of another member.
    pub(super) fn shown_path(&self) -> std::borrow::Cow<'_, str> {
        match &self.checkout {
            None => self.names.rel_path.as_str().into(),
            Some(checkout) => format!("{} in {checkout}", self.names.rel_path).into(),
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

/// What the derived half of a report gathered before the scans run (E4d-R14, R16): the rows of the
/// derived checks that ran, the checks that ran on at least one checkout, the checks that did not
/// run on a checkout of the scope, each with its reason, where the file-grain scans take their
/// documents from, and how each member was served.
#[derive(Debug)]
pub(super) struct DerivedChecks {
    pub(super) rows: Vec<Violation>,
    pub(super) ran: Vec<Check>,
    pub(super) not_run: Vec<NotRun>,
    pub(super) docs: DocSource,
    pub(super) served: Vec<Served>,
    /// The augmentation checks' rows of a checkout the report does not take whole, each with its
    /// document's file: `call` gates each through the scope, as every row-grain finding is
    /// (Ruling 17), so a sibling project's finding is scoped out and tallied.
    pub(super) scoped_rows: Vec<(Violation, PathBuf)>,
    /// The one line naming the checkouts of the report that have not opted in and what to
    /// commit; `None` when none.
    pub(super) remedy: Option<String>,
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
    /// Not opted in, or no git repository (`no_git`): nothing serves it, and it is not checked
    /// (E7e-1).
    NotOptedIn { no_git: bool },
    /// Git had not answered for its opt-in by the planning deadline: nothing serves it, and it is
    /// named `pending`.
    Late,
    /// Its opt-in could not be read: nothing serves it, for this reason.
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

/// What git says of one candidate member: how its opt-in serves it, and the name it is shown by.
struct Facts {
    state: OptIn,
    repo: String,
}

/// Ask git about the checkout at `root`: the one [`FactsOf`] production runs.
fn git_facts(root: &Path) -> Facts {
    Facts {
        state: opt_in_state(root),
        repo: checkout_name(root),
    }
}

/// How [`plan_members`] reads [`Facts`]; a test hands it a slow one.
type FactsOf = fn(&Path) -> Facts;

/// A member before git has been asked about it: what the scope makes of it, and the facts it
/// already holds (`None`: only git can say).
struct Candidate {
    root: PathBuf,
    report: bool,
    whole: bool,
    session: bool,
    session_repository: bool,
    /// The main checkout of a linked-worktree session ([`plan`]'s `main`).
    main: bool,
    state: Option<OptIn>,
    repo: Option<String>,
}

impl Candidate {
    fn new(root: PathBuf, report: bool, whole: bool) -> Candidate {
        Candidate {
            root,
            report,
            whole,
            session: false,
            session_repository: false,
            main: false,
            state: None,
            repo: None,
        }
    }

    /// Whether git has something to say of it.
    fn needs_git(&self) -> bool {
        self.state.is_none() || self.repo.is_none()
    }
}

/// The checkouts the derived path covers for the session `cp` at `scope` (E4d-R4), in report order:
/// the session's own (`session_opt_in`, what `derived_checkout` said), the main checkout of a
/// linked-worktree session, every linked worktree of the repository at `scope=repo`, and every
/// member of the project's umbrella (at every scope, for the exposure corpus; a checkout of the
/// report only at `scope=umbrella`). Each member's opt-in and name are read with git, all members
/// at once and each off the async worker, so a member whose opt-in git cannot read is `failed` and
/// the others are still read (E4d-P16), where `members_of` refuses the whole call. A member git
/// has not answered for by `deadline` is planned as [`OptIn::Late`]: served by nothing, and named
/// `pending`.
async fn plan_members(
    ctx: &ToolContext,
    cp: &CurrentProject,
    scope: Scope,
    session_opt_in: Result<OptIn>,
    deadline: tokio::time::Instant,
    facts_of: FactsOf,
) -> Vec<Planned> {
    let repo_scope = scope == Scope::Repo;
    let umbrella_scope = matches!(scope, Scope::Umbrella | Scope::All);
    let mut candidates = Vec::new();
    let state = match session_opt_in {
        Ok(state) => state,
        Err(e) => OptIn::Failed(failure_text(&e, &cp.git_root)),
    };
    candidates.push(Candidate {
        session: true,
        session_repository: true,
        state: Some(state),
        ..Candidate::new(cp.git_root.clone(), true, repo_scope)
    });
    if let Some(main) = &cp.main_root {
        candidates.push(Candidate {
            session_repository: true,
            main: true,
            ..Candidate::new(main.clone(), true, repo_scope)
        });
    }
    if repo_scope {
        let main = cp.main_root.as_deref().unwrap_or(&cp.git_root);
        for worktree in crate::util::path_security::list_git_worktrees(main) {
            let Ok(worktree) = std::fs::canonicalize(&worktree) else {
                continue; // a registered worktree whose directory is gone
            };
            candidates.push(Candidate {
                session_repository: true,
                ..Candidate::new(worktree, true, true)
            });
        }
    }
    if cp.umbrella.is_some() {
        for member in super::scope::umbrella_member_roots(ctx) {
            let path = std::fs::canonicalize(&member).unwrap_or_else(|_| member.clone());
            candidates.push(match lookup_git_root(&path) {
                Some(git_root) => Candidate::new(git_root, umbrella_scope, false),
                None => Candidate {
                    state: Some(OptIn::NotOptedIn { no_git: true }),
                    repo: Some(dir_name(&member)),
                    ..Candidate::new(path, umbrella_scope, false)
                },
            });
        }
    }

    // One blocking read per candidate git must be asked about, all started before the first is
    // awaited, so the reads overlap and the wait is bounded by one deadline.
    let reads: Vec<_> = candidates
        .iter()
        .map(|c| {
            c.needs_git().then(|| {
                let root = c.root.clone();
                tokio::task::spawn_blocking(move || facts_of(&root))
            })
        })
        .collect();

    let mut members = Vec::new();
    for (c, read) in candidates.into_iter().zip(reads) {
        // What git gave for the opt-in and the name, or what stands in for them: a member nothing
        // answered for is `Late`, one whose read panicked is `Failed`; both are named by directory.
        let (asked_state, asked_repo) = match read {
            None => (None, None),
            Some(handle) => match tokio::time::timeout_at(deadline, handle).await {
                Ok(Ok(facts)) => (Some(facts.state), Some(facts.repo)),
                Ok(Err(_panicked)) => (Some(OptIn::Failed(COULD_NOT_PLAN.to_string())), None),
                Err(_deadline) => (Some(OptIn::Late), None),
            },
        };
        let repo = c.repo.or(asked_repo).unwrap_or_else(|| dir_name(&c.root));
        let state = c
            .state
            .or(asked_state)
            .expect("a candidate git was not asked about holds its state");
        let new = Planned {
            session: c.session,
            session_repository: c.session_repository,
            ..planned(c.root, repo, c.report, c.whole, state)
        };
        plan(&mut members, new, c.main);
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

/// Run doctor's derived checks (the key and augmentation checks, `Check::is_derived_path_only`) and
/// read the documents the file-grain scans take from the derived indexes ([`DocSource`]), and never
/// refuse the report for them (E4d-R14).
///
/// A repository that has not opted in is a member of the plan served by nothing
/// ([`Source::NotOptedIn`]), whatever its umbrella's members have done; a context with no project
/// is refused ([`refuse_no_project`](crate::librarian::tools::refuse_no_project)). Otherwise every
/// member of [`plan_members`] is served from its own derived index (E4d-R16): the members that
/// opted in are read by one fan-out against one deadline ([`read_members`], half the tool timeout),
/// and a member that is pending at the deadline, whose index cannot be read, or whose opt-in git
/// cannot read is named in `served` with that state and served by nothing: it gets no check. A
/// refusal of
/// [`derived_checkout`](crate::librarian::tools::derived_checkout) is the session's own member
/// failing: whether the repository opted in is not known, and a quiet answer would hide that its
/// key checks did not run.
///
/// The derived checks run once per member of the scope served from its index (E4d-P2); a member
/// of the scope served otherwise because its read did not finish or failed gets a `not_run` entry
/// per derived check, named by the member. A derived check is a `by_check` key when it ran on at
/// least one checkout (E4d-R10).
pub(super) async fn read_derived_checks(ctx: &ToolContext, scope: Scope) -> Result<DerivedChecks> {
    let derived: Vec<Check> = Check::ALL
        .iter()
        .copied()
        .filter(|c| c.is_derived_path_only())
        .collect();
    crate::librarian::tools::refuse_no_project(ctx)?;
    // Past the refusal a project is current: the `else` is the let-else's own, never taken.
    let Some(session_cp) = ctx.current_project.as_deref() else {
        anyhow::bail!("internal: no current project after the no-project refusal");
    };
    let (cp, session_opt_in) = match crate::librarian::tools::derived_checkout(ctx) {
        // A checkout that has not opted in (E7e-1) is a member like the others: served by nothing,
        // named in `served`, its rows not checked.
        Ok(None) => (
            session_cp,
            Ok(OptIn::NotOptedIn {
                no_git: crate::librarian::tools::project_has_no_repository(ctx),
            }),
        ),
        Ok(Some(project)) => (project, Ok(OptIn::Read)),
        // `derived_checkout` refused: the session's own member cannot be judged, and is named.
        Err(e) => (session_cp, Err(e)),
    };
    // One deadline for the planning and the fan-out: the git reads of the plan are part of the budget.
    let deadline = tokio::time::Instant::now() + fanout_budget(ctx.tool_timeout_secs);
    let planned = plan_members(ctx, cp, scope, session_opt_in, deadline, git_facts).await;

    // Every member that opted in, read concurrently against one deadline: one `read_members` per
    // root, so each answer is known by its root, whatever two members are named.
    let roots: Vec<PathBuf> = planned
        .iter()
        .filter(|p| matches!(p.state, OptIn::Read))
        .map(|p| p.root.clone())
        .collect();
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
    let mut scoped_rows = Vec::new();
    let mut not_run = Vec::new();
    let mut ran = false;
    let mut unopted = Vec::new();
    let mut unopted_no_git = Vec::new();
    for (index, p) in planned.into_iter().enumerate() {
        let not_opted_in = match p.state {
            OptIn::NotOptedIn { no_git } => Some(no_git),
            _ => None,
        };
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
            OptIn::Late => Err((Source::Pending, LATE.to_string())),
            OptIn::Failed(reason) => Err((Source::Failed, reason)),
        };
        // The session's old ids are rooted at its main checkout in a linked worktree (`old_ids`,
        // no catalog read); every other member's are its paths' ids.
        let read = read.map(|index_read| {
            let ids = if p.session {
                crate::librarian::tools::doc_ref::old_ids(cp)
            } else {
                OldIds::for_root(&p.root)
            };
            (index_read, ids)
        });
        // A member nothing serves (not opted in, pending, failed) gets no check (E7e-1, R3); one
        // that has not opted in is named by `not_opted_in_remedy`, and one that is pending or
        // failed by `served` and its derived checks' `not_run` entries.
        if let Some(no_git) = not_opted_in {
            if p.report {
                unopted.push(p.name.clone());
                if no_git {
                    unopted_no_git.push(p.name.clone());
                }
            }
        }
        let (source, docs, cross_repo) = match read {
            Ok((index_read, ids)) => {
                if p.report {
                    ran = true;
                    for mut row in key_violations(&index_read.problems) {
                        if !p.session {
                            row.checkout = Some(p.name.clone());
                        }
                        // The key checks judge the checkout's key index whole; an augmentation
                        // finding is about one document, scoped like the row-grain checks.
                        if !p.whole && AUGMENTATION_CHECKS.contains(&row.check.as_str()) {
                            let file = p.root.join(&row.path);
                            scoped_rows.push((row, file));
                        } else {
                            rows.push(row);
                        }
                    }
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
    let ran = if ran { derived } else { Vec::new() };
    Ok(DerivedChecks {
        rows,
        ran,
        not_run,
        docs: DocSource::of_members(members),
        served,
        scoped_rows,
        remedy: crate::librarian::tools::not_opted_in_line(&unopted, &unopted_no_git),
    })
}

/// The derived checks' rows for `problems` (the `problem` rows of one checkout), in the order the
/// reader gives them. Pure, so a test feeds it rows without an index. No row names an absolute
/// path, and each names its document by `path` (its `rel_path`) and `key` (K3).
///
/// `duplicate_key`: one row for each holder of a key, because a row names one document and a
/// shared key addresses none of them alone: `path` the holder's `rel_path`, `key` the shared key,
/// and the detail names every holder by `rel_path`. `invalid_key`: one row for the file whose name
/// gives no key (`key` absent); the detail is the key rule's own sentence about that path
/// ([`key_of`](crate::librarian::identity::key::key_of)).
///
/// The augmentation problems, one row each about the declaring document:
/// `augmentation_unparseable` is `augmentation_declaration_unparseable`, `sidecar_missing` is
/// `augmentation_declared_but_absent` and `sidecar_invalid` is `sidecar_unparseable`; the last two
/// name the sidecar, which the problem holds after the document's path.
pub(super) fn key_violations(problems: &[ProblemRecord]) -> Vec<Violation> {
    use crate::librarian::identity::key::key_of;

    let mut rows = Vec::new();
    for problem in problems {
        let Some(rel_path) = problem.rel_paths.first() else {
            continue;
        };
        let document = || DocNames::new(rel_path.clone(), problem.key.clone());
        let sidecar = problem.rel_paths.get(1).map(String::as_str).unwrap_or("");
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
                    rows.push(Violation::derived("duplicate_key", &names, detail.clone()));
                }
            }
            "invalid_key" => {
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
                    detail,
                ));
            }
            "augmentation_unparseable" => rows.push(Violation::derived(
                "augmentation_declaration_unparseable",
                &document(),
                "its `expects_augmentation` value is neither a boolean nor a sidecar path ending \
                 .yaml/.yml, so it declares nothing and the document has no augmentation. Write \
                 `true`, or the repo-relative path of the sidecar holding its shape.",
            )),
            "sidecar_missing" => rows.push(Violation::derived(
                "augmentation_declared_but_absent",
                &document(),
                format!(
                    "frontmatter declares `expects_augmentation: {sidecar}`, but the commit holds \
                     no such file, so the document is served without augmentation. Author the \
                     sidecar it declares (`prompt`, `params_schema`, …) and commit it."
                ),
            )),
            "sidecar_invalid" => rows.push(Violation::derived(
                "sidecar_unparseable",
                &document(),
                format!(
                    "the declared sidecar `{sidecar}` is refused or does not read as an \
                     augmentation sidecar (a path that leaves the repository, a link, a file that \
                     is not UTF-8, or YAML that does not parse into a shape), so the document is \
                     served without augmentation. Repair the YAML, or declare a repo-relative \
                     sidecar that stays inside the repository."
                ),
            )),
            _ => {}
        }
    }
    rows
}

#[cfg(test)]
impl DocSource {
    /// A source of one member served from its index, whose documents are `docs`, each
    /// `(old id, abs_path, kind, status)`: how a test of a file-grain scan hands its fixture's
    /// documents to the scope ([`DoctorScope::serve`](super::scope::DoctorScope::serve)). The
    /// member has no root (each `rel_path` is the document's absolute path, so a row about it
    /// names it by that path), is no checkout of the session's repository, and gives each document
    /// its old id as its key.
    pub(super) fn of_test_docs(docs: &[(String, String, String, String)]) -> DocSource {
        let docs = docs
            .iter()
            .map(|(id, abs_path, kind, status)| DerivedDoc {
                rel_path: abs_path.clone(),
                key: Some(id.clone()),
                kind: kind.clone(),
                status: status.clone(),
                old_id: id.clone(),
                names: DocNames::new(abs_path.clone(), Some(id.clone())),
                member: 0,
                checkout: None,
            })
            .collect();
        DocSource::of_members(vec![Member {
            root: PathBuf::new(),
            name: "test".to_string(),
            repo: "test".to_string(),
            session: false,
            session_repository: false,
            whole: false,
            source: Source::Derived,
            docs,
            cross_repo: Vec::new(),
        }])
    }
}

#[cfg(test)]
mod plan_tests {
    use std::time::Duration;

    use super::*;
    use crate::librarian::derived::fanout::held::{wait_if_held, Held};
    use crate::librarian::tools::find_derived::find_derived_tests::{
        base_of, in_umbrella, member, umbrella_ctx,
    };

    /// [`git_facts`], after the test released `root` if it holds it.
    fn facts_unless_held(root: &Path) -> Facts {
        wait_if_held(root);
        git_facts(root)
    }

    /// A member whose git read outlasts the deadline is planned `Late`, and the plan returns at the
    /// deadline, not when the slow read ends. A member after it is still read. The report names the
    /// late member `pending` where the call would have timed out (the bug
    /// `2026-12-01-doctor-scope-repo-has-no-total-time-bound-the-per-member-git`).
    // mutation: await the reads with no deadline; read the members one after another; plan a late
    // member as `Read`.
    #[test]
    fn a_member_git_has_not_read_by_the_deadline_is_planned_late() {
        let tmp = tempfile::tempdir().unwrap();
        let base = base_of(&tmp);
        let alpha = member(&base, "alpha", "alpha", &[]);
        let sib = member(&base, "sib", "sib", &[]);
        let zeta = member(&base, "zeta", "zeta", &[]);
        let ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &sib, &zeta]);
        let cp = ctx.current_project.as_deref().unwrap();
        let mut held = Held::new(&[&sib]);

        let budget = Duration::from_millis(300);
        let planned = held.answer_at_deadline(budget, async {
            plan_members(
                &ctx,
                cp,
                Scope::Umbrella,
                Ok(OptIn::Read),
                tokio::time::Instant::now() + budget,
                facts_unless_held,
            )
            .await
        });

        let state_of = |dir: &str| {
            planned
                .iter()
                .find(|p| p.root.ends_with(dir))
                .unwrap_or_else(|| panic!("{dir} is planned"))
        };
        assert!(matches!(state_of("alpha").state, OptIn::Read));
        assert!(matches!(state_of("sib").state, OptIn::Late));
        assert!(
            matches!(state_of("zeta").state, OptIn::Read),
            "the read of a member waited for the slow one before it"
        );
        assert_eq!(
            state_of("sib").repo,
            "sib",
            "a late member is named by its directory"
        );
    }
}
