//! Where doctor's derived checks take their documents from (E4d Tasks 2-3): the key checks'
//! `problem` rows and the documents scans 25-44 read, gathered before the catalog lock
//! (E4d-R17) and never refusing the report (E4d-R14). Moved out of `doctor.rs` unchanged.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Serialize;

use crate::librarian::current_project;
use crate::librarian::tools::derived_read::DocNames;
use crate::librarian::tools::ToolContext;

use super::{Check, Violation};

/// The derived half of a report for the session's own checkout: the `duplicate_key` and
/// `invalid_key` rows (its derived index's `problem` table) and the documents scans 25-44 read
/// ([`DocSource::derived`], its `document` table). Both tables are read in one open of the index,
/// on a blocking thread with no catalog lock held (E4d-R17), and each document's old id comes from
/// the session's own old ids (`old_ids`, which takes the catalog lock for the one read a
/// linked-worktree session needs, and releases it).
///
/// A derived index that will not open, an `old_ids` read that fails, or a `problem` or `document`
/// row that does not decode is the error returned; [`read_derived_checks`] records it as `not_run`
/// (E4d-R14), and scans 25-44 then read the old catalog.
async fn read_key_violations(
    ctx: &ToolContext,
    project: &current_project::CurrentProject,
) -> Result<(Vec<Violation>, DocSource)> {
    use crate::librarian::derived::query;
    let (problems, documents) =
        crate::librarian::tools::get_derived::read_fresh(project, |fresh| {
            Ok((
                query::problems(&fresh.conn)?,
                query::documents(&fresh.conn)?,
            ))
        })
        .await?;
    let ids = crate::librarian::tools::doc_ref::old_ids(ctx, project)?;
    Ok((
        key_violations(&problems, &ids),
        DocSource::derived(&project.git_root, documents, &ids),
    ))
}

/// One document of the session's own checkout as its derived index holds it (E4d Task 3b): what
/// scans 25-44 select on (`kind`, `status`), where its file is (`rel_path`, below the checkout
/// root, read through the read door like any other row's file), and how a row about it is named
/// (E4d-R3): `names` and the old id, through [`Violation::derived`].
#[derive(Debug, Clone)]
pub(super) struct DerivedDoc {
    pub(super) rel_path: String,
    pub(super) key: Option<String>,
    pub(super) kind: String,
    pub(super) status: String,
    pub(super) old_id: String,
    pub(super) names: DocNames,
}

/// Whether `git_root`, the repository a catalog row's directory lies in, is another checkout nested
/// strictly below the session checkout's `root` (a linked worktree under `.worktrees/`), rather
/// than `root` itself. Both sides go through `comparable` (production: `comparable_path`, the rule
/// `containing_root` applies), so one location in two spellings is the same checkout: the catalog's
/// Windows `//?/C:/…` against the session's `\\?\C:\…`, or a trailing separator. Strictly below
/// means a separator follows `root`, so a sibling sharing its prefix (`/r/co2` beside `/r/co`) is
/// not nested. Pure, so the rule is tested on every host with either spelling.
pub(super) fn nested_checkout(
    root: &Path,
    git_root: &Path,
    comparable: impl Fn(&Path) -> Vec<u8>,
) -> bool {
    let (root, git_root) = (comparable(root), comparable(git_root));
    git_root.len() > root.len() && git_root.starts_with(&root) && git_root[root.len()] == b'/'
}

/// Where scans 25-44 take their documents from (E4d Task 3b).
///
/// `Old` is the old catalog: each scan runs its own query, as it did before this type existed, so
/// a report that is not opted in (or whose derived index could not be read) is what it was (C1).
/// `Derived` holds the `document` rows of the session's own checkout (`root`, its git root): a scan
/// takes those in place of the old catalog's rows under `root`, and keeps the old catalog's rows
/// of every other checkout (another repository, or the main checkout of a linked-worktree session)
/// until the fan-out reads their own indexes.
#[derive(Debug, Default)]
pub(super) enum DocSource {
    #[default]
    Old,
    Derived {
        root: PathBuf,
        docs: Vec<DerivedDoc>,
    },
}

impl DocSource {
    /// The documents of the checkout at `root`, from its derived `document` rows, each named by
    /// [`DocNames`] (a key two documents hold keeps the id, [`DocNames::shared`]; a document with
    /// no key keeps it too) and given its old id from `ids`.
    pub(super) fn derived(
        root: &Path,
        rows: Vec<crate::librarian::derived::query::DocumentRow>,
        ids: &crate::librarian::tools::doc_ref::OldIds,
    ) -> DocSource {
        let mut holders: std::collections::BTreeMap<String, usize> = Default::default();
        for row in &rows {
            if let Some(key) = &row.key {
                *holders.entry(key.clone()).or_insert(0) += 1;
            }
        }
        let docs = rows
            .into_iter()
            .map(|row| {
                let shared = row
                    .key
                    .as_ref()
                    .map_or(1, |key| holders.get(key).copied().unwrap_or(1));
                DerivedDoc {
                    names: DocNames::from_row(&row).shared(shared),
                    old_id: ids.id_for(&row.rel_path),
                    rel_path: row.rel_path,
                    key: row.key,
                    kind: row.kind,
                    status: row.status,
                }
            })
            .collect();
        DocSource::Derived {
            root: root.to_path_buf(),
            docs,
        }
    }

    /// The documents a scan reads, in `abs_path` order. `sql` is the scan's own query over the old
    /// catalog, selecting `abs_path` alone, `(id, abs_path)`, or `(id, abs_path, status)`; `keep`
    /// is the same selection over a derived document (its `WHERE`, as a predicate).
    ///
    /// On `Old` this is the query's rows and nothing else. On `Derived` the query's rows of the
    /// session's checkout are replaced by the derived documents `keep` accepts, and the rest stay:
    /// a row is the checkout's when it lies under the checkout root and not inside another
    /// checkout nested there (a linked worktree under `.worktrees/`, whose `.git` sits below the
    /// root; its rows are that checkout's, which this index does not hold).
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
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        if let DocSource::Derived { root, docs } = self {
            let roots = [root.clone()];
            // Directory -> whether it lies in a checkout nested under `root`, asked once each.
            let mut nested: std::collections::HashMap<PathBuf, bool> = Default::default();
            out.retain(|d| {
                let path = Path::new(&d.abs_path);
                if crate::librarian::tools::containing_root(&roots, path).is_none() {
                    return true;
                }
                let dir = path.parent().unwrap_or(path);
                *nested.entry(dir.to_path_buf()).or_insert_with(|| {
                    crate::librarian::current_project::lookup_git_root(dir).is_some_and(
                        |git_root| {
                            nested_checkout(
                                root,
                                &git_root,
                                crate::librarian::tools::comparable_path,
                            )
                        },
                    )
                })
            });
            out.extend(docs.iter().filter(|d| keep(d)).map(|d| ScanDoc {
                id: d.old_id.clone(),
                abs_path: root.join(&d.rel_path).to_string_lossy().into_owned(),
                status: d.status.clone(),
                names: Some(d.names.clone()),
            }));
            out.sort_by(|a, b| a.abs_path.cmp(&b.abs_path));
        }
        Ok(out)
    }

    /// The status of the document of this checkout whose old id is `id` (a hex id is an old id),
    /// on `Derived`; `None` on `Old` or when no document has that old id.
    pub(super) fn status_of_old_id(&self, id: &str) -> Option<&str> {
        match self {
            DocSource::Old => None,
            DocSource::Derived { docs, .. } => docs
                .iter()
                .find(|d| d.old_id == id)
                .map(|d| d.status.as_str()),
        }
    }

    /// The status of the one document of this checkout whose key is `key`, on `Derived`; `None`
    /// on `Old`, when no document holds the key, or when several do (it names none of them).
    pub(super) fn status_of_key(&self, key: &str) -> Option<&str> {
        let DocSource::Derived { docs, .. } = self else {
            return None;
        };
        let mut holders = docs.iter().filter(|d| d.key.as_deref() == Some(key));
        match (holders.next(), holders.next()) {
            (Some(only), None) => Some(only.status.as_str()),
            _ => None,
        }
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
}

impl ScanDoc {
    /// A row about this document: the old path's `artifact_id` = the catalog id and `path` =
    /// `abs_path`; the derived path's [`Violation::derived`] (`path` = `rel_path`, `key`, and the
    /// old id only where the key cannot address the document).
    pub(super) fn violation(&self, check: &str, detail: impl Into<String>) -> Violation {
        match &self.names {
            None => Violation::new(check, Some(self.id.clone()), self.abs_path.clone(), detail),
            Some(names) => Violation::derived(check, names, &self.id, detail),
        }
    }

    /// The same for a scan whose old rows carry no `artifact_id` (its query selects no id).
    pub(super) fn violation_without_id(&self, check: &str, detail: impl Into<String>) -> Violation {
        match &self.names {
            None => Violation::new(check, None, self.abs_path.clone(), detail),
            Some(names) => Violation::derived(check, names, &self.id, detail),
        }
    }

    /// How a detail names this document: `rel_path` on the derived path (G6: never an absolute
    /// path), `abs_path` on the old one, as it did.
    pub(super) fn shown_path(&self) -> &str {
        match &self.names {
            None => &self.abs_path,
            Some(names) => &names.rel_path,
        }
    }
}

/// A check that tried the derived path and could not run (E4d-R14): its name, why, and the
/// checkout it did not cover, by [`checkout_name`] (never a path). Published in
/// `summary.not_run`.
///
/// [`checkout_name`]: crate::librarian::derived::fanout::checkout_name
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct NotRun {
    pub(super) check: String,
    pub(super) reason: String,
    pub(super) scope: String,
}

/// What the derived half of a report gathered before the catalog lock (E4d-R14, R17).
#[derive(Debug)]
pub(super) enum DerivedChecks {
    /// The repository has not opted in (`derived_checkout` is `None`): the old path, whose
    /// `by_check` key set and rows are what they were before the derived checks existed (C1).
    OldPath,
    /// The derived path was tried: the rows of the derived checks that ran, the checks that ran,
    /// the checks that did not, each with its reason, and where scans 25-44 take their documents
    /// from (the derived index when it was read, else the old catalog).
    Tried {
        rows: Vec<Violation>,
        ran: Vec<Check>,
        not_run: Vec<NotRun>,
        docs: DocSource,
    },
}

/// Run doctor's derived checks (the key checks, `Check::is_derived_path_only`) and read the
/// documents scans 25-44 take from the derived index ([`DocSource`]), before the catalog lock,
/// and never refuse the report for them (E4d-R14): a repository that has not opted in is
/// [`DerivedChecks::OldPath`]; one whose opt-in git cannot read, or whose derived index will not
/// open or read, gets a `not_run` entry per derived check while the catalog checks still run, and
/// scans 25-44 read the old catalog.
///
/// A refusal of [`derived_checkout`](crate::librarian::tools::derived_checkout) counts as a run that tried the derived
/// path: whether the repository opted in is not known, and a quiet old-path answer would hide that
/// the key checks of an opted-in repository did not run. A check that did not run is not a key of
/// `by_check`, whose zero means "ran and found nothing" (E4d-R10).
pub(super) async fn read_derived_checks(ctx: &ToolContext) -> DerivedChecks {
    let derived: Vec<Check> = Check::ALL
        .iter()
        .copied()
        .filter(|c| c.is_derived_path_only())
        .collect();
    let not_run = |e: &anyhow::Error, root: &Path| DerivedChecks::Tried {
        rows: Vec::new(),
        ran: Vec::new(),
        docs: DocSource::Old,
        not_run: derived
            .iter()
            .map(|c| NotRun {
                check: c.as_str().to_string(),
                reason: crate::librarian::derived::fanout::failure_text(e, root),
                scope: crate::librarian::derived::fanout::checkout_name(root),
            })
            .collect(),
    };
    match crate::librarian::tools::derived_checkout(ctx) {
        Ok(None) => DerivedChecks::OldPath,
        Ok(Some(project)) => match read_key_violations(ctx, project).await {
            Ok((rows, docs)) => DerivedChecks::Tried {
                rows,
                ran: derived.clone(),
                not_run: Vec::new(),
                docs,
            },
            Err(e) => not_run(&e, &project.git_root),
        },
        // `derived_checkout` refuses only with a current project (it answers `None` first
        // without one), so the checkout to name is there.
        Err(e) => match ctx.current_project.as_deref() {
            Some(cp) => not_run(&e, &cp.git_root),
            None => DerivedChecks::OldPath,
        },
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
pub(super) fn key_violations(
    problems: &[crate::librarian::derived::query::ProblemRecord],
    ids: &crate::librarian::tools::doc_ref::OldIds,
) -> Vec<Violation> {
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
